"""Time real CLIs (one Markdown output per PDF, no OCR). No benchmark scoring here."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('corpus', type=Path, help='Path to opendataloader-bench/pdfs')
parser.add_argument('--repeats', type=int, default=3)
parser.add_argument('--rust', type=Path, default=HERE / 'rust/target/release/pdf2llm')
args = parser.parse_args()
if args.repeats < 1:
    parser.error('repeats must be positive')
corpus = args.corpus.resolve()
expected = {p.stem + '.md' for p in corpus.glob('*.pdf')}
if not expected:
    parser.error('empty corpus')
commands = [
    ('node', ['node', HERE/'node/cli.mjs', '--ocr', 'never', '--no-diagrams']),
    ('python', [sys.executable, HERE/'pdf2llm.py', '--ocr', 'never']),
    ('rust', [args.rust.resolve(), '--ocr', 'never', '--no-diagrams', '--no-images']),
    ('rust-4', [args.rust.resolve(), '--ocr', 'never', '--no-diagrams', '--no-images', '--jobs', '4']),
]
# Rotate invocation order. A fresh process for every engine and every repeat.
with tempfile.TemporaryDirectory(prefix='pdf2llm-time-') as tmp:
    for i in range(args.repeats):
        for label, cmd in commands:
            dst = Path(tmp) / f'{i}-{label}'
            start = time.perf_counter()
            proc = subprocess.Popen([*cmd, '-o', dst, corpus], stdout=subprocess.DEVNULL)
            if hasattr(os,'wait4'):
                _, status, resources = os.wait4(proc.pid, 0)
                proc.returncode = os.waitstatus_to_exitcode(status)
                peak = resources.ru_maxrss
            else:
                proc.wait()
                peak = None
            elapsed = time.perf_counter()-start
            if proc.returncode or {p.name for p in dst.glob('*.md')} != expected:
                raise RuntimeError(f'{label} did not convert the complete corpus')
            print(json.dumps(dict(engine=label, repeat=i+1, count=len(expected), seconds=elapsed,
                                  maxrss=peak)), flush=True)
        single, parallel = (Path(tmp)/f'{i}-{engine}' for engine in ['rust', 'rust-4'])
        if any((single/p).read_bytes() != (parallel/p).read_bytes() for p in expected):
            raise RuntimeError('different parallel output')
        commands = commands[1:]+commands[:1]
