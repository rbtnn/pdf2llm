# Local vision review record

Ground-truth sanity check using the local 1214 vision model (no external API).
Generated diagrams and their truth JSON were compared on a small sample.

| Document | Result |
|---|---|
| `containers_0006.png` | 6 service labels and 5 of 6 connections matched the truth (one shared-segment connection was not reported by the vision model); labels and dashed/solid styles matched. |
| `japanese_labels_0001.png` | All 6 Japanese labels matched the truth; all 5 connections and dashed/solid styles matched (one edge label read as 保存 instead of 登録). |

The generator truth remains authoritative. Real public diagrams should be
reviewed the same way: local vision proposes nodes/edges, then a human confirms
before committing any ground truth. Do not send confidential documents to any
model, and do not commit images whose license does not allow redistribution.
