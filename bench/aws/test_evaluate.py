#!/usr/bin/env python3
"""Unit tests for the AWS diagram benchmark evaluator."""
from __future__ import annotations

import unittest

import compare
import evaluate


def box(x, y, size=48):
    return [x, y, x + size, y + size]


def node(nid, service, label, x, y, parent=None):
    return {"id": nid, "service": service, "label": label, "bbox": box(x, y), "parent": parent}


def group(gid, gtype, label, bbox, parent=None):
    return {"id": gid, "type": gtype, "label": label, "bbox": bbox, "parent": parent}


def pred_diagram(nodes, edges, diagrams=False):
    if diagrams:
        return {"diagrams": [{"nodes": nodes, "edges": edges}]}
    return {"pages": [{"graphs": [{"nodes": nodes, "edges": edges}]}]}


class EvaluateTest(unittest.TestCase):
    def test_perfect_document(self):
        doc = {
            "id": "d1",
            "nodes": [node("n1", "AWS Lambda", "Handler", 100, 100)],
            "groups": [],
            "edges": [],
        }
        pred = pred_diagram(
            [{"id": "n1", "service": "AWS Lambda", "label": "Handler", "bbox": box(100, 100)}],
            [],
        )
        result = evaluate.evaluate_document(doc, pred)
        self.assertEqual(result["overall"], 1.0)

    def test_wrong_service_lowers_service_f1(self):
        doc = {
            "id": "d1",
            "nodes": [node("n1", "AWS Lambda", "Handler", 100, 100)],
            "groups": [],
            "edges": [],
        }
        pred = pred_diagram(
            [{"id": "n1", "service": "Amazon EC2", "label": "Handler", "bbox": box(100, 100)}],
            [],
        )
        result = evaluate.evaluate_document(doc, pred)
        self.assertEqual(result["icon_f1"], 1.0)
        self.assertEqual(result["service_f1"], 0.0)

    def test_edge_direction_and_dashed(self):
        doc = {
            "id": "d1",
            "nodes": [
                node("n1", "AWS Lambda", "A", 100, 100),
                node("n2", "Amazon DynamoDB", "B", 300, 100),
            ],
            "groups": [],
            "edges": [
                {"source": "n1", "target": "n2", "label": "", "direction": "forward", "dashed": True}
            ],
        }
        pred = pred_diagram(
            [
                {"id": "n1", "service": "AWS Lambda", "label": "A", "bbox": box(100, 100)},
                {"id": "n2", "service": "Amazon DynamoDB", "label": "B", "bbox": box(300, 100)},
            ],
            [{"source": "n1", "target": "n2", "direction": "forward", "dashed": True}],
        )
        result = evaluate.evaluate_document(doc, pred)
        self.assertEqual(result["edge_f1"], 1.0)
        self.assertEqual(result["direction"], 1.0)
        self.assertEqual(result["line_style"], 1.0)

    def test_hierarchy_requires_parent_group(self):
        doc = {
            "id": "d1",
            "nodes": [node("n1", "Amazon EC2", "Web", 120, 160, "g1")],
            "groups": [group("g1", "VPC", "VPC", [80, 100, 400, 400])],
            "edges": [],
        }
        pred = pred_diagram(
            [
                {"id": "n1", "service": "Amazon EC2", "label": "Web", "bbox": box(120, 160), "parent": "n2"},
                {"id": "n2", "service": "", "label": "VPC", "shape": "rectangle", "bbox": [80, 100, 400, 400]},
            ],
            [],
        )
        result = evaluate.evaluate_document(doc, pred)
        self.assertEqual(result["group_f1"], 1.0)
        self.assertEqual(result["hierarchy_f1"], 1.0)

    def test_negative_document_rejects_services(self):
        doc = {"id": "d1", "negative": True, "nodes": [], "groups": [], "edges": []}
        clean = pred_diagram([{"id": "n1", "service": "", "label": "Start", "shape": "rectangle", "bbox": box(10, 10)}], [])
        dirty = pred_diagram([{"id": "n1", "service": "AWS Lambda", "label": "Start", "bbox": box(10, 10)}], [])
        self.assertEqual(evaluate.evaluate_document(doc, clean)["overall"], 1.0)
        self.assertEqual(evaluate.evaluate_document(doc, dirty)["overall"], 0.0)

    def test_service_aliases(self):
        self.assertEqual(evaluate.norm_service("Amazon S3"), evaluate.norm_service("Amazon Simple Storage Service"))
        self.assertEqual(evaluate.norm_service("Amazon ECS"), evaluate.norm_service("Amazon Elastic Container Service"))

    def test_gate_rejects_regression(self):
        old = {"dev": {"documents": 1, "overall": 0.9, "missing_predictions": 0, **{k: 0.9 for k in compare.GUARDED}}}
        new = {"dev": {"documents": 1, "overall": 0.8, "missing_predictions": 0, **{k: 0.9 for k in compare.GUARDED}}}
        result = compare.compare(old, new)
        self.assertFalse(result["accepted"])
        self.assertIn("dev: overall regressed", result["reasons"])


if __name__ == "__main__":
    unittest.main()
