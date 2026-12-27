#!/usr/bin/env node
/**
 * Deterministic synthetic AWS architecture diagram generator.
 *
 * Outputs draw.io / PDF / PNG / JPEG diagrams and a truth.json per split.
 * Icons are synthesized from the numeric descriptors in
 * rust/models/service-icons.json; they are not AWS artwork.
 *
 * Usage:
 *   node bench/aws/generate.mjs --out /tmp/aws-bench [--per-category 20] [--seed 20261227]
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createCanvas, GlobalFonts } from '@napi-rs/canvas';
import zlib from 'node:zlib';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '..', '..');
const catalog = JSON.parse(fs.readFileSync(path.join(repo, 'rust/models/service-icons.json'), 'utf8'));
const iconByName = new Map();
for (const [name, color, code] of catalog) {
  if (!iconByName.has(name)) iconByName.set(name, { color, code });
}
const JP_FONT_PATH = '/usr/share/fonts/noto/NotoSansCJK-Regular.ttc';
let jpFont = 'sans-serif';
try {
  if (fs.existsSync(JP_FONT_PATH)) {
    GlobalFonts.registerFromPath(JP_FONT_PATH, 'NotoSansCJK');
    jpFont = 'NotoSansCJK';
  }
} catch {}

const SERVICE = {
  lambda: 'AWS Lambda',
  api: 'Amazon API Gateway',
  dynamodb: 'Amazon DynamoDB',
  s3: 'Amazon Simple Storage Service',
  ec2: 'Amazon EC2',
  rds: 'Amazon RDS',
  cloudfront: 'Amazon CloudFront',
  route53: 'Amazon Route 53',
  cognito: 'Amazon Cognito',
  elasticache: 'Amazon ElastiCache',
  eventbridge: 'Amazon EventBridge',
  cloudwatch: 'Amazon CloudWatch',
  ecs: 'Amazon Elastic Container Service',
  eks: 'Amazon Elastic Kubernetes Service',
  ecr: 'Amazon Elastic Container Registry',
  sqs: 'Amazon Simple Queue Service',
  sns: 'Amazon Simple Notification Service',
  elb: 'Elastic Load Balancing',
  redshift: 'Amazon Redshift',
  glue: 'AWS Glue',
  athena: 'Amazon Athena',
  kinesis: 'Amazon Kinesis',
  sagemaker: 'Amazon SageMaker',
  directconnect: 'AWS Direct Connect',
  transit: 'AWS Transit Gateway',
  kms: 'AWS Key Management Service',
  iam: 'AWS Identity and Access Management',
  secrets: 'AWS Secrets Manager',
  waf: 'AWS WAF',
  cloudformation: 'AWS CloudFormation',
};

// ---------------------------------------------------------------------------
// Deterministic RNG
// ---------------------------------------------------------------------------
function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// ---------------------------------------------------------------------------
// Synthetic icon tiles (48x48) from numeric descriptors
// ---------------------------------------------------------------------------
const tileCache = new Map();
const jpegCache = new Map();
function iconTile(service) {
  if (tileCache.has(service)) return tileCache.get(service);
  const entry = iconByName.get(service);
  if (!entry) throw new Error(`no icon descriptor for ${service}`);
  const bytes = Buffer.from(entry.code, 'base64');
  const vec = [...bytes].map((b) => (b > 127 ? b - 256 : b));
  const S = 4;
  const N = 48;
  const canvas = createCanvas(N, N);
  const ctx = canvas.getContext('2d');
  const img = ctx.createImageData(N, N);
  const set = (x, y, r, g, b) => {
    const p = (y * N + x) * 4;
    img.data[p] = r;
    img.data[p + 1] = g;
    img.data[p + 2] = b;
    img.data[p + 3] = 255;
  };
  const chroma = 70;
  const hi = 1 - chroma / 155;
  for (let cy = 0; cy < 12; cy++) {
    for (let cx = 0; cx < 12; cx++) {
      const v = vec[cy * 12 + cx];
      const f = Math.max(0, Math.min(1, (v + 128) / 255));
      const fracBg = f <= hi ? 1 : (1 - f) / (1 - hi);
      const nBg = Math.max(1, Math.round(fracBg * S * S));
      for (let py = 0; py < S; py++) {
        for (let px = 0; px < S; px++) {
          const idx = py * S + px;
          const x = cx * S + px;
          const y = cy * S + py;
          if (idx < nBg) {
            const lo = f <= hi ? Math.round((180 * f) / hi) : 180;
            set(x, y, lo + chroma, lo + 30, lo);
          } else {
            set(x, y, 180, 180, 180);
          }
        }
      }
    }
  }
  ctx.putImageData(img, 0, 0);
  tileCache.set(service, canvas);
  return canvas;
}
function iconRgb(service) {
  if (jpegCache.has(service)) return jpegCache.get(service);
  const canvas = iconTile(service);
  const rgba = canvas.getContext('2d').getImageData(0, 0, 48, 48).data;
  const rgb = Buffer.alloc(48 * 48 * 3);
  for (let i = 0, j = 0; i < rgba.length; i += 4) {
    rgb[j++] = rgba[i];
    rgb[j++] = rgba[i + 1];
    rgb[j++] = rgba[i + 2];
  }
  const deflated = zlib.deflateSync(rgb);
  jpegCache.set(service, deflated);
  return deflated;
}

// ---------------------------------------------------------------------------
// Diagram helpers
// ---------------------------------------------------------------------------
const NODE = 48;
function node(id, service, label, x, y, parent = null) {
  return { id, service, label, bbox: [x, y, x + NODE, y + NODE], parent };
}
function group(id, type, label, x, y, w, h, parent = null) {
  return { id, type, label, bbox: [x, y, x + w, y + h], parent };
}
function edge(source, target, label = '', direction = 'forward', dashed = false) {
  return { source, target, label, direction, dashed };
}
function borderPoint(box, toward) {
  const [l, t, r, b] = box;
  const cx = (l + r) / 2;
  const cy = (t + b) / 2;
  const dx = toward[0] - cx;
  const dy = toward[1] - cy;
  if (!dx && !dy) return [cx, cy];
  const hw = (r - l) / 2;
  const hh = (b - t) / 2;
  const scale = 1 / Math.max(Math.abs(dx) / hw, Math.abs(dy) / hh);
  return [cx + dx * scale, cy + dy * scale];
}
function center(box) {
  return [(box[0] + box[2]) / 2, (box[1] + box[3]) / 2];
}
function edgeGeometry(spec, e) {
  const byId = new Map([...spec.nodes, ...spec.groups].map((n) => [n.id, n]));
  const a = byId.get(e.source);
  const b = byId.get(e.target);
  if (!a || !b) return null;
  const ac = center(a.bbox);
  const bc = center(b.bbox);
  return { p1: borderPoint(a.bbox, bc), p2: borderPoint(b.bbox, ac), ac, bc, a: a.bbox, b: b.bbox };
}
function orthoPath(spec, e, edgeIndex = 0) {
  const byId = new Map([...spec.nodes, ...spec.groups].map((n) => [n.id, n]));
  const a = byId.get(e.source);
  const b = byId.get(e.target);
  if (!a || !b) return null;
  const ac = center(a.bbox);
  const bc = center(b.bbox);
  const dx = bc[0] - ac[0];
  const dy = bc[1] - ac[1];
  const offA = ((edgeIndex % 3) - 1) * 9;
  const offB = (((edgeIndex + 1) % 3) - 1) * 9;
  const labelOnLongest = (points) => {
    let best = 0;
    let bestLen = -1;
    for (let i = 0; i + 1 < points.length; i++) {
      const len = Math.hypot(points[i + 1][0] - points[i][0], points[i + 1][1] - points[i][1]);
      if (len > bestLen) {
        bestLen = len;
        best = i;
      }
    }
    const p = points[best];
    const q = points[best + 1];
    const mx = (p[0] + q[0]) / 2;
    const my = (p[1] + q[1]) / 2;
    if (Math.abs(q[0] - p[0]) >= Math.abs(q[1] - p[1])) {
      return [mx, my - 12];
    }
    return [mx + 8, my];
  };
  if (Math.abs(dy) < 16) {
    const dir = dx >= 0 ? 1 : -1;
    const p1 = [dir > 0 ? a.bbox[2] : a.bbox[0], ac[1] + offA];
    const p2 = [dir > 0 ? b.bbox[0] : b.bbox[2], bc[1] + offB];
    const points = [p1, p2];
    return { points, labelAt: labelOnLongest(points) };
  }
  if (Math.abs(dx) < 16) {
    const dir = dy >= 0 ? 1 : -1;
    const p1 = [ac[0] + offA, dir > 0 ? a.bbox[3] : a.bbox[1]];
    const p2 = [bc[0] + offB, dir > 0 ? b.bbox[1] : b.bbox[3]];
    const points = [p1, p2];
    return { points, labelAt: labelOnLongest(points) };
  }
  const dir = dx >= 0 ? 1 : -1;
  const p1 = [dir > 0 ? a.bbox[2] : a.bbox[0], ac[1] + offA];
  const p2 = [dir > 0 ? b.bbox[0] : b.bbox[2], bc[1] + offB];
  const frac = [0.35, 0.5, 0.65, 0.42, 0.58][edgeIndex % 5];
  const midX = p1[0] + (p2[0] - p1[0]) * frac;
  const points = [p1, [midX, p1[1]], [midX, p2[1]], p2];
  return { points, labelAt: labelOnLongest(points) };
}

// ---------------------------------------------------------------------------
// Category specs
// ---------------------------------------------------------------------------
function baseSpec(category, idx, format) {
  return { id: `${category}_${String(idx).padStart(4, '0')}`, category, format, width: 960, height: 640, groups: [], nodes: [], edges: [] };
}

function buildBasic(idx, format, r) {
  const spec = baseSpec('basic', idx, format);
  const pool = [SERVICE.api, SERVICE.lambda, SERVICE.dynamodb, SERVICE.s3, SERVICE.sqs, SERVICE.rds, SERVICE.cloudwatch, SERVICE.cognito];
  const count = 3 + (idx % 2);
  const chosen = [];
  for (let i = 0; i < count; i++) chosen.push(pool[(idx * 3 + i * 2) % pool.length]);
  for (let i = 0; i < count; i++) {
    spec.nodes.push(node(`n${i + 1}`, chosen[i], `Service ${i + 1}`, 140 + i * 220, 260 + (i % 2) * 40));
  }
  for (let i = 0; i + 1 < count; i++) spec.edges.push(edge(`n${i + 1}`, `n${i + 2}`, i % 2 ? 'Events' : 'HTTPS', 'forward', i === 1));
  return spec;
}

function buildServerless(idx, format) {
  const spec = baseSpec('serverless', idx, format);
  spec.nodes = [
    node('n1', SERVICE.api, 'Public API', 100, 270),
    node('n2', SERVICE.lambda, 'Handler', 330, 270),
    node('n3', SERVICE.dynamodb, 'Orders', 600, 160),
    node('n4', SERVICE.s3, 'Receipts', 600, 380),
    node('n5', SERVICE.sqs, 'Queue', 330, 460),
  ];
  spec.edges = [
    edge('n1', 'n2', 'HTTPS', 'forward', false),
    edge('n2', 'n3', 'Read/Write', 'forward', false),
    edge('n2', 'n4', 'PutObject', 'forward', false),
    edge('n2', 'n5', 'SendMessage', 'forward', true),
  ];
  if (idx % 3 === 0) {
    spec.nodes.push(node('n6', SERVICE.cloudwatch, 'Logs', 820, 270));
    spec.edges.push(edge('n2', 'n6', 'Logs', 'forward', true));
  }
  return spec;
}

function buildVpc(idx, format) {
  const spec = baseSpec('vpc_network', idx, format);
  spec.groups = [
    group('g_cloud', 'AWS Cloud', 'AWS Cloud', 20, 20, 920, 600),
    group('g_vpc', 'VPC', 'VPC', 60, 90, 840, 490, 'g_cloud'),
    group('g_pub', 'Public Subnet', 'Public Subnet', 90, 140, 360, 400, 'g_vpc'),
    group('g_priv', 'Private Subnet', 'Private Subnet', 510, 140, 360, 400, 'g_vpc'),
  ];
  spec.nodes = [
    node('n1', SERVICE.cloudfront, 'Edge', 440, 32, 'g_cloud'),
    node('n2', SERVICE.elb, 'Load Balancer', 200, 280, 'g_pub'),
    node('n3', SERVICE.ec2, 'App Server', 630, 220, 'g_priv'),
    node('n4', SERVICE.rds, 'Database', 630, 400, 'g_priv'),
  ];
  spec.edges = [
    edge('n1', 'n2', 'HTTPS', 'forward', false),
    edge('n2', 'n3', 'HTTP', 'forward', false),
    edge('n3', 'n4', 'TCP 5432', 'forward', false),
  ];
  return spec;
}

function buildMultiAz(idx, format) {
  const spec = baseSpec('multi_az', idx, format);
  spec.groups = [
    group('g_cloud', 'AWS Cloud', 'AWS Cloud', 20, 20, 920, 600),
    group('g_region', 'Region', 'Region', 50, 70, 860, 520, 'g_cloud'),
    group('g_vpc', 'VPC', 'VPC', 80, 120, 800, 440, 'g_region'),
    group('g_az1', 'Availability Zone', 'AZ 1', 100, 160, 350, 370, 'g_vpc'),
    group('g_az2', 'Availability Zone', 'AZ 2', 490, 160, 350, 370, 'g_vpc'),
  ];
  spec.nodes = [
    node('n1', SERVICE.elb, 'ALB', 456, 132, 'g_vpc'),
    node('n2', SERVICE.ec2, 'App 1', 190, 250, 'g_az1'),
    node('n3', SERVICE.ec2, 'App 2', 570, 250, 'g_az2'),
    node('n4', SERVICE.rds, 'DB 1', 190, 420, 'g_az1'),
    node('n5', SERVICE.rds, 'DB 2', 570, 420, 'g_az2'),
  ];
  spec.edges = [
    edge('n1', 'n2', 'HTTP', 'forward', false),
    edge('n1', 'n3', 'HTTP', 'forward', false),
    edge('n2', 'n4', 'TCP', 'forward', false),
    edge('n3', 'n5', 'TCP', 'forward', false),
  ];
  return spec;
}

function buildContainers(idx, format) {
  const spec = baseSpec('containers', idx, format);
  spec.nodes = [
    node('n1', SERVICE.elb, 'Ingress', 100, 260),
    node('n2', SERVICE.ecs, 'ECS Service', 330, 180),
    node('n3', SERVICE.eks, 'EKS Cluster', 330, 380),
    node('n4', SERVICE.ecr, 'Image Registry', 100, 470),
    node('n5', SERVICE.rds, 'Database', 620, 280),
    node('n6', SERVICE.s3, 'Assets', 820, 420),
  ];
  spec.edges = [
    edge('n1', 'n2', 'HTTP', 'forward', false),
    edge('n1', 'n3', 'gRPC', 'forward', false),
    edge('n4', 'n2', 'Pull', 'forward', true),
    edge('n4', 'n3', 'Pull', 'forward', true),
    edge('n2', 'n5', 'SQL', 'forward', false),
    edge('n2', 'n6', 'GetObject', 'forward', false),
  ];
  return spec;
}

function buildData(idx, format) {
  const spec = baseSpec('data_analytics', idx, format);
  spec.nodes = [
    node('n1', SERVICE.kinesis, 'Ingest', 100, 260),
    node('n2', SERVICE.s3, 'Data Lake', 330, 160),
    node('n3', SERVICE.glue, 'ETL', 330, 380),
    node('n4', SERVICE.athena, 'Query', 580, 260),
    node('n5', SERVICE.redshift, 'Warehouse', 790, 180),
    node('n6', SERVICE.sagemaker, 'Training', 580, 440),
  ];
  spec.edges = [
    edge('n1', 'n2', 'Stream', 'forward', false),
    edge('n2', 'n3', 'Crawl', 'forward', false),
    edge('n3', 'n4', 'Catalog', 'forward', false),
    edge('n4', 'n5', 'SQL', 'forward', false),
    edge('n2', 'n6', 'Dataset', 'forward', true),
  ];
  return spec;
}

function buildHybrid(idx, format) {
  const spec = baseSpec('hybrid', idx, format);
  spec.groups = [
    group('g_onprem', 'On-premises', 'On-premises', 30, 190, 250, 300),
    group('g_cloud', 'AWS Cloud', 'AWS Cloud', 340, 40, 590, 540),
    group('g_vpc', 'VPC', 'VPC', 540, 140, 360, 380, 'g_cloud'),
  ];
  spec.nodes = [
    node('n1', SERVICE.ec2, 'Local Server', 110, 280, 'g_onprem'),
    node('n2', SERVICE.directconnect, 'Direct Connect', 380, 280, 'g_cloud'),
    node('n3', SERVICE.transit, 'Transit Gateway', 380, 430, 'g_cloud'),
    node('n4', SERVICE.ec2, 'Cloud App', 630, 230, 'g_vpc'),
    node('n5', SERVICE.rds, 'Cloud DB', 630, 400, 'g_vpc'),
    node('n6', SERVICE.route53, 'DNS', 780, 80, 'g_cloud'),
  ];
  spec.edges = [
    edge('n1', 'n2', 'VPN', 'forward', false),
    edge('n2', 'n3', 'BGP', 'forward', false),
    edge('n3', 'n4', 'VPC', 'forward', false),
    edge('n4', 'n5', 'SQL', 'forward', false),
    edge('n6', 'n4', 'Resolve', 'forward', true),
  ];
  return spec;
}

function buildJapanese(idx, format) {
  const spec = baseSpec('japanese_labels', idx, format);
  spec.nodes = [
    node('n1', SERVICE.api, '受付API', 110, 260),
    node('n2', SERVICE.lambda, '注文処理', 350, 260),
    node('n3', SERVICE.dynamodb, '注文DB', 610, 160),
    node('n4', SERVICE.s3, '画像保存', 610, 380),
    node('n5', SERVICE.sqs, '通知キュー', 350, 460),
    node('n6', SERVICE.cloudwatch, '監視ログ', 830, 270),
  ];
  spec.edges = [
    edge('n1', 'n2', 'HTTPS', 'forward', false),
    edge('n2', 'n3', '登録', 'forward', false),
    edge('n2', 'n4', '保存', 'forward', false),
    edge('n2', 'n5', '通知', 'forward', true),
    edge('n2', 'n6', '記録', 'forward', true),
  ];
  return spec;
}

function buildDenseArrows(idx, format) {
  const spec = baseSpec('dense_arrows', idx, format);
  const services = [SERVICE.api, SERVICE.lambda, SERVICE.dynamodb, SERVICE.sqs, SERVICE.sns, SERVICE.s3, SERVICE.cloudwatch, SERVICE.rds, SERVICE.eventbridge];
  for (let i = 0; i < 6; i++) {
    const col = i % 3;
    const row = Math.floor(i / 3);
    spec.nodes.push(node(`n${i + 1}`, services[(idx + i) % services.length], `Node ${i + 1}`, 170 + col * 280, 180 + row * 240));
  }
  const dirs = ['forward', 'reverse', 'both', 'none'];
  const pairs = [
    [1, 2], [2, 3], [1, 4], [2, 5], [3, 6], [4, 5], [5, 6], [1, 6], [2, 4], [3, 5],
  ];
  for (let i = 0; i < pairs.length; i++) {
    const [a, b] = pairs[i];
    spec.edges.push(edge(`n${a}`, `n${b}`, i % 3 === 0 ? `Flow ${i + 1}` : '', dirs[(idx + i) % dirs.length], (idx + i) % 4 === 0));
  }
  return spec;
}

function buildNonofficial(idx, format) {
  const spec = baseSpec('nonofficial', idx, format);
  const variants = [
    ['api_gateway', 'Amazon API Gateway'],
    ['application_load_balancer', 'Application Load Balancer'],
    ['ec2', 'Amazon EC2'],
    ['lambda', 'AWS Lambda'],
    ['dynamodb', 'Amazon DynamoDB'],
    ['rds', 'Amazon RDS'],
    ['s3', 'Amazon S3'],
    ['sqs', 'Amazon SQS'],
    ['sns', 'Amazon SNS'],
    ['cognito', 'Amazon Cognito'],
  ];
  const picks = [];
  for (let i = 0; i < 5; i++) picks.push(variants[(idx * 2 + i) % variants.length]);
  picks.forEach(([key, name], i) => {
    spec.nodes.push({ ...node(`n${i + 1}`, name, `Variant ${i + 1}`, 120 + i * 170, 260), stencil: key });
  });
  for (let i = 0; i + 1 < picks.length; i++) spec.edges.push(edge(`n${i + 1}`, `n${i + 2}`, i % 2 ? 'Event' : 'HTTPS', 'forward', i === 2));
  return spec;
}

function buildLargeDense(idx, format) {
  const spec = baseSpec('large_dense', idx, format);
  spec.groups = [
    group('g_cloud', 'AWS Cloud', 'AWS Cloud', 20, 20, 920, 600),
    group('g_vpc', 'VPC', 'VPC', 60, 90, 840, 490, 'g_cloud'),
    group('g_pub', 'Public Subnet', 'Public Subnet', 90, 140, 360, 400, 'g_vpc'),
    group('g_priv', 'Private Subnet', 'Private Subnet', 510, 140, 360, 400, 'g_vpc'),
  ];
  const pub = [SERVICE.elb, SERVICE.api, SERVICE.cloudfront, SERVICE.route53, SERVICE.waf, SERVICE.cognito];
  const priv = [SERVICE.ec2, SERVICE.ecs, SERVICE.rds, SERVICE.dynamodb, SERVICE.s3, SERVICE.sqs];
  for (let i = 0; i < 6; i++) {
    const col = i % 2;
    const row = Math.floor(i / 2);
    spec.nodes.push(node(`n${i + 1}`, pub[i], `Public ${i + 1}`, 130 + col * 170, 190 + row * 120, 'g_pub'));
    spec.nodes.push(node(`n${i + 7}`, priv[i], `Private ${i + 1}`, 550 + col * 170, 190 + row * 120, 'g_priv'));
  }
  const links = [
    [1, 7], [2, 8], [3, 9], [4, 10], [5, 11], [6, 12], [7, 8], [8, 9], [9, 10], [10, 11], [11, 12], [7, 12], [2, 7], [3, 8], [4, 11], [1, 12],
  ];
  for (let i = 0; i < links.length; i++) {
    const [a, b] = links[i];
    spec.edges.push(edge(`n${a}`, `n${b}`, i % 4 === 0 ? `Link ${i + 1}` : '', ['forward', 'forward', 'reverse', 'both'][i % 4], i % 5 === 0));
  }
  return spec;
}

function buildNegative(idx, format) {
  const spec = baseSpec('negative', idx, format);
  spec.negative = true;
  if (idx % 2 === 0) {
    spec.nodes = [
      { ...node('n1', '', 'Start', 120, 260), generic: true },
      { ...node('n2', '', 'Validate', 340, 260), generic: true },
      { ...node('n3', '', 'Process', 560, 260), generic: true },
      { ...node('n4', '', 'End', 780, 260), generic: true },
    ];
    spec.edges = [
      edge('n1', 'n2', '', 'forward', false),
      edge('n2', 'n3', '', 'forward', false),
      edge('n3', 'n4', '', 'forward', false),
    ];
  } else {
    spec.nodes = [
      { ...node('n1', '', 'Input', 140, 200), generic: true },
      { ...node('n2', '', 'Transform', 380, 200), generic: true },
      { ...node('n3', '', 'Store', 620, 200), generic: true },
      { ...node('n4', '', 'Report', 380, 420), generic: true },
    ];
    spec.edges = [
      edge('n1', 'n2', '', 'forward', false),
      edge('n2', 'n3', '', 'forward', false),
      edge('n2', 'n4', '', 'forward', true),
    ];
  }
  return spec;
}

const BUILDERS = {
  basic: buildBasic,
  serverless: buildServerless,
  vpc_network: buildVpc,
  multi_az: buildMultiAz,
  containers: buildContainers,
  data_analytics: buildData,
  hybrid: buildHybrid,
  japanese_labels: buildJapanese,
  dense_arrows: buildDenseArrows,
  nonofficial: buildNonofficial,
  large_dense: buildLargeDense,
  negative: buildNegative,
};

function formatFor(category, idx) {
  if (category === 'nonofficial') return 'drawio';
  if (category === 'japanese_labels') return ['drawio', 'png', 'jpeg'][idx % 3];
  if (category === 'negative') return ['pdf', 'drawio', 'png'][idx % 3];
  return ['drawio', 'pdf', 'drawio', 'pdf', 'drawio', 'pdf', 'png', 'pdf', 'drawio', 'jpeg'][idx % 10];
}

// ---------------------------------------------------------------------------
// draw.io renderer
// ---------------------------------------------------------------------------
function xmlEscape(s) {
  return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
function drawioKey(service) {
  return service.replace(/^(Amazon|AWS)\s+/, '').replace(/\s+/g, '_');
}
const GROUP_STENCIL = {
  'AWS Cloud': 'group_aws_cloud',
  Region: 'group_region',
  VPC: 'group_vpc2',
  'Availability Zone': 'group_availability_zone',
  'Public Subnet': 'group_public_subnet',
  'Private Subnet': 'group_private_subnet',
  'Security Group': 'group_security_group',
  'AWS Account': 'group_account',
  'On-premises': 'group_on_premise',
};
function renderDrawio(spec) {
  const cells = ['<mxCell id="0"/>', '<mxCell id="1" parent="0"/>'];
  for (const g of spec.groups) {
    const [l, t, r, b] = g.bbox;
    const stencil = GROUP_STENCIL[g.type] || 'group_vpc2';
    const style = `grIcon=mxgraph.aws4.${stencil};strokeColor=#5b7fa8;fillColor=none;dashed=1;`;
    cells.push(
      `<mxCell id="${g.id}" value="${xmlEscape(g.label)}" style="${style}" vertex="1" parent="1"><mxGeometry x="${l}" y="${t}" width="${r - l}" height="${b - t}" as="geometry"/></mxCell>`,
    );
  }
  for (const n of spec.nodes) {
    const [l, t, r, b] = n.bbox;
    const style = n.generic ? 'shape=rectangle;strokeColor=#333333;fillColor=#ffffff;' : `shape=mxgraph.aws4.${n.stencil || drawioKey(n.service)};`;
    cells.push(
      `<mxCell id="${n.id}" value="${xmlEscape(n.label)}" style="${style}" vertex="1" parent="1"><mxGeometry x="${l}" y="${t}" width="${r - l}" height="${b - t}" as="geometry"/></mxCell>`,
    );
  }
  spec.edges.forEach((e, i) => {
    const start = e.direction === 'reverse' || e.direction === 'both' ? 'block' : 'none';
    const end = e.direction === 'forward' || e.direction === 'both' ? 'block' : 'none';
    const style = `endArrow=${end};startArrow=${start};dashed=${e.dashed ? 1 : 0};strokeColor=#333333;`;
    cells.push(
      `<mxCell id="e${i + 1}" value="${xmlEscape(e.label)}" style="${style}" edge="1" parent="1" source="${e.source}" target="${e.target}"><mxGeometry relative="1" as="geometry"/></mxCell>`,
    );
  });
  return `<mxGraphModel><root>${cells.join('')}</root></mxGraphModel>`;
}

// ---------------------------------------------------------------------------
// PDF renderer
// ---------------------------------------------------------------------------
function pdfEscape(s) {
  return String(s).replace(/\\/g, '\\\\').replace(/\(/g, '\\(').replace(/\)/g, '\\)');
}
function renderPdf(spec) {
  const { width, height } = spec;
  const Y = (y) => height - y;
  const ops = [];
  const images = [];
  const colors = {
    frame: '0.23 0.35 0.52',
    node: '0.20 0.25 0.32',
    edge: '0.22 0.26 0.32',
  };
  // Groups (frames) and labels
  for (const g of spec.groups) {
    const [l, t, r, b] = g.bbox;
    ops.push(`q ${colors.frame} RG 1.2 w [5 3] 0 d ${l} ${Y(b)} ${r - l} ${b - t} re S Q`);
    ops.push(`BT /F1 12 Tf 0.15 0.22 0.35 rg 1 0 0 1 ${l + 6} ${Y(t + 16)} Tm (${pdfEscape(g.label)}) Tj ET`);
  }
  // Edges
  for (const e of spec.edges) {
    const geo = edgeGeometry(spec, e);
    if (!geo) continue;
    const { p1, p2 } = geo;
    const dash = e.dashed ? '[5 3] 0 d' : '[] 0 d';
    ops.push(`q ${dash} ${colors.edge} RG 1.2 w ${p1[0]} ${Y(p1[1])} m ${p2[0]} ${Y(p2[1])} l S Q`);
    const dx = p2[0] - p1[0];
    const dy = p2[1] - p1[1];
    const len = Math.hypot(dx, dy) || 1;
    const ux = dx / len;
    const uy = dy / len;
    const arrow = (tip, ux, uy) => {
      const bx = tip[0] - ux * 9;
      const by = tip[1] - uy * 9;
      const px = -uy * 4.5;
      const py = ux * 4.5;
      ops.push(
        `q 0.18 0.22 0.28 rg ${tip[0]} ${Y(tip[1])} m ${bx + px} ${Y(by + py)} l ${bx - px} ${Y(by - py)} l h f Q`,
      );
    };
    if (e.direction === 'forward' || e.direction === 'both') arrow(p2, ux, uy);
    if (e.direction === 'reverse' || e.direction === 'both') arrow(p1, -ux, -uy);
    if (e.label) {
      const mx = (p1[0] + p2[0]) / 2;
      const my = (p1[1] + p2[1]) / 2 - 6;
      ops.push(`BT /F1 10 Tf 0.1 0.1 0.1 rg 1 0 0 1 ${mx - e.label.length * 2.5} ${Y(my)} Tm (${pdfEscape(e.label)}) Tj ET`);
    }
  }
  // Nodes
  for (const n of spec.nodes) {
    const [l, t, r, b] = n.bbox;
    if (n.generic) {
      ops.push(`q ${colors.node} RG 1 w 1 1 1 rg ${l} ${Y(b)} ${r - l} ${b - t} re B Q`);
      ops.push(`BT /F1 10 Tf 0.1 0.1 0.1 rg 1 0 0 1 ${l + 4} ${Y(t + 28)} Tm (${pdfEscape(n.label)}) Tj ET`);
    } else {
      const data = iconRgb(n.service);
      const name = `Im${images.length + 1}`;
      images.push({ name, width: 48, height: 48, data });
      ops.push(`q ${r - l} 0 0 ${b - t} ${l} ${Y(b)} cm /${name} Do Q`);
      ops.push(`BT /F1 11 Tf 0.1 0.1 0.1 rg 1 0 0 1 ${l - 4} ${Y(b + 13)} Tm (${pdfEscape(n.label)}) Tj ET`);
    }
  }
  const content = ops.join('\n');
  const objects = [];
  const add = (body) => {
    objects.push(body);
    return objects.length;
  };
  const catalogId = add(null);
  const pagesId = add(null);
  const pageId = add(null);
  const fontId = add('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
  const contentId = add(Buffer.concat([Buffer.from(`<< /Length ${Buffer.byteLength(content, 'latin1')} >>\nstream\n`, 'latin1'), Buffer.from(content, 'latin1'), Buffer.from('\nendstream', 'latin1')]));
  const imageIds = images.map((img) =>
    add(
      Buffer.concat([
        Buffer.from(
          `<< /Type /XObject /Subtype /Image /Width ${img.width} /Height ${img.height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length ${img.data.length} >>\nstream\n`,
          'latin1',
        ),
        img.data,
        Buffer.from('\nendstream', 'latin1'),
      ]),
    ),
  );
  const xobject = images.length ? ` /XObject << ${images.map((img, i) => `/${img.name} ${imageIds[i]} 0 R`).join(' ')} >>` : '';
  objects[catalogId - 1] = `<< /Type /Catalog /Pages ${pagesId} 0 R >>`;
  objects[pagesId - 1] = `<< /Type /Pages /Kids [${pageId} 0 R] /Count 1 >>`;
  objects[pageId - 1] = `<< /Type /Page /Parent ${pagesId} 0 R /MediaBox [0 0 ${width} ${height}] /Resources << /Font << /F1 ${fontId} 0 R >>${xobject} >> /Contents ${contentId} 0 R >>`;
  let out = Buffer.from('%PDF-1.4\n', 'latin1');
  const offsets = [];
  objects.forEach((body, i) => {
    offsets.push(out.length);
    out = Buffer.concat([out, Buffer.from(`${i + 1} 0 obj\n`, 'latin1'), typeof body === 'string' ? Buffer.from(body, 'latin1') : body, Buffer.from('\nendobj\n', 'latin1')]);
  });
  const xref = out.length;
  const xrefLines = [`xref`, `0 ${objects.length + 1}`, '0000000000 65535 f '];
  for (const off of offsets) xrefLines.push(`${String(off).padStart(10, '0')} 00000 n `);
  out = Buffer.concat([
    out,
    Buffer.from(`${xrefLines.join('\n')}\ntrailer\n<< /Size ${objects.length + 1} /Root ${catalogId} 0 R >>\nstartxref\n${xref}\n%%EOF\n`, 'latin1'),
  ]);
  return out;
}

// ---------------------------------------------------------------------------
// Raster renderer (PNG/JPEG)
// ---------------------------------------------------------------------------
function renderRaster(spec) {
  const canvas = createCanvas(spec.width, spec.height);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, spec.width, spec.height);
  const japanese = spec.category === 'japanese_labels';
  const font = (size) => `${size}px ${japanese ? jpFont : 'sans-serif'}`;
  // Groups
  for (const g of spec.groups) {
    const [l, t, r, b] = g.bbox;
    ctx.save();
    ctx.strokeStyle = '#2f6fed';
    ctx.lineWidth = 1.6;
    ctx.setLineDash([6, 4]);
    ctx.strokeRect(l, t, r - l, b - t);
    ctx.restore();
    ctx.fillStyle = '#263c5c';
    ctx.font = font(13);
    ctx.fillText(g.label, l + 6, t + 16);
  }
  // Edges (orthogonal connectors keep the raster path detectable)
  for (let edgeIndex = 0; edgeIndex < spec.edges.length; edgeIndex++) {
    const e = spec.edges[edgeIndex];
    const path = orthoPath(spec, e, edgeIndex);
    if (!path) continue;
    const { points, labelAt } = path;
    ctx.save();
    ctx.strokeStyle = '#1a1a1a';
    ctx.fillStyle = '#1a1a1a';
    ctx.lineWidth = 2;
    ctx.setLineDash(e.dashed ? [7, 5] : []);
    ctx.beginPath();
    ctx.moveTo(points[0][0], points[0][1]);
    for (let i = 1; i < points.length; i++) ctx.lineTo(points[i][0], points[i][1]);
    ctx.stroke();
    ctx.setLineDash([]);
    const arrow = (tip, from) => {
      const dx = tip[0] - from[0];
      const dy = tip[1] - from[1];
      const len = Math.hypot(dx, dy) || 1;
      const ux = dx / len;
      const uy = dy / len;
      const bx = tip[0] - ux * 12;
      const by = tip[1] - uy * 12;
      const px = -uy * 6;
      const py = ux * 6;
      ctx.beginPath();
      ctx.moveTo(tip[0], tip[1]);
      ctx.lineTo(bx + px, by + py);
      ctx.lineTo(bx - px, by - py);
      ctx.closePath();
      ctx.fill();
    };
    const last = points[points.length - 1];
    const prev = points[points.length - 2];
    const first = points[0];
    const next = points[1];
    if (e.direction === 'forward' || e.direction === 'both') arrow(last, prev);
    if (e.direction === 'reverse' || e.direction === 'both') arrow(first, next);
    ctx.restore();
    if (e.label) {
      ctx.font = font(11);
      const mx = labelAt[0];
      const my = labelAt[1];
      const tw = ctx.measureText(e.label).width;
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(mx - 2, my - 10, tw + 4, 13);
      ctx.fillStyle = '#222222';
      ctx.fillText(e.label, mx, my);
    }
  }
  // Nodes
  for (const n of spec.nodes) {
    const [l, t, r, b] = n.bbox;
    if (n.generic) {
      ctx.save();
      ctx.strokeStyle = '#333333';
      ctx.lineWidth = 1;
      ctx.fillStyle = '#ffffff';
      ctx.fillRect(l, t, r - l, b - t);
      ctx.strokeRect(l, t, r - l, b - t);
      ctx.restore();
      ctx.fillStyle = '#111111';
      ctx.font = font(12);
      ctx.fillText(n.label, l + 4, t + 28);
    } else {
      ctx.drawImage(iconTile(n.service), l, t, r - l, b - t);
      ctx.fillStyle = '#111111';
      ctx.font = font(12);
      const metrics = ctx.measureText(n.label);
      const lx = l + (r - l - metrics.width) / 2;
      ctx.fillText(n.label, lx, b + 16);
    }
  }
  return canvas;
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------
function parseArgs() {
  const args = process.argv.slice(2);
  const out = { out: null, perCategory: 50, seed: 20261227 };
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--out') out.out = args[++i];
    else if (args[i] === '--per-category') out.perCategory = Number(args[++i]);
    else if (args[i] === '--seed') out.seed = Number(args[++i]);
    else if (args[i] === '--help' || args[i] === '-h') {
      console.log('Usage: node bench/aws/generate.mjs --out <dir> [--per-category N] [--seed N]');
      process.exit(0);
    }
  }
  if (!out.out) {
    console.error('--out is required');
    process.exit(2);
  }
  return out;
}

function splitFor(idx, total) {
  if (idx < Math.floor(total * 0.6)) return 'dev';
  if (idx < Math.floor(total * 0.8)) return 'validation';
  return 'holdout';
}

function main() {
  const { out, perCategory, seed } = parseArgs();
  const outDir = path.resolve(out);
  const truth = { dev: {}, validation: {}, holdout: {} };
  const categories = Object.keys(BUILDERS);
  let count = 0;
  for (const category of categories) {
    for (let idx = 0; idx < perCategory; idx++) {
      const split = splitFor(idx, perCategory);
      const devEnd = Math.floor(perCategory * 0.6);
      const valEnd = Math.floor(perCategory * 0.8);
      const localIndex = split === 'dev' ? idx : split === 'validation' ? idx - devEnd : idx - valEnd;
      const format = formatFor(category, localIndex);
      const spec = BUILDERS[category](idx, format, rng(seed + idx * 131 + category.length * 17));
      spec.format = format;
      const diagramsDir = path.join(outDir, split, 'diagrams');
      fs.mkdirSync(diagramsDir, { recursive: true });
      const ext = format === 'drawio' ? 'drawio' : format;
      const file = path.join(diagramsDir, `${spec.id}.${ext}`);
      if (format === 'drawio') fs.writeFileSync(file, renderDrawio(spec));
      else if (format === 'pdf') fs.writeFileSync(file, renderPdf(spec));
      else {
        const canvas = renderRaster(spec);
        fs.writeFileSync(file, format === 'png' ? canvas.toBuffer('image/png') : canvas.toBuffer('image/jpeg', 96));
      }
      truth[split][spec.id] = {
        id: spec.id,
        category: spec.category,
        format: spec.format,
        file: `${spec.id}.${ext}`,
        width: spec.width,
        height: spec.height,
        negative: !!spec.negative,
        groups: spec.groups,
        nodes: spec.nodes.map((n) => ({ id: n.id, service: n.service, label: n.label, bbox: n.bbox, parent: n.parent })),
        edges: spec.edges,
      };
      count++;
    }
  }
  for (const split of Object.keys(truth)) {
    const dir = path.join(outDir, split);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'truth.json'), JSON.stringify(truth[split], null, 2) + '\n');
    console.log(`${split}: ${Object.keys(truth[split]).length} diagrams`);
  }
  console.log(`generated ${count} diagrams in ${outDir}`);
}

main();
