#!/usr/bin/env python3
"""Tests for the general benchmark gate."""
from __future__ import annotations

import copy
import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("general", Path(__file__).with_name("general.py"))
general = importlib.util.module_from_spec(spec)
spec.loader.exec_module(general)
canonical, compare = general.canonical, general.compare


def baseline() -> dict:
    return {
        "engine": "pdf2llm-rust",
        "documents": 200,
        "overall": 0.88,
        "nid": 0.92,
        "teds": 0.78,
        "mhs": 0.84,
        "nid_count": 200,
        "teds_count": 42,
        "mhs_count": 107,
        "missing_predictions": 0,
        "document_scores": {
            "doc-1": {"overall": 0.90, "nid": 0.95, "teds": 0.80, "mhs": 0.85}
        },
    }


class CompareTest(unittest.TestCase):
    def test_accepts_equal_metrics(self):
        self.assertTrue(compare(baseline(), baseline())["accepted"])

    def test_rejects_overall_regression(self):
        result = baseline()
        result["overall"] -= 0.00001
        self.assertFalse(compare(baseline(), result)["accepted"])

    def test_allows_small_metric_regression(self):
        result = baseline()
        result["nid"] -= 0.0005
        result["teds"] -= 0.001
        self.assertTrue(compare(baseline(), result)["accepted"])

    def test_rejects_large_metric_regression(self):
        for metric in ("nid", "teds", "mhs"):
            result = baseline()
            result[metric] -= 0.0011
            verdict = compare(baseline(), result)
            self.assertFalse(verdict["accepted"], metric)
            self.assertTrue(any(metric in reason for reason in verdict["reasons"]))

    def test_rejects_missing_predictions(self):
        result = baseline()
        result["missing_predictions"] = 1
        self.assertFalse(compare(baseline(), result)["accepted"])

    def test_rejects_wrong_document_count(self):
        result = baseline()
        result["documents"] = 199
        self.assertFalse(compare(baseline(), result)["accepted"])

    def test_rejects_metric_count_change(self):
        result = baseline()
        result["mhs_count"] = 106
        verdict = compare(baseline(), result)
        self.assertFalse(verdict["accepted"])
        self.assertTrue(any("mhs_count" in reason for reason in verdict["reasons"]))

    def test_rejects_missing_document(self):
        result = baseline()
        result["document_scores"] = {}
        verdict = compare(baseline(), result)
        self.assertFalse(verdict["accepted"])
        self.assertTrue(any("missing document scores" in reason for reason in verdict["reasons"]))

    def test_rejects_document_overall_regression(self):
        result = baseline()
        result["document_scores"]["doc-1"]["overall"] -= 0.03
        verdict = compare(baseline(), result)
        self.assertFalse(verdict["accepted"])
        self.assertTrue(any("document-level" in reason for reason in verdict["reasons"]))

    def test_allows_small_document_regression(self):
        result = baseline()
        result["document_scores"]["doc-1"]["overall"] -= 0.01
        result["document_scores"]["doc-1"]["mhs"] -= 0.04
        self.assertTrue(compare(baseline(), result)["accepted"])

    def test_rejects_document_metric_regression(self):
        result = baseline()
        result["document_scores"]["doc-1"]["mhs"] -= 0.06
        self.assertFalse(compare(baseline(), result)["accepted"])

    def test_canonical_reads_evaluator_output(self):
        evaluation = {
            "summary": {"engine_name": "pdf2llm-rust", "document_count": 200},
            "metrics": {
                "score": {
                    "overall_mean": 0.88,
                    "nid_mean": 0.92,
                    "teds_mean": 0.78,
                    "mhs_mean": 0.84,
                },
                "nid_count": 200,
                "teds_count": 42,
                "mhs_count": 107,
                "missing_predictions": 0,
            },
            "documents": [
                {
                    "document_id": "doc-1",
                    "scores": {
                        "overall": 0.90,
                        "nid": 0.95,
                        "teds": 0.80,
                        "mhs": 0.85,
                    },
                }
            ],
        }
        self.assertEqual(canonical(copy.deepcopy(evaluation)), baseline())


if __name__ == "__main__":
    unittest.main()
