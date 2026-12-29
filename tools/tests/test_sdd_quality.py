"""Model floors, Git hand-off and optional outcome metrics."""
import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import sdd_quality as q  # noqa: E402
import sdd_trace as tr  # noqa: E402


class PolicyTest(unittest.TestCase):
    def setUp(self):
        self.cfg = {
            "model_policy": {"profile": "balanced"},
            "skills": {"sdd-init": "light", "sdd-tests": "standard", "sdd-implement": "by-task",
                       "sdd-bugfix": "by-task", "sdd-review": "strong", "sdd-architecture": "strong",
                       "sdd-orchestrate": "strong", "sdd-requirements": "strong"},
            "roles": {"tester": "standard", "implementer": "standard"},
        }

    def test_matrix(self):
        for profile, expected in {
            "economy": ("light", "standard", "light"),
            "balanced": ("standard", "strong", "standard"),
            "quality": ("strong", "strong", "strong"),
        }.items():
            self.cfg["model_policy"]["profile"] = profile
            for skill, tier in zip(("sdd-init", "sdd-tests", "sdd-implement"), expected, strict=True):
                self.assertEqual(tr.model_tier(self.cfg, skill, risk="isolated"), tier)
            for skill in ("sdd-review", "sdd-architecture", "sdd-orchestrate", "sdd-requirements"):
                self.assertEqual(tr.model_tier(self.cfg, skill), "strong")
            for skill in self.cfg["skills"]:
                self.assertEqual(tr.model_tier(self.cfg, skill, risk="critical"), "strong")
                if profile == "quality":
                    self.assertEqual(tr.model_tier(self.cfg, skill), "strong")

    def test_invalid_profile_and_role_floors(self):
        self.cfg["model_policy"]["profile"] = "cheap"
        with self.assertRaises(ValueError):
            tr.model_tier(self.cfg, "sdd-implement")
        self.cfg["model_policy"]["profile"] = "balanced"
        self.assertEqual(tr.model_tier(self.cfg, "tester", role=True), "strong")
        self.assertEqual(tr.model_tier(self.cfg, "implementer", role=True), "standard")
        self.assertEqual(tr.model_tier(self.cfg, "sdd-implement", risk="isolated"), "standard")

    def test_escalation(self):
        self.cfg["model_policy"]["profile"] = "economy"
        for failures, tier in enumerate(("light", "light", "standard", "standard", "strong", "strong")):
            self.assertEqual(q.escalate("light", failures), tier)
        with self.assertRaises(ValueError):
            q.escalate("light", 6)
        self.assertEqual(tr.model_tier(self.cfg, "sdd-bugfix"), "standard")
        self.cfg["skills"]["sdd-review"] = "light"
        self.assertEqual(tr.model_tier(self.cfg, "sdd-review"), "strong")


class GuardTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.git("init", "-q")
        for path in ("src/app.py", "tests/acceptance/test_a.py", "tests/unit/test_old.py",
                     ".sdd/workflow.toml", "docs/spec/a", "tools/sdd_check.py", "src/App.csproj"):
            self.write(path, "")
        self.git("add", ".")
        self.git("commit", "-qm", "red")

    def git(self, *args):
        return subprocess.check_output(["git", "-c", "user.name=Tests", "-c", "user.email=t@example.org",
                                        *args], cwd=self.root, text=True).strip()

    def write(self, name, text):
        p = self.root / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)

    def cli(self, *args, fail=False):
        out = io.StringIO()
        with patch.object(q, "ROOT", self.root), contextlib.redirect_stdout(out):
            if fail:
                with self.assertRaises(SystemExit) as error, contextlib.redirect_stderr(io.StringIO()):
                    q.main(list(args))
                self.assertEqual(error.exception.code, 2)
            else:
                q.main(list(args))
        return out.getvalue()

    def test_protected_staged_edit_hidden_in_worktree(self):
        self.write("tests/acceptance/test_a.py", "changed")
        self.git("add", ".")
        self.write("tests/acceptance/test_a.py", "")
        self.assertIn("tests/acceptance/test_a.py", q.protected(self.root, "HEAD"))

    def test_selection_and_retry_handoff(self):
        self.write(".sdd/workflow.toml", """
            [model_policy]
            profile = "economy"
            [skills]
            sdd-implement = "by-task"
            [models.claude]
            light = "haiku"
            standard = "sonnet"
            strong = "opus"
        """)
        self.write("docs/spec/stakeholders.adoc", "[#NEED-001]\n=== NEED-001: Text\nStatus:: approved\n"
                   "Approved by:: Tester, 2026-01-01\n")
        self.write("docs/spec/requirements.adoc", "[#FR-001]\n=== FR-001: Text\nStatus:: approved\n"
                   "Approved by:: Tester, 2026-01-01\nProcess:: minimal\nTraces to:: <<NEED-001>>\n")
        self.write("tests/acceptance/test_a.py", "# @req FR-001")
        self.git("add", ".")
        self.git("commit", "-qm", "approved")
        args = ["select", "sdd-implement", "claude", "--id", "FR-001", "--risk", "isolated"]
        self.cli(*args, fail=True)
        args.append("--red")
        self.cli(*args, "--available", "opus", fail=True)
        self.assertEqual(json.loads(self.cli(*args))["tier"], "light")
        self.write("src/app.py", "partial")
        self.cli(*args, fail=True)
        args.extend(["--baseline", "HEAD"])
        self.assertEqual(json.loads(self.cli(*args, "--failures", "2"))["tier"], "standard")
        self.assertEqual(json.loads(self.cli(*args, "--blocking"))["tier"], "strong")
        self.write("tests/acceptance/test_a.py", "")
        self.cli(*args, fail=True)

    def test_token_usage(self):
        path = self.root / "usage.json"
        usage = dict(skill="sdd-tests", input=100, output=50, cached=40, tool=25, rework=20,
                     peak=90, window=1000)
        args = ["record", "r1", "FR-001", "accepted", "--attempt", "standard=test", "--usage-file", str(path)]
        for invalid in [dict(cached=101), dict(rework=-1), dict(window=0), dict(peak=1200), dict(tool=True)]:
            path.write_text(json.dumps([usage | invalid]))
            self.cli(*args, fail=True)
        path.write_text(json.dumps([usage, usage, dict(usage, skill="sdd-review")]))
        self.cli(*args, "--tokens", "900", fail=True)
        self.cli(*args)
        result = json.loads(self.cli("report"))["total"]
        self.assertEqual(result["tokens_per_accepted"], 450)
        self.assertEqual(result["usage"]["by_skill"]["sdd-tests"], 300)
        self.assertEqual(result["usage"]["cached"], 120)
        self.assertEqual(result["usage"]["max_context_fraction"], 0.09)
        self.cli("record", "r2", "FR-002", "blocked", "--estimated-tokens", "55", "--attempt", "light=x")
        total = json.loads(self.cli("report"))["total"]
        self.assertEqual(total["estimated_tokens"], 55)
        self.assertIsNone(total["tokens_per_accepted"])
        self.assertEqual(total["usage"]["runs"], 1)

    def test_metrics_round_trip(self):
        args = ["record", "r1", "FR-001", "accepted", "--attempt", "standard=test"]
        self.cli(*args, "--usd", "nan", fail=True)
        self.cli(*args, "--tokens", "-1", fail=True)
        self.cli(*args, "--usd", "0.5")
        self.cli(*args, fail=True)
        self.cli("regression", "r1")
        result = json.loads(self.cli("report"))["by_start"]["balanced/standard=test"]
        self.assertEqual(result["regressions"], 1)
        self.assertEqual(result["first_pass_rate"], 1)
        self.assertIsNone(result["tokens"])
        self.assertEqual(result["usd_per_accepted"], 0.5)

    def test_staged_untracked_and_deleted(self):
        self.write("src/app.py", "ok")
        self.write("tests/unit/test_new.py", "ok")
        self.assertEqual(q.protected(self.root, "HEAD"), [])
        self.git("mv", "tests/acceptance/test_a.py", "src/moved.py")
        for path in (".sdd/workflow.toml", "docs/spec/a", "tools/sdd_check.py",
                     "tests/unit/test_old.py", "src/App.csproj", ".github/workflows/x.yml"):
            self.write(path, "changed")
            self.assertIn(path, q.protected(self.root, "HEAD"))
        self.assertIn("tests/acceptance/test_a.py", q.protected(self.root, "HEAD"))
        self.git("add", ".")
        self.git("commit", "-qm", "mixed")
        self.assertIn("tests/acceptance/test_a.py", q.protected(self.root, "HEAD~1", "HEAD"))


class MetricsTest(unittest.TestCase):
    def test_all_attempts_and_missing_cost(self):
        row = dict(profile="economy", attempts=["light=a", "light=a", "standard=b"],
                   outcome="accepted", usd=1.5, tokens=50, findings=[1, 2, 3], regressions=1)
        result = q.summary([row, dict(row, attempts=["light=a"], usd=None, outcome="blocked")])
        self.assertEqual(result["accepted"], 1)
        self.assertEqual(result["first_pass_rate"], 0)
        self.assertEqual(result["escalation_rate"], 0.5)
        self.assertEqual(result["rework"], 2)
        self.assertIsNone(result["usd_per_accepted"])
        self.assertEqual(result["blocking"], 2)
        self.assertEqual(result["regressions"], 2)
        self.assertEqual(result["tokens"], 100)
        self.assertEqual(q.summary([row])["usd_per_accepted"], 1.5)
