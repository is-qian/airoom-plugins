"""Package API 1 releases. Signing keys stay outside the checkout."""
import gzip
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path
from catalog import entries, root
from contributions import contributions

if platform.system() != "Linux" or platform.machine() != "x86_64":
    raise SystemExit("Only Linux x86_64 has been validated")
dest = root / "target" / "dist"
dest.mkdir(parents=True, exist_ok=True)
release = root / "target" / "release"
tag = os.getenv("RELEASE_TAG", "v" + tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]["version"])
if not re.fullmatch(r"v(0|[1-9]\d*)(\.(0|[1-9]\d*)){2}", tag):
    raise SystemExit("Expected stable vX.Y.Z release tag")
key = os.getenv("PLUGIN_SIGNING_KEY")
if not key and os.getenv("RELEASE_TAG"):
    raise SystemExit("Signing key required for release")


def publisher_key():
    der = subprocess.check_output(["openssl", "pkey", "-pubin", "-in", root / "release.pub", "-outform", "DER"])
    if len(der) != 44 or not der.startswith(bytes.fromhex("302a300506032b6570032100")):
        raise ValueError("Expected an Ed25519 release public key")
    return der[-32:].hex()


public_key = publisher_key() if key else None


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def signed(data, path):
    raw = json.dumps(data, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    if not key:
        path.write_text(raw)
        return
    with tempfile.TemporaryDirectory() as tmp:
        msg = Path(tmp) / "payload"
        msg.write_text(raw)
        sig = Path(tmp) / "signature"
        subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key,
                        "-in", msg, "-out", sig], check=True)
        subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey",
                        root / "release.pub", "-in", msg, "-sigfile", sig], check=True)
        path.write_text(json.dumps(dict(payload=raw, signature=sig.read_bytes().hex(), publicKey=public_key)))


for old in dest.glob("airoom-*-linux-x86_64.tar.gz"):
    old.unlink()
index = []
for item, version in entries(os.getenv("WITH_EXAMPLE") == "1"):
    name = item["id"]
    with tempfile.TemporaryDirectory() as tmp:
        package = Path(tmp)
        if "--from-catalog" in sys.argv:
            staged = root / "target/plugin-catalog" / name
            for file in staged.iterdir():
                if file.name != "plugin.json":
                    shutil.copyfile(file, package / file.name)
        else:
            exe = "airoom-plugin-" + name
            shutil.copy2(release / exe, package / exe)
            shutil.copyfile(root / "ui/.plugins" / (name + ".js"), package / "panel.js")
            if name == "hardware":
                for helper in ("airoom-kedit", "airoom-gerber", "airoom-hardware-mcp"):
                    shutil.copy2(release / helper, package / helper)
                shutil.copyfile(root / "crates/airoom-kedit/src/Backplane-LICENSE", package / "Backplane-LICENSE")
                skills = {s.stem: s.read_text() for s in sorted((root / "hardware/skills").glob("*.md"))}
                (package / "skills.json").write_text(json.dumps(skills, ensure_ascii=False))
                (package / "tool.json").write_bytes(subprocess.check_output([release / exe, "--tool"]))
        for file in package.iterdir():
            if file.name.startswith("airoom-"):
                file.chmod(0o755)
        meta = dict(id=name, api=1, version=version, platform="linux-x86_64",
                    title=item["title"], description=item["description"])
        extension = contributions(root / name, package)
        if "--from-catalog" in sys.argv:
            original = json.loads((staged / "plugin.json").read_text())
            if "payload" in original:
                original = json.loads(original["payload"])
            if original.get("bmad") != extension.get("bmad"):
                raise ValueError("Workflow metadata differs from the staged build for " + name)
        signed(dict(meta, **extension, sha256={p.name: digest(p) for p in package.iterdir()}), package / "plugin.json")
        archive = dest / f"airoom-{name}-{version}-linux-x86_64.tar.gz"
        with archive.open("wb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as compressed:
            with tarfile.open(fileobj=compressed, mode="w") as package_tar:
                for file in sorted(package.iterdir()):
                    info = tarfile.TarInfo(f"{name}/{file.name}")
                    info.mode = 0o755 if file.name.startswith("airoom-") else 0o644
                    info.size = file.stat().st_size
                    with file.open("rb") as src:
                        package_tar.addfile(info, src)
        if archive.stat().st_size > 24 * 1024 * 1024:
            raise ValueError("Package exceeds host limit")
        index.append(dict(meta, size=archive.stat().st_size, sha256=digest(archive), asset=archive.name))
        target = root / "target/plugin-catalog" / name
        if target.exists():
            shutil.rmtree(target)
        shutil.copytree(package, target)
signed(dict(schema=1, tag=tag, plugins=index), dest / "catalog.json")
print("Signed" if key else "Unsigned development build", tag, len(index), "plugins")
