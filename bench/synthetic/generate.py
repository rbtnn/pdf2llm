#!/usr/bin/env python3
"""Generate deterministic synthetic PDFs with layout ground truth.

Development dependency: reportlab. Japanese documents use a supplied TTF when
available, otherwise the standard Japanese CID font.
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
from reportlab.graphics.shapes import Drawing, Line, Rect, String as PDFString
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.cidfonts import UnicodeCIDFont
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen import canvas
from reportlab.platypus import (
    PageBreak,
    Paragraph,
    SimpleDocTemplate,
    Spacer,
    Table,
    TableStyle,
)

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
V4_EXTRA_COUNTS = {
    "irregular_borderless_table": 150,
    "complex_spans": 100,
    "multi_table": 100,
    "cross_page_table": 100,
    "mixed_columns": 100,
    "sidebar_notes": 100,
    "japanese_business": 200,
    "japanese_vertical": 100,
    "mixed_figure_table": 100,
    "numeric_negative": 150,
}
COUNTS_V4 = {**COUNTS, **V4_EXTRA_COUNTS}
PRESETS = {"v3": COUNTS, "v4": COUNTS_V4}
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
    global JP
    if path:
        pdfmetrics.registerFont(TTFont(JP, path))
    else:
        JP = "HeiseiKakuGo-W5"
        pdfmetrics.registerFont(UnicodeCIDFont(JP))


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


def make_table(rows, widths, font="Helvetica", ruled=True, spans=None):
    table = Table(rows, colWidths=widths, repeatRows=1)
    commands = [
        ("FONT", (0, 0), (-1, -1), font, 9),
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
    return table


def blank_rows(rows):
    return [" | ".join(row) for row in rows]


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


def make_irregular_table_story(styles_, idx: int):
    rng = random.Random(12000 + idx)
    title = f"Irregular borderless report {idx}"
    caption = f"Table {idx}. Uneven columns without ruling"
    ncols = 4
    nrows = rng.randint(4, 6)
    rows = [["Reference", "Owner", "Quantity", "Details"]]
    for r in range(1, nrows):
        rows.append([
            f"REF-{idx}-{r}",
            f"Team {rng.randint(1, 4)}",
            str(rng.randint(1, 999)),
            f"row {r} note" if r % 2 else "",
        ])
    available = A4[0] - 108
    weights = [0.18, 0.22, 0.16, 0.44]
    widths = [available * w for w in weights]
    table = make_table(rows, widths, font=styles_["body"].fontName, ruled=False)
    after = f"Generated irregular table {idx} with {len(rows)} rows and {ncols} columns."
    story = [
        para(title, styles_["title"]),
        para(caption, styles_["body"]),
        table,
        Spacer(1, 10),
        para(after, styles_["body"]),
    ]
    blocks = [title, caption, *blank_rows(rows), after]
    return story, {
        "kind": "table",
        "category": "irregular_borderless_table",
        "tables": [table_truth([[cell_record(v) for v in row] for row in rows])],
        "headings": [{"level": 1, "text": title}],
        "blocks": blocks,
    }


def make_complex_span_story(styles_, idx: int):
    title = f"Complex merged grid {idx}"
    caption = f"Table {idx}. Grouped header and spanning labels"
    data = [
        ["Metrics", "Budget", "", "Variance"],
        ["", "Planned", "Revised", ""],
        [f"Income {idx}", "100", "110", "+10"],
        [f"Costs {idx}", "60", "58", "-2"],
        [f"Total {idx}", "40", "52", "+12"],
    ]
    truth_rows = [
        [cell_record("Metrics", rowspan=2), cell_record("Budget", colspan=2), cell_record("Variance", rowspan=2)],
        [cell_record("Planned"), cell_record("Revised")],
        [cell_record(f"Income {idx}"), cell_record("100"), cell_record("110"), cell_record("+10")],
        [cell_record(f"Costs {idx}"), cell_record("60"), cell_record("58"), cell_record("-2")],
        [cell_record(f"Total {idx}"), cell_record("40"), cell_record("52"), cell_record("+12")],
    ]
    available = A4[0] - 108
    widths = [available * 0.25, available * 0.25, available * 0.25, available * 0.25]
    table = make_table(
        data,
        widths,
        font=styles_["body"].fontName,
        ruled=True,
        spans=[("SPAN", (0, 0), (0, 1)), ("SPAN", (1, 0), (2, 0)), ("SPAN", (3, 0), (3, 1))],
    )
    after = f"Complex span table {idx} has a two-row header and a two-column group."
    story = [
        para(title, styles_["title"]),
        para(caption, styles_["body"]),
        table,
        Spacer(1, 10),
        para(after, styles_["body"]),
    ]
    blocks = [title, caption, *blank_rows(data), after]
    return story, {
        "kind": "table",
        "category": "complex_spans",
        "tables": [table_truth(truth_rows)],
        "headings": [{"level": 1, "text": title}],
        "blocks": blocks,
    }


def make_multi_table_story(styles_, idx: int):
    title = f"Multi-table dashboard {idx}"
    caption1 = f"Table {idx}A. Budget lines"
    caption2 = f"Table {idx}B. Delivery status"
    rows1 = [
        ["Line", "Owner", "Amount"],
        ["Design", f"Team {idx % 4 + 1}", "1200"],
        ["Review", f"Team {idx % 3 + 2}", "800"],
    ]
    rows2 = [
        ["Region", "Count", "Status"],
        ["North", str(10 + idx % 8), "Open"],
        ["South", str(20 + idx % 6), "Closed"],
    ]
    available = A4[0] - 108
    table1 = make_table(rows1, [available * 0.3, available * 0.3, available * 0.4], font=styles_["body"].fontName)
    table2 = make_table(rows2, [available * 0.4, available * 0.2, available * 0.4], font=styles_["body"].fontName)
    middle = f"Between the tables, paragraph {idx} records the review note and sign-off status."
    after = f"End of multi-table page {idx}."
    story = [
        para(title, styles_["title"]),
        para(caption1, styles_["body"]),
        table1,
        Spacer(1, 12),
        para(middle, styles_["body"]),
        para(caption2, styles_["body"]),
        table2,
        Spacer(1, 10),
        para(after, styles_["body"]),
    ]
    blocks = [title, caption1, *blank_rows(rows1), middle, caption2, *blank_rows(rows2), after]
    return story, {
        "kind": "table",
        "category": "multi_table",
        "tables": [
            table_truth([[cell_record(v) for v in row] for row in rows1]),
            table_truth([[cell_record(v) for v in row] for row in rows2]),
        ],
        "headings": [{"level": 1, "text": title}],
        "blocks": blocks,
    }


def make_cross_page_story(styles_, idx: int):
    title = f"Continuation schedule {idx}"
    caption1 = f"Table {idx}. Part one"
    caption2 = f"Table {idx}. Continued"
    rows1 = [
        ["Item", "Owner", "Value"],
        ["Alpha", f"Team {idx % 4 + 1}", "10"],
        ["Beta", f"Team {idx % 3 + 2}", "20"],
    ]
    rows2 = [
        ["Item", "Owner", "Value"],
        ["Gamma", f"Team {idx % 5 + 1}", "30"],
        ["Delta", f"Team {idx % 2 + 2}", "40"],
    ]
    available = A4[0] - 108
    table1 = make_table(rows1, [available * 0.3, available * 0.3, available * 0.4], font=styles_["body"].fontName)
    table2 = make_table(rows2, [available * 0.3, available * 0.3, available * 0.4], font=styles_["body"].fontName)
    after = f"Continuation ends for report {idx}."
    story = [
        para(title, styles_["title"]),
        para(caption1, styles_["body"]),
        table1,
        PageBreak(),
        para(caption2, styles_["body"]),
        table2,
        Spacer(1, 10),
        para(after, styles_["body"]),
    ]
    page1_blocks = [title, caption1, *blank_rows(rows1)]
    page2_blocks = [caption2, *blank_rows(rows2), after]
    pages = [
        {
            "blocks": page1_blocks,
            "expected_text": "\n".join(page1_blocks),
            "tables": [table_truth([[cell_record(v) for v in row] for row in rows1])],
            "headings": [{"level": 1, "text": title}],
        },
        {
            "blocks": page2_blocks,
            "expected_text": "\n".join(page2_blocks),
            "tables": [table_truth([[cell_record(v) for v in row] for row in rows2])],
            "headings": [],
        },
    ]
    return story, pages


def make_mixed_columns_pdf(path: Path, idx: int):
    c = canvas.Canvas(str(path), pagesize=A4)
    width, height = A4
    title = f"Mixed three-column report {idx}"
    c.setFont("Helvetica-Bold", 18)
    c.drawString(54, height - 62, title)
    columns = [
        [
            f"Left column paragraph one for report {idx} contains {10 + idx % 7} records.",
            "Left column paragraph two explains the background and scope of the review.",
        ],
        [
            "Middle column paragraph one covers the method and checks.",
            f"Middle column paragraph two records {31 + idx % 5} observations.",
        ],
        [
            "Right column paragraph one summarizes the findings.",
            "Right column paragraph two lists the follow-up actions.",
        ],
    ]
    x_positions = [54, 232, 410]
    c.setFont("Helvetica", 8.5)
    for x, paragraphs in zip(x_positions, columns):
        y = height - 108
        for paragraph in paragraphs:
            for line in textwrap.wrap(paragraph, 29):
                c.drawString(x, y, line)
                y -= 11.5
            y -= 8
    c.showPage()
    c.save()
    blocks = [title] + [paragraph for column in columns for paragraph in column]
    return {
        "kind": "columns",
        "category": "mixed_columns",
        "tables": [],
        "headings": [{"level": 1, "text": title}],
        "blocks": blocks,
    }


def make_sidebar_pdf(path: Path, idx: int):
    c = canvas.Canvas(str(path), pagesize=A4)
    width, height = A4
    title = f"Main article with sidebar {idx}"
    c.setFont("Helvetica-Bold", 18)
    c.drawString(54, height - 62, title)
    main = [
        f"Main paragraph one for document {idx} describes the operational context and the review objective.",
        "Main paragraph two explains the sequence of checks and the decisions recorded by the team.",
        "Main paragraph three gives the planned next steps and owners.",
    ]
    sidebar = [
        f"Sidebar note one contains {5 + idx % 4} reference entries.",
        "Sidebar note two highlights a follow-up item.",
        "Sidebar note three records the review date.",
    ]
    c.setFont("Helvetica", 9)
    y = height - 110
    for paragraph in main:
        for line in textwrap.wrap(paragraph, 49):
            c.drawString(54, y, line)
            y -= 12
        y -= 10
    c.setFont("Helvetica-Bold", 10)
    c.drawString(430, height - 110, "Sidebar notes")
    c.setFont("Helvetica", 8.5)
    y = height - 132
    for paragraph in sidebar:
        for line in textwrap.wrap(paragraph, 22):
            c.drawString(430, y, line)
            y -= 11
        y -= 8
    c.showPage()
    c.save()
    blocks = [title] + main + ["Sidebar notes"] + sidebar
    return {
        "kind": "sidebar",
        "category": "sidebar_notes",
        "tables": [],
        "headings": [
            {"level": 1, "text": title},
            {"level": 2, "text": "Sidebar notes"},
        ],
        "blocks": blocks,
    }


def make_japanese_business_story(styles_, idx: int):
    title = f"業務報告書 {idx}"
    h2 = "1. 実施概要"
    body = (
        f"この資料は {idx} 番目の業務報告書です。処理件数は {120 + idx} 件、"
        f"金額は ¥{100000 + idx * 37:,} です。接続先は 10.0.{idx % 250}.0/24、"
        f"期限は 2026年12月{1 + idx % 28}日です。"
    )
    rows = [
        ["項目", "担当", "金額", "期限"],
        ["基本設計", f"チーム{idx % 4 + 1}", f"¥{50000 + idx * 11:,}", "2026-12-10"],
        ["詳細設計", f"チーム{idx % 3 + 2}", f"¥{30000 + idx * 7:,}", "2026-12-20"],
    ]
    caption = f"表 {idx}: 業務報告の内訳"
    available = A4[0] - 108
    table = make_table(
        rows,
        [available * 0.25, available * 0.25, available * 0.28, available * 0.22],
        font=styles_["body"].fontName,
        ruled=True,
    )
    after = f"合計は ¥{100000 + idx * 37:,} で、承認者 {idx % 5 + 1} 名が確認しました。"
    story = [
        para(title, styles_["title"]),
        para(h2, styles_["h2"]),
        para(body, styles_["body"]),
        para(caption, styles_["body"]),
        table,
        Spacer(1, 10),
        para(after, styles_["body"]),
    ]
    blocks = [title, h2, body, caption, *blank_rows(rows), after]
    return story, {
        "kind": "japanese",
        "category": "japanese_business",
        "tables": [table_truth([[cell_record(v) for v in row] for row in rows])],
        "headings": [{"level": 1, "text": title}, {"level": 2, "text": h2}],
        "blocks": blocks,
    }


def make_japanese_vertical_pdf(path: Path, idx: int):
    c = canvas.Canvas(str(path), pagesize=A4)
    width, height = A4
    title = f"縦書き報告書 {idx}"
    c.setFont(JP, 18)
    c.drawString(54, height - 55, title)
    columns = [
        f"第一号表 {idx} 年",
        "処理件数は123件",
        "確認結果は正常",
        "担当者は5名",
    ]
    c.setFont(JP, 15)
    for column_index, text in enumerate(columns):
        x = width - 100 - column_index * 105
        y = height - 120
        for char in text:
            c.drawString(x, y, char)
            y -= 21
    c.showPage()
    c.save()
    return {
        "kind": "japanese_vertical",
        "category": "japanese_vertical",
        "tables": [],
        "headings": [{"level": 1, "text": title}],
        "blocks": [title] + columns,
        "expected_text": "\n".join([title] + columns),
    }


def make_mixed_figure_table_story(styles_, idx: int):
    title = f"Figure and table overview {idx}"
    figure = Drawing(300, 96)
    figure.add(Rect(1, 1, 298, 94, strokeColor=colors.black, fillColor=None))
    figure.add(Line(20, 20, 280, 20))
    figure.add(Line(20, 20, 20, 82))
    figure.add(PDFString(30, 66, f"Chart {idx}: alpha beta"))
    figure.add(PDFString(30, 44, "gamma delta"))
    rows = [
        ["Series", "Value", "Status"],
        ["Alpha", str(10 + idx % 8), "ok"],
        ["Beta", str(20 + idx % 7), "check"],
    ]
    caption = f"Figure {idx}. Chart labels and a summary table."
    available = A4[0] - 108
    table = make_table(rows, [available * 0.3, available * 0.3, available * 0.4], font=styles_["body"].fontName)
    after = f"Figure-table document {idx} ends here."
    story = [
        para(title, styles_["title"]),
        figure,
        Spacer(1, 8),
        para(caption, styles_["body"]),
        table,
        Spacer(1, 8),
        para(after, styles_["body"]),
    ]
    blocks = [title, f"Chart {idx}: alpha beta", "gamma delta", caption, *blank_rows(rows), after]
    return story, {
        "kind": "mixed_figure_table",
        "category": "mixed_figure_table",
        "tables": [table_truth([[cell_record(v) for v in row] for row in rows])],
        "headings": [{"level": 1, "text": title}],
        "blocks": blocks,
    }


def make_numeric_negative_story(styles_, idx: int):
    title = f"Field observations {idx}"
    p1 = (
        f"Observation {idx} records {10 + idx % 9} checks with rates between 0.25 and 0.95. "
        "The service listens on TCP/443 and uses 10.0.0.0/16 for internal traffic; "
        "the reviewed amount is ¥1,234,567 for 2026-12-26."
    )
    p2 = (
        f"The follow-up note for team {idx % 5 + 1} lists 19 measurements, 3 reviewers, "
        "and the identifier worker-12 without turning the prose into a table."
    )
    blocks = [title, p1, p2]
    story = [para(title, styles_["title"]), para(p1, styles_["body"])]
    tables = []
    if idx % 2 == 0:
        story.append(para(p2, styles_["body"]))
    else:
        rows = [
            ["Identifier", "Value"],
            [f"REF-{idx}", "443"],
            [f"TASK-{idx}", "2026-12-26"],
        ]
        table = make_table(rows, [160, 200], font=styles_["body"].fontName)
        story.extend([table, Spacer(1, 8), para(p2, styles_["body"])])
        blocks = [title, p1, *blank_rows(rows), p2]
        tables = [table_truth([[cell_record(v) for v in row] for row in rows])]
    return story, {
        "kind": "numeric_negative",
        "category": "numeric_negative",
        "tables": tables,
        "headings": [{"level": 1, "text": title}],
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


def build_multipage(out_dir: Path, split: str, doc_id: str, category: str, story_builder, jp: bool = False):
    paths = out_dir / split / "pdfs"
    paths.mkdir(parents=True, exist_ok=True)
    path = paths / f"{doc_id}.pdf"
    doc = SimpleDocTemplate(
        str(path), pagesize=A4, leftMargin=54, rightMargin=54, topMargin=54, bottomMargin=54,
        title=doc_id, author="pdf2llm synthetic benchmark",
    )
    styles_ = styles(jp)
    story, pages = story_builder(styles_)
    doc.build(story)
    for page in pages:
        page.setdefault("expected_text", "\n".join(page.get("blocks") or []))
    meta = {
        "id": doc_id,
        "pdf": f"{doc_id}.pdf",
        "kind": category,
        "category": category,
        "pages": pages,
        "blocks": [block for page in pages for block in page.get("blocks") or []],
        "expected_text": "\n\n".join(page["expected_text"] for page in pages),
    }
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
    ap.add_argument("--jp-font", help="optional TTF path for Japanese documents")
    ap.add_argument("--preset", choices=sorted(PRESETS), default="v3")
    ap.add_argument("--limit", type=int, help="Generate at most this many per category")
    ap.add_argument("--seed", type=int, default=20261226)
    args = ap.parse_args()
    random.seed(args.seed)
    if args.jp_font and not Path(args.jp_font).is_file():
        raise SystemExit(f"Japanese font not found: {args.jp_font}")
    register_fonts(args.jp_font)
    counts = PRESETS[args.preset]

    truth = {"dev": {}, "validation": {}, "holdout": {}}
    for category, total in counts.items():
        count = min(total, args.limit) if args.limit else total
        for idx in range(count):
            doc_id = f"{category}_{idx:04d}"
            split = split_for(idx, total)
            paths = args.out / split / "pdfs"
            paths.mkdir(parents=True, exist_ok=True)
            if category == "columns":
                meta = make_column_pdf(paths / f"{doc_id}.pdf", idx, jp=False)
                meta.update(id=doc_id, pdf=f"{doc_id}.pdf", expected_text="\n".join(meta["blocks"]))
            elif category == "mixed_columns":
                meta = make_mixed_columns_pdf(paths / f"{doc_id}.pdf", idx)
                meta.update(id=doc_id, pdf=f"{doc_id}.pdf", expected_text="\n".join(meta["blocks"]))
            elif category == "sidebar_notes":
                meta = make_sidebar_pdf(paths / f"{doc_id}.pdf", idx)
                meta.update(id=doc_id, pdf=f"{doc_id}.pdf", expected_text="\n".join(meta["blocks"]))
            elif category == "japanese_vertical":
                meta = make_japanese_vertical_pdf(paths / f"{doc_id}.pdf", idx)
                meta.update(id=doc_id, pdf=f"{doc_id}.pdf")
            elif category == "cross_page_table":
                meta = build_multipage(
                    args.out, split, doc_id, category,
                    lambda s, i=idx: make_cross_page_story(s, i),
                )
            elif category == "irregular_borderless_table":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_irregular_table_story(s, i), jp=False)
            elif category == "complex_spans":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_complex_span_story(s, i), jp=False)
            elif category == "multi_table":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_multi_table_story(s, i), jp=False)
            elif category == "japanese_business":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_japanese_business_story(s, i), jp=True)
            elif category == "mixed_figure_table":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_mixed_figure_table_story(s, i), jp=False)
            elif category == "numeric_negative":
                meta = build_platypus(args.out, split, doc_id, lambda s, i=idx: make_numeric_negative_story(s, i), jp=False)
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
