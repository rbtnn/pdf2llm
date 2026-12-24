"""Summarise local benchmark results without copying any document content."""
import json
from pathlib import Path
from statistics import median
import sys

root = Path(sys.argv[1])
results = {}
for name in ['fast', 'standard', 'full', 'python', 'rust']:
    for suffix in ['', '-raw']:
        label = 'pdf2llm-' + name + suffix
        evaluation = json.loads((root / 'prediction' / label / 'evaluation.json').read_text())
        metrics = evaluation['metrics']
        if metrics['missing_predictions'] or metrics['nid_count'] != 200:
            raise ValueError(f'Incomplete predictions: {label}')
        results[label] = metrics
runs = [json.loads(line) for line in Path(sys.argv[2]).read_text().splitlines()]
speeds = {}
for engine in ['node', 'python', 'rust', 'rust-4']:
    batch = [r for r in runs if r['engine'] == engine]
    if not batch or any(r['count'] != 200 for r in batch):
        raise ValueError(f'Incomplete timings: {engine}')
    seconds = [r['seconds'] for r in batch]
    speeds[engine] = {'seconds': seconds, 'median_seconds': median(seconds)}
print(json.dumps({'metrics': results, 'cli': speeds}, indent=2))
