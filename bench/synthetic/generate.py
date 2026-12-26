#!/usr/bin/env python3
"""Generate deterministic one-page PDFs with layout ground truth.

Development dependency: reportlab. Japanese documents also need a Japanese TTF.
The generated corpus is intentionally separate from opendataloader-bench.
"""
from __future__ import annotations

import argparse
import json
import random
import textwrap
from pathlib import Path
from xml.sax.saxutils import escape

from reportlab.lib import colors
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle, getSampleStyleSheet
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen import canvas
from reportlab.platypus import Paragraph, SimpleDocTemplate, Spacer, Table, TableStyle

COUNTS = {
    "ruled_table": 100,
    "borderless_table": 100,
    "empty_cells": 100,
    "multiline_cells": 100,
    "span_cells": 100,
    "borderless_multiline": 100,
    "headings": 150,
    "columns": 100,
    "japanese": 100,
    "negative_table": 100,
    "negative_heading": 100,
    "hard_headings": 100,
    "hard_negative_heading": 100,
}
TABLE_CATEGORIES = {
    "ruled_table",
    "borderless_table",
    "empty_cells",
    "multiline_cells",
    "span_cells",
    "borderless_multiline",
}
JP = "NotoSansJP"


def register_fonts(path: str | None) -> None:
    if path:
        pdfmetrics.registerFont(TTFont(JP, path))


def styles(jp: bool):
    base = getSampleStyleSheet()
    body_font = JP if jp else "Helvetica"
    bold_font = JP if jp else "Helvetica-Bold"
    kw = {"wordWrap": "CJK"} if jp else {}
    return {
        "title": ParagraphStyle(
            "SynthTitle", parent=base["Title"], fontName=bold_font, fontSize=22, leading=28, spaceAfter=12, **kw
        ),
        "h2": ParagraphStyle(
            "SynthH2", parent=base["Heading2"], fontName=bold_font, fontSize=16, leading=21, spaceBefore=10, spaceAfter=8, **kw
        ),
        "h3": ParagraphStyle(
            "SynthH3", parent=base["Heading3"], fontName=bold_font, fontSize=12.5, leading=17, spaceBefore=8, spaceAfter=6, **kw
        ),
        "body": ParagraphStyle(
            "SynthBody", parent=base["BodyText"], fontName=body_font, fontSize=10, leading=14, spaceAfter=8, **kw
        ),
        "cell": ParagraphStyle(
            "SynthCell", parent=base["BodyText"], fontName=body_font, fontSize=9, leading=11, spaceAfter=0, **kw
        ),
    }


def para(text: str, style) -> Paragraph:
    return Paragraph(escape(text), style)


def cell_record(text: str, rowspan: int = 1, colspan: int = 1) -> dict:
    return {"text": text, "rowspan": rowspan, "colspan": colspan}


def table_truth(rows: list[list[dict]], spans: list[dict] | None = None) -> dict:
    return {
        "rows": len(rows),
        "cols": max((sum(c["colspan"] for c in row) for row in rows), default=0),
        "cells": rows,
        "spans": spans or [],
    }


def add_table(styles_, table, width, ruled=True, empty=False, spans=None) -> None:
    commands = [
        ("FONT", (0, 0), (-1, -1), JP if styles_["body"].fontName == JP else "Helvetica", 9),
        ("VALIGN", (0, 0), (-1, -1), "TOP"),
        ("LEFTPADDING", (0, 0), (-1, -1), 5),
        ("RIGHTPADDING", (0, 0), (-1, -1), 5),
        ("TOPPADDING", (0, 0), (-1, -1), 4),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 4),
    ]
    if ruled:
        commands.append(("GRID", (0, 0), (-1, -1), 0.6, colors.black))
    if spans:
        commands.extend(spans)
    table.setStyle(TableStyle(commands))
    table.hAlign = "LEFT"


def make_table_story(styles_, idx: int, category: str):
    rng = random.Random(20261226 + idx * 1009 + sum(map(ord, category)))
    nrows = rng.randint(3, 5)
    ncols = rng.randint(2, 4)
    title = f"Synthetic {category.replace('_', ' ')} study {idx}"
    caption = rng.random() < 0.75
    caption_text = f"Table {idx}. Generated {category.replace('_', ' ')} data"
    headings = [{"level": 1, "text": title}]
    story = [para(title, styles_["title"])]
    blocks = [title]

    if caption:
        story.append(para(caption_text, styles_["body"]))
        blocks.append(caption_text)

    if category == "span_cells":
        # A 4-row, 3-column table with a two-column header and a two-row label.
        table_cells = [
            ["Monthly totals", f"Group {idx % 7 + 1}", "Note"],
            [f"Item {idx}", "10", "21"],
            ["Subtotal", "31", "ok"],
            ["Total", "31", "done"],
        ]
        spans = [("SPAN", (0, 0), (1, 0)), ("SPAN", (0, 1), (0, 2))]
        truth_rows = [
            [cell_record("Monthly totals", colspan=2), cell_record("Note")],
            [cell_record(f"Item {idx}", rowspan=2), cell_record("10"), cell_record("21")],
            [cell_record("31"), cell_record("ok")],
            [cell_record("Total"), cell_record("31"), cell_record("done")],
        ]
        # Keep the visual table aligned with the truth rows above; the label
        # inside the row-span is represented once in the anchor cell.
        data = [
            ["Monthly totals", "", "Note"],
            [f"Item {idx}", "10", "21"],
            ["", "31", "ok"],
            ["Total", "31", "done"],
        ]
        cell_objs = data
    else:
        data = [[f"Column {c + 1}" for c in range(ncols)]]
        for r in range(nrows - 1):
            row = []
            for c in range(ncols):
                if category == "empty_cells" and rng.random() < 0.38:
                    value = ""
                elif category in {"multiline_cells", "borderless_multiline"}:
                    value = f"Item {r + 1}-{c + 1} description with several words and value {idx + r * 10 + c}"
                else:
                    value = f"Item {r + 1}-{c + 1} value {idx + r * 10 + c}"
                row.append(value)
            data.append(row)
        truth_rows = [[cell_record(v) for v in row] for row in data]
        cell_objs = data
        if category in {"multiline_cells", "borderless_multiline"}:
            cell_objs = [
                [para(v, styles_["cell"]) if v else "" for v in row]
                for row in data
            ]
        spans = None

    widths = []
    available = A4[0] - 108
    weights = [1.25 if i == 0 else 1.0 for i in range(ncols)]
    for w in weights:
        widths.append(available * w / sum(weights))
    table = Table(cell_objs, colWidths=widths, repeatRows=1)
    ruled = category not in {"borderless_table", "borderless_multiline"}
    # Reportlab expects TableStyle SPAN commands as tuples.
    style_spans = []
    if category == "span_cells":
        style_spans = [("SPAN", (0, 0), (1, 0)), ("SPAN", (0, 1), (0, 2))]
    add_table(styles_, table, available, ruled=ruled, spans=style_spans)
    story.extend([table, Spacer(1, 10), para(
        f"Generated table {idx} with {len(data)} rows and {ncols} columns; checksum {idx * 17 + 3}.", styles_["body"]
    )])
    blocks.extend([" | ".join(row) for row in data])
    blocks.append(f"Generated table {idx} with {len(data)} rows and {ncols} columns; checksum {idx * 17 + 3}.")
    meta = {
        "kind": "table",
        "category": category,
        "tables": [table_truth(truth_rows)],
        "headings": headings,
        "blocks": blocks,
    }
    return story, meta


def make_heading_story(styles_, idx: int):
    rng = random.Random(7781 + idx)
    title = f"Annual Operations Report {idx}"
    story = [para(title, styles_["title"])]
    headings = [{"level": 1, "text": title}]
    blocks = [title]
    count = rng.randint(2, 4)
    for n in range(1, count + 1):
        h2 = f"{n}. Service Overview {idx}"
        story.append(para(h2, styles_["h2"]))
        headings.append({"level": 2, "text": h2})
        blocks.append(h2)
        body = f"Section {n} contains {20 + n * idx % 80} records and explains the operating process for team {idx}."
        story.append(para(body, styles_["body"]))
        blocks.append(body)
        if n % 2 == 0:
            h3 = f"{n}.1 Detail section {idx}"
            story.append(para(h3, styles_["h3"]))
            headings.append({"level": 3, "text": h3})
            blocks.append(h3)
            body = f"The detailed check covers {3 + n} cases with a tolerance of {0.25 + n / 100:.2f} units."
            story.append(para(body, styles_["body"]))
            blocks.append(body)
    return story, {
        "kind": "headings",
        "category": "headings",
        "tables": [],
        "headings": headings,
        "blocks": blocks,
    }


def make_negative_table(styles_, idx: int):
    rng = random.Random(998 + idx)
    title = f"Field Notes {idx}"
    story = [para(title, styles_["title"])]
    blocks = [title]
    headings = [{"level": 1, "text": title}]
    for p in range(4):
        text = (
            f"Observation {p + 1} for study {idx}: the team reviewed {11 + p + idx % 19} records, "
            "compared the notes with the source material, and recorded the remaining uncertainty in the appendix. "
            "The paragraphs here are prose and are not arranged as a table."
        )
        story.append(para(text, styles_["body"]))
        blocks.append(text)
    story.append(para("Items considered: alpha; beta; gamma; delta. No tabular structure is present.", styles_["body"]))
    blocks.append("Items considered: alpha; beta; gamma; delta. No tabular structure is present.")
    return story, {
        "kind": "negative_table",
        "category": "negative_table",
        "tables": [],
        "headings": headings,
        "blocks": blocks,
    }


def make_negative_heading(styles_, idx: int):
    story = [para(
        f"This page contains ordinary paragraphs for document {idx}. "
        "Although some words are emphasized, there are no section headings.",
        styles_["body"],
    )]
    blocks = [
        f"This page contains ordinary paragraphs for document {idx}. "
        "Although some words are emphasized, there are no section headings."
    ]
    for p in range(4):
        text = (
            f"<b>Important note {p + 1}</b>: the value {idx + p + 5} is mentioned inside a sentence and should "
            "not become a heading. The rest of the sentence continues with ordinary explanatory prose and numbers."
        )
        story.append(Paragraph(text, styles_["body"]))
        blocks.append(text.replace("<b>", "").replace("</b>", ""))
    story.append(para(f"ALL CAPS WARNING {idx} IS PART OF A PARAGRAPH, NOT A HEADING.", styles_["body"]))
    blocks.append(f"ALL CAPS WARNING {idx} IS PART OF A PARAGRAPH, NOT A HEADING.")
    return story, {
        "kind": "negative_heading",
        "category": "negative_heading",
        "tables": [],
        "headings": [],
        "blocks": blocks,
    }


def make_japanese_story(styles_, idx: int):
    title = f"合成文書 {idx} の概要"
    story = [para(title, styles_["title"])]
    headings = [{"level": 1, "text": title}]
    blocks = [title]
    body = f"この資料は {idx} 番目の試験用文書です。処理件数は {120 + idx} 件で、保存期間は {30 + idx} 日です。"
    story.append(para(body, styles_["body"]))
    blocks.append(body)
    caption = f"表 {idx}: 処理結果"
    story.append(para(caption, styles_["body"]))
    blocks.append(caption)
    data = [["項目", "件数", "備考"], [f"処理 {idx}", str(120 + idx), "正常"], ["保留", str(3 + idx % 5), "確認中"]]
    table = Table(data, colWidths=[160, 120, 180], repeatRows=1)
    table.setStyle(TableStyle([
        ("FONT", (0, 0), (-1, -1), JP, 10),
        ("GRID", (0, 0), (-1, -1), 0.6, colors.black),
        ("BACKGROUND", (0, 0), (-1, 0), colors.lightgrey),
        ("VALIGN", (0, 0), (-1, -1), "MIDDLE"),
    ]))
    story.extend([table, Spacer(1, 8), para(f"合計は {123 + idx} 件です。", styles_["body"])])
    blocks.extend([" | ".join(row) for row in data])
    blocks.append(f"合計は {123 + idx} 件です。")
    return story, {
        "kind": "japanese",
        "category": "japanese",
        "tables": [table_truth([[cell_record(v) for v in row] for row in data])],
        "headings": headings,
        "blocks": blocks,
    }


def make_hard_heading_story(styles_, idx: int):
    base = styles_["body"]
    same_bold = ParagraphStyle(
        "HardSameBold", parent=base, fontName="Helvetica-Bold", fontSize=10, leading=13
    )
    slight = ParagraphStyle(
        "HardSlight", parent=base, fontName="Helvetica", fontSize=11, leading=14
    )
    small_caps = ParagraphStyle(
        "HardCaps", parent=base, fontName="Helvetica", fontSize=11, leading=14
    )
    title = f"Field Guide {idx}"
    story = [para(title, base)]
    headings = [{"level": 1, "text": title}]
    blocks = [title]

    h2 = f"1. Scope and purpose {idx}"
    story.append(para(h2, same_bold))
    headings.append({"level": 2, "text": h2})
    blocks.append(h2)
    body = f"The scope covers {12 + idx} records and {3 + idx % 5} review stages."
    story.append(para(body, base))
    blocks.append(body)

    h3 = f"2. Review findings {idx}"
    story.append(para(h3, slight))
    headings.append({"level": 2, "text": h3})
    blocks.append(h3)
    body = f"Review finding {idx} identifies {7 + idx % 9} open questions for follow-up."
    story.append(para(body, base))
    blocks.append(body)

    caps = f"3. OPERATIONAL CHANGES {idx}"
    story.append(para(caps, small_caps))
    headings.append({"level": 2, "text": caps})
    blocks.append(caps)
    body = f"Operational note {idx} records a threshold of {0.25 + (idx % 7) / 100:.2f}."
    story.append(para(body, base))
    blocks.append(body)

    inline = f"<b>4. Follow-up actions {idx}</b> The team recorded {21 + idx} actions for {5 + idx % 4} owners."
    story.append(Paragraph(inline, base))
    headings.append({"level": 2, "text": f"4. Follow-up actions {idx}"})
    blocks.append(f"4. Follow-up actions {idx}")
    blocks.append(f"The team recorded {21 + idx} actions for {5 + idx % 4} owners.")

    wrapped = f"5. Longer heading for document {idx}"
    story.append(Paragraph(f"<b>{wrapped}<br/>with a continuation line</b>", same_bold))
    headings.append({"level": 2, "text": f"{wrapped} with a continuation line"})
    blocks.append(f"{wrapped} with a continuation line")

    note = f"<b>Important note {idx}</b>: this inline label must stay in the body. Figure {idx} shows {4 + idx % 3} items."
    story.append(Paragraph(note, base))
    blocks.append(f"Important note {idx}: this inline label must stay in the body. Figure {idx} shows {4 + idx % 3} items.")
    story.append(para(f"Figure {idx}. A caption with {2 + idx % 4} labels is not a heading.", base))
    blocks.append(f"Figure {idx}. A caption with {2 + idx % 4} labels is not a heading.")

    return story, {
        "kind": "headings",
        "category": "hard_headings",
        "tables": [],
        "headings": headings,
        "blocks": blocks,
    }


def make_hard_negative_heading_story(styles_, idx: int):
    title = f"Dense label page {idx}"
    story = [para(title, styles_["title"])]
    headings = [{"level": 1, "text": title}]
    blocks = [title]
    for i in range(10):
        label = f"Service label {i + 1}"
        story.append(para(label, styles_["body"]) if False else Paragraph(
            f"<b>{label}</b>", styles_["body"]
        ))
        body = f"Value {idx * 10 + i + 1} belongs to the label and is ordinary body text."
        story.append(para(body, styles_["body"]))
        blocks.append(label)
        blocks.append(body)
    story.append(para(f"Table {idx}. A compact summary caption, not a heading.", styles_["body"]))
    blocks.append(f"Table {idx}. A compact summary caption, not a heading.")
    return story, {
        "kind": "negative_heading",
        "category": "hard_negative_heading",
        "tables": [],
        "headings": headings,
        "blocks": blocks,
    }


def make_column_pdf(path: Path, idx: int, jp: bool):
    rng = random.Random(4242 + idx)
    c = canvas.Canvas(str(path), pagesize=A4)
    width, height = A4
    font = JP if jp else "Helvetica"
    bold = JP if jp else "Helvetica-Bold"
    title = f"Column Article {idx}" if not jp else f"段組み資料 {idx}"
    c.setFont(bold, 20)
    c.drawString(54, height - 70, title)
    left_paras = [
        ("Left column paragraph one. " * 2 + f"Reference {idx} has {10 + idx % 7} entries."),
        ("Left column paragraph two. " * 2 + "The report describes background conditions and scope."),
        ("Left column paragraph three. " * 2 + "Additional checks were completed without exception."),
    ]
    right_paras = [
        ("Right column paragraph one. " * 2 + f"Follow-up data contains {31 + idx % 5} observations."),
        ("Right column paragraph two. " * 2 + "The second stage examines the same measurements."),
        ("Right column paragraph three. " * 2 + "Results are summarized in the final section."),
    ]
    width_chars = 42
    c.setFont(font, 10)
    y_left = height - 115
    for p in left_paras:
        for line in textwrap.wrap(p, width_chars):
            c.drawString(54, y_left, line)
            y_left -= 14
        y_left -= 8
    y_right = height - 115
    for p in right_paras:
        for line in textwrap.wrap(p, width_chars):
            c.drawString(310, y_right, line)
            y_right -= 14
        y_right -= 8
    c.showPage()
    c.save()
    blocks = [title] + left_paras + right_paras
    return {
        "kind": "columns",
        "category": "columns",
        "tables": [],
        "headings": [{"level": 1, "text": title}],
        "blocks": blocks,
    }


def build_platypus(out_dir: Path, split: str, doc_id: str, story_builder, jp: bool):
    paths = out_dir / split / "pdfs"
    paths.mkdir(parents=True, exist_ok=True)
    path = paths / f"{doc_id}.pdf"
    doc = SimpleDocTemplate(
        str(path), pagesize=A4, leftMargin=54, rightMargin=54, topMargin=54, bottomMargin=54,
        title=doc_id, author="pdf2llm synthetic benchmark",
    )
    styles_ = styles(jp)
    story, meta = story_builder(styles_)
    doc.build(story)
    meta["id"] = doc_id
    meta["pdf"] = f"{doc_id}.pdf"
    meta["expected_text"] = "\n".join(meta["blocks"])
    return meta


def split_for(idx: int, count: int) -> str:
    if idx < int(count * 0.6):
        return "dev"
    if idx < int(count * 0.8):
        return "validation"
    return "holdout"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--jp-font", help="TTF path for Japanese documents")
    ap.add_argument("--limit", type=int, help="Generate at most this many per category")
    ap.add_argument("--seed", type=int, default=20261226)
    args = ap.parse_args()
    random.seed(args.seed)
    register_fonts(args.jp_font)
    if args.jp_font:
        if not Path(args.jp_font).is_file():
            raise SystemExit(f"Japanese font not found: {args.jp_font}")
    else:
        raise SystemExit("--jp-font is required; Japanese documents are part of the benchmark")

    truth = {"dev": {}, "validation": {}, "holdout": {}}
    for category, total in COUNTS.items():
        count = min(total, args.limit) if args.limit else total
        for idx in range(count):
            doc_id = f"{category}_{idx:04d}"
            split = split_for(idx, total)
            if category == "columns":
                paths = args.out / split / "pdfs"
                paths.mkdir(parents=True, exist_ok=True)
                meta = make_column_pdf(paths / f"{doc_id}.pdf", idx, jp=False)
                meta.update(id=doc_id, pdf=f"{doc_id}.pdf", expected_text="\n".join(meta["blocks"]))
            elif category == "headings":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_heading_story(s, i), jp=False)
            elif category == "negative_table":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_negative_table(s, i), jp=False)
            elif category == "negative_heading":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_negative_heading(s, i), jp=False)
            elif category == "japanese":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_japanese_story(s, i), jp=True)
            elif category == "hard_headings":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_hard_heading_story(s, i), jp=False)
            elif category == "hard_negative_heading":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_hard_negative_heading_story(s, i), jp=False)
            else:
                meta = build_platypus(
                    args.out, split, doc_id,
                    lambda s, i=idx, c=category: make_table_story(s, i, c), jp=False,
                )
            truth[split][doc_id] = meta

    for split in truth:
        path = args.out / split / "truth.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(truth[split], ensure_ascii=False, indent=2) + "\n")
        print(f"{split}: {len(truth[split])} documents")


if __name__ == "__main__":
    main()
