"""Isolated Open CASCADE worker. Build shells and verify staged solids."""

import json
from pathlib import Path
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace, BRepBuilderAPI_MakePolygon
from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism
from OCP.gp import gp_Vec
from OCP.Bnd import Bnd_Box
from OCP.BRepBndLib import BRepBndLib

from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse, BRepAlgoAPI_Common
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_Reader, STEPControl_Writer, STEPControl_AsIs
from OCP.StlAPI import StlAPI_Writer
from OCP.TopAbs import TopAbs_SOLID, TopAbs_EDGE
from OCP.TopoDS import TopoDS
from OCP.BRepFilletAPI import BRepFilletAPI_MakeFillet
from OCP.BRepAdaptor import BRepAdaptor_Curve
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.TopExp import TopExp_Explorer


def prism(points, delta):
    wire = BRepBuilderAPI_MakePolygon()
    for point in points:
        wire.Add(gp_Pnt(*point))
    wire.Close()
    face = BRepBuilderAPI_MakeFace(wire.Wire()).Face()
    return BRepPrimAPI_MakePrism(face, gp_Vec(*delta)).Shape()


def sweep_boxes(motion):
    # The initial box and the prisms swept by its leading faces cover the full translation.
    dims = motion["size"]
    low = [v - d / 2 for v, d in zip(motion["from"], dims)]
    delta = [b - a for a, b in zip(motion["from"], motion["to"])]
    yield BRepPrimAPI_MakeBox(gp_Pnt(*low), *dims).Shape()
    for axis, dist in enumerate(delta):
        if dist == 0:
            continue
        points = []
        for a, b in ((0, 0), (1, 0), (1, 1), (0, 1)):
            p = low.copy()
            if dist > 0:
                p[axis] += dims[axis]
            i, j = (axis + 1) % 3, (axis + 2) % 3
            p[i] += a * dims[i]
            p[j] += b * dims[j]
            points.append(p)
        yield prism(points, delta)


def validate(shape):
    solids = TopExp_Explorer(shape, TopAbs_SOLID)
    if not solids.More() or not BRepCheck_Analyzer(shape).IsValid():
        raise ValueError("Invalid solid")
    solids.Next()
    if solids.More():
        raise ValueError("Disconnected solid")


def export(kind, shapes):
    body = None
    for item in shapes:
        if item["kind"] != kind:
            continue
        origin = gp_Pnt(*item["at"])
        size = item["size"]
        if item["bore"]:
            axis = gp_Ax2(origin, gp_Dir(0, 0, 1))
            post = BRepPrimAPI_MakeCylinder(axis, size[0] / 2, size[2]).Shape()
            bore = BRepPrimAPI_MakeCylinder(axis, item["bore"] / 2, size[2]).Shape()
            body = BRepAlgoAPI_Fuse(body, post).Shape()
            body = BRepAlgoAPI_Cut(body, bore).Shape()
        else:
            if item.get("polygon"):
                box = prism(
                    [[x, y, item["at"][2]] for x, y in item["polygon"]], [0, 0, size[2]]
                )
            else:
                box = BRepPrimAPI_MakeBox(origin, *size).Shape()
            if item["radius"]:
                fillet = BRepFilletAPI_MakeFillet(box)
                edges = TopExp_Explorer(box, TopAbs_EDGE)
                while edges.More():
                    edge = TopoDS.Edge(edges.Current())
                    curve = BRepAdaptor_Curve(edge)
                    if abs(curve.Line().Direction().Z()) > 0.99:
                        fillet.Add(item["radius"], edge)
                    edges.Next()
                box = fillet.Shape()
            if body is None:
                body = box
            elif item["cut"]:
                body = BRepAlgoAPI_Cut(body, box).Shape()
            else:
                body = BRepAlgoAPI_Fuse(body, box).Shape()
    validate(body)
    writer = STEPControl_Writer()
    if (
        writer.Transfer(body, STEPControl_AsIs) != IFSelect_RetDone
        or writer.Write(kind + ".step") != IFSelect_RetDone
    ):
        raise ValueError("STEP export failed")
    reader = STEPControl_Reader()
    if (
        reader.ReadFile(kind + ".step") != IFSelect_RetDone
        or reader.TransferRoots() != 1
    ):
        raise ValueError("STEP readback failed")
    validate(reader.OneShape())
    mesh = BRepMesh_IncrementalMesh(body, 0.02, False, 0.18)
    if not mesh.IsDone() or not StlAPI_Writer().Write(body, kind + ".stl"):
        raise ValueError("STL export failed")
    return reader.OneShape()


with open("geometry.json", encoding="utf8") as source:
    geometry = json.load(source)
tray, lid = [export(part, geometry) for part in ("tray", "lid")]


def interference(a, b):
    overlap = BRepAlgoAPI_Common(a, b)
    if not overlap.IsDone():
        raise ValueError("Intersection failed")
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(overlap.Shape(), props)
    volume = abs(props.Mass())
    if not volume >= 0:
        raise ValueError("Invalid volume")
    return volume


options = json.loads(Path("options.json").read_text())
checks = {"tray/lid": interference(tray, lid)}
report = {
    "pair": ["tray", "lid"],
    "volume_mm3": checks["tray/lid"],
    "scope": "STEP solids and optional translated probe only",
    "checks": checks,
}
bodies = {"tray": tray, "lid": lid}
if options["pcba"]:
    reader = STEPControl_Reader()
    if reader.ReadFile("pcba.step") != IFSelect_RetDone or not reader.TransferRoots():
        raise ValueError("Invalid PCBA")
    assembly = reader.OneShape()
    if not BRepCheck_Analyzer(assembly).IsValid():
        raise ValueError("Invalid PCBA geometry")
    solids = TopExp_Explorer(assembly, TopAbs_SOLID)
    aligned = False
    while solids.More():
        b = Bnd_Box()
        BRepBndLib.AddOptimal_s(solids.Current(), b)
        w, h, _ = options["board"]
        if all(
            abs(a - b) < 0.05
            for a, b in zip(
                b.CornerMin().Coord() + b.CornerMax().Coord()[:2], (0, -h, 0, w, 0)
            )
        ):
            aligned = True
        solids.Next()
    if not aligned:
        raise ValueError("Cannot verify PCB frame")
    for name, body in bodies.items():
        checks["pcba/" + name] = interference(assembly, body)
    bodies["pcba"] = assembly

def screw_checks(screw):
    top = Bnd_Box()
    for body in bodies.values():
        BRepBndLib.AddOptimal_s(body, top)
    above = top.CornerMax().Z() + 1
    closed = options["closed"]
    for mount in options["mounts"]:
        x, y, _ = mount["hole"]
        seat = mount["grip"]
        head = seat + screw["headHeight"]
        shoulder = head + screw["reach"]
        key = "screw#" + str(mount["index"]) + "/"

        def probe(name, diameter, start, end, targets):
            if end <= start:
                return
            axis = gp_Ax2(gp_Pnt(x, -y, start), gp_Dir(0, 0, 1))
            solid = BRepPrimAPI_MakeCylinder(axis, diameter / 2, end - start).Shape()
            for part in targets:
                checks[key + name + "/" + part] = interference(solid, bodies[part])

        # The only intended overlap is the shank below Z=0 in its own blind pilot.
        probe("shank", screw["diameter"], 0, seat, bodies)
        if "pcba" in bodies:
            probe("tip", screw["diameter"], -mount["penetration"][1], 0, ["pcba"])
        if not closed:
            probe("seated", screw["headDiameter"], seat, head, ["lid"])
        installed = [part for part in bodies if closed or part != "lid"]
        probe("head", screw["headDiameter"], seat, max(above, head), installed)
        probe("driver", screw["driverDiameter"], head, shoulder, installed)
        probe("handle", screw["handleDiameter"], shoulder, max(above, shoulder + 1), installed)


if options.get("screw"):
    screw_checks(options["screw"])
    report["scope"] = "STEP solids and nominal straight access envelopes, excluding thread engagement"
plug_count = 0
for item in geometry:
    if item["kind"] == "sweep":
        plug_count += 1
        key = "plug" if plug_count == 1 else f"plug{plug_count}"
        sweep = BRepPrimAPI_MakeBox(gp_Pnt(*item["at"]), *item["size"]).Shape()
        report[key + "_mm3"] = {
            name: interference(sweep, bodies[name]) for name in ("tray", "lid")
        }
        checks.update({key + "/" + k: v for k, v in report[key + "_mm3"].items()})
if options["motion"]:
    probes = list(sweep_boxes(options["motion"]))
    for name, body in bodies.items():
        checks["motion/" + name] = sum(interference(p, body) for p in probes)
report["conflicts"] = [key for key, value in checks.items() if value > 1e-6]
Path("interference.json").write_text(json.dumps(report, allow_nan=False))
