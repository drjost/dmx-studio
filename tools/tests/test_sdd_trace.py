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
Approved by:: Dana, 2026-12-01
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

    def test_obsolete_case_cannot_cover_a_requirement(self):
        for status in ("approved", "implemented"):
            with self.subTest(status=status):
                self.write("docs/spec/requirements.adoc", REQS.format(status=status))
                retired = "= TC-001: Old\nStatus:: obsolete\nTraces to:: FR-001\n"
                self.write("docs/test-plan.adoc", retired)
                self.assertTrue(any("has no test" in e for e in self.errors()))
                self.assertFalse(next(c.ok for c in tr.readiness(self.model(), "FR-001") if c.id == "DOR-4"))
                self.assertFalse(next(c.ok for c in tr.doneness(self.model(), self.root, "FR-001") if c.id == "DOD-1"))
                self.write("docs/test-plan.adoc", retired + "= TC-002: Current\nTraces to:: FR-001\n")
                self.assertEqual(self.errors(), [])
                self.assertIn("<<TC-001,TC-001>> (obsolete)", tr.matrix(self.model()))

    def test_needs_table_counts_obsolete_requirements_instead_of_listing_them(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="obsolete"))
        matrix = tr.matrix(self.model())
        needs, requirements = matrix.split("== Requirements")
        self.assertIn("|<<STK-001,STK-001>> |<<NFR-001,NFR-001>> (+1 obsolete)\n", needs)
        self.assertNotIn("FR-001,FR-001", needs.replace("NFR-001", ""))
        self.assertIn("|<<FR-001,FR-001>> |Export CSV |obsolete |", requirements)

    def test_obsolete_targets_in_code_and_test_markers(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="obsolete"))
        self.write("docs/spec/stories/US-001.adoc", "= US-001: Old\nStatus:: obsolete\nTraces to:: FR-001\n")
        self.write("docs/decisions/0001-migrate.adoc",
                   "= ADR-0001: Replace CSV\n:status: accepted\n\nTraces to:: FR-001, NFR-001\n")
        self.assertEqual(self.errors(), [])  # Retain historical links in the spec.
        self.write("tests/test_x.py", "# @req NFR-001\n# @req NFR-001, FR-001, US-001\n")
        self.write("src/x.py", "# @req US-001\n")
        errors = [str(f) for f in self.findings() if f.level == "error"]
        self.assertEqual(len(errors), 3, errors)
        tests, code = "tests/test_x.py:2", "src/x.py:1"  # forward slashes on every platform
        expected = [(tests, "FR-001"), (tests, "US-001"), (code, "US-001")]
        for path, target in expected:
            self.assertTrue(any(path in e and target in e and "obsolete" in e for e in errors))
        self.assertIn("ADR-0001", tr.impact(self.model(), "FR-001"))

    def test_warn_only_softens_the_new_rules_but_not_code_on_obsolete_requirements(self):
        # dmx-studio: [checks] warn_only while existing data is migrated.
        self.write("docs/spec/requirements.adoc", REQS.format(status="obsolete"))
        self.write("docs/spec/stories/US-001.adoc", "= US-001: Old\nStatus:: draft\nTraces to:: FR-001\n")
        self.write("tests/test_x.py", "# @req FR-001\n")
        self.write("src/x.py", "# @req FR-001\n")
        self.write(".sdd/workflow.toml", '[checks]\nwarn_only = ["obsolete-parent", "obsolete-marker", "unknown"]\n')
        found = self.findings()
        errors = [f"{f.where} {f.message}" for f in found if f.level == "error"]
        warnings = [f"{f.where} {f.message}" for f in found if f.level == "warning"]
        self.assertEqual([e for e in errors if "obsolete" in e], ["src/x.py:1 @req references obsolete FR-001"])
        self.assertTrue(any("US-001" in w and "traces to obsolete FR-001" in w for w in warnings))
        self.assertTrue(any("tests/test_x.py:1" in w for w in warnings))

    def test_obsolete_need_does_not_make_an_approved_requirement_ready(self):
        self.approved_spec()
        self.write("docs/spec/stakeholders.adoc", STAKEHOLDERS.replace("approved", "obsolete"))
        self.assertTrue(any("NEED-001" in e and "obsolete" in e for e in self.errors()))
        self.assertFalse(next(c.ok for c in tr.readiness(self.model(), "FR-001") if c.id == "DOR-1"))
        self.assertNotIn("implement", self.steps())

    def test_obsolete_story_cannot_be_used_as_ready_scope(self):
        self.approved_spec()
        self.write("docs/spec/stories/US-002.adoc", "= US-002: Old\nStatus:: obsolete\nTraces to:: FR-001\n")
        with self.assertRaisesRegex(ValueError, "obsolete"):
            tr.readiness(self.model(), "US-002")

    def test_only_historical_items_can_keep_retired_parents(self):
        self.write("docs/spec/requirements.adoc", REQS.format(status="obsolete"))
        for path, ident in (("docs/spec/stories/US-001.adoc", "US-001"), ("docs/test-plan.adoc", "TC-001")):
            item = f"= {ident}: Export\nTraces to:: FR-001\n"
            self.write(path, item)
            self.assertTrue(any("obsolete" in e and "FR-001" in e for e in self.errors()))
            self.write(path, item + "Status:: obsolete\n")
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

    def dependency_spec(self, blockers="<<US-002>>", parent="Status:: draft"):
        self.approved_spec()
        self.write(".sdd/workflow.toml", "".join(
            f'[[phase]]\nid = "{phase}"\nactor = "agent"\nparallel = true\n' for phase in ("tests", "implement")))
        self.write("docs/spec/stories/US-001.adoc", f"""= US-001: Export
Traces to:: <<FR-001>>
Blocked by:: {blockers}
Given a report, when exporting, then CSV.
""")
        self.write("docs/spec/stories/US-002.adoc", f"""= US-002: Prepare
Traces to:: <<NFR-001>>
{parent}
Given a report, when preparing, then ready.
""")

    def test_story_dependencies_gate_tests_and_implementation(self):
        self.dependency_spec()
        for ident in ("US-001", "FR-001"):
            self.assertTrue(any(c.ok is False for c in tr.readiness(self.model(), ident)))
        self.assertIn("US-001", tr.impact(self.model(), "US-002"))
        self.assertEqual(self.steps()["implement"]["units"], {"US-002": ["NFR-001"]})
        self.write("tests/test_x.py", "")
        self.assertEqual(self.steps()["tests"]["units"], {"US-002": ["NFR-001"]})
        self.dependency_spec(parent="Status:: implemented")
        self.write("src/app.py", "# @req NFR-001")
        self.assertEqual(self.steps()["implement"]["units"], {"US-001": ["FR-001"]})

    def test_dependency_errors(self):
        for blockers, parent in [("US-001", ""), ("US-002", "Blocked by:: US-001"),
                                 ("US-002", "Status:: obsolete"), ("US-404", ""),
                                 ("FR-001", ""), ("US-002, typo", ""), ("", "")]:
            with self.subTest(blockers=blockers, parent=parent):
                self.dependency_spec(blockers, parent)
                self.assertTrue(any(f.level == "error" and "block" in f.message.lower()
                                    for f in tr.check(self.model())))
                self.assertTrue(any(c.ok is False for c in tr.readiness(self.model(), "US-001")))

    def test_ready_alternative_to_blocked_story(self):
        self.dependency_spec()
        self.write("docs/spec/stories/US-003.adoc", "= US-003: Preview\nTraces to:: FR-001\nGiven x when y then z")
        self.assertEqual(self.steps()["implement"]["units"]["US-003"], ["FR-001"])

    def test_parallel_units_reserve_the_whole_story(self):
        self.approved_spec()
        self.write(".sdd/workflow.toml", '[[phase]]\nid = "implement"\nactor = "agent"\nparallel = true\n')
        self.write("docs/spec/stories/US-002.adoc", "= US-002: Preview\nTraces to:: FR-001, NFR-001\n"
                   "Given a report, when previewed, then CSV.\n")
        self.assertEqual(self.steps()["implement"]["units"], {"US-001": ["FR-001"]})
        self.write("src/app.py", "# @req FR-001")
        self.assertEqual(self.steps()["implement"]["units"], {"US-002": ["NFR-001"]})

    def test_all_prerequisites_must_be_implemented(self):
        self.dependency_spec("<<US-002>>, US-003", "Status:: implemented")
        self.write("docs/spec/stories/US-003.adoc", "= US-003: Validate\nStatus:: draft\nTraces to:: NFR-001")
        self.assertFalse(self.model().findings)
        self.assertNotIn("US-001", self.steps()["implement"]["units"])
        self.assertIn("US-003", tr.show(self.model(), "US-001", brief=True))

    def test_testers_and_implementers_cannot_claim_shared_work(self):
        self.dependency_spec()
        self.write("docs/spec/stories/US-001.adoc", "= US-001: Export\nTraces to:: FR-001\nGiven x when y then z")
        self.write("docs/spec/stories/US-002.adoc", "= US-002: Preview\nTraces to:: FR-001, NFR-001\n"
                   "Given a report, when previewed, then CSV.\n")
        self.write("tests/test_x.py", "# @req FR-001")
        steps = self.steps()
        self.assertEqual(steps["tests"]["units"], {"US-002": ["NFR-001"]})
        self.assertNotIn("implement", steps)
        self.write("tests/test_x.py", "# @req FR-001, NFR-001")
        self.assertEqual(self.steps()["implement"]["units"], {"US-001": ["FR-001"]})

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

    def test_next_waits_for_the_whole_story_and_keeps_independent_work(self):
        self.approved_spec()
        self.write(".sdd/workflow.toml", '[[phase]]\nid = "implement"\nactor = "agent"\nparallel = true\n')
        self.write("docs/spec/stories/US-001.adoc", "= US-001: Export\nTraces to:: FR-001, NFR-001\n"
                   "Given a report, when exported, then CSV.\n")
        self.write("docs/spec/requirements.adoc", REQS.format(status="approved").replace(
            "Status:: approved", "Status:: approved\nApproved by:: Dana, 2026-12-01"))
        self.assertNotIn("implement", self.steps())  # NFR-001 is still draft.
        self.write("docs/spec/stories/US-002.adoc", "= US-002: Preview\nTraces to:: FR-001\n"
                   "Given a report, when previewed, then CSV.\n")
        step = self.steps()["implement"]
        self.assertEqual(step["units"], {"US-002": ["FR-001"]})
        self.assertIn("US-002: FR-001", tr.format_steps([step]))

    def test_ready_story_cannot_borrow_criteria_or_ignore_unknown_requirements(self):
        self.approved_spec()
        self.write("docs/spec/stories/US-002.adoc", "= US-002: Preview\nTraces to:: FR-001, NFR-404\n")
        bad = {c.id for c in tr.readiness(self.model(), "US-002") if c.ok is False}
        self.assertEqual(bad, {"DOR-1", "DOR-3"})

    def test_next_reports_story_that_still_needs_closure(self):
        self.approved_spec()
        self.write("src/x.py", "# @req FR-001, NFR-001\n")
        self.write("CHANGELOG.adoc", "* CSV (FR-001, NFR-001)\n")
        reqs = self.root / "docs/spec/requirements.adoc"
        reqs.write_text(reqs.read_text().replace("Status:: approved", "Status:: implemented"))
        self.write("docs/spec/stories/US-001.adoc", "= US-001: Export\nStatus:: approved\nTraces to:: FR-001\n"
                   "Given a report, when exported, then CSV.\n")
        self.assertEqual(self.steps().get("verify", {}).get("items"), ["US-001"])

    def process_spec(self, process, status="approved"):
        self.write("docs/spec/requirements.adoc", f"""\
            [#FR-001]
            === FR-001: Export CSV
            Status:: {status}
            Approved by:: Dana, 2026-12-01
            Process:: {process}
            Traces to:: <<NEED-001>>
            Priority:: must

            When asked, the system shall export CSV.
        """)

    def test_minimal_needs_an_approval_and_a_test_but_no_separate_story(self):
        self.process_spec("minimal", "draft")
        steps = self.steps()
        self.assertNotIn("stories", steps)
        self.assertEqual(steps["tests"]["process"], {"FR-001": "minimal"})
        self.assertEqual(steps["tests"]["items"], ["FR-001"])
        self.assertNotIn("implement", steps)
        self.write("tests/test_x.py", "# @req FR-001\n")
        self.assertEqual(self.steps()["approve-requirements"]["items"], ["FR-001"])
        self.process_spec("minimal")
        self.assertEqual(self.steps()["implement"]["items"], ["FR-001"])
        self.write("docs/spec/stories/US-001.adoc", "= US-001: Export\nTraces to:: FR-001\n")
        self.assertNotIn("implement", self.steps())  # An existing story still needs criteria.
        self.assertIn("stories", self.steps())
        self.process_spec("standard")
        self.assertFalse(next(c.ok for c in tr.readiness(self.model(), "FR-001") if c.id == "DOR-3"))

    def test_extended_schedules_risk_and_design_and_rechecks_evidence(self):
        self.process_spec("extended")
        self.write("tests/test_x.py", "# @req FR-001\n")
        self.assertIn("stories", self.steps())
        self.write("docs/spec/stories/US-001.adoc", "= US-001: Export\nTraces to:: FR-001\n"
                   "Given a report, when exported, then CSV.\n")
        path = "docs/architecture.adoc"
        design = "== Building block view\nExporter implements <<FR-001>>.\n"
        risk = "== Risks and technical debt\nLimit export size for <<FR-001>>.\n"
        self.write(path, "== Risks and technical debt\n// example <<FR-001>>\n" + design.replace("FR-001", "FR-009"))
        steps = self.steps()
        self.assertEqual(steps["risk"]["items"], ["FR-001"])
        self.assertIn("architecture", steps)
        self.assertNotIn("implement", steps)
        self.write(path, risk)
        self.assertNotIn("risk", self.steps())
        self.assertNotIn("implement", self.steps())
        self.write(path, design + risk)
        self.assertEqual(self.steps()["implement"]["items"], ["FR-001"])
        self.assertNotIn("architecture", self.steps())
        self.assertFalse(any(c.ok is False for c in tr.readiness(self.model(), "US-001")))
        self.process_spec("extended", "implemented")
        self.write(path, design)
        self.assertTrue(any(c.ok is False and "risk" in c.text.lower()
                            for c in tr.doneness(self.model(), self.root, "FR-001")))

    def test_extended_nfr_cannot_skip_a_story_at_completion(self):
        self.write("docs/spec/requirements.adoc", "= NFR-001: Latency\nStatus:: implemented\n"
                   "Process:: extended\nTraces to:: NEED-001\n")
        self.assertIn("stories", self.steps())
        self.assertFalse(next(c.ok for c in tr.doneness(self.model(), self.root, "NFR-001") if c.id == "DOD-3"))

    def test_all_parent_needs_must_be_approved(self):
        self.process_spec("minimal", "draft")
        self.write("docs/spec/stakeholders.adoc", STAKEHOLDERS + "= NEED-002: Audit\nStatus:: draft\n")
        reqs = self.root / "docs/spec/requirements.adoc"
        reqs.write_text(reqs.read_text().replace("<<NEED-001>>", "NEED-001, NEED-002"))
        self.write("tests/test_x.py", "# @req FR-001\n")
        self.assertNotIn("approve-requirements", self.steps())
        reqs.write_text(reqs.read_text().replace("Status:: draft", "Status:: approved"))
        self.assertNotIn("implement", self.steps())

    def test_missing_need_approval_blocks_minimal_work(self):
        self.write("docs/spec/stakeholders.adoc", "= STK-001: Owner\n= NEED-001: Export\n"
                   "Status:: approved\nTraces to:: STK-001\n")
        self.write("tests/test_x.py", "# @req FR-001\n")
        self.process_spec("minimal", "draft")
        self.assertNotIn("approve-requirements", self.steps())
        self.process_spec("minimal")
        self.assertNotIn("implement", self.steps())

    def test_open_question_blocks_affected_approvals_only(self):
        self.process_spec("minimal", "draft")
        self.write("tests/test_x.py", "# @req FR-001\n")
        self.write("docs/spec/questions.adoc", "= Q-001: Scope?\nStatus:: open\nTraces to:: NEED-001\n")
        self.write("docs/spec/stakeholders.adoc", STAKEHOLDERS.replace("approved", "draft"))
        self.assertNotIn("approve-needs", self.steps())
        self.assertNotIn("approve-requirements", self.steps())
        self.write("docs/spec/stakeholders.adoc", STAKEHOLDERS)
        self.assertNotIn("approve-requirements", self.steps())
        self.process_spec("minimal")
        self.assertNotIn("implement", self.steps())
        self.assertFalse(next(c.ok for c in tr.readiness(self.model(), "FR-001") if c.id == "DOR-2"))
        self.write("docs/spec/questions.adoc", "= Q-001: Scope?\nStatus:: obsolete\nTraces to:: NEED-001\n")
        self.assertIn("implement", self.steps())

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
