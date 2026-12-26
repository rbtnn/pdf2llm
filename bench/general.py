#!/usr/bin/env python3
"""Run the local opendataloader-bench build and apply the quality gate."""
from __future__ import annotations

import argparse
import json
import math
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_BASELINE = REPO / "bench" / "general-baseline.json"
ENGINE = "pdf2llm-rust"
TOLERANCE = {"nid": 0.001, "teds": 0.001, "mhs": 0.001}
COUNTS = ("nid_count", "teds_count", "mhs_count")
METRICS = ("overall", "nid", "teds", "mhs")
DOCUMENT_OVERALL_TOLERANCE = 0.02
DOCUMENT_METRIC_TOLERANCE = 0.05


def finite(value) -> bool:
    return isinstance(value, (int, float)) and math.isfinite(value)


def canonical(evaluation: dict, engine: str = ENGINE) -> dict:
    metrics = evaluation.get("metrics") or {}
    score = metrics.get("score") or {}
    summary = evaluation.get("summary") or {}
    document_scores = {}
    for document in evaluation.get("documents") or []:
        scores = document.get("scores") or {}
        document_scores[document["document_id"]] = {
            metric: scores.get(metric) for metric in METRICS
        }
    return {
        "engine": summary.get("engine_name", engine),
        "documents": summary.get("document_count", 0),
        "overall": score.get("overall_mean"),
        "nid": score.get("nid_mean"),
        "teds": score.get("teds_mean"),
        "mhs": score.get("mhs_mean"),
        "nid_count": metrics.get("nid_count", 0),
        "teds_count": metrics.get("teds_count", 0),
        "mhs_count": metrics.get("mhs_count", 0),
        "missing_predictions": metrics.get("missing_predictions"),
        "document_scores": document_scores,
    }


def document_regressions(
    old: dict,
    new: dict,
    overall_tolerance: float = DOCUMENT_OVERALL_TOLERANCE,
    metric_tolerance: float = DOCUMENT_METRIC_TOLERANCE,
) -> list[dict]:
    old_scores = old.get("document_scores") or {}
    new_scores = new.get("document_scores") or {}
    if not old_scores or not new_scores:
        return []
    regressions = []
    for document_id in sorted(set(old_scores) & set(new_scores)):
        for metric in METRICS:
            before = old_scores[document_id].get(metric)
            after = new_scores[document_id].get(metric)
            if before is None or after is None:
                continue
            drop = before - after
            limit = overall_tolerance if metric == "overall" else metric_tolerance
            if drop > limit + 1e-12:
                regressions.append(
                    {
                        "document_id": document_id,
                        "metric": metric,
                        "baseline": before,
                        "current": after,
                        "delta": after - before,
                    }
                )
    return regressions


def compare(
    old: dict,
    new: dict,
    overall_tolerance: float = DOCUMENT_OVERALL_TOLERANCE,
    metric_tolerance: float = DOCUMENT_METRIC_TOLERANCE,
) -> dict:
    reasons = []
    for name in (
        "documents",
        "overall",
        "nid",
        "teds",
        "mhs",
        "missing_predictions",
        *COUNTS,
    ):
        if not finite(old.get(name)) or not finite(new.get(name)):
            reasons.append(f"missing {name}")
    if reasons:
        return {"accepted": False, "reasons": reasons}
    if old["documents"] != new["documents"]:
        reasons.append("document count differs")
    for count in COUNTS:
        if old[count] != new[count]:
            reasons.append(f"{count} differs: {old[count]} -> {new[count]}")
    if new["missing_predictions"] != 0:
        reasons.append(f"missing predictions: {new['missing_predictions']}")
    if new["overall"] + 1e-12 < old["overall"]:
        reasons.append("overall regressed")
    for metric, limit in TOLERANCE.items():
        if new[metric] + limit < old[metric]:
            reasons.append(f"{metric} regressed by more than {limit}")
    old_ids = set(old.get("document_scores") or {})
    new_ids = set(new.get("document_scores") or {})
    if old_ids != new_ids:
        if old_ids - new_ids:
            reasons.append(f"missing document scores: {len(old_ids - new_ids)}")
        if new_ids - old_ids:
            reasons.append(f"unexpected document scores: {len(new_ids - old_ids)}")
    regressions = document_regressions(old, new, overall_tolerance, metric_tolerance)
    if regressions:
        worst = max(regressions, key=lambda row: abs(row["delta"]))
        reasons.append(
            f"{len(regressions)} document-level regressions exceed tolerance "
            f"(worst {worst['document_id']} {worst['metric']} {worst['delta']:+.4f})"
        )
    return {"accepted": not reasons, "reasons": reasons}


def differences(old: dict, new: dict) -> dict[str, float]:
    return {metric: new[metric] - old[metric] for metric in METRICS}


def history_record(result: dict) -> dict:
    try:
        commit = subprocess.check_output(
            ["git", "-C", str(REPO), "rev-parse", "HEAD"], text=True
        ).strip()
    except (OSError, subprocess.CalledProcessError):
        commit = None
    return {
        "recorded_at": datetime.now(timezone.utc).isoformat(),
        "git_commit": commit,
        "result": result,
    }


def run(root: Path, cli: Path, evaluator_python: Path | None = None) -> dict:
    root = root.resolve()
    cli = cli.resolve()
    run_script = REPO / "bench" / "run.mjs"
    evaluator = root / "src" / "evaluator.py"
    if not (root / "pdfs").is_dir() or not (root / "ground-truth" / "markdown").is_dir():
        raise SystemExit(f"invalid benchmark root: {root}")
    if not evaluator.is_file():
        raise SystemExit(f"missing evaluator: {evaluator}")
    if not cli.is_file():
        raise SystemExit(f"missing converter: {cli}")

    subprocess.run(
        ["node", str(run_script), str(root), "rust", str(cli)],
        cwd=REPO,
        check=True,
    )
    python = evaluator_python or root / "venv" / "bin" / "python"
    if not python.is_file():
        python = Path(sys.executable)
    subprocess.run(
        [
            str(python),
            str(evaluator),
            "--ground-truth-dir",
            str(root / "ground-truth" / "markdown"),
            "--prediction-root",
            str(root / "prediction"),
            "--engine",
            ENGINE,
            "--log-level",
            "WARNING",
        ],
        cwd=REPO,
        check=True,
    )
    path = root / "prediction" / ENGINE / "evaluation.json"
    return json.loads(path.read_text())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", required=True, type=Path, help="opendataloader-bench checkout")
    parser.add_argument("--cli", required=True, type=Path, help="pdf2llm Rust binary")
    parser.add_argument("--baseline", type=Path, default=DEFAULT_BASELINE)
    parser.add_argument("--out", type=Path, help="write the canonical result JSON")
    parser.add_argument("--evaluator-python", type=Path)
    parser.add_argument("--history-dir", type=Path)
    parser.add_argument(
        "--document-overall-tolerance",
        type=float,
        default=DOCUMENT_OVERALL_TOLERANCE,
    )
    parser.add_argument(
        "--document-metric-tolerance",
        type=float,
        default=DOCUMENT_METRIC_TOLERANCE,
    )
    parser.add_argument(
        "--no-baseline",
        action="store_true",
        help="report metrics without applying the regression gate",
    )
    args = parser.parse_args()

    result = canonical(run(args.root, args.cli, args.evaluator_python))
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(result, indent=2) + "\n")
    if args.history_dir:
        args.history_dir.mkdir(parents=True, exist_ok=True)
        record = history_record(result)
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        (args.history_dir / f"{stamp}-{result.get('engine', ENGINE)}.json").write_text(
            json.dumps(record, indent=2) + "\n"
        )

    if args.no_baseline:
        print(json.dumps(result, indent=2))
        return 0

    baseline = json.loads(args.baseline.read_text())
    verdict = compare(
        baseline,
        result,
        args.document_overall_tolerance,
        args.document_metric_tolerance,
    )
    print("metric     baseline    current      delta")
    for metric in METRICS:
        print(
            f"{metric:<9} {baseline[metric]:>9.6f} {result[metric]:>10.6f} "
            f"{result[metric] - baseline[metric]:>+10.6f}"
        )
    regressions = document_regressions(
        baseline,
        result,
        args.document_overall_tolerance,
        args.document_metric_tolerance,
    )
    if regressions:
        print("document-level regressions:")
        for row in sorted(regressions, key=lambda r: r["delta"])[:10]:
            print(
                f"  {row['document_id'][-3:]} {row['metric']}: "
                f"{row['baseline']:.4f} -> {row['current']:.4f} ({row['delta']:+.4f})"
            )
    print("accepted" if verdict["accepted"] else "BLOCKED: " + "; ".join(verdict["reasons"]))
    return 0 if verdict["accepted"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
