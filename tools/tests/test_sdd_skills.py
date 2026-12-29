"""Tests for tools/sdd_skills.py (run: python -m unittest discover -s tools/tests)."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import sdd_skills as sk  # noqa: E402

ROLE = "---\nname: sdd-tester\ndescription: Use for tests.\n---\n\nBody\n\n---\nmore\n"
CONFIG = """
[model_policy]
profile = "economy"
[skills]
sdd-tests = "standard"
sdd-implement = "by-task"
[roles]
tester = "standard"
[models.claude]
light = "small"
standard = "medium"
strong = "large"
"""


class RoleAdapterTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        old = {k: getattr(sk, k) for k in ("ROOT", "ROLES", "ROLE_TARGETS")}
        self.addCleanup(lambda: [setattr(sk, k, v) for k, v in old.items()])
        sk.ROOT = self.root
        sk.ROLES = self.root / ".agents" / "roles"
        sk.ROLE_TARGETS = [("claude", self.root / "c", ".md"), ("copilot", self.root / "g", ".agent.md")]
        self.write(".agents/roles/sdd-tester.md", ROLE)

    def write(self, rel, text):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")

    def test_model_only_for_tools_with_names(self):
        self.write(".sdd/workflow.toml", CONFIG)
        out = sk.role_adapters()
        self.assertEqual(out[self.root / "c" / "sdd-tester.md"],
                         ROLE.replace("tests.\n---", "tests.\nmodel: medium\n---"))
        self.assertEqual(out[self.root / "g" / "sdd-tester.agent.md"], ROLE)

    def test_without_config_the_role_is_copied(self):
        self.assertEqual(set(sk.role_adapters().values()), {ROLE})

    def test_names_with_special_characters_are_quoted(self):
        self.assertIn('\nmodel: "Model X (vendor)"\n---\n', sk.with_model(ROLE, "Model X (vendor)"))

    def test_changed_model_makes_the_adapter_stale(self):
        self.write(".sdd/workflow.toml", CONFIG)
        for path, text in sk.role_adapters().items():
            self.write(path.relative_to(self.root), text)
        self.assertEqual(sk.stale_roles(), [])
        self.write(".sdd/workflow.toml", CONFIG.replace("medium", "other"))
        self.assertEqual(sk.stale_roles(), [self.root / "c" / "sdd-tester.md"])

    def test_models_lists_tiers_and_names(self):
        self.write(".sdd/workflow.toml", CONFIG)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(sk.models(), 0)
        self.assertIn("by-task: sdd-implement", out.getvalue())
        self.assertIn("models for claude: light = small, standard = medium, strong = large", out.getvalue())


if __name__ == "__main__":
    unittest.main()
