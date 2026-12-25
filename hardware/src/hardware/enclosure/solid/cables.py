def cable_solid(route):
    from OCP.BOPAlgo import BOPAlgo_ArgumentAnalyzer
    from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeWire, BRepBuilderAPI_MakeFace
    from OCP.BRepOffsetAPI import BRepOffsetAPI_MakePipe
    from OCP.GC import GC_MakeArcOfCircle
    from OCP.gp import gp_Ax2, gp_Circ

    path = BRepBuilderAPI_MakeWire()
    last = tangent = None
    for a, b in route.pop("runs"):
        start, end = gp_Pnt(*a), gp_Pnt(*b)
        if last is None:
            section = gp_Ax2(start, gp_Dir(gp_Vec(start, end)))
        else:
            arc = GC_MakeArcOfCircle(last, tangent, start).Value()
            path.Add(BRepBuilderAPI_MakeEdge(arc).Edge())
        path.Add(BRepBuilderAPI_MakeEdge(start, end).Edge())
        last, tangent = end, gp_Vec(start, end)
    line = GProp_GProps()
    BRepGProp.LinearProperties_s(path.Wire(), line)
    require(math.isclose(line.Mass(), route["length"], rel_tol=1e-7))
    route["centerMm"] = line.CentreOfMass().Coord()
    radius = route["diameter"]/2
    rim = BRepBuilderAPI_MakeEdge(gp_Circ(section, radius)).Edge()
    profile = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(rim).Wire()).Face()
    pipe = BRepOffsetAPI_MakePipe(path.Wire(), profile)
    require(pipe.IsDone())
    body, = solids(pipe.Shape())
    require(BRepCheck_Analyzer(body).IsValid())
    check = BOPAlgo_ArgumentAnalyzer()
    check.SetShape1(body)
    check.SelfInterMode = True
    check.Perform()
    require(not check.HasErrors() and not check.HasFaulty())
    expected = math.pi * radius**2 * route["length"]
    verify(body, expected, bounds(body))
    out = STEPControl_Writer()
    require(out.Transfer(body, STEPControl_AsIs) == IFSelect_RetDone)
    require(out.Write(route["file"]) == IFSelect_RetDone)
    saved, = solids(read(route["file"]))
    route["volume"] = verify(saved, expected, bounds(body))
    return saved
