"""Tests for tools/sdd_trace.py (run: python -m unittest discover -s tools/tests)."""

import contextlib
import io
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import sdd_trace as tr  # noqa: E402

STAKEHOLDERS = """
= Stakeholders
[#STK-001]
=== STK-001: Operator
Role:: runs it
== Needs
[#NEED-001]
=== NEED-001: Monthly report
Status:: approved
Traces to:: <<STK-001>>

Needs the report.
"""

REQS = """
= Requirements
[#FR-001]
=== FR-001: Export CSV
Status:: {status}
Traces to:: <<NEED-001>>

When requested, the system shall return CSV.
[#NFR-001]
=== NFR-001: Fast export
Status:: draft
Quality:: performance efficiency
Traces to:: <<NEED-001>>
////
=== FR-099: commented out example
Traces to:: NEED-404
////
// === FR-098: line comment
----
=== FR-097: inside a listing block
----
"""


class TraceTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.write("docs/spec/stakeholders.adoc", STAKEHOLDERS)

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, rel, text):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(textwrap.dedent(text), encoding="utf-8")

    def findings(self):
        return tr.check(tr.load(self.root, ["src"], ["tests"]))

    def errors(self):
        return [f.message for f in self.findings() if f.level == "error"]

    def test_empty_template_is_clean(self):
        (self.root / "docs/spec/stakeholders.adoc").unlink()
        self.assertEqual(self.findings(), [])

    def test_comments_are_ignored(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="draft"))
        model = tr.load(self.root, ["src"], ["tests"])
        for hidden in ("FR-099", "FR-098", "FR-097"):
            self.assertNotIn(hidden, model.items)

    def test_approved_requirement_needs_test(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="approved"))
        self.assertTrue(any("has no test" in e for e in self.errors()))
        self.write("tests/test_x.py", "# @req FR-001\ndef test_x(): pass\n")
        self.assertEqual(self.errors(), [])

    def test_code_for_draft_requirement_is_error(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="draft"))
        self.write("src/x.py", "# @req FR-001\n")
        self.assertTrue(any("needs approval first" in e for e in self.errors()))

    def test_unknown_reference_and_duplicate(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="draft"))
        self.write("docs/spec/stories/US-001.adoc", "=== US-001: x\nTraces to:: <<FR-001>>, <<FR-777>>\n")
        self.write("docs/spec/stories/US-002.adoc", "=== US-001: dup\nTraces to:: <<FR-001>>\n")
        errs = self.errors()
        self.assertTrue(any("unknown ID FR-777" in e for e in errs))
        self.assertTrue(any("duplicate ID US-001" in e for e in errs))

    def test_marker_lists_and_comment_styles(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="approved"))
        self.write("tests/T.java", "// @req FR-001, NFR-001\nclass T {}\n")
        model = tr.load(self.root, ["src"], ["tests"])
        self.assertEqual(model.markers[0].ids, ["FR-001", "NFR-001"])

    def test_need_without_stakeholder(self):
        self.write("docs/spec/stakeholders.adoc", "=== NEED-001: x\nStatus:: draft\n")
        self.assertTrue(any("stakeholder" in e for e in self.errors()))

    def test_adr_from_file_name(self):
        self.write("docs/decisions/0003-use-x.adoc", "= ADR-0003: Use X\n:status: accepted\n")
        self.write("docs/decisions/0004-use-y.md", "---\nstatus: proposed\n---\n# Use Y\n")
        self.write("docs/decisions/adr-template.adoc", "= template\n")
        model = tr.load(self.root, ["src"], ["tests"])
        self.assertEqual(model.items["ADR-0003"].status, "accepted")
        self.assertEqual(model.items["ADR-0004"].status, "proposed")
        self.assertEqual(tr.next_id(model, "ADR"), "ADR-0005")
        self.assertEqual(tr.next_id(model, "FR"), "FR-001")

    def test_matrix_check_roundtrip(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="draft"))
        args = ["--root", str(self.root), "matrix"]
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(tr.main(args + ["--check"]), 1)
            self.assertEqual(tr.main(args), 0)
            self.assertEqual(tr.main(args + ["--check"]), 0)
        text = (self.root / "docs/traceability.adoc").read_text()
        self.assertIn("|<<FR-001,FR-001>> |Export CSV |draft |<<NEED-001,NEED-001>>", text)
        self.assertTrue((self.root / "docs/spec/stories/_index.adoc").exists())

    def test_impact_is_transitive(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="approved"))
        self.write("docs/spec/stories/US-001.adoc", "= US-001: x\nStatus:: draft\nTraces to:: <<FR-001>>\n")
        self.write("tests/test_x.py", "# @req US-001\n")
        self.write("src/x.py", "# @req FR-001\n")
        out = tr.impact(tr.load(self.root, ["src"], ["tests"]), "NEED-001")
        self.assertIn("FR-001 (approved)", out)
        self.assertIn("US-001 (draft)", out)
        self.assertIn("tests/test_x.py", out)
        self.assertIn("src/x.py", out)

    def test_markdown_still_supported(self):
        self.write("docs/spec/legacy.md", "### FR-005: md item\n- Status: draft\n- Traces to: NEED-001\n")
        model = tr.load(self.root, ["src"], ["tests"])
        self.assertEqual(model.items["FR-005"].traces, ["NEED-001"])
    def steps(self):
        return {s["id"]: s for s in tr.next_steps(tr.load(self.root, ["src"], ["tests"]), self.root)}

    def test_next_walks_the_workflow(self):
        self.write(".sdd/profile", "python\n")
        self.assertEqual(self.steps()["requirements"]["items"], ["NEED-001"])
        self.write("docs/spec/requirements.adoc", REQS.format(status="draft"))
        q = "[#Q-001]\n=== Q-001: How fast?\nStatus:: open\nTraces to:: <<NFR-001>>\n"
        self.write("docs/spec/questions.adoc", q)
        s = self.steps()
        self.assertNotIn("requirements", s)
        self.assertEqual(s["stories"]["items"], ["FR-001"])
        self.assertEqual(s["tests"]["items"], ["FR-001", "NFR-001"])
        self.assertEqual(s["clarify"]["items"], ["Q-001 (NFR-001)"])
        self.write("tests/test_x.py", "# @req FR-001, NFR-001\n")
        self.assertEqual(self.steps()["approve-requirements"]["items"], ["FR-001"])  # NFR-001 has a question

    def approved_spec(self):
        self.write(".sdd/profile", "python\n")
        self.write("docs/spec/requirements.adoc", REQS.format(status="approved").replace(
            "Status:: draft", "Status:: approved").replace(
            "Status:: approved", "Status:: approved\nApproved by:: Dana, 2026-12-01"))
        self.write("docs/spec/stories/US-001.adoc", "= US-001: x\nTraces to:: <<FR-001>>\n\n"
                   "Given a report, when exported, then CSV.\n")
        self.write("tests/test_x.py", "# @req FR-001, NFR-001\n")

    def model(self):
        return tr.load(self.root, ["src"], ["tests"])

    def test_next_groups_parallel_work_by_story(self):
        self.approved_spec()
        self.write(".sdd/workflow.toml", '[[phase]]\nid = "implement"\nactor = "agent"\nparallel = true\n'
                   '[[phase]]\nid = "verify"\nactor = "agent"\n')
        s = tr.next_steps(self.model(), self.root)
        self.assertEqual([x["id"] for x in s], ["implement"])
        self.assertEqual(s[0]["units"], {"US-001": ["FR-001"], "NFR-001": ["NFR-001"]})
        self.assertIn("parallel US-001: FR-001", tr.format_steps(s))
        self.write("src/x.py", "# @req FR-001, NFR-001\n")
        s = tr.next_steps(self.model(), self.root)
        self.assertEqual([(x["id"], x["items"]) for x in s], [("verify", ["FR-001", "NFR-001"])])
        for rel in ("docs/spec/requirements.adoc", "docs/spec/stories/US-001.adoc"):
            p = self.root / rel
            p.write_text(p.read_text().replace("Status:: approved", "Status:: implemented")
                         .replace("= US-001: x\n", "= US-001: x\nStatus:: implemented\n"))
        self.write("CHANGELOG.adoc", "* CSV export (US-001), fast (NFR-001)\n")
        self.assertEqual(tr.next_steps(self.model(), self.root), [])

    def test_ready_and_done_criteria(self):
        self.approved_spec()
        ready = {c.id: c.ok for c in tr.readiness(self.model(), "US-001")}
        self.assertEqual(ready, {"DOR-1": True, "DOR-2": True, "DOR-3": True, "DOR-4": True,
                                 "DOR-5": None, "DOR-6": None})
        self.write("docs/spec/questions.adoc", "[#Q-001]\n=== Q-001: x\nStatus:: open\nTraces to:: <<FR-001>>\n")
        self.write("docs/spec/stories/US-001.adoc", "= US-001: x\nTraces to:: <<FR-001>>\n")
        bad = {c.id for c in tr.readiness(self.model(), "FR-001") if c.ok is False}
        self.assertEqual(bad, {"DOR-2", "DOR-3"})
        steps = {s["id"]: s["items"] for s in tr.next_steps(self.model(), self.root)}
        self.assertEqual(steps["implement"], ["NFR-001"])  # FR-001 is not ready
        done = {c.id for c in tr.doneness(self.model(), self.root, "US-001") if c.ok is False}
        self.assertEqual(done, {"DOD-2", "DOD-3", "DOD-4", "DOD-5"})
        with self.assertRaises(ValueError):
            tr.readiness(self.model(), "NEED-001")

    def test_next_on_empty_template(self):
        (self.root / "docs/spec/stakeholders.adoc").unlink()
        self.assertEqual(list(self.steps())[:2], ["init", "stakeholders"])

    def test_answered_question_needs_answer_and_target(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="draft"))
        q = "[#Q-001]\n=== Q-001: Separator?\nStatus:: answered\nTraces to:: <<FR-001>>\n"
        self.write("docs/spec/questions.adoc", q)
        errs = " ".join(self.errors())
        for part in ("no Answer", "Answered by", "Applied in"):
            self.assertIn(part, errs)
        self.write("docs/spec/questions.adoc", q + "Answer:: Semicolon.\nAnswered by:: Dana, 2026-12-01\n"
                   "Applied in:: <<FR-001>>\n")
        self.assertEqual(self.errors(), [])
        self.assertIn("|<<Q-001,Q-001>> |Separator? |answered |<<FR-001,FR-001>> |<<FR-001,FR-001>> |Dana, 2026-12-01",
                      tr.matrix(tr.load(self.root, ["src"], ["tests"])))

    def test_profile_sets_trace_dirs(self):
        self.write(".sdd/profile", "java\n")
        self.write("profiles/java/profile.toml", 'trace_code = ["src/main"]\ntrace_tests = ["src/test"]\n')
        self.assertEqual(tr.profile_dirs(self.root), (["src/main"], ["src/test"]))
        (self.root / ".sdd/profile").unlink()
        self.assertEqual(tr.profile_dirs(self.root), (["src"], ["tests"]))


if __name__ == "__main__":
    unittest.main()
