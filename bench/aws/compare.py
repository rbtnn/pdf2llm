#!/usr/bin/env python3
"""Gate AWS diagram benchmark results between two pdf2llm builds."""
from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path

GUARDED = {
    "icon_f1": 0.001,
    "service_f1": 0.001,
    "localization": 0.001,
    "label_f1": 0.001,
    "edge_f1": 0.001,
    "direction": 0.001,
    "group_f1": 0.001,
    "hierarchy_f1": 0.001,
    "line_style": 0.001,
}


def finite(value) -> bool:
    return isinstance(value, (int, float)) and math.isfinite(value)


def compare(old: dict, new: dict, require_improvement: bool = False) -> dict:
    reasons = []
    if set(old) != set(new):
        reasons.append("split set differs")
    for split in sorted(set(old) & set(new)):
        a, b = old[split], new[split]
        if a.get("documents") != b.get("documents"):
            reasons.append(f"{split}: document count differs")
        if b.get("missing_predictions", 0):
            reasons.append(f"{split}: missing predictions")
        for metric in ("overall", *GUARDED):
            if not finite(a.get(metric)) or not finite(b.get(metric)):
                reasons.append(f"{split}: missing {metric}")
        if reasons:
            continue
        if b["overall"] + 1e-12 < a["overall"]:
            reasons.append(f"{split}: overall regressed")
        for metric, limit in GUARDED.items():
            if b[metric] + limit < a[metric]:
                reasons.append(f"{split}: {metric} regressed by more than {limit}")
    if require_improvement and not reasons:
        if not any(new[s]["overall"] > old[s]["overall"] + 0.0005 for s in new):
            reasons.append("no split improved overall by at least 0.0005")
    return {"accepted": not reasons, "reasons": reasons}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("old", type=Path)
    ap.add_argument("new", type=Path)
    ap.add_argument("--require-improvement", action="store_true")
    args = ap.parse_args()
    result = compare(
        json.loads(args.old.read_text()),
        json.loads(args.new.read_text()),
        args.require_improvement,
    )
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0 if result["accepted"] else 1


if __name__ == "__main__":
    sys.exit(main())
