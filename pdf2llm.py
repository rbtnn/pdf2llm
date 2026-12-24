#!/usr/bin/env python3
"""pdf2llm — PDF を LLM が読める Markdown に変換する。

このツールの狙い:
  画像を扱えない（テキストのみの）LLM/エージェントに PDF の中身を渡すため、
  「テキスト」「表」「画像の中の文字」をすべてテキストへ落とす。

処理:
  1. テキストレイヤーがあるページ … pdftotext -bbox の単語座標から行・表を再構成
  2. テキストレイヤーが無いページ … pdftoppm でレンダリング → tesseract で OCR
  3. 本文に埋め込まれた画像 … pdfimages で取り出して OCR（重複画像は 1 回だけ処理）
  4. 表 … 行の集合から列（縦の空き帯）を求めて GFM (Markdown) テーブルにする

依存: poppler-utils (pdftotext / pdftoppm / pdfimages / pdfinfo) と
      tesseract-ocr (+ 言語データ)。Python の外部パッケージは不要。
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import html
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

# --------------------------------------------------------------------------- #
# 基本ユーティリティ
# --------------------------------------------------------------------------- #


class PdfError(RuntimeError):
    pass


def run(cmd, check=True):
    p = subprocess.run(cmd, capture_output=True)
    stdout = p.stdout.decode("utf-8", "replace")
    stderr = p.stderr.decode("utf-8", "replace")
    if check and p.returncode != 0:
        raise PdfError(f"{' '.join(cmd)}\n{stderr.strip()}")
    return p.returncode, stdout, stderr


def have(cmd: str) -> bool:
    return shutil.which(cmd) is not None


# --------------------------------------------------------------------------- #
# 単語 / 行のデータモデル
# --------------------------------------------------------------------------- #


@dataclass
class Word:
    x0: float
    y0: float
    x1: float
    y1: float
    text: str

    @property
    def cx(self) -> float:
        return (self.x0 + self.x1) / 2.0

    @property
    def cy(self) -> float:
        return (self.y0 + self.y1) / 2.0

    @property
    def h(self) -> float:
        return self.y1 - self.y0

    @property
    def w(self) -> float:
        return self.x1 - self.x0


@dataclass
class Row:
    words: list = field(default_factory=list)

    @property
    def cy(self) -> float:
        return statistics.median(w.cy for w in self.words)

    @property
    def x0(self) -> float:
        return min(w.x0 for w in self.words)

    @property
    def x1(self) -> float:
        return max(w.x1 for w in self.words)


_OCR_DIGITS = str.maketrans(
    {chr(c): str(i) for i, c in enumerate(range(0xFF10, 0xFF1A))}
    | {chr(c): chr(c - 0xFF21 + 0x41) for c in range(0xFF21, 0xFF3B)}
    | {chr(c): chr(c - 0xFF41 + 0x61) for c in range(0xFF41, 0xFF5B)}
    | {chr(c): str(c - 0x2460 + 1) for c in range(0x2460, 0x2474)}
    | {0x24EA: "0", 0x24FF: "0", 0x3007: "0"}
)


def normalize_ocr_text(text: str) -> str:
    """OCR が数字を全角・丸付き数字に誤認識したとき用の正規化。"""
    if not any(ch.isascii() and ch.isalnum() for ch in text):
        return text
    return text.translate(_OCR_DIGITS)


def is_cjk(ch: str) -> bool:
    if not ch:
        return False
    o = ord(ch)
    return (
        0x3000 <= o <= 0x30FF  # 記号・かな
        or 0x3400 <= o <= 0x9FFF  # 漢字
        or 0xF900 <= o <= 0xFAFF
        or 0xFF00 <= o <= 0xFF60  # 全角形
        or 0xFFE0 <= o <= 0xFFE6
        or 0x20000 <= o <= 0x2FFFF
    )


def median_char_width(words) -> float:
    vals = [(w.w / max(1, len(w.text))) for w in words if w.text.strip()]
    return statistics.median(vals) if vals else 8.0


# 記号の前後は、PDF 側で入っていた空白を尊重して 1 つ空白を置く
def _is_sym(ch: str) -> bool:
    """ASCII の記号（= + - など）なら True。CJK の約物は対象外。"""
    return ord(ch) < 0x3000 and not ch.isalnum() and not ch.isspace()


def _word_cw(w) -> float:
    n = len(w.text)
    return (w.x1 - w.x0) / n if n else 8.0


def _separator(left: str, right: str, gap: float, char_w: float, cjk_gap: float) -> str:
    if gap <= 0.10 * char_w:
        return ""
    if not is_cjk(left) and not is_cjk(right):
        if gap <= 1.15 * char_w:
            return " "
        if gap <= 3.0 * char_w:
            return "  "
        return "    "
    if gap <= cjk_gap * char_w:
        if _is_sym(left) or _is_sym(right):
            return " " if gap > 0.15 * char_w else ""
        return ""
    if gap <= 2.2 * char_w:
        return " "
    if gap <= 5.0 * char_w:
        return "  "
    return "    "


def join_words(words, char_w: float = 8.0, cjk_gap: float = 0.45, collapse_singles: bool = False) -> str:
    """同じ行（または同じ表セル）の単語を連結する。

    座標の空き（gap）から空白の有無を推定する。
      - 列の境界のように大きく空いたところは空白（複数）を入れて列構造を保つ
      - 1 文字ずつ均等割り付けされた CJK の並びは、その中では空白を入れず連結する
    """
    ws = [w for w in sorted(words, key=lambda w: w.x0) if w.text.strip()]
    if not ws:
        return ""

    def single_cjk(items):
        return all(len(w.text) == 1 and is_cjk(w.text) for w in items)

    if collapse_singles and single_cjk(ws):
        return "".join(w.text for w in ws)

    clusters = [[ws[0]]]
    if not collapse_singles:
        clusters = [[ws[0]]]
        for a, b in zip(ws, ws[1:]):
            cw = max(1.0, (_word_cw(a) + _word_cw(b)) / 2.0)
            if b.x0 - a.x1 > 1.5 * cw:
                clusters.append([])
            clusters[-1].append(b)
    else:
        clusters = [ws]

    out = ""
    prev_last = None
    for cluster in clusters:
        if not cluster:
            continue
        if out:
            a, b = prev_last, cluster[0]
            cw = max(1.0, (_word_cw(a) + _word_cw(b)) / 2.0)
            out += _separator(a.text[-1], b.text[0], b.x0 - a.x1, cw, cjk_gap)
        if single_cjk(cluster):
            out += "".join(w.text for w in cluster)
        else:
            text = cluster[0].text
            for a, b in zip(cluster, cluster[1:]):
                cw = max(1.0, (_word_cw(a) + _word_cw(b)) / 2.0)
                text += _separator(a.text[-1], b.text[0], b.x0 - a.x1, cw, cjk_gap) + b.text
            out += text
        prev_last = cluster[-1]
    return out


def md_cell(s: str) -> str:
    s = s.replace("\\", "\\\\").replace("|", "\\|").replace("\n", " ").strip()
    return s or " "


# --------------------------------------------------------------------------- #
# PDF からの単語取り出し（テキストレイヤー）
# --------------------------------------------------------------------------- #

_PAGE_RE = re.compile(r'<page\s+width="([\d.]+)"\s+height="([\d.]+)">(.*?)</page>', re.S)
_WORD_RE = re.compile(
    r'<word\s+xMin="([-\d.]+)"\s+yMin="([-\d.]+)"\s+xMax="([-\d.]+)"\s+yMax="([-\d.]+)">(.*?)</word>',
    re.S,
)


def pdfinfo(pdf: str, password: str | None) -> dict:
    cmd = ["pdfinfo"]
    if password:
        cmd += ["-upw", password]
    cmd.append(pdf)
    rc, out, err = run(cmd, check=False)
    if rc != 0 and not out:
        raise PdfError(err.strip() or "pdfinfo に失敗しました（パスワード保護の可能性）")
    info = {}
    for line in out.splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            info[k.strip()] = v.strip()
    return info


def extract_text_pages(pdf: str, password: str | None, first=None, last=None):
    """ページごとの (page_width, page_height, [Word]) を返す。"""
    cmd = ["pdftotext", "-bbox", "-enc", "UTF-8"]
    if password:
        cmd += ["-upw", password]
    if first:
        cmd += ["-f", str(first)]
    if last:
        cmd += ["-l", str(last)]
    cmd += [pdf, "-"]
    rc, out, err = run(cmd, check=False)
    if rc != 0 and "Invalid" in err or "password" in err.lower() or "Incorrect" in err:
        if not out.strip():
            raise PdfError(
                "PDF を開けませんでした。暗号化されている場合は --password / --password-file を指定してください。\n"
                + err.strip()
            )
    pages = []
    for m in _PAGE_RE.finditer(out):
        pw, ph, body = float(m.group(1)), float(m.group(2)), m.group(3)
        words = []
        for wm in _WORD_RE.finditer(body):
            x0, y0, x1, y1 = (float(wm.group(i)) for i in range(1, 5))
            t = html.unescape(wm.group(5)).replace("\u00ad", "").strip()
            if not t:
                continue
            words.append(Word(x0, y0, x1, y1, t))
        pages.append({"width": pw, "height": ph, "words": words})
    return pages


# --------------------------------------------------------------------------- #
# OCR
# --------------------------------------------------------------------------- #


def ocr_words(image: str, lang: str, psm: int, min_conf: float, dpi: int, dimensions=None):
    """tesseract の TSV 出力から単語と座標を得る（座標は pt に変換）。"""
    cmd = ["tesseract", image, "stdout", "-l", lang, "--psm", str(psm), "tsv"]
    rc, out, err = run(cmd, check=False)
    if rc != 0 and not out.strip():
        raise PdfError(f"tesseract に失敗しました: {err.strip()}")
    scale = 72.0 / float(dpi)
    words = []
    reader = csv.DictReader(out.splitlines(), delimiter="\t")
    for rec in reader:
        if dimensions is not None and rec.get('level') == '1':
            dimensions[:] = [int(rec['width']), int(rec['height'])]
        if rec.get("level") != "5":
            continue
        text = (rec.get("text") or "").strip()
        if not text:
            continue
        if re.fullmatch(r"[|｜丨│┃_＿~～]+", text):
            continue
        try:
            conf = float(rec.get("conf", "-1"))
        except ValueError:
            continue
        if conf < min_conf:
            continue
        if not any(ch.isalnum() or is_cjk(ch) or ch in "=+-\u2212\u00d7\u00f7<>/.,;:!?()[]{}%#&@*\u30fb\u3001\u3002\u300c\u300d" for ch in text):
            continue
        try:
            left = float(rec["left"])
            top = float(rec["top"])
            width = float(rec["width"])
            height = float(rec["height"])
        except (KeyError, TypeError, ValueError):
            continue
        if width <= 1 or height <= 1:
            continue
        words.append(
            Word(
                left * scale,
                top * scale,
                (left + width) * scale,
                (top + height) * scale,
                normalize_ocr_text(text),
            )
        )
    return words


def render_page(pdf: str, page_no: int, dpi: int, outdir: str, password: str | None) -> str:
    base = os.path.join(outdir, f"page-{page_no}")
    cmd = ["pdftoppm", "-r", str(dpi), "-f", str(page_no), "-l", str(page_no), "-png", "-singlefile"]
    if password:
        cmd += ["-upw", password]
    cmd += [pdf, base]
    run(cmd)
    path = base + ".png"
    if not os.path.exists(path):
        raise PdfError(f"ページ {page_no} のレンダリングに失敗しました")
    return path


def list_images(pdf: str, password: str | None):
    """pdfimages -list を [(page, width_px, height_px, w_pt, h_pt, xref_key)] に。"""
    cmd = ["pdfimages", "-list"]
    if password:
        cmd += ["-upw", password]
    cmd.append(pdf)
    rc, out, err = run(cmd, check=False)
    if rc != 0:
        return []
    items = []
    for line in out.splitlines():
        parts = line.split()
        if len(parts) < 14 or not parts[0].isdigit():
            continue
        if parts[2] not in ("image", "smask", "stencil"):
            continue
        try:
            page = int(parts[0])
            wpx, hpx = int(parts[3]), int(parts[4])
            xppi, yppi = float(parts[-4]), float(parts[-3])
        except ValueError:
            continue
        if xppi <= 0 or yppi <= 0:
            continue
        items.append(
            {
                "page": page,
                "px": (wpx, hpx),
                "pt": (wpx / xppi * 72.0, hpx / yppi * 72.0),
                "num": int(parts[1]),
            }
        )
    return items


def extract_images_for_page(pdf: str, page_no: int, outdir: str, password: str | None):
    prefix = os.path.join(outdir, f"img-{page_no}")
    cmd = ["pdfimages", "-png", "-f", str(page_no), "-l", str(page_no)]
    if password:
        cmd += ["-upw", password]
    cmd += [pdf, prefix]
    run(cmd)
    files = sorted(Path(outdir).glob(f"img-{page_no}-*.png"), key=lambda p: p.name)
    return files


# --------------------------------------------------------------------------- #
# ページ → 行 → 表 の再構成
# --------------------------------------------------------------------------- #


def build_rows(words):
    if not words:
        return []
    heights = [w.h for w in words if w.h > 0]
    med_h = statistics.median(heights) if heights else 10.0
    tol = max(2.0, 0.45 * med_h)
    rows = []
    for w in sorted(words, key=lambda w: (w.cy, w.x0)):
        for r in reversed(rows[-3:]):
            if abs(w.cy - r.cy) <= tol:
                r.words.append(w)
                break
        else:
            rows.append(Row([w]))
    rows.sort(key=lambda r: r.cy)
    return rows


def split_blocks(rows):
    if len(rows) < 2:
        return [rows] if rows else []
    deltas = [b.cy - a.cy for a, b in zip(rows, rows[1:]) if b.cy - a.cy > 0.1]
    pitch = statistics.median(deltas) if deltas else 10.0
    gap_thr = max(6.0, 1.5 * pitch)
    blocks, cur = [], [rows[0]]
    for a, b in zip(rows, rows[1:]):
        if b.cy - a.cy > gap_thr:
            blocks.append(cur)
            cur = [b]
        else:
            cur.append(b)
    blocks.append(cur)
    return blocks


_MARKER_RE = re.compile(
    r"^(?:[•・\-–—*◦▪▫‣⁃∙›»○●◎■□◆◇▶►]|\(?\d{1,2}[.)]|[\u2460-\u2473])$"
)


def is_list_marker(text: str) -> bool:
    return bool(_MARKER_RE.match(re.sub(r"\s+", "", text or "")))


def table_is_consistent(grid, cols, char_w: float) -> bool:
    """列ごとに、セルの右端（または左端）が揃っているかを見る。

    帳票では右揃えの数値と中央寄せの見出しが混在するため「片端だけ揃っていれば OK」
    とする。どちらも揃っていない列は、別の列に属する語を拾っている＝復元ミスなので表にしない。
    """
    tol = max(4.0, 1.5 * char_w)
    for c in range(len(cols)):
        cells = [join_words(row[c], char_w, collapse_singles=True) for row in grid if row[c]]
        if cells and all(is_list_marker(t) for t in cells):
            # 箇条書きの記号だけの列 = 表ではなく箇条書き
            return False
        lefts, rights = [], []
        for row in grid:
            if row[c]:
                lefts.append(min(w.x0 for w in row[c]))
                rights.append(max(w.x1 for w in row[c]))
        if len(lefts) < 2:
            continue
        if (max(lefts) - min(lefts)) > tol and (max(rights) - min(rights)) > tol:
            return False
    return True


def try_table(block, page_w: float, char_w: float):
    """ブロックが表なら (markdown 行のリスト, 情報 dict) を返す。違うなら None。"""
    thr = max(3.0, 0.012 * page_w)
    intervals = sorted((w.x0, w.x1) for r in block for w in r.words)
    if not intervals:
        return None
    cols = []
    for a, b in intervals:
        if cols and a <= cols[-1][1] + thr:
            cols[-1][1] = max(cols[-1][1], b)
        else:
            cols.append([a, b])
    if len(cols) < 2:
        return None

    def col_index(x):
        best, best_d = 0, 1e18
        for i, (a, b) in enumerate(cols):
            if a <= x <= b:
                return i
            d = min(abs(x - a), abs(x - b))
            if d < best_d:
                best, best_d = i, d
        return best

    grid = [[[] for _ in cols] for _ in block]
    for ri, r in enumerate(block):
        for w in r.words:
            grid[ri][col_index(w.cx)].append(w)

    filled_rows = [g for g in grid if sum(1 for cell in g if cell) >= 2]
    if len(filled_rows) < 2:
        return None
    if not table_is_consistent(grid, cols, char_w):
        return None

    def cell_text(cell):
        return md_cell(join_words(cell, char_w))

    lines = []
    header = [cell_text(c) for c in grid[0]]
    lines.append("| " + " | ".join(header) + " |")
    lines.append("|" + "|".join([" --- "] * len(header)) + "|")
    for g in grid[1:]:
        lines.append("| " + " | ".join(cell_text(c) for c in g) + " |")

    bbox = [
        round(min(w.x0 for r in block for w in r.words), 1),
        round(min(w.y0 for r in block for w in r.words), 1),
        round(max(w.x1 for r in block for w in r.words), 1),
        round(max(w.y1 for r in block for w in r.words), 1),
    ]
    info = {
        "rows": [[join_words(c, char_w) for c in g] for g in grid],
        "bbox": bbox,
        "markdown": "\n".join(lines),
    }
    return lines, info


def split_paragraphs(rows, pitch, char_w, cjk_gap=0.45):
    if not rows:
        return []
    base = min(r.x0 for r in rows)
    out, cur = [], []
    for i, r in enumerate(rows):
        if cur:
            prev = rows[i - 1]
            gap = r.cy - prev.cy
            if gap > 1.45 * pitch:
                out.append(cur)
                cur = []
        cur.append(r)
    if cur:
        out.append(cur)

    paras = []
    for para in out:
        lines = []
        for r in para:
            level = int(round((r.x0 - base) / (2.2 * char_w))) if char_w > 0 else 0
            level = max(0, min(4, level))
            lines.append("  " * level + join_words(r.words, char_w, cjk_gap))
        paras.append(lines)
    return paras


def layout_page(words, page_w: float, page_h: float, want_tables=True, cjk_gap=0.45):
    """単語群から -> (ページ本文 md, [表 info], 行数)"""
    rows = build_rows(words)
    if not rows:
        return "", [], 0
    char_w = median_char_width(words)
    deltas = [b.cy - a.cy for a, b in zip(rows, rows[1:]) if b.cy - a.cy > 0.1]
    pitch = statistics.median(deltas) if deltas else (rows[0].words[0].h or 10.0)

    chunks, tables = [], []
    for block in split_blocks(rows):
        t = try_table(block, page_w, char_w) if want_tables else None
        if t:
            chunks.append(t[0])
            tables.append(t[1])
        else:
            chunks.extend(split_paragraphs(block, pitch, char_w, cjk_gap))

    md = "\n\n".join("\n".join(c) for c in chunks if c)
    return md.strip(), tables, len(rows)


# --------------------------------------------------------------------------- #
# 1 ファイルの変換
# --------------------------------------------------------------------------- #


IMAGE_TYPES = {'.png', '.jpg', '.jpeg'}


def convert_image(path, lang, psm, min_conf, tables, ocr_mode, first, last):
    if (first is not None and first > 1) or (last is not None and last < 1):
        raise PdfError('画像は1ページです。ページ範囲を確認してください')
    if ocr_mode == 'never' or not have('tesseract'):
        raise PdfError('Python 版で画像を読むには Tesseract と OCR の有効化が必要です')
    dimensions = []
    words = ocr_words(path, lang, psm, min_conf, 72, dimensions)
    if not dimensions:
        raise PdfError('画像を読み取れませんでした')
    width, height = dimensions
    text, found, _ = layout_page(words, width, height, want_tables=tables, cjk_gap=0.65)
    md = '## ページ 1 (画像から OCR)\n\n' + (text or '_（テキストなし）_')
    page = {'page': 1, 'input': 'image', 'source': 'ocr', 'width': width, 'height': height,
            'unit': 'px', 'markdown': md, 'tables': found, 'images': []}
    stats = {'ocr_pages': 1, 'text_pages': 0, 'tables': len(found), 'images': 0, 'ocr_images': 0}
    return {'file': path, 'markdown': f'# {Path(path).name}\n\n{md}\n', 'pages': [page], 'stats': stats}


def convert_pdf(
    pdf: str,
    password: str | None = None,
    lang: str = "jpn+eng",
    dpi: int = 300,
    ocr_mode: str = "auto",
    tables: bool = True,
    images: bool = True,
    ocr_all_images: bool = False,
    min_conf: float = 40.0,
    psm: int = 3,
    max_ocr_images: int = 40,
    first: int | None = None,
    last: int | None = None,
    verbose: bool = False,
):
    pdf = os.path.abspath(pdf)
    if Path(pdf).suffix.lower() in IMAGE_TYPES:
        return convert_image(pdf, lang, psm, min_conf, tables, ocr_mode, first, last)
    stem = Path(pdf).stem
    info = pdfinfo(pdf, password)
    npages_total = int(info.get("Pages", "0") or 0)
    if first is None:
        first = 1
    if last is None:
        last = npages_total or 1

    text_pages = extract_text_pages(pdf, password, first, last)
    if not text_pages:
        # ページが取れない = 暗号化 or 破損
        raise PdfError(
            "テキストを取得できませんでした。暗号化 PDF なら --password / --password-file を指定してください。"
        )
    offset = first - 1

    img_meta = {}
    if images and ocr_mode != 'never':
        for it in list_images(pdf, password):
            img_meta.setdefault(it["page"], []).append(it)

    md_pages, json_pages = [], []
    seen_img_hash = {}
    ocr_image_count = 0
    stats = {"ocr_pages": 0, "text_pages": 0, "tables": 0, "images": 0, "ocr_images": 0}

    with tempfile.TemporaryDirectory(prefix="pdf2llm-") as tmp:
        for i, page in enumerate(text_pages):
            page_no = offset + i + 1
            pw, ph = page["width"], page["height"]
            words = page["words"]
            use_ocr = ocr_mode == "always" or (ocr_mode == "auto" and not words)
            if use_ocr and ocr_mode != "never" and have("tesseract") and have("pdftoppm"):
                try:
                    png = render_page(pdf, page_no, dpi, tmp, password)
                    recognized = ocr_words(png, lang, psm, min_conf, dpi)
                    if words and not recognized:
                        raise PdfError('OCR は空のため元のテキストを保持しました')
                    words = recognized
                    source = "ocr"
                    stats["ocr_pages"] += 1
                except PdfError as e:  # OCR 失敗時はテキストにフォールバック
                    print(f"[warn] p{page_no} OCR 失敗: {e}", file=sys.stderr)
                    source = "text"
                    stats["text_pages"] += 1
            else:
                source = "text"
                stats["text_pages"] += 1

            md, tbls, nrows = layout_page(
                words, pw, ph, want_tables=tables, cjk_gap=0.65 if source == "ocr" else 0.45
            )
            stats["tables"] += len(tbls)

            img_blocks = []
            if images and source == "text" and page_no in img_meta:
                page_area = pw * ph
                metas = img_meta[page_no]
                files = None
                for idx, meta in enumerate(metas):
                    if ocr_image_count >= max_ocr_images:
                        break
                    wpt, hpt = meta["pt"]
                    if wpt < 30 or hpt < 15:
                        continue
                    if (not ocr_all_images and wpt * hpt > 0.5 * page_area
                            and sum(1 for w in words if ph * .15 < w.y0 < ph * .85) >= 20):
                        # ヘッダーだけに文字があるスキャンは除外しない
                        continue
                    if files is None:
                        try:
                            files = extract_images_for_page(pdf, page_no, tmp, password)
                        except PdfError:
                            files = []
                    if idx >= len(files):
                        break
                    f = files[idx]
                    digest = hashlib.md5(f.read_bytes()).hexdigest()
                    if digest in seen_img_hash:
                        first_page = seen_img_hash[digest]
                        if first_page:
                            img_blocks.append(
                                {
                                    "id": f.name,
                                    "size_px": list(meta["px"]),
                                    "duplicate_of_page": first_page,
                                    "ocr": None,
                                }
                            )
                        continue
                    if not have("tesseract"):
                        break
                    ocr_image_count += 1
                    stats["ocr_images"] += 1
                    try:
                        w2 = ocr_words(str(f), lang, int(os.environ.get("PDF2LLM_IMG_PSM", "3")), min_conf, dpi=72)
                    except PdfError:
                        w2 = []
                    text2, _, _ = layout_page(w2, wpt, hpt, want_tables=False, cjk_gap=0.65)
                    if len(re.sub(r"\s", "", text2)) < 5:
                        # 文字の無い画像（写真・図）は無視。同じ画像を何度も OCR しない
                        seen_img_hash[digest] = None
                        continue
                    seen_img_hash[digest] = page_no
                    img_blocks.append({"id": f.name, "size_px": list(meta["px"]), "ocr": text2})

            chunks = []
            if md:
                chunks.append(md)
            for b in img_blocks:
                if b.get("ocr"):
                    head = f"### 画像内テキスト (p.{page_no}, {b['size_px'][0]}x{b['size_px'][1]}px)"
                    body = "\n".join("> " + l if l.strip() else ">" for l in b["ocr"].splitlines())
                    chunks.append(head + "\n" + body)
                elif b.get("duplicate_of_page"):
                    chunks.append(
                        f"### 画像 (p.{page_no}) — p.{b['duplicate_of_page']} と同じ画像のため省略"
                    )

            title = f"## ページ {page_no}" + (" (画像から OCR)" if source == "ocr" else "")
            md_pages.append(title + "\n\n" + ("\n\n".join(chunks) if chunks else "_（テキストなし）_"))
            json_pages.append(
                {
                    "page": page_no,
                    "source": source,
                    "markdown": md_pages[-1],
                    "tables": tbls,
                    "images": img_blocks,
                }
            )
            if verbose:
                print(f"  p.{page_no}: {source} rows={nrows} tables={len(tbls)}", file=sys.stderr)

    header = [
        f"# {Path(pdf).name}",
        "",
        f"- 元ファイル: {pdf}",
        f"- ページ数: {len(md_pages)}",
        f"- テキスト抽出: {stats['text_pages']} ページ / OCR: {stats['ocr_pages']} ページ",
        f"- 表: {stats['tables']} 件 / 画像 OCR: {stats['ocr_images']} 件",
        "",
        "---",
        "",
    ]
    document = "\n".join(header) + "\n".join(md_pages) + "\n"
    return {
        "file": pdf,
        "markdown": document,
        "pages": json_pages,
        "stats": stats,
        "meta": info,
    }


# --------------------------------------------------------------------------- #
# CLI
# --------------------------------------------------------------------------- #


def parse_pages(spec: str | None):
    if not spec:
        return None, None
    spec = spec.strip()
    if "-" in spec:
        a, b = spec.split("-", 1)
        return int(a), int(b)
    n = int(spec)
    return n, n


def main(argv=None):
    ap = argparse.ArgumentParser(
        prog="pdf2llm",
        description="PDF を LLM が読める Markdown（本文 + 表 + 画像 OCR）に変換する",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="""例:
  pdf2llm document.pdf                 # -> document.md
  pdf2llm -o text/ scans/*.pdf         # -> text/<name>.md
  pdf2llm --password-file pw.txt a.pdf # パスワード付き PDF
  pdf2llm --ocr always slide.pdf       # テキストレイヤーがあっても OCR
  pdf2llm --pages 3-5 doc.pdf          # ページ範囲指定
""",
    )
    ap.add_argument("inputs", nargs="*", help="PDF・PNG・JPEG ファイル（複数可）またはディレクトリ")
    ap.add_argument("-o", "--out", default=None, help="出力ディレクトリ（'-' で標準出力）")
    ap.add_argument("--password", default=None)
    ap.add_argument("--password-file", default=None)
    ap.add_argument("--lang", default="jpn+eng", help="tesseract の言語 (既定: jpn+eng)")
    ap.add_argument("--dpi", type=int, default=300, help="ページ OCR の解像度 (既定: 300)")
    ap.add_argument(
        "--ocr",
        choices=["auto", "always", "never"],
        default="auto",
        help="auto: テキストレイヤーの無いページだけ OCR（既定）",
    )
    ap.add_argument("--no-tables", action="store_true", help="表の再構成をしない")
    ap.add_argument("--no-images", action="store_true", help="画像の OCR をしない")
    ap.add_argument(
        "--ocr-all-images",
        action="store_true",
        help="ページ全体を覆う画像も OCR する（既定は背景扱いでスキップ）",
    )
    ap.add_argument("--min-conf", type=float, default=40.0, help="OCR の語の信頼度しきい値")
    ap.add_argument("--psm", type=int, default=3, help="ページ OCR の tesseract --psm (既定: 3)")
    ap.add_argument("--max-ocr-images", type=int, default=40)
    ap.add_argument("--pages", default=None, help="ページ範囲 (例: 1-3 / 5)")
    ap.add_argument("--json", action="store_true", help="JSON も出力する")
    ap.add_argument("--json-dir", default=None, help="JSON の出力先ディレクトリ")
    ap.add_argument("-v", "--verbose", action="store_true")
    args = ap.parse_args(argv)

    if not args.inputs:
        ap.print_help()
        return 1

    password = args.password
    if args.password_file:
        password = Path(args.password_file).read_text(encoding="utf-8").strip()

    first, last = parse_pages(args.pages)

    files = []
    for item in args.inputs:
        p = Path(item)
        if p.is_dir():
            files.extend(sorted(f for f in p.rglob('*') if f.is_file() and f.suffix.lower() in IMAGE_TYPES | {'.pdf'}))
        elif p.is_file():
            files.append(p)
        else:
            print(f"[warn] 見つかりません: {item}", file=sys.stderr)
    if not files:
        print('エラー: 対象ファイルがありません', file=sys.stderr)
        return 1
    if any(f.suffix.lower() not in IMAGE_TYPES for f in files):
        missing = [c for c in ('pdftotext', 'pdfinfo', 'pdfimages', 'pdftoppm') if not have(c)]
        if missing:
            print(f"エラー: 次のコマンドが見つかりません: {', '.join(missing)}", file=sys.stderr)
            return 2

    out_dir = Path(args.out) if args.out and args.out != "-" else None
    if out_dir:
        out_dir.mkdir(parents=True, exist_ok=True)
    if args.json_dir:
        Path(args.json_dir).mkdir(parents=True, exist_ok=True)

    rc = 0
    written = set()
    for f in files:
        try:
            targets = {(out_dir or f.parent) / (f.stem + '.md')}
            if args.json:
                targets.add(Path(args.json_dir or out_dir or f.parent) / (f.stem + '.json'))
            targets = {p.resolve() for p in targets}
            if args.out != '-' and written.intersection(targets):
                raise PdfError('同一バッチ内で出力先が重複します')
            res = convert_pdf(
                str(f),
                password=password,
                lang=args.lang,
                dpi=args.dpi,
                ocr_mode=args.ocr,
                tables=not args.no_tables,
                images=not args.no_images,
                ocr_all_images=args.ocr_all_images,
                min_conf=args.min_conf,
                psm=args.psm,
                max_ocr_images=args.max_ocr_images,
                first=first,
                last=last,
                verbose=args.verbose,
            )
        except PdfError as e:
            print(f"[error] {f}: {e}", file=sys.stderr)
            rc = 1
            continue

        if args.out == "-":
            sys.stdout.write(res["markdown"])
            continue

        target_dir = out_dir if out_dir else f.parent
        target_dir.mkdir(parents=True, exist_ok=True)
        md_path = target_dir / (f.stem + ".md")
        md_path.write_text(res["markdown"], encoding="utf-8")
        written.update(targets)
        print(
            f"{f} -> {md_path}  "
            f"(pages={len(res['pages'])}, tables={res['stats']['tables']}, "
            f"ocr_pages={res['stats']['ocr_pages']}, ocr_images={res['stats']['ocr_images']})"
        )
        if args.json:
            jdir = Path(args.json_dir) if args.json_dir else target_dir
            (jdir / (f.stem + ".json")).write_text(
                json.dumps(
                    {
                        "file": res["file"],
                        "stats": res["stats"],
                        "pages": res["pages"],
                    },
                    ensure_ascii=False,
                    indent=2,
                ),
                encoding="utf-8",
            )
    return rc


if __name__ == "__main__":
    sys.exit(main())
