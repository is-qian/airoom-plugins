"""Reject dependencies on other extensions, including target-specific ones."""
import json
import shlex
import subprocess
import sys
from pathlib import Path

from catalog import directory, read_entry, root, target


def check(names):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1",
    ]))
    packages = {Path(pkg["manifest_path"]).parent: pkg for pkg in metadata["packages"]}
    sdk = root / "sdk/rust"
    selected = {sdk: sdk}
    for name in names:
        base = directory(name)
        item, _ = read_entry(name)
        selected[base / "backend"] = base
        tools = {base / "tools" / tool for tool in item.get("package", {}).get("tools", [])}
        if tools != {p for p in packages if p.parent == base / "tools"}:
            raise SystemExit(f"Check declared tools for {name}")
        selected.update({tool: base for tool in tools})
    for path, owner in selected.items():
        for dep in packages[path]["dependencies"]:
            if dep.get("path") and Path(dep["path"]) != sdk and selected.get(Path(dep["path"])) != owner:
                raise SystemExit(f"Disallowed dependency: {packages[path]['name']} -> {dep['name']}")


def check_built(names):
    # Cargo includes assets and files pulled in with include! in the dep-info.
    for name in names:
        base = directory(name)
        item, _ = read_entry(name)
        spec = item.get("package", {})
        for binary in ["airoom-plugin-" + name] + spec.get("tools", []) + spec.get("binaries", []):
            info = (target / "release" / (binary + ".d")).read_text()
            for source in shlex.split(info.splitlines()[0].split(": ", 1)[1]):
                file = Path(source).resolve()
                if file.is_relative_to(root / "extensions") and not file.is_relative_to(base):
                    raise SystemExit(f"Disallowed build input for {name}: {file.relative_to(root)}")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--built"]:
        check_built(sys.argv[2:])
    else:
        check(sys.argv[1:])
