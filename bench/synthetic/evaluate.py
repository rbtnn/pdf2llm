#!/usr/bin/env python3
"""Evaluate pdf2llm against the synthetic PDF layout corpus."""
from __future__ import annotations

import argparse
import collections
import difflib
import json
import math
import re
import subprocess
import unicodedata
from pathlib import Path

try:
    from rapidfuzz.distance import Indel
except Exception:  # pragma: no cover - optional dependency
    Indel = None

NUM = re.compile(r"\d+(?:[.,]\d+)?")
HEAD = re.compile(r"^(#{1,6})\s+(.*)$", re.M)


def nfkc(text: str) -> str:
    return unicodedata.normalize("NFKC", text or "")


def norm_key(text: str) -> str:
    return re.sub(r"[\W_]+", "", nfkc(text), flags=re.UNICODE).casefold()


def plain_markdown(text: str) -> str:
    text = nfkc(text or "")
    text = re.sub(r"<[^>]+>", " ", text)
    text = re.sub(r"!\[[^\]]*\]\([^)]*\)", " ", text)
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = text.replace("\u00ad", "")
    text = re.sub(r"^[\s>*_`#-]+", " ", text, flags=re.M)
    text = re.sub(r"[\s*_`#|~]+", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def lev_ratio(a: str, b: str) -> float:
    if not a and not b:
        return 1.0
    if not a or not b:
        return 0.0
    if Indel is not None:
        return 1.0 - float(Indel.normalized_distance(a, b))
    return difflib.SequenceMatcher(None, a, b).ratio()


def nid_score(ref: str, pred: str) -> float:
    a, b = plain_markdown(ref), plain_markdown(pred)
    if not a and not b:
        return 1.0
    if not a or not b:
        return 0.0
    if Indel is not None:
        return max(0.0, 1.0 - float(Indel.normalized_distance(a, b)))
    return difflib.SequenceMatcher(None, a, b).ratio()


def f1(tp: int, fp: int, fn: int) -> tuple[float, float, float]:
    precision = tp / (tp + fp) if tp + fp else 0.0
    recall = tp / (tp + fn) if tp + fn else 0.0
    score = 2 * precision * recall / (precision + recall) if precision + recall else 0.0
    return precision, recall, score


def parse_pipe_tables(markdown: str) -> list[list[list[dict]]]:
    result = []
    lines = markdown.splitlines()
    i = 0
    while i + 1 < len(lines):
        if lines[i].lstrip().startswith("|") and re.match(r"^\s*\|?\s*:?-{3,}", lines[i + 1]):
            rows = []
            start = i
            i += 2
            while i < len(lines) and lines[i].lstrip().startswith("|"):
                cells = []
                for cell in lines[i].strip().strip("|").split("|"):
                    cells.append({"text": cell.strip().replace("\\|", "|"), "rowspan": 1, "colspan": 1})
                rows.append(cells)
                i += 1
            if rows:
                result.append(rows)
            _ = start
        else:
            i += 1
    return result


def pred_tables(page: dict) -> list[list[list[dict]]]:
    tables = []
    for table in page.get("tables") or []:
        rows = []
        for row in table:
            cells = []
            for cell in row:
                cells.append({
                    "text": str(cell.get("text", "")),
                    "rowspan": int(cell.get("rowspan", 1) or 1),
                    "colspan": int(cell.get("colspan", 1) or 1),
                })
            rows.append(cells)
        if rows:
            tables.append(rows)
    if not tables:
        tables = parse_pipe_tables(page.get("markdown", ""))
    return tables


def expected_tables(doc: dict) -> list[list[list[dict]]]:
    out = []
    for table in doc.get("tables") or []:
        rows = table.get("cells") or []
        out.append([[dict(c) for c in row] for row in rows])
    return out


def normalized_document(doc: dict) -> dict:
    """Flatten the per-page truth schema used by multi-page synthetic PDFs."""
    pages = doc.get("pages")
    if not pages:
        return doc
    merged = {key: value for key, value in doc.items() if key not in {"pages", "expected_text"}}
    tables = []
    headings = []
    blocks = []
    page_texts = []
    for page in pages:
        tables.extend(page.get("tables") or [])
        headings.extend(page.get("headings") or [])
        page_blocks = page.get("blocks") or []
        blocks.extend(page_blocks)
        page_texts.append(page.get("expected_text") or "\n".join(page_blocks))
    merged["tables"] = tables
    merged["headings"] = headings
    merged["blocks"] = blocks
    merged["expected_text"] = "\n\n".join(text for text in page_texts if text)
    return merged


def merged_prediction(pages: list[dict]) -> dict:
    markdown = "\n\n".join(page.get("markdown", "") for page in pages if page)
    tables = []
    for page in pages:
        tables.extend(page.get("tables") or [])
    return {"markdown": markdown, "tables": tables}


def evaluate_document(doc: dict, pages: list[dict]) -> dict:
    return evaluate_doc(normalized_document(doc), merged_prediction(pages))


def cell_multiset(rows: list[list[dict]]) -> collections.Counter:
    return collections.Counter(norm_key(c.get("text", "")) for row in rows for c in row if norm_key(c.get("text", "")))


def cell_f1(exp: list[list[dict]], pred: list[list[dict]]) -> float:
    a, b = cell_multiset(exp), cell_multiset(pred)
    tp = sum((a & b).values())
    p, r, v = f1(tp, sum(b.values()) - tp, sum(a.values()) - tp)
    _ = (p, r)
    return v


def table_shape(rows: list[list[dict]]) -> tuple[int, int]:
    return len(rows), max((sum(int(c.get("colspan", 1) or 1) for c in row) for row in rows), default=0)


def span_accuracy(exp: list[list[dict]], pred: list[list[dict]]) -> float:
    pe = collections.defaultdict(collections.Counter)
    pp = collections.defaultdict(collections.Counter)
    for row in exp:
        for c in row:
            pe[norm_key(c.get("text", ""))][(int(c.get("colspan", 1) or 1), int(c.get("rowspan", 1) or 1))] += 1
    for row in pred:
        for c in row:
            pp[norm_key(c.get("text", ""))][(int(c.get("colspan", 1) or 1), int(c.get("rowspan", 1) or 1))] += 1
    total = sum(min(pe[k].total(), pp[k].total()) for k in pe)
    if not total:
        return 0.0
    hit = 0
    for k, counts in pe.items():
        for span, n in counts.items():
            hit += min(n, pp[k].get(span, 0))
    return hit / total


def extract_headings(markdown: str) -> list[dict]:
    return [{"level": len(m.group(1)), "text": m.group(2).strip()} for m in HEAD.finditer(markdown or "")]


def match_headings(exp: list[dict], pred: list[dict]) -> tuple[int, int, int, int]:
    used = set()
    tp = 0
    level_ok = 0
    for e in exp:
        key = norm_key(e.get("text", ""))
        best = None
        for j, p in enumerate(pred):
            if j in used:
                continue
            a, b = key, norm_key(p.get("text", ""))
            score = difflib.SequenceMatcher(None, a, b).ratio()
            if a == b:
                score = 1.0
            if best is None or score > best[0]:
                best = (score, j)
        if best and best[0] >= 0.85:
            used.add(best[1])
            tp += 1
            if int(e.get("level", 1)) == int(pred[best[1]].get("level", 1)):
                level_ok += 1
    return tp, len(pred) - len(used), len(exp) - tp, level_ok


def numbers(text: str) -> collections.Counter:
    return collections.Counter(NUM.findall(nfkc(text)))


def evaluate_doc(doc: dict, page: dict) -> dict:
    ref_text = doc.get("expected_text") or "\n".join(doc.get("blocks") or [])
    md = page.get("markdown", "")
    nid = nid_score(ref_text, md)

    etabs = expected_tables(doc)
    ptabs = pred_tables(page)
    used_p = set()
    matched_exp = 0
    shape_ok = 0
    span_scores = []
    cell_scores = []
    table_tp = table_fp = table_fn = 0
    for exp in etabs:
        best = (0.0, None)
        for j, pred in enumerate(ptabs):
            if j in used_p:
                continue
            score = cell_f1(exp, pred)
            if score > best[0]:
                best = (score, j)
        cell_scores.append(best[0])
        if best[1] is not None and best[0] >= 0.5:
            used_p.add(best[1])
            matched_exp += 1
            table_tp += 1
            if table_shape(exp) == table_shape(ptabs[best[1]]):
                shape_ok += 1
            span_scores.append(span_accuracy(exp, ptabs[best[1]]))
        else:
            table_fn += 1
    table_fp += len(ptabs) - len(used_p)
    if etabs:
        table_cell_score = sum(cell_scores) / len(etabs)
        table_detection_score = len([x for x in cell_scores if x >= 0.5]) / len(etabs)
    else:
        table_cell_score = 1.0 if not ptabs else 0.0
        table_detection_score = 1.0 if not ptabs else 0.0

    eheads = doc.get("headings") or []
    pheads = extract_headings(md)
    htp, hfp, hfn, level_ok = match_headings(eheads, pheads)
    if eheads:
        hp, hr, hf1 = f1(htp, hfp, hfn)
    else:
        hp, hr, hf1 = (1.0 if not pheads else 0.0, 1.0 if not pheads else 0.0, 1.0 if not pheads else 0.0)

    nr, np = numbers(plain_markdown(ref_text)), numbers(plain_markdown(md))
    ntp = sum((nr & np).values())
    nprec = ntp / sum(np.values()) if np else (1.0 if not nr else 0.0)
    nrec = ntp / sum(nr.values()) if nr else 1.0

    components = [nid, table_cell_score, hf1]
    overall = sum(components) / len(components)
    return {
        "nid": nid,
        "table_cell_f1": table_cell_score,
        "table_detection": table_detection_score,
        "table_tp": table_tp,
        "table_fp": table_fp,
        "table_fn": table_fn,
        "table_shape_ok": shape_ok,
        "table_span": sum(span_scores) / len(span_scores) if span_scores else (1.0 if not etabs and not ptabs else 0.0),
        "heading_p": hp,
        "heading_r": hr,
        "heading_f1": hf1,
        "heading_tp": htp,
        "heading_fp": hfp,
        "heading_fn": hfn,
        "heading_level_ok": level_ok,
        "number_p": nprec,
        "number_r": nrec,
        "overall": overall,
        "pred_tables": len(ptabs),
        "expected_tables": len(etabs),
    }


def mean(values):
    vals = [v for v in values if v is not None and math.isfinite(v)]
    return sum(vals) / len(vals) if vals else 0.0


def evaluate_split(cli: Path, data: Path, split: str, work: Path) -> dict:
    truth = json.loads((data / split / "truth.json").read_text())
    pred = work / split
    if pred.exists():
        import shutil
        shutil.rmtree(pred)
    pred.mkdir(parents=True)
    cmd = [
        str(cli), "--json", "--body", "--ocr", "never", "--no-images", "--no-diagrams",
        "--jobs", "4", "-o", str(pred), str(data / split / "pdfs"),
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise SystemExit(proc.stderr[-4000:] or f"conversion failed: {proc.returncode}")
    rows = []
    missing = 0
    for doc_id, doc in truth.items():
        path = pred / f"{doc_id}.json"
        if not path.is_file():
            missing += 1
            continue
        pages = json.loads(path.read_text()).get("pages") or []
        row = evaluate_document(doc, pages if pages else [{}])
        row["id"] = doc_id
        row["category"] = doc.get("category", "")
        rows.append(row)
    if missing:
        raise SystemExit(f"{missing} predictions missing")
    table_matched = sum(1 for r in rows for _ in range(r["table_tp"]))
    table_fp = sum(r["table_fp"] for r in rows)
    table_fn = sum(r["table_fn"] for r in rows)
    tp = sum(r["heading_tp"] for r in rows)
    fp = sum(r["heading_fp"] for r in rows)
    fn = sum(r["heading_fn"] for r in rows)
    summary = {
        "split": split,
        "documents": len(rows),
        "overall": mean(r["overall"] for r in rows),
        "nid": mean(r["nid"] for r in rows),
        "table_cell_f1": mean(r["table_cell_f1"] for r in rows),
        "table_detection_precision": table_matched / (table_matched + table_fp) if table_matched + table_fp else 0.0,
        "table_detection_recall": table_matched / (table_matched + table_fn) if table_matched + table_fn else 0.0,
        "table_detection_f1": (lambda p, r: 2 * p * r / (p + r) if p + r else 0.0)(
            table_matched / (table_matched + table_fp) if table_matched + table_fp else 0.0,
            table_matched / (table_matched + table_fn) if table_matched + table_fn else 0.0,
        ),
        "table_shape_accuracy": sum(r["table_shape_ok"] for r in rows) / sum(r["table_tp"] for r in rows) if sum(r["table_tp"] for r in rows) else 0.0,
        "table_span_accuracy": mean(r["table_span"] for r in rows),
        "heading_precision": tp / (tp + fp) if tp + fp else 0.0,
        "heading_recall": tp / (tp + fn) if tp + fn else 0.0,
        "heading_f1": (lambda p, r: 2 * p * r / (p + r) if p + r else 0.0)(tp / (tp + fp) if tp + fp else 0.0, tp / (tp + fn) if tp + fn else 0.0),
        "heading_level_accuracy": sum(r["heading_level_ok"] for r in rows) / tp if tp else 0.0,
        "number_precision": mean(r["number_p"] for r in rows),
        "number_recall": mean(r["number_r"] for r in rows),
        "categories": {},
    }
    for cat in sorted(set(r["category"] for r in rows)):
        group = [r for r in rows if r["category"] == cat]
        summary["categories"][cat] = {
            "documents": len(group),
            "overall": mean(r["overall"] for r in group),
            "nid": mean(r["nid"] for r in group),
            "table_cell_f1": mean(r["table_cell_f1"] for r in group),
            "heading_f1": mean(r["heading_f1"] for r in group),
        }
    summary["rows"] = rows
    return summary


def markdown_report(data: dict, path: Path) -> None:
    lines = ["# Synthetic PDF layout benchmark", ""]
    lines.append("| Split | Docs | Overall | NID | Table cell F1 | Table det P/R | Heading P/R/F1 | Number P/R |")
    lines.append("|---|---:|---:|---:|---:|---:|---:|---:|")
    for split, s in data.items():
        lines.append(
            f"| {split} | {s['documents']} | {s['overall']:.4f} | {s['nid']:.4f} | {s['table_cell_f1']:.4f} | "
            f"{s['table_detection_precision']:.4f}/{s['table_detection_recall']:.4f} | "
            f"{s['heading_precision']:.4f}/{s['heading_recall']:.4f}/{s['heading_f1']:.4f} | "
            f"{s['number_precision']:.4f}/{s['number_recall']:.4f} |"
        )
    lines += ["", "| Split | Category | Docs | Overall | NID | Table F1 | Heading F1 |", "|---|---|---:|---:|---:|---:|---:|"]
    for split, s in data.items():
        for cat, c in s["categories"].items():
            lines.append(
                f"| {split} | {cat} | {c['documents']} | {c['overall']:.4f} | {c['nid']:.4f} | "
                f"{c['table_cell_f1']:.4f} | {c['heading_f1']:.4f} |"
            )
    path.write_text("\n".join(lines) + "\n")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True, type=Path)
    ap.add_argument("--data", required=True, type=Path)
    ap.add_argument("--work", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--splits", default="dev,validation,holdout")
    args = ap.parse_args()
    data = {}
    for split in [x.strip() for x in args.splits.split(",") if x.strip()]:
        data[split] = evaluate_split(args.cli, args.data, split, args.work)
        print(f"{split}: overall={data[split]['overall']:.4f} nid={data[split]['nid']:.4f} "
              f"table={data[split]['table_cell_f1']:.4f} heading={data[split]['heading_f1']:.4f}")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
    markdown_report(data, args.out.with_suffix(".md"))


if __name__ == "__main__":
    main()
