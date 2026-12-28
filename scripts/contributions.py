"""Attach optional workflow metadata to the signed package manifest."""
import json


def contributions(directory, package):
    spec = directory / "bmad.json"
    if not spec.is_file():
        return {}
    data = json.loads(spec.read_text())
    skills = json.loads((package / "skills.json").read_text()) if (package / "skills.json").exists() else {}
    ids = set()
    for rule in data["skills"]:
        key = rule["id"]
        if key in ids:
            raise ValueError("Duplicate contribution " + key)
        ids.add(key)
        if key not in skills:
            rule["document"] = (directory / "skills" / (key + ".md")).read_text()
        if "name: " + key + "\n" not in (skills.get(key) or rule["document"]):
            raise ValueError("Invalid contribution " + key)
    return {"bmad": data}
