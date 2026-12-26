/** Optional manual regression on a public whitepaper. No network access, no document text exported. */
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { createNodeEnv, loadDocument, terminateOcr } from '../node/env-node.js';
import { convertPdf } from '../docs/site/lib/convert.js';

if (!process.argv[2]) throw Error('Usage: node scripts/check-aws-sample.mjs /path/to/serverless.pdf');
const data = new Uint8Array(readFileSync(process.argv[2]));
const hash = createHash('sha256').update(data).digest('hex');
const expectedHash = '854a9711322d7400352a05fca4690d4c256d592a5f26dba1850265a075fed24d';
if (hash !== expectedHash) {
  console.error(
    'This PDF differs from the annotated sample. Verify pages and service names manually before comparing.',
  );
  process.exit(2);
}
const lambda = 'AWS Lambda',
  api = 'Amazon API Gateway',
  dd = 'Amazon DynamoDB',
  acm = 'AWS Certificate Manager',
  rds = 'Amazon RDS',
  cache = 'Amazon ElastiCache',
  cf = 'Amazon CloudFront',
  cognito = 'Amazon Cognito',
  s3 = 'Amazon Simple Storage Service';
// Only coloured service tiles are counted, not resource glyphs, customers or boundaries.
const expected = new Map([
  [12, [lambda, api, rds, cache]],
  [22, [lambda, lambda, lambda, api, rds, dd, cognito, 'AWS Secrets Manager']],
  [23, [lambda, lambda, lambda, lambda, api, acm, cf, s3, s3, dd, cache]],
  [25, [lambda, lambda, lambda, api, acm, cf, cognito, dd, 'Amazon Route 53']],
  [27, [lambda, lambda, lambda, lambda, api, api, api]],
]);
const doc = await loadDocument(data);
try {
  const result = await convertPdf(
    doc,
    { lang: 'eng', pageRange: [...expected.keys()].join(',') },
    createNodeEnv({ onWarn: console.warn }),
  );
  let matched = 0,
    extra = 0,
    missing = 0;
  for (const page of result.pages) {
    const wanted = expected.get(page.page).slice();
    const found = page.graphs.flatMap((g) => g.nodes.map((n) => n.service).filter(Boolean));
    for (const name of found) {
      const i = wanted.indexOf(name);
      if (i < 0) {
        extra++;
        console.error(`p.${page.page}: unexpected ${name}`);
      } else {
        matched++;
        wanted.splice(i, 1);
      }
    }
    missing += wanted.length;
    console.log(
      `p.${page.page}: ${found.length} service matches, ${page.graphs.reduce((a, g) => a + g.edges.length, 0)} candidate connections, missing: ${wanted.join(', ') || '-'}`,
    );
  }
  console.log({ matched, extra, missing });
  if (extra || missing || result.pages.length !== expected.size) process.exitCode = 1;
} finally {
  await doc.loadingTask.destroy();
  await terminateOcr();
}
