"""Create a generic panel plugin from the tested hello example."""
import argparse
import json
import re
import subprocess
from catalog import entries, root

parser = argparse.ArgumentParser()
parser.add_argument("id")
parser.add_argument("title")
parser.add_argument("description")
args = parser.parse_args()
name = args.id
reserved = {"constructor", "prototype", "project", "extensions", "changes", "hello"}
if not re.fullmatch("[a-z][a-z0-9-]{0,47}", name) or name in reserved:
    parser.error("Use a lowercase API 1 extension id")
backend = root / name
panel = root / "ui/src" / (name + ".tsx")
catalog = root / "catalog.json"
manifest = root / "Cargo.toml"
if backend.exists() or panel.exists() or any(row["id"] == name for row, _ in entries()):
    parser.error("Extension already exists")
workspace = manifest.read_text()
if 'members = [' not in workspace:
    parser.error("Cannot locate workspace members")
example = root / "examples/hello"
(backend / "src").mkdir(parents=True)
(backend / "Cargo.toml").write_text((example / "Cargo.toml").read_text()
    .replace("airoom-plugin-hello", "airoom-plugin-" + name).replace("../../sdk", "../sdk"))
(backend / "src/main.rs").write_text((example / "src/main.rs").read_text().replace('serve("hello"', f'serve("{name}"'))
panel.write_text((root / "ui/src/Hello.tsx").read_text())
manifest.write_text(workspace.replace("members = [", f'members = ["{name}", ', 1))
items = json.loads(catalog.read_text())
items.append(dict(id=name, title=args.title, description=args.description, entry="./" + name, exports="Panel"))
catalog.write_text(json.dumps(items, ensure_ascii=False, indent=2) + "\n")
subprocess.run(["cargo", "check", "-p", "airoom-plugin-" + name], cwd=root, check=True)
print("Created", name, "and", panel.relative_to(root))
