"""Smoke test the packed binaries without accessing a device or project."""
import argparse
import os
import hashlib
import json
import subprocess
import tarfile
from catalog import check_binary, directory, entries, native_platform, output, package_files
from contributions import contributions

parser = argparse.ArgumentParser()
parser.add_argument("--only")
args = parser.parse_args()
host = native_platform()
expected_items = {p["id"]: (p, v) for p, v in entries(os.getenv("WITH_EXAMPLE") == "1", host, args.only)}
target = output(args.only)
dist = target / "dist"


def read(raw):
    doc = json.loads(raw)
    return json.loads(doc["payload"]) if "payload" in doc else doc


items = read((dist / "catalog.json").read_bytes())["plugins"]
assert sorted(item["id"] for item in items) == sorted(expected_items)
for item in items:
    assert item["platform"] == host
    name = item["id"]
    spec, version = expected_items[name]
    assert item["version"] == version and item["api"] == 1
    path = dist / item["asset"]
    assert hashlib.sha256(path.read_bytes()).hexdigest() == item["sha256"]
    with tarfile.open(path) as archive:
        manifest = read(archive.extractfile(name + "/plugin.json").read())
        assert manifest["id"] == name and manifest["version"] == item["version"]
        assert manifest["platform"] == host and item["asset"] == f'airoom-{name}-{item["version"]}-{host}.tar.gz'
        assert sorted(archive.getnames()) == sorted(name + "/" + f for f in package_files(spec))
        assert set(manifest["sha256"]) == package_files(spec) - {"plugin.json"}
        assert manifest["panelApi"] == item["panelApi"] == 2
        assert manifest["packageAssets"] == sorted(package_files(spec) - {"plugin.json", "panel.js", "airoom-plugin-" + name})
        for key in ("locales", "icon"):
            assert manifest.get(key) == item.get(key) == spec.get(key)
        expected = contributions(directory(name), target / "plugin-catalog" / name)
        assert manifest.get("host") == spec.get("host")
        assert manifest.get("bmad") == expected.get("bmad")
        for file, digest in manifest["sha256"].items():
            packed = archive.extractfile(name + "/" + file).read()
            tested = target / "plugin-catalog" / name / file
            assert packed == tested.read_bytes() and hashlib.sha256(packed).hexdigest() == digest
            if file.startswith("airoom-"):
                check_binary(tested, host)
                if host == "macos-aarch64":
                    subprocess.run(["codesign", "--verify", "--strict", tested], check=True)
    program = target / "plugin-catalog" / name / ("airoom-plugin-" + name)
    req = json.dumps(dict(jsonrpc="2.0", id=1, method="hello", params=None))
    reply = subprocess.check_output([program], input=req + "\n", text=True, timeout=8)
    assert json.loads(reply)["result"] == dict(api=1, id=name)
    print(name, "OK")
