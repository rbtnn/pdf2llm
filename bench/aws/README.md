# AWS Diagram Benchmark v1

Development-only benchmark for the offline AWS architecture-diagram analyzer.
It does not ship with the converter and is separate from the general and
synthetic PDF benchmarks.

The converter itself remains fully offline, LLM-free and GPU-free. LLMs/VLMs
may be used only while building and reviewing benchmark ground truth.

## Design

- Deterministic synthetic diagrams with known nodes, services, groups, edges,
  directions and dashed styles.
- Four input formats: `drawio`, `pdf`, `png`, `jpeg`.
- Service icons for PDF/PNG/JPEG are synthesized from the numeric descriptors
  in `rust/models/service-icons.json`. They are not AWS artwork; they exercise
  the icon detection, localization and graph-building pipeline. Real-world
  artwork accuracy must be checked separately against reviewed public diagrams.
- Negative documents contain ordinary flowcharts/tables with no AWS services.
- Splits are deterministic: 60% dev, 20% validation, 20% holdout. Holdout is
  reserved for final confirmation.

## Ground-truth schema

Each split has `truth.json` mapping document id to:

```json
{
  "id": "vpc_network_0000",
  "category": "vpc_network",
  "format": "pdf",
  "width": 960,
  "height": 640,
  "nodes": [
    {
      "id": "n1",
      "service": "Amazon EC2",
      "label": "Web",
      "bbox": [120, 180, 168, 228],
      "parent": "g_vpc"
    }
  ],
  "groups": [
    {
      "id": "g_vpc",
      "type": "VPC",
      "label": "VPC",
      "bbox": [60, 100, 900, 600],
      "parent": "g_cloud"
    }
  ],
  "edges": [
    {
      "source": "n1",
      "target": "n2",
      "label": "HTTPS",
      "direction": "forward",
      "dashed": false
    }
  ]
}
```

- `bbox` is `[left, top, right, bottom]` in top-left coordinates. For PDF it is
  points, for PNG/JPEG pixels, for draw.io diagram coordinates.
- `direction` is `forward`, `reverse`, `both` or `none` relative to the drawn
  line from `source` to `target`.
- Negative documents have `"negative": true` and no service nodes.

## Categories

| Category | Focus |
|---|---|
| `basic` | small service chains |
| `serverless` | API Gateway, Lambda, DynamoDB, S3, SQS |
| `vpc_network` | AWS Cloud / VPC / public and private subnets |
| `multi_az` | Region, Availability Zones, replicated services |
| `containers` | ECS/EKS/ECR/ELB |
| `data_analytics` | S3, Glue, Athena, Redshift, Kinesis, SageMaker |
| `hybrid` | On-premises, Direct Connect, Transit Gateway, CloudFront |
| `japanese_labels` | Japanese labels |
| `dense_arrows` | dashed, reverse, bidirectional and crossing arrows |
| `nonofficial` | draw.io alternate AWS stencil names |
| `large_dense` | many nodes, nested groups and many edges |
| `negative` | non-AWS flowcharts |

## Metrics

| Metric | Weight |
|---|---:|
| Icon detection F1 | 0.15 |
| Service identification F1 | 0.15 |
| Localization IoU | 0.05 |
| Node label F1 | 0.10 |
| Edge F1 | 0.20 |
| Direction accuracy | 0.10 |
| Group F1 | 0.10 |
| Hierarchy F1 | 0.10 |
| Line style accuracy | 0.05 |

The overall score is the weighted mean. Negative documents score 1.0 only when
no AWS service node is predicted.

## Usage

```sh
# Generate the v1 corpus (default: 50 per category = 600 documents)
node bench/aws/generate.mjs --out /tmp/aws-bench

# Smaller quick run (20 per category = 240 documents)
node bench/aws/generate.mjs --out /tmp/aws-bench --per-category 20

# Evaluate
python3 bench/aws/evaluate.py \
  --cli rust/target/release/pdf2llm \
  --data /tmp/aws-bench \
  --work /tmp/aws-bench-work \
  --out /tmp/aws-bench-result.json

# Compare against the committed baseline
python3 bench/aws/compare.py bench/aws/baseline.json /tmp/aws-bench-result.json
```

`evaluate.py` runs the converter with `--json --no-tables --ocr auto`.
PDF and draw.io inputs are fast; PNG/JPEG inputs use local OCR for labels.

## Current baseline

`baseline.json` / `baseline.md` record the current implementation measured on
the 600-document v1 corpus:

| Split | Docs | Overall | Icon F1 | Service F1 | Edge F1 | Direction | Group F1 | Hierarchy F1 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| dev | 360 | 0.9645 | 0.9967 | 0.9967 | 0.8989 | 0.9773 | 0.9629 | 0.9578 |
| validation | 120 | 0.9649 | 0.9970 | 0.9970 | 0.8995 | 0.9792 | 0.9629 | 0.9578 |
| holdout | 120 | 0.9651 | 0.9970 | 0.9970 | 0.9014 | 0.9764 | 0.9629 | 0.9578 |

By format (dev): draw.io 1.000, PDF 0.988, PNG 0.918, JPEG 0.798.

Known failure areas:
- raster (PNG/JPEG) edge recovery: broken lines at labels, shared-segment
  junctions, and weak arrowhead detection
- JPEG icon matching on small 48px synthetic icons
- raster group frames: colored frames are detected, dark dashed frames are not

## Gate

`compare.py` rejects overall decreases and regressions larger than 0.001 in any
guarded metric, mirroring the other benchmark gates.
