import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("synthetic_evaluate", Path(__file__).with_name("evaluate.py"))
ev = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ev)


class SyntheticEvaluationTests(unittest.TestCase):
    def test_exact_table_and_heading(self):
        doc = {
            "expected_text": "Report\n\nName Value\nA 10\nB 20",
            "tables": [{
                "rows": 3,
                "cols": 2,
                "cells": [
                    [{"text": "Name", "rowspan": 1, "colspan": 1}, {"text": "Value", "rowspan": 1, "colspan": 1}],
                    [{"text": "A", "rowspan": 1, "colspan": 1}, {"text": "10", "rowspan": 1, "colspan": 1}],
                    [{"text": "B", "rowspan": 1, "colspan": 1}, {"text": "20", "rowspan": 1, "colspan": 1}],
                ],
            }],
            "headings": [{"level": 1, "text": "Report"}],
        }
        page = {
            "markdown": "# Report\n\n| Name | Value |\n|---|---|\n| A | 10 |\n| B | 20 |",
            "tables": [[
                [{"text": "Name", "rowspan": 1, "colspan": 1}, {"text": "Value", "rowspan": 1, "colspan": 1}],
                [{"text": "A", "rowspan": 1, "colspan": 1}, {"text": "10", "rowspan": 1, "colspan": 1}],
                [{"text": "B", "rowspan": 1, "colspan": 1}, {"text": "20", "rowspan": 1, "colspan": 1}],
            ]],
        }
        result = ev.evaluate_doc(doc, page)
        self.assertEqual(result["table_cell_f1"], 1.0)
        self.assertEqual(result["heading_f1"], 1.0)
        self.assertEqual(result["table_shape_ok"], 1)

    def test_html_span_attributes_are_not_document_numbers(self):
        doc = {"expected_text": "Header A 1", "tables": [], "headings": []}
        page = {"markdown": "<table><tr><td colspan=\"2\">Header A</td></tr><tr><td>1</td></tr></table>", "tables": []}
        result = ev.evaluate_doc(doc, page)
        self.assertEqual(result["number_p"], 1.0)

    def test_multipage_document_combines_pages_in_order(self):
        doc = {
            "pages": [
                {
                    "expected_text": "First page\nName Value\nA 1",
                    "tables": [{
                        "rows": 2,
                        "cols": 2,
                        "cells": [
                            [{"text": "Name", "rowspan": 1, "colspan": 1}, {"text": "Value", "rowspan": 1, "colspan": 1}],
                            [{"text": "A", "rowspan": 1, "colspan": 1}, {"text": "1", "rowspan": 1, "colspan": 1}],
                        ],
                    }],
                    "headings": [{"level": 1, "text": "First page"}],
                },
                {
                    "expected_text": "Second page\nB 2",
                    "tables": [],
                    "headings": [{"level": 1, "text": "Second page"}],
                },
            ],
        }
        pages = [
            {
                "markdown": "# First page\n\n| Name | Value |\n|---|---|\n| A | 1 |",
                "tables": [[
                    [{"text": "Name", "rowspan": 1, "colspan": 1}, {"text": "Value", "rowspan": 1, "colspan": 1}],
                    [{"text": "A", "rowspan": 1, "colspan": 1}, {"text": "1", "rowspan": 1, "colspan": 1}],
                ]],
            },
            {"markdown": "# Second page\n\nB 2", "tables": []},
        ]
        result = ev.evaluate_document(doc, pages)
        self.assertEqual(result["table_cell_f1"], 1.0)
        self.assertEqual(result["heading_f1"], 1.0)
        self.assertEqual(result["number_r"], 1.0)

    def test_negative_table_is_not_rewarded_for_false_table(self):
        doc = {"expected_text": "Just prose.", "tables": [], "headings": []}
        page = {"markdown": "Just prose.\n\n| A | B |\n|---|---|\n| 1 | 2 |", "tables": []}
        result = ev.evaluate_doc(doc, page)
        self.assertEqual(result["table_cell_f1"], 0.0)
        self.assertEqual(result["table_fp"], 1)


if __name__ == "__main__":
    unittest.main()
