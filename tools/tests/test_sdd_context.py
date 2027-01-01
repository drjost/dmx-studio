"""Small agent views must retain constraints, failures and gates."""
import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import sdd_check as ck  # noqa: E402
import sdd_context as ctx  # noqa: E402
import sdd_tokens as tokens  # noqa: E402
import sdd_trace as tr  # noqa: E402


class ContextTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.write("docs/spec/items.adoc", """=== NEED-001: Input
Status:: approved
Approved by:: Ana, 2026-01-01
=== FR-001: Limit
Status:: implemented
Traces to:: <<NEED-001>>
Approved by:: Ana, 2026-01-01
Priority:: must

The system shall reject a length above 100.
----
=== FR-999: Literal inside example
----
[#FR-002]
=== FR-002: Unrelated
Status:: draft
Traces to:: <<NEED-001>>
=== US-001: Edit
Status:: implemented
Traces to:: <<FR-001>>
==== Acceptance
Given a length of 101, when saving, then reject it.
=== Q-001: Parent question
Status:: open
Traces to:: <<NEED-001>>
=== TC-001: Manual
Status:: obsolete
Traces to:: <<FR-002>>
""")
        self.write("docs/decisions/0001-limit.adoc", "= Rule\n:status: proposed\nTraces to:: <<FR-001>>\nReason")
        self.write("docs/architecture.adoc", "== Storage\nGuard <<FR-001>>\n== Other\nWrong section <<FR-002>>")
        self.write("src/app.py", "# @req FR-001")
        self.write("tests/test_a.py", "# @req FR-001")
        self.model = tr.load(self.root, ["src"], ["tests"])

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def test_lossless_scope(self):
        text = ctx.build(self.root, self.model, "US-001", "implement")
        for value in ("reject a length above 100", "FR-999: Literal", "when saving, then reject",
                      "Q-001", "Parent question", "Reason", "Guard <<FR-001>>", "tests/test_a.py", "src/app.py"):
            self.assertIn(value, text)
        self.assertNotIn("Unrelated", text)
        self.assertNotIn("Wrong section", text)
        self.assertNotIn("src/app.py", ctx.build(self.root, self.model, "FR-001", "tests"))
        with self.assertRaises(ValueError):
            ctx.build(self.root, self.model, "FR-404", "review")

    def test_linked_nonfunctional_constraint(self):
        item = self.model.items["FR-001"]
        item.body += " See <<NFR-011>>."
        self.write("docs/spec/limit.adoc", "=== NFR-011: Latency\nThe system shall respond within 1 ms.")
        self.model.items["NFR-011"] = tr.parse_markdown(self.root / "docs/spec/limit.adoc", self.root)[0]
        self.assertIn("within 1 ms", ctx.build(self.root, self.model, "US-001", "review"))

    def test_budget_boundary(self):
        self.assertEqual(tokens.estimate("1234567"), 2)
        fixture = [("fixture", "1234567", 2)]
        with patch.object(tokens, "inputs", return_value=fixture), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(tokens.check(self.root), 0)
            self.assertEqual(tokens.check(self.root, count=len), 1)

    def test_summary(self):
        summary = tr.summary(self.model)
        self.assertEqual(summary["requirements"], {"implemented": 1, "draft": 1})
        self.assertEqual(summary["without_test"], 1)
        self.assertEqual(summary["without_code"], 1)
        self.assertEqual(summary["open_questions"], 1)
        self.assertEqual(summary["requirements_blocked_by_questions"], 2)
        self.assertEqual(summary["proposed_decisions"], 1)

    def test_window_keeps_complete_units_and_late_human_gates(self):
        step = dict(actor="agent", items=["a", "b", "c"], units={"story": ["a", "b"], "other": ["c"]},
                    process={"a": "standard", "b": "minimal", "c": "extended"})
        gate = dict(actor="human", items=["q", "r"])
        steps = [step, dict(actor="agent", items=[]), gate]
        first, last = tr.window(steps, 1)
        self.assertEqual(last, gate)
        self.assertEqual(first["items"], ["a", "b"])
        self.assertEqual(first["units"], {"story": ["a", "b"]})
        self.assertEqual(set(first["process"]), {"a", "b"})
        self.assertEqual(first["remaining"], 2)
        self.assertEqual(len(step["items"]), 3)
        self.assertEqual(len(tr.window(steps, 3)), 3)

    def test_failure_retained(self):
        with patch.object(ck, "ROOT", self.root), contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(ck.main(["--done"]), 1)
        self.assertIn("DOD-4", out.getvalue())
        self.assertIn("DOD-6", out.getvalue())
        self.assertIn("DOD-7", out.getvalue())
        with patch.object(ck, "ROOT", self.root), contextlib.redirect_stdout(io.StringIO()) as full:
            self.assertEqual(ck.main(["--done", "--verbose"]), 1)
        self.assertIn("Definition of done for FR-001", full.getvalue())
        self.assertNotIn("Definition of done for FR-001", out.getvalue())

    def test_scoped_glossary_without_id_links(self):
        self.write("docs/architecture.adoc", """== Glossary
[cols="1,3",options="header"]
|===
|Term |Meaning
|Length |Number of Unicode characters
|Edit |Change to a record
|Len |Substring only
|Invoice |An unrelated definition
|===
== Other
Unrelated architecture
""")
        for role in ("tests", "implement", "review", "bugfix"):
            text = ctx.build(self.root, self.model, "US-001", role)
            self.assertIn("Number of Unicode characters", text)
            self.assertIn("Change to a record", text)
            self.assertNotIn("Substring only", text)
            self.assertNotIn("unrelated definition", text)
            self.assertNotIn("Unrelated architecture", text)
