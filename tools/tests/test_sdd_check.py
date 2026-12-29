"""Tests for tools/sdd_check.py (run: python -m unittest discover -s tools/tests)."""

import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import sdd_check as ck  # noqa: E402


class NextBlockTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.old = ck.ROOT
        ck.ROOT = Path(self.tmp.name)

    def tearDown(self):
        ck.ROOT = self.old
        self.tmp.cleanup()

    def write(self, rel, text):
        p = ck.ROOT / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8")

    def test_failures_come_first_then_steps_and_gates(self):
        self.write("docs/decisions/0001-x.adoc", "= ADR-0001: X\n:status: proposed\n")
        out = ck.next_block(["trace"])
        self.assertTrue(out[0].startswith("fix   trace"))
        self.assertTrue(any(x.startswith("next  sdd-init") for x in out))
        self.assertTrue(any(x.startswith("gate  accept-decisions") and "ADR-0001" in x for x in out))

    def test_nothing_open(self):
        self.write(".sdd/profile", "python\n")
        self.write("docs/spec/stakeholders.adoc", "[#STK-001]\n=== STK-001: Op\n\n[#NEED-001]\n=== NEED-001: N\n"
                   "Status:: approved\nTraces to:: <<STK-001>>\n")
        self.write("docs/spec/requirements.adoc", "[#NFR-001]\n=== NFR-001: R\nStatus:: implemented\n"
                   "Traces to:: <<NEED-001>>\n")
        self.write("tests/test_x.py", "# @req NFR-001\n")
        self.write("CHANGELOG.adoc", "* Fast (NFR-001)\n")
        out = ck.next_block([])
        self.assertTrue(out[0].startswith("next  nothing open"))

    def test_ready_and_done_reports(self):
        self.write("docs/spec/stakeholders.adoc", "[#STK-001]\n=== STK-001: Op\n\n[#NEED-001]\n=== NEED-001: N\n"
                   "Status:: approved\nApproved by:: Dana, 2026-12-01\nTraces to:: <<STK-001>>\nPriority:: must\n")
        self.write("docs/spec/requirements.adoc", "[#NFR-001]\n=== NFR-001: R\nStatus:: approved\n"
                   "Approved by:: Dana, 2026-12-01\nQuality:: security\nTraces to:: <<NEED-001>>\n\n"
                   "The system shall encrypt data at rest.\n")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(ck.gate_report("ready", ["NFR-001"], False), 1)  # no test yet
            self.write("tests/test_x.py", "# @req NFR-001\n")
            self.assertEqual(ck.gate_report("ready", ["NFR-001"], False), 0)
            self.assertEqual(ck.gate_report("done", ["NFR-001"], False), 1)
            self.assertEqual(ck.gate_report("ready", ["NEED-001", "FR-404"], False), 1)
        text = out.getvalue()
        self.assertIn("FAIL   DOR-4", text)
        self.assertIn("FAIL   DOD-3", text)
        self.assertIn("FR-404: not found", text)

    def test_done_runs_profile_once_per_invocation_and_shares_failures(self):
        self.write(".sdd/profile", "python\n")
        self.write("docs/spec/requirements.adoc", "".join(
            f"[#NFR-{i}]\n=== NFR-{i}: Output\nStatus:: implemented\nApproved by:: Dana, 2026-12-01\n"
            "Quality:: reliability\nTraces to:: NEED-001\nThe system shall retry 2 times.\n\n"
            for i in ("001", "002")))
        self.write("tests/test_x.py", "# @req NFR-001, NFR-002\n")
        self.write("CHANGELOG.adoc", "NFR-001 and NFR-002\n")
        model = ck.tr.load(ck.ROOT, ["src"], ["tests"])
        for path, content in ck.tr.generated(model, ck.ROOT).items():
            self.write(path, content)

        def result(code):
            return subprocess.CompletedProcess([], code, stdout="", stderr="test failed" if code else "")

        failing = io.StringIO()
        with patch.object(ck.subprocess, "run", side_effect=[result(0), result(1), result(0), result(0)]) as run:
            with contextlib.redirect_stdout(failing):
                self.assertEqual(ck.main(["--done", "--code"]), 1)
            self.assertEqual([call.args[0][-1] for call in run.call_args_list], ["lint", "test"])
            self.assertEqual(failing.getvalue().count("not met: DOD-1"), 2)
            self.assertEqual(failing.getvalue().count("test failed"), 1)
            with contextlib.redirect_stdout(io.StringIO()) as passed:
                self.assertEqual(ck.main(["--done", "NFR-001", "NFR-002", "--code"]), 0)
            self.assertIn("DONE 2/2", passed.getvalue())
            self.assertEqual(passed.getvalue().count("DOD-7"), 1)
            self.assertNotIn("Lint/tests not run", passed.getvalue())
            self.assertEqual(run.call_count, 4)

    def test_no_profile_run_for_empty_or_invalid_scope(self):
        self.write(".sdd/profile", "python\n")
        with patch.object(ck.subprocess, "run") as run, contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(ck.main(["--done", "--code"]), 0)
            self.assertEqual(ck.main(["--done", "FR-404", "--code"]), 1)
            run.assert_not_called()

    def test_done_sweep_covers_implemented_items(self):
        self.write("docs/spec/stakeholders.adoc", "[#STK-001]\n=== STK-001: Op\n\n[#NEED-001]\n=== NEED-001: N\n"
                   "Status:: approved\nTraces to:: <<STK-001>>\n")
        self.write("docs/spec/requirements.adoc", "[#FR-001]\n=== FR-001: R\nStatus:: implemented\n"
                   "Traces to:: <<NEED-001>>\n")
        self.write("tests/test_x.py", "# @req FR-001\n")
        ok, lines = ck.done_sweep()
        self.assertFalse(ok)
        self.assertIn("DOD-2", lines[0])
        self.assertIn("DOD-4", lines[0])
        self.write("src/x.py", "# @req FR-001\n")
        self.write("CHANGELOG.adoc", "* R (FR-001)\n")
        self.assertEqual(ck.done_sweep(), (True, ["1 implemented item(s) meet the automatic criteria"]))


if __name__ == "__main__":
    unittest.main()
