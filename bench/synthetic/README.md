# Synthetic PDF layout benchmark

Development-only benchmark for table, heading, reading-order and negative-case
quality. It does not ship with the converter and is separate from the public
`opendataloader-bench` corpus.

## Dependencies

- Python 3.11+
- `reportlab` (see `requirements.txt`) for PDF generation
- A Japanese TTF for the Japanese subset (for example `NotoSansJP-Regular.ttf`)
- For evaluation, `rapidfuzz` is optional; without it the evaluator uses
  `difflib`.

```sh
python3 -m venv /tmp/p2l-synth
/tmp/p2l-synth/bin/pip install -r bench/synthetic/requirements.txt
/tmp/p2l-synth/bin/python bench/synthetic/generate.py \
  --out /tmp/p2l-synthetic \
  --jp-font /path/to/NotoSansJP-Regular.ttf
/tmp/p2l-synth/bin/python bench/synthetic/evaluate.py \
  --cli rust/target/release/pdf2llm \
  --data /tmp/p2l-synthetic \
  --work /tmp/p2l-synthetic-pred \
  --out /tmp/p2l-synthetic-result.json
```

The generator creates 1,350 deterministic one-page PDFs split into 810 dev,
270 validation and 270 holdout documents. Categories cover ruled, borderless,
empty-cell, multiline-cell, borderless-multiline and spanning-cell tables; ordinary and hard headings;
two-column articles; Japanese documents; table-like prose; heading-like prose;
and dense-label negatives. The
truth JSON stores expected table cells/spans, headings, reading-order blocks
and numbers.

`evaluate.py` converts with `--json --body --ocr never --no-images
--no-diagrams` and compares table cell F1, table detection precision/recall,
table shape/span accuracy, heading precision/recall/F1 and level accuracy,
reading-order NID, number preservation, and overall. These are custom
reproducible metrics; they are not the official `opendataloader-bench` scores.

## Current baseline

`baseline.md` records the current ruled-table implementation measured on the generated corpus:

| Split | Documents | Overall | NID | Table cell F1 | Heading F1 |
|---|---:|---:|---:|---:|---:|
| dev | 810 | 0.9870 | 0.9812 | 0.9799 | 1.0000 |
| validation | 270 | 0.9851 | 0.9804 | 0.9750 | 1.0000 |
| holdout | 270 | 0.9833 | 0.9823 | 0.9677 | 1.0000 |

The corpus is intentionally kept out of git because it contains generated PDFs
and truth data. The generator and evaluator are committed so the measurement
can be recreated. Use separate generated corpora before and during algorithm
changes; do not tune on the holdout split.

## Regression gate

```sh
python3 bench/synthetic/compare.py \
  bench/synthetic/baseline.json /tmp/p2l-synthetic-result.json --require-improvement
```

The gate rejects an overall decrease or a regression larger than 0.001 in NID,
table-cell F1, heading F1, table-detection precision/recall, or number
precision/recall in any split. `--require-improvement` additionally requires an
overall gain of at least 0.0005 in one split. The holdout split is for final
confirmation, not for tuning.
