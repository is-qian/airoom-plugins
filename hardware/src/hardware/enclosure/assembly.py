"""Cross-check SolidCraft parts and assemble their STEP solids in the PCB frame."""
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
from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE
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
    BRepGProp.VolumeProperties_s(shape, props)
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
    x, y, _ = part["features"][index-1]["at"]
    faces = TopExp_Explorer(body, TopAbs_FACE)
    while faces.More():
        surface = BRepAdaptor_Surface(TopoDS.Face(faces.Current()))
        if surface.GetType() == GeomAbs_Cylinder:
            ax = surface.Cylinder().Axis()
            if abs(ax.Direction().Z()) > 1-1e-9 and near(ax.Location().Coord()[:2], (x, y), 1e-6):
                return x, y
        faces.Next()
    raise ValueError("No surviving cylindrical datum")


def placement(part, body):
    pose = gp_Trsf()
    mate = part.get("mate")
    angle = mate["angle"] if mate else part.get("turn") or 0
    pose.SetRotation(gp_Ax1(gp_Pnt(), gp_Dir(0, 0, 1)), math.radians(angle))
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


job = json.loads(Path("job.json").read_text())
poses, bodies, local = {}, {}, {}
plan = job["plan"]
gap = plan.get("clearance", 0)
report = {"parts": [], "checks": [], "issues": [], "clearance": gap}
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

if "board" in job:
    w, h, t = job["board"]
    pcb = read("pcba.step")
    # KiCad may export the substrate without outer copper and solder mask.
    frame, = [b for b in map(bounds, solids(pcb)) if near(b[:5], [0, -h, 0, w, 0], 0.05)]
    require(frame[5] > 0)
    margin = max(0, t - frame[5])
    report["board"] = dict(nominal=t, exported=frame[5], margin=margin)
    bodies["PCBA"] = pcb
    require(writer.Transfer(pcb, STEPControl_AsIs) == IFSelect_RetDone)
    require(writer.Write("preview.step") == IFSelect_RetDone)
    if job["coverage"]["missing"]:
        report["issues"].append("PCBA: missing models")

for a, b in itertools.combinations(bodies, 2):
    first, second = bodies[a], bodies[b]
    common = BRepAlgoAPI_Common(first, second)
    require(common.IsDone())
    overlap = volume(common.Shape())
    distance = BRepExtrema_DistShapeShape(first, second)
    require(distance.IsDone())
    actual = distance.Value()
    minimum = gap + (margin if b == "PCBA" else 0)
    status = "overlap" if overlap > 1e-6 else "gap" if actual + 1e-6 < minimum else "clear"
    check = dict(pair=[a, b], minimum=minimum, overlap=overlap, gap=actual)
    if b in local and local[b][0].get("parent") == a:
        mate = local[b][0].get("mate") or {}
        if mate.get("contact"):
            area = contact_area(first, second, mate["plane"]) if actual <= 1e-6 else 0
            check["contactArea"] = area
            if status == "clear" and area <= 1e-6:
                status = "no_contact"
    report["checks"].append(dict(check, status=status))
    if status != "clear":
        report["issues"].append(f"{a}/{b}: {status}")

Path("result.json").write_text(json.dumps(report, allow_nan=False))
