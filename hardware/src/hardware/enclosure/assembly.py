"""Cross-check SolidCraft parts and assemble their STEP solids in the PCB frame."""
from collections import deque
from decimal import Decimal
import itertools
import json
import math
from pathlib import Path

from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.GeomAbs import GeomAbs_Cylinder, GeomAbs_Plane
from OCP.TopoDS import TopoDS
from OCP.Bnd import Bnd_Box
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import BRepBuilderAPI_Transform
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepExtrema import BRepExtrema_DistShapeShape
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_Reader, STEPControl_Writer, STEPControl_AsIs
from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE, TopAbs_REVERSED, TopAbs_FORWARD
from OCP.TopExp import TopExp_Explorer
from OCP.gp import gp_Ax1, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec


def require(condition):
    if not condition:
        raise ValueError("Invalid assembly or inconsistent readback")


def read(path):
    reader = STEPControl_Reader()
    require(reader.ReadFile(path) == IFSelect_RetDone and reader.TransferRoots())
    shape = reader.OneShape()
    require(BRepCheck_Analyzer(shape).IsValid())
    return shape


def solids(shape):
    explorer = TopExp_Explorer(shape, TopAbs_SOLID)
    while explorer.More():
        yield explorer.Current()
        explorer.Next()


def bounds(shape):
    box = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, box)
    return box.CornerMin().Coord() + box.CornerMax().Coord()


def properties(shape):
    props = GProp_GProps()
    # Adaptive integration keeps trimmed conical faces accurate.
    BRepGProp.VolumeProperties_s(shape, props, 1e-7)
    return props


def volume(shape):
    return abs(properties(shape).Mass())


def near(a, b, tol=0.005):
    return len(a) == len(b) and all(abs(x-y) <= tol for x, y in zip(a, b))


def verify(shape, expected, size):
    actual = volume(shape)
    require(actual > 0 and math.isclose(actual, expected, rel_tol=0.001))
    require(near(bounds(shape), size))
    return actual


def axis(part, body, index):
    feature = part["features"][index-1]
    x, y, _ = (0, 0, 0) if feature["kind"] == "fastener" else feature["at"]
    faces = TopExp_Explorer(body, TopAbs_FACE)
    while faces.More():
        surface = BRepAdaptor_Surface(TopoDS.Face(faces.Current()))
        if surface.GetType() == GeomAbs_Cylinder:
            ax = surface.Cylinder().Axis()
            if abs(ax.Direction().Z()) > 1-1e-9 and near(ax.Location().Coord()[:2], (x, y), 1e-6):
                return x, y
        faces.Next()
    raise ValueError("No surviving cylindrical datum")


def members(feature, seed):
    x, y, _ = seed["at"]
    if feature["kind"] == "grid":
        for row in range(feature["rows"]):
            for col in range(feature["columns"]):
                yield x + col*feature["pitch_x"], y + row*feature["pitch_y"]
    elif feature["kind"] == "circular":
        cx, cy = feature["cx"], feature["cy"]
        for i in range(feature["count"]):
            angle = i * math.tau / feature["count"]
            c, s = math.cos(angle), math.sin(angle)
            yield cx + (x-cx)*c - (y-cy)*s, cy + (x-cx)*s + (y-cy)*c
    else:
        yield x, y
        twice = 2 * feature["distance"]
        yield (twice-x, y) if feature["axis"] == "x" else (x, twice-y)


def cylindrical_walls(body):
    faces = TopExp_Explorer(body, TopAbs_FACE)
    while faces.More():
        face = TopoDS.Face(faces.Current())
        faces.Next()
        surface = BRepAdaptor_Surface(face)
        if surface.GetType() != GeomAbs_Cylinder:
            continue
        cyl = surface.Cylinder()
        axis = cyl.Axis()
        if abs(axis.Direction().Z()) < 1-1e-9 or abs(surface.LastUParameter()-surface.FirstUParameter()-math.tau) > 1e-6:
            continue
        # A trimmed wall can still span a full turn in the parameter space.
        lo, hi = bounds(face)[2::3]
        props = GProp_GProps()
        BRepGProp.SurfaceProperties_s(face, props, 1e-7)
        if math.isclose(props.Mass(), math.tau*cyl.Radius()*(hi-lo), rel_tol=1e-6):
            yield (axis.Location().Coord()[:2], cyl.Radius()*2, face.Orientation(), (lo, hi))


def check_patterns(part, body, numbers):
    features = part["features"]
    if not any("seed" in f for f in features):
        return
    walls = list(cylindrical_walls(body))
    used = {}
    for i, f in enumerate(features):
        if "seed" not in f:
            continue
        seed = features[f["seed"]-1]
        side = TopAbs_REVERSED if seed["op"] == "cut" else TopAbs_FORWARD
        z = seed["at"][2]
        centers = list(members(f, seed))
        missing = []
        for n, xy in enumerate(centers):
            # A surviving wall may be shared only by repeat uses of the same original.
            owner = (f["seed"], 0) if n == 0 else (i+1, n)
            match = next((k for k, (center, diameter, orientation, (lo, hi)) in enumerate(walls)
                          if orientation == side and near(center, xy, 1e-5)
                          and abs(diameter-seed["diameter"]) <= 1e-5
                          and min(hi, z+seed["height"])-max(lo, z) > 1e-6
                          and used.get(k, owner) == owner), None)
            if match is None:
                missing.append(xy)
            else:
                used[match] = owner
        report.setdefault("patterns", []).append(dict(part=part["name"], feature=numbers[i],
            seed=numbers[f["seed"]-1], kind=f["kind"], diameter=seed["diameter"],
            centerZ=z+seed["height"]/2,
            expected=len(centers), verified=len(centers)-len(missing), missing=missing))
        if missing:
            report["issues"].append(f"{part['name']} #{numbers[i]}: {len(missing)} unverified pattern walls")


def placement(part, body):
    pose = gp_Trsf()
    mate = part.get("mate")
    angle = mate["angle"] if mate else part.get("turn") or 0
    pose.SetRotation(gp_Ax1(gp_Pnt(), gp_Dir(0, 0, 1)), math.radians(angle))
    if part.get("tilt"):
        for direction, degrees in zip(((0, 1, 0), (1, 0, 0)), reversed(part["tilt"])):
            rotation = gp_Trsf()
            rotation.SetRotation(gp_Ax1(gp_Pnt(), gp_Dir(*direction)), math.radians(degrees))
            pose.Multiply(rotation)
    if mate:
        parent, base = local[part["parent"]]
        a = b = (0, 0)
        if mate.get("axes"):
            i, j = mate["axes"]
            a, b = axis(parent, base, i), axis(part, body, j)
        i, j = {"bottom": (2, 2), "top": (5, 5), "above": (5, 2), "below": (2, 5)}[mate["plane"]]
        pivot = gp_Pnt(*b, bounds(body)[j]).Transformed(pose)
        dest = gp_Pnt(*a, bounds(base)[i] + mate["distance"])
        pose.SetTranslationPart(gp_Vec(pivot, dest))
    else:
        pose.SetTranslationPart(gp_Vec(*part["at"]))
    at = pose.TranslationPart().Coord()
    require(all(abs(v) <= 1000 for v in at))
    if part.get("parent"):
        pose = poses[part["parent"]].Multiplied(pose)
    return pose, dict(at=at, turn=angle)



def faces_on(shape, z):
    explorer = TopExp_Explorer(shape, TopAbs_FACE)
    while explorer.More():
        face = TopoDS.Face(explorer.Current())
        surface = BRepAdaptor_Surface(face)
        if surface.GetType() == GeomAbs_Plane:
            plane = surface.Plane()
            if abs(plane.Axis().Direction().Z()) > 1-1e-10 and abs(plane.Location().Z()-z) <= 1e-6:
                yield face
        explorer.Next()


def contact_area(first, second, plane):
    z = bounds(first)[5 if plane == "above" else 2]
    area = 0
    for i, (a, b) in enumerate(itertools.product(faces_on(first, z), faces_on(second, z))):
        require(i < 256)
        common = BRepAlgoAPI_Common(a, b)
        require(common.IsDone())
        props = GProp_GProps()
        BRepGProp.SurfaceProperties_s(common.Shape(), props)
        area += props.Mass()
    return area


def surfaces(name, index, inside, frame):
    part, body = local[name]
    x, y = axis(part, body, index)
    feature = part["features"][index-1]
    center = gp_Pnt(x, y, 0).Transformed(frame.Multiplied(poses[name]))
    faces = TopExp_Explorer(transformed(bodies[name], frame), TopAbs_FACE)
    while faces.More():
        face = TopoDS.Face(faces.Current())
        faces.Next()
        surf = BRepAdaptor_Surface(face)
        if surf.GetType() != GeomAbs_Cylinder or face.Orientation() != (TopAbs_REVERSED if inside else TopAbs_FORWARD):
            continue
        cylinder = surf.Cylinder()
        ax = cylinder.Axis()
        if abs(ax.Direction().Z()) < 1-1e-9 or not near(ax.Location().Coord()[:2], center.Coord()[:2], 1e-6):
            continue
        if feature["kind"] == "cylinder" and (abs(2*cylinder.Radius()-feature["diameter"]) > 1e-6
                                               or (feature["op"] == "cut") != inside):
            continue
        if abs(surf.LastUParameter()-surf.FirstUParameter()-math.tau) < 1e-6:
            yield 2*cylinder.Radius(), bounds(face)[2::3]


def fit_check(parent, child, mate):
    fit = mate["fit"]
    (b0, b1), (s0, s1), (lo, hi) = ([Decimal(str(n)) for n in fit[k]] for k in ("bore", "shaft", "required"))
    low, high = b0-s1, b1-s0
    result = dict(**fit, measured=[float(low), float(high)], margin=float(min(low-lo, hi-high)))
    i, j = mate["axes"]
    frame = poses[parent].Inverted()
    pairs = [(b, s) for b, s in itertools.product(surfaces(parent, i, True, frame), surfaces(child, j, False, frame))
             if min(b[1][1], s[1][1])-max(b[1][0], s[1][0]) > 1e-5]
    if len(pairs) != 1:
        return dict(result, status="ambiguous_geometry")
    (bore, _), (shaft, _) = pairs[0]
    result.update(nominal=[bore, shaft])
    if any(not a-1e-6 <= n <= b+1e-6 for n, (a, b) in zip((bore, shaft), (fit["bore"], fit["shaft"]))):
        return dict(result, status="outside_limits")
    return dict(result, status="clear" if lo <= low and high <= hi else "out_of_range")


def hardware_bom(parts):
    refs = {"socket_head_cap_screw": "ISO 4762", "washer": "ISO 7089", "hex_nut": "ISO 4032",
            "brass_standoff": "05.03.103"}
    rows = {}
    for part in parts:
        feature = part["features"][0]
        if feature["kind"] != "fastener":
            continue
        family, size, length = feature["family"], feature["size"], feature.get("length")
        row = rows.setdefault((family, size, length), dict(family=family, size=size, length=length,
                              reference=refs[family], occurrences=[], quantity=0, simplified=True))
        row["occurrences"].append(part["name"])
        row["quantity"] += 1
    return list(rows.values())


def transformed(shape, pose):
    return BRepBuilderAPI_Transform(shape, pose, True).Shape()


def measure(a, b, first, second):
    common = BRepAlgoAPI_Common(first, second)
    require(common.IsDone())
    overlap = volume(common.Shape())
    distance = BRepExtrema_DistShapeShape(first, second)
    require(distance.IsDone())
    actual = distance.Value()
    # The case seats on the PCB and lid. Only moving/custom parts need the requested gap.
    constrained = a in local or a in cables or b in cables
    minimum = gap + (margin if "PCBA" in (a, b) else 0) if constrained else 0
    status = "overlap" if overlap > 1e-6 else "gap" if actual + 1e-6 < minimum else "clear"
    return dict(pair=[a, b], status=status, minimum=minimum, overlap=overlap, gap=actual)


def transmission(m):
    normal = gp_Vec(gp_Dir(*m["axis"]))
    pivot = gp_Pnt(*m["pivot"])
    omega = abs(math.radians(m["angle"]))
    # Each entry gives the initial pivot, maximum angular and linear rates per unit t.
    groups = {m["part"]: (pivot, omega, math.hypot(*m["travel"]))}
    cranks = {}
    for d in m.get("drives", []):
        if d["kind"] == "gear":
            a, b = d["teeth"]
            groups[d["part"]] = (gp_Pnt(*d["pivot"]), omega*a/b, 0)
        else:
            r, length = d["radius"], d["length"]
            side = normal.Crossed(gp_Vec(*d["direction"])).Normalized()
            forward = side.Crossed(normal).Normalized()
            cranks[d["rod"]] = (forward, side)
            # |d asin(r sin(theta)/L)/d theta| <= r/L because L > r.
            groups[d["rod"]] = (pivot.Translated(forward.Multiplied(r)), omega*r/length, omega*r)
            groups[d["slider"]] = (pivot, 0, 2*omega*r)

    def outputs(t):
        angle = m["angle"]*t
        theta = math.radians(angle)
        state = {m["part"]: (angle, [v*t for v in m["travel"]])}
        for d in m.get("drives", []):
            if d["kind"] == "gear":
                a, b = d["teeth"]
                state[d["part"]] = (-angle*a/b, [0, 0, 0])
            else:
                forward, side = cranks[d["rod"]]
                r, length = d["radius"], d["length"]
                dx, dy = r*(math.cos(theta)-1), r*math.sin(theta)
                shift = forward.Multiplied(dx).Added(side.Multiplied(dy))
                stroke = dx + math.sqrt(length**2-dy**2)-length
                state[d["rod"]] = (-math.degrees(math.asin(dy/length)), shift.Coord())
                state[d["slider"]] = (0, forward.Multiplied(stroke).Coord())
        return state

    return groups, outputs


def removal_check(sequence):
    removed = []
    steps = []
    remaining = 240
    for index, item in enumerate(sequence):
        name, direction = item["part"], item["direction"]
        dim, sign = "XYZ".index(direction[1]), 1 if direction[0] == "+" else -1
        fixed = [other for other in bodies if other != name and other not in removed]
        box = bounds(bodies[name])
        # The trailing face must clear the farthest remaining extent along this axis.
        near = sign*box[dim if sign > 0 else dim+3]
        far = max(sign*bounds(bodies[other])[dim+3 if sign > 0 else dim] for other in fixed)
        distance = max(box[dim+3]-box[dim], far-near+gap+margin)+1
        travel = [0, 0, 0]
        travel[dim] = sign*distance
        m = dict(part=name, axis=[0, 0, 1], pivot=[0, 0, 0], angle=0, travel=travel, steps=2, adaptive=True)
        # Reserve the endpoints and midpoint for every later extraction.
        reserve = 3*sum(len(fixed)-j for j in range(1, len(sequence)-index))
        step = motion_check(m, removed, remaining-reserve)
        step.update(direction=direction, removed=removed.copy(), distance=distance)
        steps.append(step)
        remaining -= step["sweep"]["checks"]
        if step["sweep"]["status"] != "clear":
            break
        removed.append(name)
    complete = len(removed) == len(sequence)
    return dict(steps=steps, checks=240-remaining, skipped=len(sequence)-len(steps),
                insertion=list(reversed(removed)) if complete else [])


def motion_check(m, removed=None, budget=240):
    groups, outputs = transmission(m)
    owners = {}
    for part in plan["parts"]:
        name = part["name"]
        if name in groups:
            owners[name] = name
        elif removed is None and part.get("parent") in owners:
            owners[name] = owners[part["parent"]]
    moving = list(owners)
    fixed = [name for name in bodies if name not in owners and name not in (removed or [])]
    pairs = [(a, b) for a in moving for b in fixed]
    pairs.extend((a, b) for a, b in itertools.combinations(moving, 2) if owners[a] != owners[b])
    require(pairs and len(pairs)*(m["steps"]+1) <= budget)
    axes = {name: gp_Ax1(point, gp_Dir(*m["axis"])) for name, (point, _, _) in groups.items()}
    samples = {}

    def sample(t):
        state = outputs(t)
        poses = {}
        for root, (angle, travel) in state.items():
            rotation, shift = gp_Trsf(), gp_Trsf()
            rotation.SetRotation(axes[root], math.radians(angle))
            shift.SetTranslation(gp_Vec(*travel))
            poses[root] = shift.Multiplied(rotation)
        placed = bodies.copy()
        for name, root in owners.items():
            placed[name] = transformed(bodies[name], poses[root])
        checks = [measure(a, b, placed[a], placed[b]) for a, b in pairs]
        worst = min(checks, key=lambda row: (row["status"] != "overlap", row["gap"]-row["minimum"], -row["overlap"]))
        samples[t] = dict(worst, t=t, angle=m["angle"]*t, violations=sum(c["status"] != "clear" for c in checks))
        if m.get("drives"):
            samples[t]["outputs"] = [dict(part=root, angle=angle, travel=travel)
                                     for root, (angle, travel) in state.items() if root != m["part"]]

    grid = [i/m["steps"] for i in range(m["steps"]+1)]
    for t in grid:
        sample(t)
    result = dict(spec=m, moving=moving, fixed=fixed, sampled=True)
    if m.get("drives"):
        result["groups"] = [dict(part=root, pivot=point.Coord(), members=[n for n in moving if owners[n] == root])
                            for root, (point, _, _) in groups.items()]
    if m.get("adaptive"):
        speeds = {}
        for name, root in owners.items():
            point, angular, linear = groups[root]
            normal = gp_Vec(axes[root].Direction())
            box = bounds(bodies[name])
            radius = max(gp_Vec(point, gp_Pnt(*corner)).Crossed(normal).Magnitude()
                         for corner in itertools.product(*zip(box[:3], box[3:])))
            speeds[name] = linear + angular*radius
        # Two approaching bodies can close a gap at the sum of their speed bounds.
        speed = max(speeds[a]+speeds.get(b, 0) for a, b in pairs)
        result["sweep"] = refine(speed, len(pairs), grid, samples, sample, budget)
    frames = [dict(samples[t], step=i) for i, t in enumerate(sorted(samples))]
    failed = sum(bool(f["violations"]) for f in frames)
    if failed:
        report["issues"].append(f"{m['part']}: {failed} sampled poses failed")
    return dict(result, frames=frames, failed=failed)


def refine(speed, pairs, grid, samples, sample, budget):
    pending = deque((a, b, 0) for a, b in zip(grid, grid[1:]))
    unresolved = []
    covered = blocked = 0
    lower = None
    while pending:
        a, b, depth = pending.popleft()
        left, right = samples[a], samples[b]
        span = speed*(b-a)
        if left["violations"] or right["violations"]:
            if (left["violations"] and right["violations"]) or span <= 0.01 or depth == 12 or (len(samples)+1)*pairs > budget:
                blocked += 1
                continue
        else:
            # Endpoint margins bound the minimum along the interval by the triangle inequality.
            bound = (left["gap"]-left["minimum"] + right["gap"]-right["minimum"] - span)/2
            if bound > 1e-5:
                covered += 1
                lower = bound if lower is None else min(lower, bound)
                continue
            if depth == 12 or (len(samples)+1)*pairs > budget:
                unresolved.append(dict(start=a, end=b, reason="depth" if depth == 12 else "budget"))
                continue
        mid = (a+b)/2
        sample(mid)
        pending.extend(((a, mid, depth+1), (mid, b, depth+1)))
    if unresolved:
        report["issues"].append(f"Motion: {len(unresolved)} unresolved intervals")
    state = "blocked" if blocked else "unresolved" if unresolved else "clear"
    return dict(status=state, covered=covered, blocked=blocked, unresolved=sorted(unresolved, key=lambda r: r["start"]),
                checks=len(samples)*pairs, added=len(samples)-len(grid), pathBound=speed,
                marginBound=lower if state == "clear" else None)


def mass_properties(parts):
    missing, items = [], []
    for part, row in zip(parts, report["parts"]):
        name, material = part["name"], part.get("material")
        if not material:
            missing.append(name)
            continue
        native, = json.loads(Path(row["file"] + ".summary").read_text())["bodies"]
        require(native["material"] == material and native["density_g_cm3"] > 0)
        density = native["density_g_cm3"] / 1000
        props = properties(bodies[name])
        mass = props.Mass() * density
        require(mass > 0 and math.isclose(mass, native["mass_g"], rel_tol=0.001))
        tensor = props.MatrixOfInertia()
        inertia = [[tensor.Value(i+1, j+1)*density for j in range(3)] for i in range(3)]
        items.append(dict(name=name, material=material, densityGcm3=native["density_g_cm3"],
                          massG=mass, centerMm=props.CentreOfMass().Coord(), inertiaGmm2=inertia))

    result = dict(parts=items, missing=missing, scope="plan.parts", pose="initial")
    if missing:
        return result
    mass = sum(row["massG"] for row in items)
    center = [sum(row["massG"]*row["centerMm"][i] for row in items)/mass for i in range(3)]
    # STEP solids are already in assembly axes. Shift each centroidal tensor to the common center.
    inertia = [[0.0]*3 for _ in range(3)]
    for row in items:
        delta = [x-y for x, y in zip(row["centerMm"], center)]
        square = sum(v*v for v in delta)
        for i, j in itertools.product(range(3), repeat=2):
            shift = (square if i == j else 0) - delta[i]*delta[j]
            inertia[i][j] += row["inertiaGmm2"][i][j] + row["massG"]*shift
    return dict(result, massG=mass, centerMm=center, inertiaGmm2=inertia)


def preview_mesh(name, shape):
    from OCP.BRepMesh import BRepMesh_IncrementalMesh
    from OCP.StlAPI import StlAPI_Writer
    mesh = BRepMesh_IncrementalMesh(shape, 0.05, False, 0.35, False)
    require(mesh.IsDone())
    stl = StlAPI_Writer()
    stl.ASCIIMode = False
    require(stl.Write(shape, "preview.stl"))
    Path("preview.stl").rename(f"view-{name}.stl")



job = json.loads(Path("job.json").read_text())
poses, bodies, local = {}, {}, {}
plan = job["plan"]
gap = plan.get("clearance", 0)
margin = 0
report = {"parts": [], "checks": [], "issues": [], "clearance": gap}
bom = hardware_bom(plan["parts"])
if bom:
    report["hardware"] = bom
    Path("hardware-bom.json").write_text(json.dumps(bom, indent=2))
writer = STEPControl_Writer()
for index, part in enumerate(plan["parts"], 1):
    name = part["name"]
    stem = f"part{index}"
    native, = json.loads(Path(stem + ".summary").read_text())["bodies"]
    require(native["closed"])
    body, = solids(read(stem + ".step"))
    bbox = native["bbox"]
    v = verify(body, native["volume_mm3"], bbox["min"] + bbox["max"])
    center = properties(body).CentreOfMass()
    require(near(center.Coord(), native["center_of_mass"]))
    check_patterns(part, body, job["featureNumbers"][index-1])
    pose, relative = placement(part, body)
    local[name] = part, body
    poses[name] = pose
    placed = BRepBuilderAPI_Transform(body, pose, True).Shape()
    require(writer.Transfer(placed, STEPControl_AsIs) == IFSelect_RetDone)
    report["parts"].append(dict(name=name, file=stem, volume=v, bounds=bounds(placed), relative=relative,
                                features=len(part["features"]), center=center.Transformed(pose).Coord(),
                                pose=[[pose.Value(i, j) for j in range(1, 5)] for i in range(1, 4)]))

require(writer.Write("assembly.step") == IFSelect_RetDone)
saved = list(solids(read("assembly.step")))
require(len(saved) == len(report["parts"]))
for part, shape in zip(report["parts"], saved):
    verify(shape, part["volume"], part["bounds"])
    require(near(properties(shape).CentreOfMass().Coord(), part["center"]))
    bodies[part["name"]] = shape

if any(p.get("material") for p in plan["parts"]):
    report["massProperties"] = mass_properties(plan["parts"])

if "board" in job:
    w, h, t = job["board"]
    pcb = read("pcba.step")
    # KiCad may export the substrate without outer copper and solder mask.
    substrate, = [s for s in solids(pcb) if near(bounds(s)[:5], [0, -h, 0, w, 0], 0.05)]
    frame = bounds(substrate)
    require(frame[5] > 0)
    margin = max(0, t - frame[5])
    report["board"] = dict(nominal=t, exported=frame[5], margin=margin)
    if plan.get("enclosure"):
        for name in ("Tray", "Lid"):
            shell, = solids(read(name.lower()+".step"))
            bodies[name] = shell
            require(writer.Transfer(shell, STEPControl_AsIs) == IFSelect_RetDone)
        report["enclosure"] = ["Tray", "Lid"]
    bodies["PCBA"] = pcb
    require(writer.Transfer(pcb, STEPControl_AsIs) == IFSelect_RetDone)
    if job["coverage"]["missing"]:
        report["issues"].append("PCBA: missing models")

cables = {}
for route in job["routes"]:
    name = route["name"]
    try:
        cables[name] = cable_solid(route)
    except Exception:
        Path("result.json").write_text(json.dumps({"invalidCable": name}))
        raise SystemExit(0)
    for reason in route["issues"]:
        report["issues"].append(f"{name}: {reason}")
    require(writer.Transfer(cables[name], STEPControl_AsIs) == IFSelect_RetDone)
if cables:
    report["cables"] = job["routes"]
    bodies.update(cables)
if "board" in job or cables:
    require(writer.Write("preview.step") == IFSelect_RetDone)

if plan.get("systemMass") is not None:
    report["systemMass"] = system_mass(plan["systemMass"])

for a, b in itertools.combinations(bodies, 2):
    first, second = bodies[a], bodies[b]
    check = measure(a, b, first, second)
    actual, status = check["gap"], check["status"]
    if b in local and local[b][0].get("parent") == a:
        mate = local[b][0].get("mate") or {}
        if mate.get("fit"):
            fit = fit_check(a, b, mate)
            check["fit"] = fit
            if status == "clear" and fit["status"] != "clear":
                status = "fit"
        if mate.get("contact"):
            frame = poses[a].Inverted()
            area = contact_area(transformed(first, frame), transformed(second, frame), mate["plane"]) if actual <= 1e-6 else 0
            check["contactArea"] = area
            if status == "clear" and area <= 1e-6:
                status = "no_contact"
    report["checks"].append(dict(check, status=status))
    if status != "clear":
        report["issues"].append(f"{a}/{b}: {status}")

if plan.get("removal"):
    report["removal"] = removal_check(plan["removal"])

if plan.get("motion"):
    report["motion"] = motion_check(plan["motion"])

Path("result.json").write_text(json.dumps(report, allow_nan=False))

if job.get("preview") and ("board" in job or cables):
    try:
        for name in bodies.keys() - local.keys():
            preview_mesh(name, bodies[name])
    except Exception:
        # The STEP snapshots remain usable if CAD mesh export is unavailable.
        pass
