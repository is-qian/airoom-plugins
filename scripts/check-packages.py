"""Smoke test the packed binaries without accessing a device or project."""
import hashlib
import json
import subprocess
import tarfile
from catalog import root
from contributions import contributions

dist = root / "target/dist"


def read(raw):
    doc = json.loads(raw)
    return json.loads(doc["payload"]) if "payload" in doc else doc


for item in read((dist / "catalog.json").read_bytes())["plugins"]:
    name = item["id"]
    path = dist / item["asset"]
    assert hashlib.sha256(path.read_bytes()).hexdigest() == item["sha256"]
    with tarfile.open(path) as archive:
        manifest = read(archive.extractfile(name + "/plugin.json").read())
        assert manifest["id"] == name and manifest["version"] == item["version"]
        expected = contributions(root / name, root / "target/plugin-catalog" / name)
        assert manifest.get("bmad") == expected.get("bmad")
        for file, digest in manifest["sha256"].items():
            assert hashlib.sha256(archive.extractfile(name + "/" + file).read()).hexdigest() == digest
    program = root / "target/plugin-catalog" / name / ("airoom-plugin-" + name)
    req = json.dumps(dict(jsonrpc="2.0", id=1, method="hello", params=None))
    reply = subprocess.check_output([program], input=req + "\n", text=True, timeout=8)
    assert json.loads(reply)["result"] == dict(api=1, id=name)
    print(name, "OK")
