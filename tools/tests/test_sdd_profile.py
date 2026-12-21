"""Tests for tools/sdd_profile.py (run: python -m unittest discover -s tools/tests)."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import sdd_profile as sp  # noqa: E402


class ProfileTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        prof = root / "profiles" / "demo"
        (prof / "skeleton" / "src").mkdir(parents=True)
        (prof / "skeleton" / "src" / "a.txt").write_text("skeleton")
        (prof / "profile.toml").write_text('test = "true"\ndependabot = "npm"\n')
        (root / ".github").mkdir()
        (root / ".github" / "dependabot.yml").write_text("version: 2\nupdates:\n")
        self.saved = (sp.ROOT, sp.PROFILES, sp.STATE)
        sp.ROOT, sp.PROFILES, sp.STATE = root, root / "profiles", root / ".sdd" / "profile"
        self.root = root

    def tearDown(self):
        sp.ROOT, sp.PROFILES, sp.STATE = self.saved
        self.tmp.cleanup()

    def quiet(self, *args):
        with contextlib.redirect_stdout(io.StringIO()):
            return sp.main(list(args))

    def test_apply_copies_once_and_adds_dependabot(self):
        self.assertEqual(self.quiet("apply", "demo"), 0)
        self.assertEqual(sp.current(), "demo")
        self.assertTrue((self.root / "src" / "a.txt").exists())
        dep = (self.root / ".github" / "dependabot.yml").read_text()
        self.assertEqual(dep.count("package-ecosystem: npm"), 1)
        (self.root / "src" / "a.txt").unlink()
        self.quiet("apply", "demo")
        self.assertFalse((self.root / "src" / "a.txt").exists(), "re-apply must not restore deleted files")
        self.assertEqual((self.root / ".github" / "dependabot.yml").read_text().count("npm"), 1)
        self.quiet("apply", "demo", "--files")
        self.assertTrue((self.root / "src" / "a.txt").exists())

    def test_dependabot_list_sets_directories(self):
        (self.root / "profiles" / "demo" / "profile.toml").write_text(
            '[[dependabot]]\necosystem = "cargo"\ndirectory = "/server"\n'
            '[[dependabot]]\necosystem = "npm"\ndirectory = "/client"\n'
        )
        self.quiet("apply", "demo")
        self.quiet("apply", "demo")
        dep = (self.root / ".github" / "dependabot.yml").read_text()
        self.assertEqual(dep.count("package-ecosystem: cargo\n    directory: /server\n"), 1)
        self.assertEqual(dep.count("package-ecosystem: npm\n    directory: /client\n"), 1)

    def test_existing_files_are_kept(self):
        (self.root / "src").mkdir()
        (self.root / "src" / "a.txt").write_text("mine")
        self.quiet("apply", "demo")
        self.assertEqual((self.root / "src" / "a.txt").read_text(), "mine")

    def test_run_without_profile_skips(self):
        self.assertEqual(self.quiet("run", "test"), 0)

    def test_run_uses_profile_command(self):
        self.quiet("apply", "demo")
        self.assertEqual(self.quiet("run", "test"), 0)
        self.assertEqual(self.quiet("run", "missing-step"), 0)


if __name__ == "__main__":
    unittest.main()
