"""Fixed IPC operations on a staged KiCad document."""

import json
import math
import os
from pathlib import Path
import subprocess
import sys
import time

from google.protobuf import descriptor_pb2, descriptor_pool, message_factory
import pynng

runtime = Path(sys.argv[1])
source = Path(sys.argv[2])
request = json.loads(Path("request.json").read_text())
descriptor = (runtime / "share/backplane/api.desc").read_bytes()
pool = descriptor_pool.DescriptorPool()
for file in descriptor_pb2.FileDescriptorSet.FromString(descriptor).file:
    pool.Add(file)


def message(name, **kwargs):
    return message_factory.GetMessageClass(pool.FindMessageTypeByName("kiapi." + name))(
        **kwargs
    )


def call(name, **kwargs):
    packet = message("common.ApiRequest", header={"client_name": "airoom"})
    packet.message.Pack(message(name, **kwargs))
    for _ in range(80):
        sock.send(packet.SerializeToString())
        response = message("common.ApiResponse").FromString(sock.recv())
        if response.status.status != 4:
            break
        time.sleep(0.05)
    if response.status.status != 1:
        raise ValueError(name)
    kind = response.message.TypeName()
    if kind and kind != "google.protobuf.Empty":
        return message_factory.GetMessageClass(
            pool.FindMessageTypeByName(kind)
        ).FromString(response.message.value)


def number(value, low=-1e12, high=1e12):
    if (
        type(value) not in (float, int)
        or not math.isfinite(value)
        or not low <= value <= high
    ):
        raise ValueError()
    return value


def project_parts(plan):
    rows = request["netlist"]["rows"]
    refs = [r[1] for r in rows if r[0] == "component"]
    models = plan["models"]
    if not refs or len(set(refs)) != len(refs) or set(refs) != set(models):
        raise ValueError("Provide a model or explicit port for every reference")
    nodes = {plan["ground"]: 0}
    seen = set()
    pins = {ref: {} for ref in refs}
    for _, name, connections in (r for r in rows if r[0] == "net"):
        if not name or name in seen:
            raise ValueError()
        seen.add(name)
        nodes.setdefault(name, len(nodes))
        for label in connections.split(" · "):
            ref, pin = label.rsplit(".", 1)
            if pin in pins[ref]:
                raise ValueError()
            pins[ref][pin] = nodes[name]
    if plan["ground"] not in seen:
        raise ValueError()
    parts, ports, devices = [], [], []
    for ref, model in sorted(models.items()):
        if model == "port":
            ports.append(ref)
            continue
        mapped = set()
        for kind, order, value in model if isinstance(model[0], list) else [model]:
            if len(order) != (3 if kind == "NMOS" else 2) or len(set(order)) != len(
                order
            ):
                raise ValueError("Check model pin mapping")
            mapped.update(order)
            nets = [pins[ref][p] for p in order]
            if kind in ("D", "NMOS"):
                devices.append((kind, nets, value))
            else:
                parts.append([kind, *nets, value])
        if mapped != set(pins[ref]):
            raise ValueError("Check model pin mapping")
    for kind, a, b, value in plan.get("sources", []):
        if kind not in ("V", "I"):
            raise ValueError()
        parts.append([kind, nodes[a], nodes[b], value])
    if (
        {n for _, a, b, _ in parts for n in (a, b)}
        | {n for _, ns, _ in devices for n in ns}
    ) != set(nodes.values()):
        raise ValueError("Every net must participate")
    return parts, {i: name for name, i in nodes.items()}, ports, devices


def simulate(doc, plan):
    # Generate every SPICE token here, including identifiers and measurement names.
    project = "models" in plan
    if ("parts" in plan and project) or (
        not project and ("ground" in plan or "sources" in plan)
    ):
        raise ValueError()
    parts, labels, ports, devices = (
        project_parts(plan) if project else (plan["parts"], {}, [], [])
    )
    if not 1 <= len(parts) <= 64 or len(devices) > 64:
        raise ValueError()
    names = set()
    for kind, a, b, value in parts:
        if (
            kind not in ("R", "V", "I", "C", "L")
            or a == b
            or not all(type(n) is int and 0 <= n <= 64 for n in (a, b))
        ):
            raise ValueError()
        number(value, 1e-15 if kind in ("R", "C", "L") else -1e12)
        names.update((a, b))
    extra = []
    for i, (kind, nets, params) in enumerate(devices):
        names.update(nets)
        if kind == "D":
            a, k = nets
            saturation, emission, resistance = params
            extra.extend(
                [
                    f"D{i} {a} {k} di{i}",
                    f".model di{i} D(IS={number(saturation, 1e-40, 1):.12e} N={number(emission, 0.1, 20):.12e} RS={number(resistance, 0, 1e6):.12e})",
                ]
            )
        else:
            d, g, s = nets
            vt, kp = params
            extra.extend(
                [
                    f"M{i} {d} {g} {s} {s} mt{i} L=1u W=1u",
                    f".model mt{i} NMOS(LEVEL=1 VTO={number(vt, -100, 100):.12e} KP={number(kp, 1e-12, 1e5):.12e})",
                ]
            )
    if 0 not in names:
        raise ValueError()
    if set(plan) - {
        "models",
        "ground",
        "sources",
        "parts",
        "target",
        "pulse",
        "probe",
        "vary",
        "tran",
        "sweep",
    }:
        raise ValueError()
    index = plan.get("vary", 1)
    if type(index) != int or not 1 <= index <= len(parts):
        raise ValueError()
    target = plan.get("target")
    tran = plan.get("tran")
    command = ".op"
    probe = plan.get("probe")
    if probe is not None:
        labels_by_name = {labels.get(n, str(n)): n for n in names if n}
        if not isinstance(probe, list) or not 1 <= len(probe) <= 16:
            raise ValueError()
        names = {labels_by_name[s] for s in probe} | {0}
    if tran is not None:
        dt, stop = (number(x, 1e-12, 10) for x in tran)
        if not 5 <= stop / dt <= 2000 or len(names) > 17 or target is not None:
            raise ValueError()
        command = f".tran {dt:.12e} {stop:.12e}"
    if "pulse" in plan and (
        tran is None
        or type(plan["pulse"]) != int
        or not 1 <= plan["pulse"] <= len(parts)
        or parts[plan["pulse"] - 1][0] != "V"
    ):
        raise ValueError()
    rows, waves, candidates, dc = [], [], [], []
    samples = plan.get("sweep", [1])
    if not isinstance(samples, list) or not 1 <= len(samples) <= (
        3 if tran is not None else 16
    ):
        raise ValueError()
    for factor in samples:
        number(factor, 1e-9, 1000)
        circuit = ["airoom circuit", *extra]
        for i, (kind, a, b, value) in enumerate(parts, 1):
            if i == index:
                value = number(
                    value * factor, 1e-15 if kind in ("R", "C", "L") else -1e12
                )
            rhs = f"{value:.12e}"
            if i == plan.get("pulse"):
                rhs = f"PULSE(0 {rhs} {dt:.12e} {dt:.12e} {dt:.12e} {stop / 2:.12e} {stop * 2:.12e})"
            circuit.append(f"{kind}{i} {a} {b} {rhs}")
        signals = [f"v({n})" for n in sorted(names) if n]
        result = call(
            "backplane.sim.RunSimulation",
            document=doc,
            command=command,
            netlist="\n".join(circuit + [".end", ""]),
            timeout_ms=3000,
            max_points=256,
            max_run_points=10000,
            signals=signals,
        )
        if result.status != 1:
            raise ValueError()

        def label(signal):
            n = int(signal[2:-1])
            return labels.get(n, signal.upper())

        if tran is not None:
            data = {v.name.lower(): list(v.real) for v in result.vectors}
            times = data["time"]
            if (
                not 2 <= len(times) <= 256
                or times[-1] < stop * 0.999
                or any(not math.isfinite(x) for x in times)
            ):
                raise ValueError()
            for signal in signals:
                values = data[signal]
                if len(values) != len(times) or any(
                    not math.isfinite(x) for x in values
                ):
                    raise ValueError()
                rows.append(
                    [
                        label(signal),
                        f"×{factor}",
                        f"{min(values):.6g}…{max(values):.6g} V",
                        f"{len(times)} samples",
                    ]
                )
                waves.append(
                    {
                        "name": label(signal),
                        "factor": factor,
                        "time": times,
                        "volts": values,
                    }
                )
        else:
            data = {i.signal.lower(): i.value for i in result.values}
            for signal in signals:
                value = data[signal]
                if not math.isfinite(value):
                    raise ValueError()
                if request.get("verifyDc"):
                    dc.append(value)
                rows.append([label(signal), f"{value:.8g}", f"×{factor}"])
                if target is not None and label(signal).lower() == target[0].lower():
                    candidates.append((abs(value - number(target[1])), factor, value))
    if target is not None:
        err, factor, value = min(candidates)
        rows.insert(
            0,
            [
                "Best sample",
                target[0],
                f"×{factor}",
                f"{value:.8g} V",
                f"Δ {err:.6g} V",
                f"#{index} = {parts[index - 1][3] * factor:.8g}",
            ],
        )
    return {
        "rows": rows,
        "ngspice": result.ngspice_version,
        **({"dc": dc} if dc else {}),
        "waves": waves,
        "ports": ports,
        "scope": "schematic connectivity, supplied device models"
        if project
        else "linear test circuit only",
    }


def run():
    ver = call("common.commands.GetVersion").version.full_version
    if ver != "10.99.0-bp.17.3":
        raise ValueError()
    board = source.suffix == ".kicad_pcb"
    docs = call("common.commands.GetOpenDocuments", type=3 if board else 1).documents
    if len(docs) != 1:
        raise ValueError()
    doc = docs[0]
    if board:
        nets = call("board.commands.GetNets", board=doc).nets
        data = {"rows": [[net.name, str(net.code.value)] for net in nets if net.name]}
    elif "simulation" in request:
        data = simulate(doc, request["simulation"])
    else:
        raise ValueError()
    return dict(data, ipcVersion=ver)


path = str(Path.cwd() / "api.sock")
proc = subprocess.Popen(
    [
        runtime / "bin/kicad-cli",
        "api-server",
        "--socket",
        path,
        "--parent-pid",
        str(os.getpid()),
        "--idle-exit",
        "12",
        source,
    ],
    env=dict(os.environ, KICAD_CONFIG_HOME=str(Path.cwd() / "config")),
)
try:
    for _ in range(160):
        if os.path.exists(path):
            break
        time.sleep(0.05)
    with pynng.Req0(dial="ipc://" + path, recv_timeout=6500, send_timeout=3000) as sock:
        Path("result.json").write_text(json.dumps(run(), allow_nan=False))
finally:
    proc.terminate()
    try:
        proc.wait(timeout=2)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
