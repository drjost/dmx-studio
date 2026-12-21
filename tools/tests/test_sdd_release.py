"""Tests for tools/sdd_release.py (run: python -m unittest discover -s tools/tests)."""

import re
import sys
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import sdd_release as r  # noqa: E402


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
