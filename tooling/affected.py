"""Select PR checks. A missing base or a platform-wide change runs the full suite."""
import os
import subprocess
from pathlib import Path

from catalog import entries, native_platform
from cli import shared_packages


def affected(changed, host):
    names = {item["id"] for item, _ in entries()}
    supported = {item["id"] for item, _ in entries(host=host)}
    selected = set()
    for path in changed:
        parts = Path(path).parts
        if len(parts) >= 3 and parts[0] == "extensions" and parts[1] in names:
            selected.add(parts[1])
        elif len(parts) >= 3 and parts[0] == "shared":
            consumers = {n for n in names if any(p.name == parts[1] for p in shared_packages(n))}
            if not consumers:
                return ["--all"]
            selected.update(consumers)
        else:
            return ["--all"]
    return sorted(selected & supported)


if __name__ == "__main__":
    base = os.getenv("PR_BASE")
    scope = ["--all"]
    if base:
        diff = subprocess.run(["git", "diff", "--no-renames", "--name-only", "-z", base, "HEAD"], capture_output=True)
        if diff.returncode == 0:
            scope = affected(os.fsdecode(diff.stdout).strip("\0").split("\0"), native_platform())
    if not list(entries(host=native_platform())):
        scope = []
    print("scope=" + " ".join(scope))
    print("hardware=" + str(Path("extensions/hardware").is_dir() and
                            ("--all" in scope or "hardware" in scope)).lower())
