# Synthetic PDF layout benchmark

Development-only benchmark for table, heading, reading-order and negative-case
quality. It does not ship with the converter and is separate from the public
`opendataloader-bench` corpus.

## Dependencies

- Python 3.11+
- `reportlab` (see `requirements.txt`) for PDF generation
- A Japanese TTF for the Japanese subset is optional (for example
  `NotoSansJP-Regular.ttf`). When omitted, generation uses ReportLab's standard
  Japanese CID font (`HeiseiKakuGo-W5`).
- For evaluation, `rapidfuzz` is optional; without it the evaluator uses
  `difflib`.

```sh
python3 -m venv /tmp/p2l-synth
/tmp/p2l-synth/bin/pip install -r bench/synthetic/requirements.txt
/tmp/p2l-synth/bin/python bench/synthetic/generate.py \
  --preset v4 \
  --out /tmp/p2l-synthetic-v4
/tmp/p2l-synth/bin/python bench/synthetic/evaluate.py \
  --cli rust/target/release/pdf2llm \
  --data /tmp/p2l-synthetic-v4 \
  --work /tmp/p2l-synthetic-pred-v4 \
  --out /tmp/p2l-synthetic-result-v4.json
```

`--preset v3` (the default) creates the original 1,350 deterministic one-page
PDFs split into 810 dev, 270 validation and 270 holdout documents.
`--preset v4` includes those 1,350 documents plus 1,200 harder cases, for
2,550 documents split into 1,530 dev, 510 validation and 510 holdout
documents. The v4 additions cover irregular borderless tables, complex spans,
multiple tables per page, cross-page tables, mixed columns, sidebars,
Japanese business documents, vertical Japanese, mixed figures/tables and
numeric-preservation negatives. The truth JSON stores expected table
cells/spans, headings, reading-order blocks and numbers; multi-page truth uses
a `pages` list.

`evaluate.py` converts with `--json --body --ocr never --no-images
--no-diagrams` and compares table cell F1, table detection precision/recall,
table shape/span accuracy, heading precision/recall/F1 and level accuracy,
reading-order NID, number preservation, and overall. These are custom
reproducible metrics; they are not the official `opendataloader-bench` scores.

## Current baseline

`baseline.md` records the current implementation measured on the v3 corpus:

| Split | Documents | Overall | NID | Table cell F1 | Heading F1 |
|---|---:|---:|---:|---:|---:|
| dev | 810 | 0.9966 | 0.9898 | 1.0000 | 1.0000 |
| validation | 270 | 0.9968 | 0.9903 | 1.0000 | 1.0000 |
| holdout | 270 | 0.9967 | 0.9900 | 1.0000 | 1.0000 |

`baseline-v4.json` / `baseline-v4.md` record the current v4 baseline:

| Split | Documents | Overall | NID | Table cell F1 | Heading F1 |
|---|---:|---:|---:|---:|---:|
| dev | 1,530 | 0.9932 | 0.9795 | 1.0000 | 1.0000 |
| validation | 510 | 0.9943 | 0.9828 | 1.0000 | 1.0000 |
| holdout | 510 | 0.9942 | 0.9826 | 1.0000 | 1.0000 |

The v4 holdout is for final confirmation, not tuning. The initial v4 baseline
exposed low categories (`japanese_vertical`, `mixed_columns`, `sidebar_notes`,
`borderless_multiline`); generic fixes now cover single-character vertical
Japanese columns, prose mixed columns, sidebar headings, and captionless
borderless tables with one or more data rows. Remaining NID gaps are mainly
HTML span-table serialization of negative cells, figure labels, and some
multi-page reading-order cases.

The corpora are intentionally kept out of git because they contain generated PDFs
and truth data. The generator and evaluator are committed so the measurement
can be recreated. Use separate generated corpora before and during algorithm
changes; do not tune on the holdout split.

## Regression gate

```sh
python3 bench/synthetic/compare.py \
  bench/synthetic/baseline.json /tmp/p2l-synthetic-result.json --require-improvement
# v4:
python3 bench/synthetic/compare.py \
  bench/synthetic/baseline-v4.json /tmp/p2l-synthetic-result-v4.json
```

The gate rejects an overall decrease or a regression larger than 0.001 in NID,
table-cell F1, heading F1, table-detection precision/recall, or number
precision/recall in any split. `--require-improvement` additionally requires an
overall gain of at least 0.0005 in one split. The holdout split is for final
confirmation, not for tuning.
