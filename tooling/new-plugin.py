"""Create an API 1 panel inside this workspace or in a new standalone checkout."""
import argparse
import json
import shutil
import subprocess
from pathlib import Path

from catalog import root, valid_id


def standalone(dest):
    dest.mkdir()
    for name in ("plugin", "Cargo.lock", "package.json", "package-lock.json", "tsconfig.json", ".gitignore"):
        shutil.copy2(root / name, dest / name)
    for name in ("sdk", "tooling", "templates/basic"):
        shutil.copytree(root / name, dest / name, ignore=shutil.ignore_patterns("__pycache__", "node_modules"))
    lockfile = dest / "package-lock.json"
    lock = json.loads(lockfile.read_text())
    for path, pkg in list(lock["packages"].items()):
        if path.startswith(("extensions/", "shared/")) or pkg.get("link") and pkg["resolved"].startswith(("extensions/", "shared/")):
            del lock["packages"][path]
    lockfile.write_text(json.dumps(lock, indent=2) + "\n")
    workspace = (root / "Cargo.toml").read_text().replace(', "extensions/*/tools/*"', '')
    (dest / "Cargo.toml").write_text(workspace)
    (dest / "docs").mkdir()
    for doc in (root / "docs").glob("*.md"):
        content = doc.read_text().replace("](../extensions/", "](https://github.com/is-qian/airoom-plugins/tree/main/extensions/")
        content = content.replace("](../README_zh.md#文档)", "](../README.md)").replace("](../README.md#documentation)", "](../README.md)")
        (dest / "docs" / doc.name).write_text(content.replace("[release.pub](../release.pub)", "`release.pub`"))
    (dest / ".github/workflows").mkdir(parents=True)
    shutil.copy2(root / ".github/workflows/plugins.yml", dest / ".github/workflows")


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("id")
parser.add_argument("title", nargs="?")
parser.add_argument("description", nargs="?", default="An airoom panel")
parser.add_argument("--standalone", type=Path, metavar="NEW_DIRECTORY")
args = parser.parse_args()
name = args.id
if not valid_id(name) or args.standalone and name in {"serial", "terminal", "hardware"}:
    parser.error("Expected a non-reserved lowercase API 1 ID")
if args.standalone:
    if args.standalone.exists():
        parser.error("Choose a new directory")
    standalone(args.standalone)
workspace = args.standalone or root
base = workspace / "extensions" / name
if base.exists():
    parser.error("Extension already exists")
shutil.copytree(workspace / "templates/basic", base, ignore=shutil.ignore_patterns("node_modules"))
title = args.title or name
for file, before, after in [
    ("backend/Cargo.toml", "airoom-plugin-hello", "airoom-plugin-" + name),
    ("backend/src/main.rs", 'serve("hello"', f'serve("{name}"'),
    ("frontend/package.json", "@airoom/panel-hello", "@airoom/panel-" + name),
    ("README.md", "hello", name),
]:
    path = base / file
    path.write_text(path.read_text().replace(before, after))
manifest = dict(id=name, title=title, description=args.description, api=1)
(base / "plugin.toml").write_text("".join(
    f"{k} = {json.dumps(v, ensure_ascii=False)}\n" for k, v in manifest.items()
) + "\n[host]\nquery = true\n")
readme = base / "README.md"
readme.write_text(readme.read_text().replace("# Hello", "# " + title).replace("Panel demo", args.description))
if args.standalone:
    (workspace / "README.md").write_text(
        f"# {title}\n\n[Plugin](extensions/{name}/README.md) · [Distribution](docs/release.md)\n\n"
        "```sh\nnpm ci\n./plugin test --all\n./plugin pack --all\n```\n"
    )
subprocess.run(["cargo", "check", "-p", "airoom-plugin-" + name], cwd=workspace, check=True)
subprocess.run(["npm", "install", "--package-lock-only", "--ignore-scripts", "--no-audit", "--no-fund"],
               cwd=workspace, check=True)
print("Created", base.relative_to(workspace))
