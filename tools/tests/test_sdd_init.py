"""Fresh copies have no inherited items, even after selecting a profile."""
import contextlib
import io
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import sdd_init as init  # noqa: E402
import sdd_profile as profile  # noqa: E402
import sdd_trace as tr  # noqa: E402
import sdd_validate as validate  # noqa: E402


class EmptyTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        (self.root / ".sdd").mkdir()
        (self.root / ".sdd/template-version").write_text("0.3.0\n")
        (self.root / "docs/decisions").mkdir(parents=True)

    def test_explicit_blank_check_does_not_block_real_projects(self):
        (self.root / "docs/decisions/0001-choice.adoc").write_text("= Choice\n:status: proposed\n")
        (self.root / ".sdd/profile").write_text("python\n")
        args = ["--root", str(self.root)]
        self.assertEqual(validate.main(["template", *args]), 1)
        self.assertEqual(validate.main(["spec", *args]), 0)

    def test_obsolete_items_and_markers_are_not_an_empty_project(self):
        (self.root / "docs/spec").mkdir()
        item = self.root / "docs/spec/spec.adoc"
        item.write_text("=== FR-001: Legacy\nStatus:: obsolete\n")
        self.assertTrue(init.empty_errors(self.root))
        item.write_text("")
        (self.root / "tests").mkdir()
        (self.root / "tests/test_a.py").write_text("# @req FR-001")
        self.assertTrue(init.empty_errors(self.root))


@unittest.skipUnless((ROOT / ".sdd/template").is_dir(), "upstream template fixtures only")
class InitTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = self.root = Path(tmp.name)
        self.enterContext(contextlib.redirect_stdout(io.StringIO()))
        for folder in ("docs", "profiles", ".sdd/template"):
            shutil.copytree(ROOT / folder, root / folder)
        for file in ("README.adoc", ".sdd/template-version", ".github/CODEOWNERS",
                     ".github/dependabot.yml", "CHANGELOG.adoc", "AGENTS.md", "LICENSE"):
            (root / file).parent.mkdir(exist_ok=True)
            shutil.copy(ROOT / file, root / file)
        for key, path in (("ROOT", root), ("PROFILES", root / "profiles"), ("STATE", root / ".sdd/profile")):
            self.enterContext(patch.object(profile, key, path))

    def test_initialise_and_protect_edits(self):
        root = self.root
        self.assertFalse(init.empty_errors(root))
        init.initialise(root, "python", "Counter", "Count words", ["@example/team"])
        self.assertFalse(init.empty_errors(root))
        self.assertFalse((root / ".sdd/template").exists())
        self.assertIn("Counter", (root / "README.adoc").read_text())
        self.assertIn("@example/team", (root / ".github/CODEOWNERS").read_text())
        self.assertIn("Language profile:: python", (root / "docs/constitution.adoc").read_text())
        self.assertEqual((root / "LICENSE").read_bytes(), (ROOT / "LICENSE").read_bytes())
        self.assertEqual(tr.next_id(tr.load(root, ["src"], ["tests"]), "ADR"), "ADR-0001")
        (root / "README.adoc").write_text("Own work")
        with self.assertRaises(ValueError):
            init.initialise(root, "python", "Again", "Again", [])
        self.assertEqual((root / "README.adoc").read_text(), "Own work")

    def test_no_partial_write_with_modified_template(self):
        (self.root / ".sdd/template/quickstart.adoc").write_text("Local notes")
        with self.assertRaises(ValueError):
            init.initialise(self.root, "python", "Demo", "Test", [])
        self.assertFalse(profile.STATE.exists())

    def test_nonempty_project_changelog_is_preserved(self):
        log = self.root / "CHANGELOG.adoc"
        log.write_text("Project news")
        with self.assertRaisesRegex(ValueError, "changelog"):
            init.initialise(self.root, "python", "Demo", "Test", [])
        self.assertEqual(log.read_text(), "Project news")
        self.assertFalse(profile.STATE.exists())

    def test_owner_and_name_validation(self):
        for name, owner in [("A\nB", "@team"), ("A", "@bad owner"), ("A", "*")]:
            with self.assertRaises(ValueError):
                init.initialise(self.root, "python", name, "Test", [owner])
        self.assertFalse(profile.STATE.exists())


@unittest.skipUnless((ROOT / ".sdd/template").is_dir() and (ROOT / ".git").exists(), "upstream only")
class MigrationTest(unittest.TestCase):
    def test_release_baselines(self):
        for version in ("0.1.0", "0.2.0"):
            with self.subTest(version=version), tempfile.TemporaryDirectory() as work:
                tag = "template-v" + version
                if not subprocess.check_output(["git", "tag", "-l", tag], cwd=ROOT):
                    self.skipTest("release tags unavailable")
                root = Path(work)
                data = subprocess.check_output(["git", "archive", tag], cwd=ROOT)
                with tarfile.open(fileobj=io.BytesIO(data)) as archive:
                    archive.extractall(root, filter="data")
                cmd = [sys.executable, str(ROOT / ".sdd/template/migrate.py"), work]
                decisions = root / "docs/decisions"
                custom = decisions / "0014-project.adoc"
                owners = root / ".github/CODEOWNERS"
                owners.write_text("* @team\n")
                local = next(decisions.glob("0004-*.adoc"))
                local.write_text("[#ADR-0004]\n= ADR-0004: Own choice\n:status: accepted\n")
                log = root / "CHANGELOG.adoc"
                log.write_text(log.read_text().replace("== [Unreleased]", "== [Unreleased]\n\n* Project work"))
                custom.write_text("See <<ADR-0001>>\n")
                result = subprocess.run([*cmd, "--apply"], capture_output=True, text=True)
                self.assertIn("review references", result.stderr)
                self.assertTrue(list(decisions.glob("0001-*")))
                custom.write_text("[#ADR-0014]\n= ADR-0014: Local\n:status: proposed\n")
                subprocess.check_output(cmd)
                self.assertTrue(list(decisions.glob("0001-*")))
                subprocess.check_output([*cmd, "--apply"])
                self.assertEqual(set(decisions.glob("0*.adoc")), {local, custom})
                self.assertIn("Own choice", local.read_text())
                self.assertIn(custom.name, (decisions / "_index.adoc").read_text())
                self.assertEqual(owners.read_text(), "* @team\n")
                self.assertIn("Project work", log.read_text())
                self.assertNotIn("template-v", log.read_text())
                self.assertNotIn("upstream", (root / "AGENTS.md").read_text().lower())
