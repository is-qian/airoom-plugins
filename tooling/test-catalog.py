"""Platform and package selection tests that can run on either builder."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from contributions import contributions, validate_stages
from affected import affected
from catalog import check_binary, entries, native_platform, output, package_files, root


class CatalogTest(unittest.TestCase):
    def test_hardware_stages(self):
        with tempfile.TemporaryDirectory() as tmp:
            bmad = contributions(root / "extensions/hardware", Path(tmp))["bmad"]
        stages = bmad["stages"]
        expected = {
            "components": ("component-selection", "component-check"),
            "mechanical": ("mechanical-design", "mechanical-check"),
            "assembly": ("mechanical-design", "mechanical-check"),
            "simulation": ("power-integrity", "engineering-check"),
            "electrical": ("signal-integrity", "engineering-check"),
            "firmware": ("hardware-firmware-integration", "firmware-check"),
            "manufacturing": ("dfm-review", "design-audit"),
        }
        self.assertEqual(set(stages), {"design", "pcba", "layout", "review"} | expected.keys())
        rules = {rule["id"]: rule for rule in bmad["skills"]}
        for key, (skill, rule_id) in expected.items():
            with self.subTest(stage=key):
                rule = rules[rule_id]
                self.assertIn(skill, stages[key]["skills"])
                self.assertIn(skill, rule["bind"])
                self.assertIn("hardware:" + key, rule["stages"])
                self.assertEqual(rule["tool"], "hardware_query")
                self.assertIn("hardware:" + key, rules["workflow-planning"]["document"])
                self.assertTrue({"feature", "fix"} <= set(stages[key]["flows"]))
        self.assertNotIn("review", stages["mechanical"]["flows"])
        for key in ("assembly", "firmware", "manufacturing"):
            self.assertIn("review", stages[key]["flows"])
            self.assertTrue(stages[key]["review"])
        self.assertEqual(rules["firmware-check"]["checks"], ["CubeMX"])
        self.assertTrue(stages["review"]["review"])
        self.assertNotIn("review", stages["layout"]["flows"])
        refs = {key for skill in bmad["skills"] for key in skill.get("stages", []) if ":" in key}
        self.assertEqual(refs, {"hardware:" + key for key in stages})
        for patch in ({"flows": []}, {"review": 1}, {"write": True}, {"title": ""}):
            with self.assertRaises(ValueError):
                validate_stages({"layout": {**stages["layout"], **patch}})

    def test_platforms(self):
        for os, cpu, name in [("Darwin", "arm64", "macos-aarch64"), ("Linux", "x86_64", "linux-x86_64")]:
            with patch("platform.system", return_value=os), patch("platform.machine", return_value=cpu):
                self.assertEqual(native_platform(), name)
                names = {item["id"] for item, _ in entries(host=name)}
                expected = {item["id"] for item, _ in entries() if name in item.get("platforms", [name])}
                self.assertEqual(names, expected)
        with patch("platform.system", return_value="Darwin"), patch("platform.machine", return_value="x86_64"):
            with self.assertRaises(SystemExit):
                native_platform()

    def test_single_scope(self):
        rows = list(entries())
        self.assertNotIn("hello", [item["id"] for item, _ in rows])
        for item, version in rows:
            name = item["id"]
            self.assertEqual(list(entries(only=name)), [(item, version)])
            self.assertNotEqual(output(name), output(None))
            self.assertEqual(affected([f"extensions/{name}/plugin.toml"], "linux-x86_64"),
                             [name] if "linux-x86_64" in item.get("platforms", ["linux-x86_64"]) else [])
        for bad in ("../sdk", "extensions", "invalid/id", "constructor", "NOT-VALID"):
            with self.assertRaises(ValueError):
                list(entries(only=bad))

    def test_invalid_files(self):
        for file in ("../file", "plugin.json", "panel.js", "sub/file", "disabled", "generation", "source.json"):
            with self.assertRaises(ValueError):
                package_files(dict(id="demo", package=dict(files={file: "input"})))

    def test_global_changes(self):
        for path in ("sdk/rust/src/lib.rs", "tooling/catalog.py", "Cargo.lock", "extensions/removed/plugin.toml"):
            self.assertEqual(affected([path], "linux-x86_64"), ["--all"])

    @unittest.skipUnless((root / "shared/roomies-ui").is_dir(), "Official shared libraries")
    def test_official_consumers(self):
        self.assertEqual(affected(["shared/roomies-ui/index.tsx"], "linux-x86_64"), ["desktop-pet", "pixel-office"])
        self.assertEqual(affected(["shared/roomies-ui/index.tsx"], "macos-aarch64"), ["pixel-office"])
        self.assertEqual(affected(["shared/terminal-screen/index.ts"], "linux-x86_64"), ["serial"])
        self.assertEqual(affected(["extensions/desktop-pet/README.md"], "macos-aarch64"), [])
        self.assertTrue({"serial", "terminal", "hardware", "pixel-office", "desktop-pet"} <=
                        {item["id"] for item, _ in entries()})
        with self.assertRaises(ValueError):
            list(entries(only="desktop-pet", host="macos-aarch64"))

    def test_only_native_binaries_are_accepted(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "helper"
            for header, expected in [
                ("cffaedfe0c000001000000000200000000000000", "macos-aarch64"),
                ("7f454c4602010100000000000000000003003e00", "linux-x86_64"),
                ("cffaedfe07000001000000000200000000000000", None),
                ("cffaedfe0c000001000000000600000000000000", None),
                ("cffaedfe0c0000010000000002000000", None),
                ("7f454c4602010100000000000000000001003e00", None),
                ("", None),
            ]:
                exe.write_bytes(bytes.fromhex(header))
                for host in ("linux-x86_64", "macos-aarch64"):
                    if host == expected:
                        check_binary(exe, host)
                    else:
                        with self.assertRaises(ValueError):
                            check_binary(exe, host)


if __name__ == "__main__":
    unittest.main()
