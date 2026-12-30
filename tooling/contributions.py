"""Attach optional workflow metadata to the signed package manifest."""
import json


def contributions(directory, package):
    spec = directory / "bmad.json"
    if not spec.is_file():
        return {}
    data = json.loads(spec.read_text())
    checks = data.get("checks", [])
    workflow = data.get("workflow")
    if workflow is not None:
        defaults = workflow.get("defaultChecks", [])
        if (workflow.get("kind") != "project-review" or len(set(defaults)) != len(defaults)
                or not set(defaults) <= set(checks)
                or not set(workflow.get("inputs", {}).values()) <= set(checks)):
            raise ValueError("Invalid workflow contribution")
    for key, consumers in data.get("sharedInputs", {}).items():
        if not key or not isinstance(consumers, list) or not consumers or not set(consumers) <= set(checks):
            raise ValueError("Unknown shared input consumers for " + key)
    if "regeneratePlacement" in data and (not isinstance(data["regeneratePlacement"], bool)
                                         or "Placement" not in checks):
        raise ValueError("Placement regeneration requires a declared Placement check")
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
