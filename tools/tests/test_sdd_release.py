"""Tests for tools/sdd_release.py (run: python -m unittest discover -s tools/tests)."""

import contextlib
import io
import re
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import sdd_release as r  # noqa: E402


class TemplateVersionTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.enterContext(patch.object(r, "ROOT", root))
        self.output = self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        self.enterContext(contextlib.redirect_stderr(io.StringIO()))
        self.path = root / ".sdd/template-version"
        self.path.parent.mkdir()
        self.path.write_text("0.3.4\n")

    def test_read_and_increment_without_git(self):
        self.assertEqual(r.main(["template-version"]), 0)
        self.assertEqual(self.output.getvalue(), "0.3.4\n")
        for level, expected in [("patch", "0.3.5"), ("minor", "0.4.0"), ("major", "1.0.0")]:
            self.assertEqual(r.main(["template-bump", level]), 0)
            self.assertEqual(self.path.read_text(), expected + "\n")

    def test_invalid_input_never_overwrites_baseline(self):
        for args in [[], ["feature"], ["major", "minor"]]:
            self.assertNotEqual(r.main(["template-bump", *args]), 0)
            self.assertEqual(self.path.read_text(), "0.3.4\n")
        for bad in ["", "01.2.3", "v1.2.3", "1.0", "1.2.3-rc", "1.0.0\n2.0.0"]:
            self.path.write_text(bad)
            self.assertNotEqual(r.main(["template-bump", "patch"]), 0)
            self.assertEqual(self.path.read_text(), bad)
        self.path.unlink()
        self.assertNotEqual(r.main(["template-version"]), 0)

    def test_validation_requires_a_valid_baseline(self):
        import sdd_validate

        args = ["template", "--root", str(r.ROOT)]
        self.assertEqual(sdd_validate.main(args), 0)
        self.path.write_text("invalid")
        self.assertEqual(sdd_validate.main(args), 1)
        self.path.unlink()
        self.assertEqual(sdd_validate.main(args), 1)

    def test_project_release_keeps_template_version(self):
        changelog = r.ROOT / "CHANGELOG.adoc"
        changelog.write_text("== [Unreleased]\n\n* New feature\n")
        with patch.object(r, "CHANGELOG", changelog), patch.object(r, "git", return_value=""):
            self.assertEqual(r.main(["prepare", "2.0.0"]), 0)
        self.assertIn("[2.0.0]", changelog.read_text())
        self.assertEqual(self.path.read_text(), "0.3.4\n")


class ReleaseTest(unittest.TestCase):
    def test_bump_levels(self):
        self.assertEqual(r.bump("1.2.3", [("fix: x", "")]), "1.2.4")
        self.assertEqual(r.bump("1.2.3", [("fix: x", ""), ("feat(api): y", "")]), "1.3.0")
        self.assertEqual(r.bump("1.2.3", [("feat!: drop z", "")]), "2.0.0")
        self.assertEqual(r.bump("1.2.3", [("fix: z", "BREAKING CHANGE: gone")]), "2.0.0")
        self.assertEqual(r.bump("0.4.1", [("feat!: drop z", "")]), "0.5.0")
        self.assertEqual(r.bump("1.2.3", []), "1.2.3")

    def test_notes_group_and_ids(self):
        grouped = r.notes([
            ("feat: export CSV", "Refs: FR-001, US-001"),
            ("fix(report): empty month", "Refs: FR-002"),
            ("docs: typo", ""),
            ("feat!: remove XML export", ""),
        ])
        self.assertEqual(grouped["Added"], ["export CSV (FR-001, US-001)", "*Breaking:* remove XML export"])
        self.assertEqual(grouped["Fixed"], ["empty month (FR-002)"])
        self.assertNotIn("docs", str(grouped))
        self.assertTrue(r.render(grouped).startswith("=== Added"))

    def test_every_profile_version_pattern_matches_its_skeleton(self):
        for toml in sorted((ROOT / "profiles").glob("*/profile.toml")):
            cfg = tomllib.loads(toml.read_text())
            with self.subTest(profile=toml.parent.name):
                text = (toml.parent / "skeleton" / cfg["version_file"]).read_text()
                m = re.search(cfg["version_pattern"], text)
                self.assertIsNotNone(m)
                self.assertEqual(m.group(1), "0.1.0")


if __name__ == "__main__":
    unittest.main()
