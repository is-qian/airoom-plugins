"""Attach optional workflow metadata to the signed package manifest."""
import json
import re
import unicodedata


def validate_stages(stages):
    def line(value, limit):
        return (isinstance(value, str) and value.strip() and len(value) <= limit
                and not any(unicodedata.category(c) == "Cc" for c in value))

    if not isinstance(stages, dict) or len(stages) > 24:
        raise ValueError("Expected up to 24 BMAD stages")
    for key, stage in stages.items():
        if (not re.fullmatch(r"[a-z][a-z0-9-]{0,47}", key)
                or key in {"project", "changes", "extensions", "constructor", "prototype"}
                or not isinstance(stage, dict)
                or set(stage) - {"title", "titleZh", "description", "flows", "skills", "review"}):
            raise ValueError("Invalid BMAD stage " + key)
        flows, skills = stage.get("flows"), stage.get("skills", [])
        if (not all(line(stage.get(k), 80) for k in ("title", "titleZh"))
                or not line(stage.get("description"), 500)
                or not isinstance(flows, list) or not flows
                or not all(f in ("feature", "fix", "review") for f in flows)
                or len(set(flows)) != len(flows)
                or not isinstance(skills, list) or len(skills) > 24
                or not all(line(s, 128) for s in skills)
                or not isinstance(stage.get("review", False), bool)):
            raise ValueError("Invalid BMAD stage definition " + key)


def contributions(directory, package):
    spec = directory / "bmad.json"
    if not spec.is_file():
        return {}
    data = json.loads(spec.read_text())
    validate_stages(data.get("stages", {}))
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
    for rule in data.get("skills", []):
        key = rule["id"]
        if key in ids:
            raise ValueError("Duplicate contribution " + key)
        ids.add(key)
        if key not in skills:
            rule["document"] = (directory / "skills" / (key + ".md")).read_text()
        if "name: " + key + "\n" not in (skills.get(key) or rule["document"]):
            raise ValueError("Invalid contribution " + key)
    return {"bmad": data}
