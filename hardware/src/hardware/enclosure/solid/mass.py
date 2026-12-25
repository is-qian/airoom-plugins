def system_mass(config):
    items, missing, stale = [], [], []
    limit = config.get("limitG")

    def add(kind, name, mass, center, **basis):
        require(mass > 0 and math.isfinite(mass) and all(map(math.isfinite, center)))
        items.append(dict(kind=kind, name=name, massG=mass, centerMm=center, **basis))

    def uniform(kind, name, body, density):
        if density is None:
            missing.append(name)
            return
        props = properties(body)
        v = props.Mass()
        add(kind, name, v*density/1000, props.CentreOfMass().Coord(), volumeMm3=v, densityGcm3=density)

    mechanical = {r["name"]: r for r in report.get("massProperties", {}).get("parts", [])}
    for part in plan["parts"]:
        name = part["name"]
        if name not in mechanical:
            missing.append("part:" + name)
            continue
        row = mechanical[name]
        kind = "fastener" if part["features"][0]["kind"] == "fastener" else "part"
        add(kind, name, row["massG"], row["centerMm"], material=row["material"], densityGcm3=row["densityGcm3"])

    if "board" in job:
        board = config.get("pcba")
        if board is not None:
            if any(board.get(k) is None for k in ("massG", "x", "y", "z")):
                missing.append("PCBA")
            else:
                add("pcba", "PCBA", board["massG"], [board[k] for k in "xyz"])
        else:
            uniform("board", "PCB", substrate, config.get("boardDensityGcm3"))
            weights = config.get("componentG", {})
            refs = {p["reference"] for p in job["components"]}
            stale = sorted(set(weights) - refs)
            for part in job["components"]:
                ref = part["reference"]
                if not part["unique"] or ref not in weights:
                    missing.append("component:" + ref)
                    continue
                add("component", ref, weights[ref], part["centerMm"], estimatedCenter=True)
        for name in report.get("enclosure", []):
            uniform("case", name, bodies[name], config.get(name.lower()+"DensityGcm3"))

    for route, cable in zip(job["routes"], plan.get("cables", [])):
        name, rate = route["name"], cable.get("gramsPerMeter")
        if rate is None:
            missing.append(name)
            continue
        center = route["centerMm"]
        add("cable", name, route["length"]*rate/1000, center, gramsPerMeter=rate, lengthMm=route["length"])

    total = math.fsum(row["massG"] for row in items)
    result = dict(items=items, missing=missing, unknownRefs=stale, knownMassG=total, pose="initial", limitG=limit)
    if missing or stale:
        report["issues"].append("systemMass: incomplete")
        return dict(result, status="incomplete")
    center = [math.fsum(r["massG"]*r["centerMm"][i] for r in items)/total for i in range(3)]
    margin = None if limit is None else limit - total
    if margin is not None and abs(margin) < 1e-9:
        margin = 0.0
    exceeded = margin is not None and margin < 0
    if exceeded:
        report["issues"].append("systemMass: over_limit")
    return dict(result, massG=total, centerMm=center, status="over_limit" if exceeded else "clear",
                marginG=margin)
