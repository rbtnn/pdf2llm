// Run against a separate checkout of opendataloader-bench. Never read the ground truth here.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { performance } from 'node:perf_hooks';

const [root, mode, rustBinary] = process.argv.slice(2);
if (!root || !['fast', 'standard', 'full', 'rust', 'python'].includes(mode) || (mode === 'rust' && !rustBinary)) {
  throw Error('Usage: node bench/run.mjs <benchmark root> fast|standard|full|python|rust [rust binary]');
}
const inputs = path.resolve(root, 'pdfs');
const files = fs.readdirSync(inputs).filter(f => /\.pdf$/i.test(f)).sort();
if (!files.length) throw Error('No PDFs');
const name = `pdf2llm-${mode}`;
const out = suffix => path.resolve(root, 'prediction', name + suffix, 'markdown');
const suffixes = ['', '-raw'];
for (const suffix of suffixes) {
  fs.mkdirSync(out(suffix), {recursive:true});
  if (fs.readdirSync(out(suffix)).some(f => f.endsWith('.md') && !files.includes(f.slice(0,-3)+'.pdf'))) {
    throw Error('Stale predictions in ' + out(suffix));
  }
}
const start = performance.now();
let pages = 0, ocr = 0, warnings = 0;
if (mode === 'rust') {
  // Derive both variants from a single conversion, as for the other engines.
  const run = spawnSync(rustBinary, ['--ocr','never','--no-diagrams','--no-images','-o', out('-raw'), inputs], {stdio:'inherit'});
  if (run.status !== 0) throw run.error || Error('Rust conversion failed');
} else if (mode === 'python') {
  const { fileURLToPath } = await import('node:url');
  const cli = fileURLToPath(new URL('../pdf2llm.py',import.meta.url));
  const run = spawnSync('python3',[cli,'--ocr','never','-o',out('-raw'),inputs],{stdio:['ignore','ignore','inherit']});
  if (run.status !== 0) throw run.error || Error('Python conversion failed');
} else {
  const {convertPdf, buildDocument} = await import('../docs/site/lib/convert.js');
  const {createNodeEnv, loadDocument, terminateOcr} = await import('../node/env-node.js');
  const env = createNodeEnv({onWarn: msg => { warnings++; console.error(msg); }});
  const opts = {ocrMode:mode==='fast'?'never':'auto', diagrams:mode==='full',lang:'eng+jpn'};
  try {
    for (const file of files) {
      const filename = path.join(inputs,file);
      const doc = await loadDocument(new Uint8Array(fs.readFileSync(filename)));
      try {
        const result = await convertPdf(doc,opts,env);
        pages += result.pages.length;
        ocr += result.stats.ocrPages + result.stats.ocrImages;
        const stem = file.slice(0,-4)+'.md';
        // Exclude file metadata, page wrappers and auxiliary OCR/diagram annotations only.
        const body = result.pages.flatMap(p=>p.blocks.map(b=>b.markdown)).join('\n\n');
        fs.writeFileSync(path.join(out(''),stem),body+'\n');
        fs.writeFileSync(path.join(out('-raw'),stem),buildDocument(file,filename,result,{pageCount:doc.numPages}));
      } finally { await doc.loadingTask.destroy(); }
    }
  } finally { await terminateOcr(); }
}
if (mode==='rust' || mode==='python') {
  for (const file of files) {
    const stem=file.slice(0,-4)+'.md';
    const raw=fs.readFileSync(path.join(out('-raw'),stem),'utf8');
    const sections=raw.split(/^## ページ \d+[ \t]*$/m).slice(1);
    if (!sections.length) throw Error('No pages: '+file);
    pages += sections.length;
    const body=sections.map(s=>s.trim().replace(/^_（テキストなし(?:・OCR 未実施)?）_$/, '')).join('\n\n');
    fs.writeFileSync(path.join(out(''),stem),body+'\n');
  }
}
const elapsed = (performance.now()-start)/1000;
const summary = {engine_name:name,document_count:files.length,total_elapsed:elapsed,elapsed_per_doc:elapsed/files.length};
for (const suffix of suffixes) {
  if (!files.every(f=>fs.existsSync(path.join(out(suffix),f.slice(0,-4)+'.md')))) throw Error('Missing predictions');
  fs.writeFileSync(path.join(out(suffix),'..','summary.json'), JSON.stringify({...summary,engine_name:name+suffix},null,2));
}
console.log(JSON.stringify({...summary,pages:pages||undefined,ocr,warnings}));
