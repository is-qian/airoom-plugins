import os
import platform
import re
import sys
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[1]
target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target")).resolve()
platforms = {("Linux", "x86_64"): "linux-x86_64", ("Darwin", "arm64"): "macos-aarch64"}


def native_platform():
    host = platforms.get((platform.system(), platform.machine()))
    if not host:
        raise SystemExit("Requires native Linux x86_64 or macOS Apple Silicon")
    return host


def check_binary(path, host):
    with path.open("rb") as stream:
        header = stream.read(20)
    linux = header[:6] == b"\x7fELF\x02\x01" and header[16:18] in (b"\x02\0", b"\x03\0") and header[18:20] == b"\x3e\x00"
    mac = header[:8] == bytes.fromhex("cffaedfe0c000001") and header[12:16] == bytes.fromhex("02000000")
    if len(header) != 20 or not {"linux-x86_64": linux, "macos-aarch64": mac}.get(host):
        raise ValueError(f"Wrong executable format for {host}: {path.name}")


RESERVED = {"constructor", "prototype", "project", "changes", "extensions", "hello", "sdk"}


def valid_id(name):
    return bool(re.fullmatch("[a-z][a-z0-9-]{0,47}", name)) and name not in RESERVED


def directory(name):
    return root / "templates/basic" if name == "hello" else root / "extensions" / name


def package_files(item):
    spec = item.get("package", {})
    files = ["panel.js", "plugin.json", "airoom-plugin-" + item["id"]]
    files.extend(spec.get("tools", []))
    files.extend(spec.get("binaries", []))
    files.extend(spec.get("files", {}))
    if spec.get("skills"):
        files.append("skills.json")
    if spec.get("tool"):
        files.append("tool.json")
    if len(files) != len(set(files)) or any(not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9._-]*", f) for f in files):
        raise ValueError("Invalid or duplicate package file")
    if len(files) > 35 or any(len(f) > 128 or f.lower() in {"source.json", "generation", "disabled"} for f in files):
        raise ValueError("Reserved or excessive package files")
    return set(files)


def read_entry(name):
    base = directory(name)
    item = tomllib.loads((base / "plugin.toml").read_text())
    if item["id"] != name or item["api"] != 1 or not all(item[k].strip() for k in ("title", "description")):
        raise ValueError("Invalid plugin metadata for " + name)
    if "icon" in item and not re.fullmatch(r"[A-Za-z][A-Za-z0-9]{0,47}", item["icon"]):
        raise ValueError("Invalid icon")
    for lang, text in item.get("locales", {}).items():
        if not re.fullmatch(r"[a-z]{2}(-[A-Za-z]{2,8})?", lang) or not all(
            isinstance(text.get(k), str) and text[k].strip() for k in ("title", "description")
        ):
            raise ValueError("Invalid localized metadata")
    package = tomllib.loads((base / "backend/Cargo.toml").read_text())["package"]
    if package["name"] != "airoom-plugin-" + name or not re.fullmatch(r"(0|[1-9]\d*)(\.(0|[1-9]\d*)){2}", package["version"]):
        raise ValueError("Invalid package or version for " + name)
    supported = item.get("platforms", list(platforms.values()))
    if not isinstance(supported, list) or not supported or not set(supported) <= set(platforms.values()):
        raise ValueError("Invalid platforms for " + name)
    spec = item.get("package", {})
    if set(spec) - {"tools", "binaries", "files", "skills", "tool"}:
        raise ValueError("Unknown packaging option for " + name)
    package_files(item)
    for binary in spec.get("tools", []) + spec.get("binaries", []):
        if not binary.startswith("airoom-"):
            raise ValueError("Invalid binary name")
    for file, source in spec.get("files", {}).items():
        if file.startswith("airoom-") or not (base / source).resolve().is_relative_to(base.resolve()):
            raise ValueError("Invalid package resource")
    return item, package["version"]


def entries(example=False, host=None, only=None):
    if only:
        if only != "hello" and not valid_id(only):
            raise ValueError("Invalid extension ID")
        names = [only]
    else:
        names = sorted(p.name for p in (root / "extensions").iterdir() if p.is_dir() and not p.name.startswith("."))
        if not names or not all(map(valid_id, names)):
            raise ValueError("Missing extensions or invalid directory name")
        if example:
            names.append("hello")
    for name in names:
        if not (directory(name) / "plugin.toml").is_file():
            raise ValueError("Missing plugin.toml for " + name)
        item, version = read_entry(name)
        if host is None or host in item.get("platforms", platforms.values()):
            yield item, version
        elif only:
            raise ValueError(f"{name} does not support {host}")


def output(only):
    return target / "extensions" / only if only else target


if __name__ == "__main__":
    native = native_platform()
    if "--exclusions" in sys.argv:
        allowed = {item["id"] for item, _ in entries(host=native)}
        for item, _ in entries():
            if item["id"] not in allowed:
                print("--exclude=airoom-plugin-" + item["id"])
    else:
        for item, _ in entries(host=native):
            print("airoom-plugin-" + item["id"])
