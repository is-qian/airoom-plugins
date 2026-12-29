import stat
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as archive:
    entries = archive.infolist()
    if not 0 < len(entries) <= 2048 or sum(x.file_size for x in entries) > 64 << 20:
        sys.exit(1)
    for entry in entries:
        name = entry.filename
        if (name.startswith("/") or ":" in name or "\\" in name or ".." in name.split("/")
                or stat.S_ISLNK(entry.external_attr >> 16) or entry.flag_bits & 1):
            sys.exit(1)

    # KiCad may silently pick just the board from a mixed standard export.
    if sys.argv[1].endswith(".zip"):
        import json
        from pathlib import Path

        drawings = {}
        for entry in entries:
            if not entry.filename.lower().endswith(".json"):
                continue
            if entry.file_size > 8 << 20:
                sys.exit(1)
            data = archive.read(entry)
            try:
                document = json.loads(data)
            except (ValueError, UnicodeError):
                continue
            if not isinstance(document, dict) or not isinstance(document.get("head"), dict):
                continue
            kind = str(document["head"].get("docType", ""))
            if kind not in ("1", "3") or "shape" not in document:
                continue
            if kind in drawings:
                sys.exit(1)
            drawings[kind] = data

        if sum(map(len, drawings.values())) > 8 << 20:
            sys.exit(1)
        for kind, data in drawings.items():
            Path("drawing" + kind + ".json").write_bytes(data)
