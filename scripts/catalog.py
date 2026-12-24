import json
import re
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[1]


def entries(example=False):
    items = json.loads((root / "catalog.json").read_text())
    if example:
        items.append(dict(id="hello", title="Hello", description="Panel demo", entry="./Hello", exports="Panel"))
    seen = {"constructor", "prototype", "project", "changes", "extensions"}
    for item in items:
        name = item["id"]
        if not re.fullmatch("[a-z][a-z0-9-]{0,47}", name) or name in seen:
            raise ValueError("Invalid or duplicate extension id")
        seen.add(name)
        path = root / ("examples/hello" if name == "hello" else name) / "Cargo.toml"
        package = tomllib.loads(path.read_text())["package"]
        if package["name"] != "airoom-plugin-" + name or not re.fullmatch(r"(0|[1-9]\d*)(\.(0|[1-9]\d*)){2}", package["version"]):
            raise ValueError("Invalid package or version for " + name)
        yield item, package["version"]


if __name__ == "__main__":
    for item, _ in entries():
        print("airoom-plugin-" + item["id"])
