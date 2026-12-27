#!/usr/bin/env python3
"""Evaluate pdf2llm against the synthetic AWS architecture diagram corpus."""
from __future__ import annotations

import argparse
import json
import math
import re
import subprocess
import sys
from pathlib import Path

WEIGHTS = {
    "icon_f1": 0.15,
    "service_f1": 0.15,
    "localization": 0.05,
    "label_f1": 0.10,
    "edge_f1": 0.20,
    "direction": 0.10,
    "group_f1": 0.10,
    "hierarchy_f1": 0.10,
    "line_style": 0.05,
}
GROUP_TYPES = {
    "AWS Cloud",
    "Region",
    "VPC",
    "Availability Zone",
    "Public Subnet",
    "Private Subnet",
    "Security Group",
    "AWS Account",
    "On-premises",
    "VPC Endpoint",
    "VPC Endpoints",
}


def norm_text(s: str) -> str:
    return re.sub(r"[\W_]+", "", (s or "").casefold(), flags=re.UNICODE)


def norm_service(s: str) -> str:
    key = norm_text(s)
    aliases = {
        "amazonsimplestorageservice": "s3",
        "amazons3": "s3",
        "s3": "s3",
        "amazonelasticcontainerservice": "ecs",
        "amazonecs": "ecs",
        "ecs": "ecs",
        "amazonelastickubernetesservice": "eks",
        "amazoneks": "eks",
        "eks": "eks",
        "amazonelasticcontainerregistry": "ecr",
        "amazonecr": "ecr",
        "ecr": "ecr",
        "amazonsimplequeueservice": "sqs",
        "amazonsqs": "sqs",
        "sqs": "sqs",
        "amazonsimplenotificationservice": "sns",
        "amazonsns": "sns",
        "sns": "sns",
        "elasticloadbalancing": "elb",
        "applicationloadbalancer": "elb",
        "networkloadbalancer": "elb",
        "amazonapi gateway": "apigateway",
        "amazonapigateway": "apigateway",
        "apigateway": "apigateway",
        "amazonvirtualprivatecloud": "vpc",
        "vpc": "vpc",
    }
    return aliases.get(key, key)


def bbox_iou(a, b) -> float:
    if not a or not b:
        return 0.0
    l = max(a[0], b[0])
    t = max(a[1], b[1])
    r = min(a[2], b[2])
    btm = min(a[3], b[3])
    inter = max(0.0, r - l) * max(0.0, btm - t)
    if inter <= 0:
        return 0.0
    area_a = max(0.0, a[2] - a[0]) * max(0.0, a[3] - a[1])
    area_b = max(0.0, b[2] - b[0]) * max(0.0, b[3] - b[1])
    union = area_a + area_b - inter
    return inter / union if union > 0 else 0.0


def center(b):
    if not b:
        return (0.0, 0.0)
    return ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)


def f1(tp: int, fp: int, fn: int) -> float:
    if tp == 0 and fp == 0 and fn == 0:
        return 1.0
    precision = tp / (tp + fp) if tp + fp else 0.0
    recall = tp / (tp + fn) if tp + fn else 0.0
    return 2 * precision * recall / (precision + recall) if precision + recall else 0.0


def predicted_nodes(doc_json: dict) -> tuple[list[dict], list[dict]]:
    nodes: list[dict] = []
    edges: list[dict] = []
    diagrams = list(doc_json.get("diagrams") or [])
    for page in doc_json.get("pages") or []:
        diagrams.extend(page.get("graphs") or [])
        for image in page.get("images") or []:
            diagrams.extend(image.get("graphs") or [])
    seen_ids: set[str] = set()
    for diagram in diagrams:
        local_ids: dict[str, str] = {}
        for node in diagram.get("nodes") or []:
            original = str(node.get("id", ""))
            if not original:
                continue
            # Different diagrams/pages may reuse n1; keep them distinct.
            key = original if original not in seen_ids else f"{original}@{len(nodes)}"
            seen_ids.add(key)
            local_ids[original] = key
            item = dict(node)
            item["id"] = key
            item["_orig"] = original
            nodes.append(item)
        for edge in diagram.get("edges") or []:
            src = local_ids.get(str(edge.get("source", "")), str(edge.get("source", "")))
            dst = local_ids.get(str(edge.get("target", "")), str(edge.get("target", "")))
            item = dict(edge)
            item["source"] = src
            item["target"] = dst
            edges.append(item)
    return nodes, edges


def group_candidate(node: dict) -> bool:
    service = node.get("service") or ""
    shape = node.get("shape") or ""
    if service in GROUP_TYPES:
        return True
    if service:
        return False
    return shape in {"rectangle", "swimlane"} or "group" in shape


def arrow_set(source: str, target: str, direction: str) -> set[tuple[str, str]]:
    arrows = set()
    if direction in {"forward", "both"}:
        arrows.add((source, target))
    if direction in {"reverse", "both"}:
        arrows.add((target, source))
    return arrows


def evaluate_document(doc: dict, pred_json: dict) -> dict:
    pred_nodes, pred_edges = predicted_nodes(pred_json)
    exp_nodes = [n for n in (doc.get("nodes") or []) if n.get("service")]
    exp_groups = list(doc.get("groups") or [])
    exp_edges = list(doc.get("edges") or [])
    negative = bool(doc.get("negative"))

    pred_groups = [n for n in pred_nodes if group_candidate(n)]
    pred_service_nodes = [n for n in pred_nodes if n.get("service") and not group_candidate(n)]

    if negative:
        fp = len(pred_service_nodes)
        score = 1.0 if fp == 0 else 0.0
        return {
            "negative": True,
            "false_positive_services": fp,
            "icon_f1": score,
            "service_f1": score,
            "localization": 1.0,
            "label_f1": 1.0,
            "edge_f1": 1.0,
            "direction": 1.0,
            "group_f1": 1.0,
            "hierarchy_f1": 1.0,
            "line_style": 1.0,
            "overall": score,
        }

    # Match expected service nodes to predicted service nodes.
    candidates = []
    for ei, exp in enumerate(exp_nodes):
        for pi, pred in enumerate(pred_service_nodes):
            iou = bbox_iou(exp.get("bbox"), pred.get("bbox"))
            same_service = norm_service(exp.get("service", "")) == norm_service(pred.get("service", ""))
            ec = center(exp.get("bbox"))
            pc = center(pred.get("bbox"))
            dist = math.hypot(ec[0] - pc[0], ec[1] - pc[1])
            if iou >= 0.15 or (same_service and dist <= 70.0):
                candidates.append((1 if same_service else 0, iou, -dist, ei, pi))
    candidates.sort(reverse=True)
    used_e: set[int] = set()
    used_p: set[int] = set()
    node_map: dict[str, str] = {}
    matched_pairs: list[tuple[dict, dict, float]] = []
    for same, iou, neg_dist, ei, pi in candidates:
        if ei in used_e or pi in used_p:
            continue
        used_e.add(ei)
        used_p.add(pi)
        exp = exp_nodes[ei]
        pred = pred_service_nodes[pi]
        matched_pairs.append((exp, pred, iou))
        node_map[pred["id"]] = exp["id"]

    icon_tp = len(matched_pairs)
    icon_fp = len(pred_service_nodes) - icon_tp
    icon_fn = len(exp_nodes) - icon_tp
    icon_f1 = f1(icon_tp, icon_fp, icon_fn)

    service_tp = 0
    label_tp = 0
    label_fp = 0
    label_fn = 0
    loc_values = []
    for exp, pred, iou in matched_pairs:
        same = norm_service(exp.get("service", "")) == norm_service(pred.get("service", ""))
        if same:
            service_tp += 1
            loc_values.append(iou)
        exp_label = norm_text(exp.get("label", ""))
        pred_label = norm_text(pred.get("label", ""))
        label_ok = bool(exp_label) and (
            exp_label == pred_label
            or (len(exp_label) >= 4 and (exp_label in pred_label or pred_label in exp_label))
        )
        if label_ok:
            label_tp += 1
        elif same:
            label_fp += 1
            label_fn += 1
    service_fp = len(pred_service_nodes) - service_tp
    service_fn = len(exp_nodes) - service_tp
    service_f1 = f1(service_tp, service_fp, service_fn)
    localization = sum(loc_values) / len(loc_values) if loc_values else (1.0 if not exp_nodes else 0.0)
    # Unmatched expected nodes also miss labels.
    label_fn += len(exp_nodes) - len(matched_pairs)
    label_f1 = f1(label_tp, label_fp, label_fn)

    # Match groups.
    group_candidates = []
    for ei, exp in enumerate(exp_groups):
        for pi, pred in enumerate(pred_groups):
            iou = bbox_iou(exp.get("bbox"), pred.get("bbox"))
            exp_type = norm_text(exp.get("type", ""))
            exp_label = norm_text(exp.get("label", ""))
            pred_service = norm_text(pred.get("service", ""))
            pred_label = norm_text(pred.get("label", ""))
            type_ok = bool(exp_type) and (
                pred_service == exp_type
                or pred_label == exp_type
                or (len(exp_label) >= 3 and pred_label == exp_label)
                or (len(exp_type) >= 3 and exp_type in pred_label)
            )
            if iou >= 0.15 or (type_ok and iou >= 0.05):
                group_candidates.append((1 if type_ok else 0, iou, ei, pi))
    group_candidates.sort(reverse=True)
    used_ge: set[int] = set()
    used_gp: set[int] = set()
    group_map: dict[str, str] = {}
    group_tp = 0
    for type_ok, iou, ei, pi in group_candidates:
        if ei in used_ge or pi in used_gp:
            continue
        used_ge.add(ei)
        used_gp.add(pi)
        group_tp += 1
        group_map[pred_groups[pi]["id"]] = exp_groups[ei]["id"]
    group_fp = len(pred_groups) - group_tp
    group_fn = len(exp_groups) - group_tp
    group_f1 = f1(group_tp, group_fp, group_fn)

    # Hierarchy: expected service node parent group must be the predicted
    # node's direct parent (or inferred parent for draw.io frames).
    expected_parents = {n["id"]: n.get("parent") for n in exp_nodes if n.get("parent")}
    predicted_with_parent = 0
    hierarchy_ok = 0
    pred_by_id = {n["id"]: n for n in pred_nodes}
    for pred, exp in [(p, e) for e, p, _ in matched_pairs]:
        parent = pred.get("parent") or pred.get("inferred_parent")
        if parent and parent in pred_by_id:
            predicted_with_parent += 1
        expected_parent = expected_parents.get(exp["id"])
        if expected_parent:
            # Walk predicted parent chain.
            chain = []
            cur = parent
            guard = 0
            while cur and cur in pred_by_id and guard < 12:
                chain.append(cur)
                cur = pred_by_id[cur].get("parent") or pred_by_id[cur].get("inferred_parent")
                guard += 1
            mapped = [group_map.get(c) for c in chain]
            if expected_parent in mapped:
                hierarchy_ok += 1
    exp_parent_count = len(expected_parents)
    if exp_parent_count == 0 and predicted_with_parent == 0:
        hierarchy_f1 = 1.0
    else:
        hierarchy_f1 = f1(
            hierarchy_ok,
            max(0, predicted_with_parent - hierarchy_ok),
            max(0, exp_parent_count - hierarchy_ok),
        )

    # Match edges by mapped endpoints (unordered) and check direction/dash.
    def edge_key(a: str, b: str) -> tuple[str, str]:
        return (a, b) if a <= b else (b, a)

    exp_edges_by_key: dict[tuple[str, str], list[int]] = {}
    for i, e in enumerate(exp_edges):
        exp_edges_by_key.setdefault(edge_key(e["source"], e["target"]), []).append(i)
    pred_edges_by_key: dict[tuple[str, str], list[dict]] = {}
    mapped_pred_edges = []
    for e in pred_edges:
        src = node_map.get(e.get("source"))
        dst = node_map.get(e.get("target"))
        if not src or not dst:
            continue
        item = dict(e)
        item["_mapped_source"] = src
        item["_mapped_target"] = dst
        mapped_pred_edges.append(item)
        pred_edges_by_key.setdefault(edge_key(src, dst), []).append(item)

    edge_tp = 0
    direction_ok = 0
    style_ok = 0
    matched_edges = 0
    used_exp_edges: set[int] = set()
    used_pred_edge_ids: set[int] = set()
    for key, exp_indices in exp_edges_by_key.items():
        preds = pred_edges_by_key.get(key, [])
        for idx in exp_indices:
            if not preds:
                continue
            pred = None
            for p in preds:
                if id(p) not in used_pred_edge_ids:
                    pred = p
                    break
            if pred is None:
                continue
            exp = exp_edges[idx]
            used_pred_edge_ids.add(id(pred))
            used_exp_edges.add(idx)
            edge_tp += 1
            matched_edges += 1
            exp_arrows = arrow_set(exp["source"], exp["target"], exp.get("direction", "forward"))
            pred_arrows = arrow_set(
                pred["_mapped_source"], pred["_mapped_target"], pred.get("direction", "forward")
            )
            if exp_arrows == pred_arrows:
                direction_ok += 1
            if bool(exp.get("dashed")) == bool(pred.get("dashed")):
                style_ok += 1
    edge_fp = len(mapped_pred_edges) - edge_tp
    edge_fn = len(exp_edges) - edge_tp
    edge_f1 = f1(edge_tp, edge_fp, edge_fn)
    if matched_edges == 0:
        direction = 1.0 if not exp_edges and not mapped_pred_edges else 0.0
        line_style = 1.0 if not exp_edges and not mapped_pred_edges else 0.0
    else:
        direction = direction_ok / matched_edges
        line_style = style_ok / matched_edges

    metrics = {
        "icon_f1": icon_f1,
        "service_f1": service_f1,
        "localization": localization,
        "label_f1": label_f1,
        "edge_f1": edge_f1,
        "direction": direction,
        "group_f1": group_f1,
        "hierarchy_f1": hierarchy_f1,
        "line_style": line_style,
    }
    overall = sum(WEIGHTS[k] * metrics[k] for k in WEIGHTS)
    metrics["overall"] = overall
    metrics.update(
        {
            "negative": False,
            "expected_nodes": len(exp_nodes),
            "predicted_service_nodes": len(pred_service_nodes),
            "expected_edges": len(exp_edges),
            "matched_edges": matched_edges,
            "expected_groups": len(exp_groups),
            "matched_groups": group_tp,
        }
    )
    return metrics


def run_cli(cli: Path, files: list[Path], work: Path) -> None:
    work.mkdir(parents=True, exist_ok=True)
    command = [str(cli), "--json", "--no-tables", "-o", str(work), *[str(f) for f in files]]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        sys.stderr.write(result.stderr[-4000:])
        raise SystemExit(f"converter failed ({result.returncode})")


def mean(values):
    vals = [v for v in values if v is not None and math.isfinite(v)]
    return sum(vals) / len(vals) if vals else 0.0


def evaluate_split(cli: Path, data: Path, split: str, work: Path, reuse: bool = False) -> dict:
    truth = json.loads((data / split / "truth.json").read_text())
    pred_dir = work / split
    diagrams = data / split / "diagrams"
    files = sorted(diagrams.glob("*"))
    if not reuse:
        if pred_dir.exists():
            import shutil

            shutil.rmtree(pred_dir)
        run_cli(cli, files, pred_dir)
    rows = []
    for doc_id, doc in sorted(truth.items()):
        pred_path = pred_dir / f"{doc_id}.json"
        if not pred_path.exists():
            rows.append({"id": doc_id, "category": doc.get("category"), "overall": 0.0, "missing": True})
            continue
        pred_json = json.loads(pred_path.read_text())
        metrics = evaluate_document(doc, pred_json)
        metrics["id"] = doc_id
        metrics["category"] = doc.get("category")
        metrics["format"] = doc.get("format")
        rows.append(metrics)
    categories = {}
    for row in rows:
        categories.setdefault(row["category"], []).append(row)
    summary = {
        "split": split,
        "documents": len(rows),
        "overall": mean([r["overall"] for r in rows]),
        "icon_f1": mean([r.get("icon_f1") for r in rows]),
        "service_f1": mean([r.get("service_f1") for r in rows]),
        "localization": mean([r.get("localization") for r in rows]),
        "label_f1": mean([r.get("label_f1") for r in rows]),
        "edge_f1": mean([r.get("edge_f1") for r in rows]),
        "direction": mean([r.get("direction") for r in rows]),
        "group_f1": mean([r.get("group_f1") for r in rows]),
        "hierarchy_f1": mean([r.get("hierarchy_f1") for r in rows]),
        "line_style": mean([r.get("line_style") for r in rows]),
        "missing_predictions": sum(1 for r in rows if r.get("missing")),
        "categories": {
            cat: {
                "documents": len(group),
                "overall": mean([r["overall"] for r in group]),
                "service_f1": mean([r.get("service_f1") for r in group]),
                "edge_f1": mean([r.get("edge_f1") for r in group]),
                "direction": mean([r.get("direction") for r in group]),
                "group_f1": mean([r.get("group_f1") for r in group]),
                "hierarchy_f1": mean([r.get("hierarchy_f1") for r in group]),
                "label_f1": mean([r.get("label_f1") for r in group]),
            }
            for cat, group in sorted(categories.items())
        },
        "rows": rows,
    }
    return summary


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True, type=Path)
    ap.add_argument("--data", required=True, type=Path)
    ap.add_argument("--work", required=True, type=Path)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--splits", default="dev,validation,holdout")
    ap.add_argument("--reuse", action="store_true", help="reuse existing prediction JSON")
    args = ap.parse_args()
    result = {}
    for split in [s.strip() for s in args.splits.split(",") if s.strip()]:
        summary = evaluate_split(args.cli, args.data, split, args.work, reuse=args.reuse)
        result[split] = summary
        print(
            f"{split}: overall={summary['overall']:.4f} service={summary['service_f1']:.4f} "
            f"edge={summary['edge_f1']:.4f} direction={summary['direction']:.4f} "
            f"group={summary['group_f1']:.4f} hierarchy={summary['hierarchy_f1']:.4f}"
        )
    if args.out:
        args.out.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
