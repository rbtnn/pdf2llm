// 公開用静的ファイルをインストール済みのパッケージだけで準備する。
import { cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
const root = fileURLToPath(new URL('../', import.meta.url));
const siteRoot = path.join(root, 'docs', 'site');
function copy(source, dest = source) {
  const out = path.join(siteRoot, 'vendor', dest);
  mkdirSync(path.dirname(out), { recursive: true });
  cpSync(path.join(root, 'node_modules', source), out, { recursive: true });
}
for (const asset of [
  'build/pdf.min.mjs',
  'build/pdf.worker.min.mjs',
  'cmaps',
  'standard_fonts',
  'wasm',
  'LICENSE',
]) {
  copy(`pdfjs-dist/${asset}`);
}
for (const asset of [
  'tesseract.esm.min.js',
  'worker.min.js',
  'worker.min.js.LICENSE.txt',
  'tesseract.min.js.LICENSE.txt',
]) {
  copy(`tesseract.js/dist/${asset}`);
}
for (const variant of ['', '-simd', '-relaxedsimd']) {
  copy(`tesseract.js-core/tesseract-core${variant}-lstm.wasm.js`);
}
copy('tesseract.js/LICENSE.md');
copy('tesseract.js-core/LICENSE');
for (const lang of ['jpn', 'eng']) {
  const name = `${lang}.traineddata.gz`;
  copy(`@tesseract.js-data/${lang}/4.0.0_best_int/${name}`, `lang/${name}`);
}

// GitHub Pages serves main /docs; docs/site remains the standalone app directory.
const source = readFileSync(path.join(siteRoot, 'index.html'), 'utf8');
writeFileSync(
  path.join(root, 'docs', 'index.html'),
  source.replace(
    '<head>',
    '<head>\n    <!-- Generated from docs/site/index.html by npm run prepare-site. -->\n    <base href="./site/" />',
  ),
);
