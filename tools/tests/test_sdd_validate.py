"""Tests for tools/sdd_validate.py (run: python -m unittest discover -s tools/tests)."""

import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import sdd_validate as v  # noqa: E402

GOOD = """
[#NEED-001]
=== NEED-001: Report
Status:: approved
Approved by:: Dana Example, 2026-12-01
Traces to:: <<STK-001>>
Priority:: must

The operator needs a report.

[#FR-001]
=== FR-001: Export CSV
Status:: draft
Traces to:: <<NEED-001>>
Priority:: must

When the operator requests the report, the system shall return a CSV file.
"""


class ValidateTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, rel, text):
        p = self.root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(textwrap.dedent(text), encoding="utf-8")

    def spec(self, text):
        self.write("docs/spec/requirements.adoc", text)
        rep = v.Report()
        v.check_spec(self.root, rep)
        return [(f.level, f.message) for f in rep.items]

    def test_good_requirement_is_clean(self):
        self.assertEqual(self.spec(GOOD), [])

    def test_process_only_accepts_known_variants_on_requirements(self):
        for process in ("minimal", "standard", "extended"):
            self.assertEqual(self.spec(GOOD.replace("Status:: draft", f"Status:: draft\nProcess:: {process}")), [])
        for bad in (GOOD.replace("Status:: draft", "Status:: draft\nProcess:: light"),
                    GOOD.replace("Status:: approved", "Status:: approved\nProcess:: minimal")):
            self.assertTrue(any(level == "error" and "Process" in text for level, text in self.spec(bad)))

    def test_missing_shall_and_vague_words(self):
        out = self.spec(GOOD.replace("the system shall return a CSV file", "the system returns a fast CSV file"))
        self.assertIn("error", [lvl for lvl, _ in out])
        self.assertTrue(any("ambiguous term(s): fast" in m for _, m in out))

    def test_two_shalls_and_weak_modal(self):
        extra = "shall return a CSV file and shall log it, it should be quick"
        out = self.spec(GOOD.replace("shall return a CSV file", extra))
        msgs = " ".join(m for _, m in out)
        self.assertIn("2× 'shall'", msgs)
        self.assertIn("weak modal", msgs)

    def test_missing_anchor(self):
        out = self.spec(GOOD.replace("[#FR-001]\n", ""))
        self.assertTrue(any("add the anchor [#FR-001]" in m for _, m in out))

    def test_open_question_blocks_approval(self):
        q = "\n[#Q-001]\n=== Q-001: Separator?\nStatus:: open\nTraces to:: <<FR-001>>\nAsked:: 2026-12-01, agent\n"
        approved = GOOD.replace("Status:: draft", "Status:: approved\nApproved by:: Dana, 2026-12-02")
        self.write("docs/spec/questions.adoc", q)
        out = self.spec(approved)
        self.assertTrue(any(lvl == "error" and "Q-001" in m for lvl, m in out))
        self.write("docs/spec/questions.adoc", q.replace("open", "answered"))
        self.assertEqual(self.spec(approved), [])

    def test_approval_needs_a_person(self):
        out = self.spec(GOOD.replace("Status:: draft", "Status:: approved"))
        self.assertTrue(any(lvl == "error" and "Approved by" in m for lvl, m in out))

    def test_approval_rejects_placeholder_names_and_invalid_dates(self):
        for who in ("<name>, 2026-12-01", "Dana, 2026-02-29", "Dana, 2026-12-01 pending"):
            with self.subTest(who=who):
                findings = self.spec(GOOD.replace("Dana Example, 2026-12-01", who))
                self.assertTrue(any(level == "error" and "Approved by" in msg for level, msg in findings))

    def test_legacy_question_line_warns(self):
        out = self.spec(GOOD + "\n== Open questions\n\n* Q-001 (FR-001): Which separator?\n")
        self.assertTrue(any("questions.adoc" in m for _, m in out))

    def test_accepted_adr_names_decision_makers(self):
        self.write("docs/decisions/0001-x.adoc", "= ADR-0001: X\n:status: accepted\n:decision-makers: <names>\n")
        self.assertTrue(any("decision-makers" in m for _, m in self.spec(GOOD)))

    def test_placeholder_in_approved(self):
        out = self.spec(GOOD.replace("Status:: draft", "Status:: approved\nApproved by:: D, 2026-12-01").replace(
            "a CSV file", "a TBD file"))
        self.assertTrue(any(lvl == "error" and "placeholder" in m for lvl, m in out))

    def test_story_needs_criteria_when_approved(self):
        self.write("docs/spec/stories/US-001-x.adoc", """
            [#US-001]
            === US-001: Download
            Status:: approved
            Traces to:: <<FR-001>>

            As an operator, I want the report, so that I can share it.
            """)
        out = self.spec(GOOD)
        self.assertTrue(any(lvl == "error" and "Given/When/Then" in m for lvl, m in out))

    def test_nfr_number_rule_depends_on_quality(self):
        nfr = """
[#NFR-001]
=== NFR-001: Logs
Status:: draft
Quality:: {q}
Traces to:: <<NEED-001>>

The system shall not write passwords to logs.
"""
        self.assertFalse(any("without a number" in m for _, m in self.spec(GOOD + nfr.format(q="security"))))
        self.assertTrue(any("without a number" in m for _, m in self.spec(GOOD + nfr.format(q="reliability"))))

    def test_broken_cross_reference(self):
        self.write("docs/architecture.adoc", "= Architecture\n\nSee <<FR-001>> and <<FR-999>>.\n")
        self.write("docs/spec/requirements.adoc", GOOD)
        rep = v.Report()
        v.check_xrefs(self.root, rep)
        msgs = " ".join(f.message for f in rep.items)
        self.assertIn("<<FR-999>>", msgs)
        self.assertNotIn("<<FR-001>>", msgs)

    def test_skill_rules(self):
        body = "---\nname: Other_Name\ndescription: x\nfoo: bar\n---\n[r](references/missing.md)\n"
        self.write(".agents/skills/bad-skill/SKILL.md", body)
        rep = v.Report()
        v.check_skills(self.root, rep)
        msgs = " ".join(f.message for f in rep.items)
        for part in ("lowercase", "match the directory", "non-portable", "does not exist"):
            self.assertIn(part, msgs)

    def test_token_budgets(self):
        long = "Use when " + "x" * 200
        self.write(".agents/skills/big/SKILL.md", f"---\nname: big\ndescription: {long}\n---\n" + "y" * 4000)
        self.write(".agents/roles/sdd-r.md", f"---\nname: sdd-r\ndescription: {long}\n---\n")
        self.write("AGENTS.md", "z" * 2500)
        rep = v.Report()
        v.check_skills(self.root, rep)
        found = [(f.level, f.where, f.message.split(" (")[0].split(";")[0]) for f in rep.items]
        msgs = " ".join(m for _, _, m in found)
        self.assertIn("budget 200", " ".join(f.message for f in rep.items))
        self.assertIn("SKILL.md has", msgs)
        self.assertTrue(any(lvl == "warning" and w == "AGENTS.md" for lvl, w, _ in found))
        self.assertTrue(any(lvl == "error" and "roles" in w for lvl, w, _ in found))

    def test_model_tiers(self):
        self.write(".agents/skills/a/SKILL.md", "---\nname: a\ndescription: Use for a.\n---\n")
        self.write(".agents/skills/b/SKILL.md", "---\nname: b\ndescription: Use for b.\n---\n")
        self.write(".agents/roles/sdd-r.md", "---\nname: sdd-r\ndescription: Use for r.\n---\n")
        good = """
            [skills]
            a = "strong"
            b = "by-task"
            [roles]
            r = "light"
            [models.any]
            light = "s"
            standard = "m"
            strong = "l"
            """

        def errors(text):
            self.write(".sdd/workflow.toml", text)
            rep = v.Report()
            v.check_skills(self.root, rep)
            return " ".join(f"{f.where} {f.message}" for f in rep.items if f.level == "error")

        self.assertEqual(errors(good), "")
        self.assertIn("no model tier for 'a'", errors(good.replace('a = "strong"', "")))
        self.assertIn("unknown tier 'huge'", errors(good.replace('a = "strong"', 'a = "huge"')))
        self.assertIn("'c' does not exist", errors(good.replace("[roles]", 'c = "light"\n            [roles]')))
        self.assertIn("unknown tier 'by-task' for 'r'", errors(good.replace('r = "light"', 'r = "by-task"')))
        self.assertIn("no model name for standard", errors(good.replace('standard = "m"', "")))


if __name__ == "__main__":
    unittest.main()
