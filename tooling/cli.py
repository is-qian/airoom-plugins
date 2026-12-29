"""Build and verify a plugin and its declared dependencies."""
import argparse
import json
import os
import subprocess
import sys

from catalog import directory, entries, native_platform, output, root


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def shared_packages(name):
    manifest = directory(name) / "frontend/package.json"
    deps = json.loads(manifest.read_text())["dependencies"]
    return [p for p in (root / "shared").glob("*/") if "@airoom/" + p.name in deps]


def rust_env():
    env = os.environ.copy()
    flags = env.get("CARGO_ENCODED_RUSTFLAGS") or "\x1f".join(env.get("RUSTFLAGS", "").split())
    # Cargo's encoded delimiter preserves spaces in checkout paths.
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(filter(None, (
        flags, f"--remap-path-prefix={root}=.", f"--remap-path-prefix={root.home()}=~",
    )))
    return env


def main():
    if sys.argv[1:2] == ["new"]:
        run(sys.executable, "tooling/new-plugin.py", *sys.argv[2:])
        return
    parser = argparse.ArgumentParser(description=__doc__, epilog="Create a plugin with ./plugin new ID [TITLE] [DESCRIPTION]")
    parser.add_argument("action", choices=["deps", "build", "test", "pack", "check", "panels", "test-ui"])
    scope = parser.add_mutually_exclusive_group(required=True)
    scope.add_argument("--all", action="store_true")
    scope.add_argument("id", nargs="?")
    args = parser.parse_args()
    action = args.action
    test = action in ("test", "test-ui")
    rows = list(entries(test or os.getenv("WITH_EXAMPLE") == "1", native_platform(), args.id))
    names = [item["id"] for item, _ in rows]
    paths = [directory(n).relative_to(root) / "frontend" for n in names]
    only = ["--only", args.id] if args.id else []
    if action == "pack" and (args.id or os.getenv("WITH_EXAMPLE") == "1") and os.getenv("RELEASE_TAG"):
        parser.error("A release requires the full production catalog")
    if not names:
        parser.error("No plugins support this platform")
    if action == "deps":
        run("npm", "ci", "--no-audit", "--no-fund",
            *(["--workspace", paths[0], "--include-workspace-root"] if args.id else []))
        return
    if action == "check":
        run(sys.executable, "tooling/check-packages.py", *only)
        return
    run(sys.executable, "tooling/check-boundaries.py", *names)
    run("node", "tooling/build-panels.mjs", *names)
    if action == "panels":
        return
    if test:
        libraries = {p for n in names for p in shared_packages(n)}
        tests = sorted(f for path in paths for f in (path / "tests").glob("*.test.mjs"))
        tests.extend(sorted(f for p in libraries for f in p.glob("*.test.mjs")))
        if tests:
            run("node", "--loader", "./tooling/typescript.mjs", "--test", *tests)
        if action == "test-ui":
            return
    packages = []
    for item, _ in rows:
        packages.extend(["-p", "airoom-plugin-" + item["id"]])
        for helper in item.get("package", {}).get("tools", []):
            packages.extend(["-p", helper])
    if test:
        if args.all:
            packages.extend(["-p", "airoom-plugin-sdk"])
        run("cargo", "test", "--locked", *packages, "--", "--test-threads=1")
    else:
        run("cargo", "build", "--locked", "--release", "--bins", *packages, env=rust_env())
        run(sys.executable, "tooling/check-boundaries.py", "--built", *names)
        if action == "pack":
            run(sys.executable, "tooling/package-plugins.py", *only)
            run(sys.executable, "tooling/check-packages.py", *only)
            print("Packages:", output(args.id) / "dist")


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
    except ValueError as error:
        sys.exit(str(error))
