"""Package API 1 releases. Signing keys stay outside the checkout."""
import gzip
import hashlib
import json
import os
import argparse
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path
from catalog import check_binary, directory, entries, native_platform, output, package_files, platforms, root, target
from contributions import contributions

parser = argparse.ArgumentParser()
source = parser.add_mutually_exclusive_group()
source.add_argument("--from-catalog", action="store_true", help="Repack the native staged catalog")
source.add_argument("--from-builds", type=Path, help="Merge tested <platform>/<id> directories")
parser.add_argument("--only", help="Write a separate single-plugin development distribution")
args = parser.parse_args()
example = os.getenv("WITH_EXAMPLE") == "1"
if (args.only or example) and (args.from_builds or os.getenv("RELEASE_TAG")):
    parser.error("A release requires the full production catalog")
hosts = platforms.values() if args.from_builds else [native_platform()]
plans = [(host, list(entries(example, host, args.only))) for host in hosts]
out = output(args.only)
dest = out / "dist"
dest.mkdir(parents=True, exist_ok=True)
release = target / "release"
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


def package_one(item, version, host, staged):
    name = item["id"]
    base = directory(name)
    spec = item.get("package", {})
    with tempfile.TemporaryDirectory() as tmp:
        package = Path(tmp)
        if staged:
            required = package_files(item)
            if staged.is_symlink() or {p.name for p in staged.iterdir()} != required:
                raise ValueError(f"Unexpected contents of {host}/{name}")
            for file in staged.iterdir():
                if file.is_symlink() or not file.is_file():
                    raise ValueError("Invalid staged file")
                if file.name != "plugin.json":
                    shutil.copyfile(file, package / file.name)
        else:
            exe = "airoom-plugin-" + name
            shutil.copy2(release / exe, package / exe)
            shutil.copyfile(target / "panels" / (name + ".js"), package / "panel.js")
            for helper in spec.get("tools", []) + spec.get("binaries", []):
                shutil.copy2(release / helper, package / helper)
            for filename, source in spec.get("files", {}).items():
                shutil.copyfile(base / source, package / filename)
            if spec.get("skills"):
                skills = {s.stem: s.read_text() for s in sorted((base / "skills").glob("*.md"))}
                (package / "skills.json").write_text(json.dumps(skills, ensure_ascii=False))
            if spec.get("tool"):
                (package / "tool.json").write_bytes(subprocess.check_output([release / exe, "--tool"], timeout=15))
        for file in package.iterdir():
            if file.name.startswith("airoom-"):
                check_binary(file, host)
                file.chmod(0o755)
        meta = dict(id=name, api=1, panelApi=2, version=version, platform=host,
                    title=item["title"], description=item["description"])
        for key in ("locales", "icon"):
            if key in item:
                meta[key] = item[key]
        extension = contributions(base, package)
        if "host" in item:
            extension["host"] = item["host"]
        if spec.get("tool"):
            tool = json.loads((package / "tool.json").read_text())
            extension["toolContributions"] = [{"name": tool["function"]["name"], "asset": "tool.json"}]
        assets = sorted(package_files(item) - {"plugin.json", "panel.js", "airoom-plugin-" + name})
        data = dict(meta, **extension, packageAssets=assets, sha256={p.name: digest(p) for p in package.iterdir()})
        if staged:
            original = json.loads((staged / "plugin.json").read_text())
            if "payload" in original:
                original = json.loads(original["payload"])
            if original != data:
                raise ValueError(f"Metadata or digest differs from tested build for {host}/{name}")
        signed(data, package / "plugin.json")
        archive = dest / f"airoom-{name}-{version}-{host}.tar.gz"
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
        if not args.from_builds:
            unpacked = out / "plugin-catalog" / name
            if unpacked.exists():
                shutil.rmtree(unpacked)
            shutil.copytree(package, unpacked)
        return dict(meta, size=archive.stat().st_size, sha256=digest(archive), asset=archive.name)


index = []
for host, rows in plans:
    base = args.from_builds / host if args.from_builds else out / "plugin-catalog"
    for item, version in rows:
        staged = base / item["id"] if args.from_builds or args.from_catalog else None
        index.append(package_one(item, version, host, staged))
for old in dest.glob("airoom-*.tar.gz"):
    if old.name not in {item["asset"] for item in index}:
        old.unlink()
signed(dict(schema=1, tag=tag, plugins=index), dest / "catalog.json")
print("Signed" if key else "Unsigned development build", tag, len(index), "packages")
