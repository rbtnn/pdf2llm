/** draw.io 編集データを解析する。座標や AWS の慣例から接続を補わない。 */
const LIMIT = 16 * 1024 * 1024;
const aws = new Map(
  Object.entries({
    ec2: 'Amazon EC2',
    ec2_instance: 'EC2 Instance',
    ec2_auto_scaling: 'EC2 Auto Scaling',
    lambda: 'AWS Lambda',
    lambda_function: 'Lambda Function',
    s3: 'Amazon S3',
    s3_bucket: 'S3 Bucket',
    rds: 'Amazon RDS',
    aurora: 'Amazon Aurora',
    dynamodb: 'Amazon DynamoDB',
    elasticache: 'Amazon ElastiCache',
    cloudfront: 'Amazon CloudFront',
    route_53: 'Amazon Route 53',
    route53: 'Amazon Route 53',
    api_gateway: 'Amazon API Gateway',
    application_load_balancer: 'Application Load Balancer',
    network_load_balancer: 'Network Load Balancer',
    elastic_load_balancing: 'Elastic Load Balancing',
    nat_gateway: 'NAT Gateway',
    internet_gateway: 'Internet Gateway',
    vpc: 'Amazon VPC',
    group_vpc: 'VPC',
    group_public_subnet: 'Public Subnet',
    group_private_subnet: 'Private Subnet',
    group_region: 'Region',
    group_aws_cloud: 'AWS Cloud',
    group_availability_zone: 'Availability Zone',
    group_auto_scaling_group: 'Auto Scaling Group',
    group_security_group: 'Security Group',
    ecs: 'Amazon ECS',
    eks: 'Amazon EKS',
    fargate: 'AWS Fargate',
    sqs: 'Amazon SQS',
    sns: 'Amazon SNS',
    simple_queue_service: 'Amazon SQS',
    simple_notification_service: 'Amazon SNS',
    cloudwatch: 'Amazon CloudWatch',
    step_functions: 'AWS Step Functions',
    eventbridge: 'Amazon EventBridge',
    endpoint: 'VPC Endpoint',
    simple_storage_service: 'Amazon S3',
    elastic_compute_cloud: 'Amazon EC2',
    relational_database_service: 'Amazon RDS',
    identity_and_access_management: 'AWS IAM',
    certificate_manager: 'AWS Certificate Manager',
    dynamodb_table: 'DynamoDB Table',
    simple_storage_service_s3: 'Amazon S3',
    elastic_container_service: 'Amazon ECS',
    elastic_kubernetes_service: 'Amazon EKS',
    elastic_file_system: 'Amazon EFS',
    elastic_block_store: 'Amazon EBS',
    transit_gateway: 'AWS Transit Gateway',
    cognito: 'Amazon Cognito',
    cloudtrail: 'AWS CloudTrail',
    waf: 'AWS WAF',
    key_management_service: 'AWS KMS',
    secrets_manager: 'AWS Secrets Manager',
  }),
);

function xml(text, Parser) {
  if (text.length > LIMIT || /<!DOCTYPE/i.test(text)) throw new Error('未対応の XML サイズまたは DOCTYPE');
  const doc = new Parser().parseFromString(text, 'application/xml');
  if (!doc.documentElement || doc.getElementsByTagName('parsererror').length)
    throw new Error('不正な draw.io XML');
  return doc.documentElement;
}

async function decompress(compressed, format) {
  const stream = new Blob([compressed]).stream().pipeThrough(new DecompressionStream(format));
  const decoder = new TextDecoder();
  let str = '';
  const reader = stream.getReader();
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      str += decoder.decode(value, { stream: true });
      if (str.length > LIMIT) throw new Error('draw.io 展開サイズ超過');
    }
    return str + decoder.decode();
  } finally {
    await reader.cancel();
  }
}

async function inflate(encoded) {
  const compressed = Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0));
  return decodeURIComponent(await decompress(compressed, 'deflate-raw'));
}

// Read only editable diagram metadata, never execute/render imported SVG content.
export async function drawioSource(input, Parser = globalThis.DOMParser, optional = false) {
  const data = input instanceof Uint8Array ? input : new Uint8Array(input);
  const decode = (a) => new TextDecoder().decode(a);
  let text = '';
  if (data[0] === 137 && decode(data.subarray(1, 4)) === 'PNG') {
    const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
    for (let p = 8; p + 12 <= data.length;) {
      const n = view.getUint32(p),
        type = decode(data.subarray(p + 4, p + 8));
      if (p + 12 + n > data.length) throw Error('PNG データが途中で切れています');
      const chunk = data.subarray(p + 8, p + 8 + n);
      if (type === 'tEXt' || type === 'zTXt') {
        const zero = chunk.indexOf(0);
        if (zero > 0 && ['mxGraphModel', 'mxfile'].includes(decode(chunk.subarray(0, zero)))) {
          text =
            type === 'zTXt'
              ? await decompress(chunk.subarray(zero + 2), 'deflate')
              : decode(chunk.subarray(zero + 1));
          break;
        }
      }
      p += 12 + n;
    }
    if (!text && optional) return null;
    if (!text) throw Error('PNG に draw.io 編集データがありません');
  } else {
    text = decode(data).trim();
    if (/<svg\b/i.test(text.slice(0, 1024)) && !/<(?:mxfile|mxGraphModel)\b/.test(text.slice(0, 1024))) {
      const svg = xml(text.replace(/<!DOCTYPE svg[^>]*>/i, ''), Parser);
      text = svg.getAttribute('content') || '';
      if (!text) throw Error('SVG に draw.io 編集データがありません');
    }
  }
  return /^%3c/i.test(text) ? decodeURIComponent(text) : text;
}

function label(value, html) {
  if (html)
    value = value
      .replace(/<[^>]*>/g, ' ')
      .replace(
        /&(nbsp|lt|gt|quot|amp|#39);/g,
        (_, key) => ({ nbsp: ' ', lt: '<', gt: '>', quot: '"', amp: '&', '#39': "'" })[key],
      );
  return value.replace(/\s+/g, ' ').trim();
}

function cellData(cell) {
  const wrapper = cell.parentNode.nodeName === 'root' ? null : cell.parentNode;
  const style = Object.fromEntries(
    (cell.getAttribute('style') || '')
      .split(';')
      .filter(Boolean)
      .map((s) => {
        const i = s.indexOf('=');
        return i === -1 ? [s, '1'] : [s.slice(0, i), s.slice(i + 1)];
      }),
  );
  const value = wrapper?.getAttribute('label') ?? cell.getAttribute('value') ?? '';
  // 図形名や本文に EC2 等が出ても、AWS 固有の名前空間がない限りサービスとして扱わない。
  const icon = [style.resIcon, style.grIcon, style.shape].find((k) => /^mxgraph\.aws\d*\./.test(k)) || '';
  const shape =
    style.shape || ['ellipse', 'rhombus', 'swimlane', 'group', 'text'].find((k) => k in style) || '';
  const geometry = cell.getElementsByTagName('mxGeometry')[0];
  return {
    id: wrapper?.getAttribute('id') || cell.getAttribute('id'),
    parent: cell.getAttribute('parent'),
    hidden: cell.getAttribute('visible') === '0',
    vertex: cell.getAttribute('vertex') === '1',
    edge: cell.getAttribute('edge') === '1',
    source: cell.getAttribute('source'),
    target: cell.getAttribute('target'),
    label: label(value, style.html === '1'),
    shape,
    icon,
    service: icon ? aws.get(icon.split('.').pop()) || '' : '',
    geometry:
      geometry &&
      Object.fromEntries(['x', 'y', 'width', 'height', 'relative'].map((k) => [k, geometry.getAttribute(k)])),
    style,
  };
}

function graph(model, name) {
  if (model.nodeName !== 'mxGraphModel') throw new Error('mxGraphModel がありません');
  const cells = Array.from(model.getElementsByTagName('mxCell'), cellData);
  const byId = new Map(cells.map((c) => [c.id, c]));
  if (byId.size !== cells.length || cells.some((c) => !c.id))
    throw new Error('図形 ID が重複または欠落しています');
  const visible = cells.filter((c) => {
    let depth = 0;
    for (let p = c; p; p = byId.get(p.parent)) {
      if (p.hidden) return false;
      if (++depth > 256) throw new Error('図形の親子関係が循環または深すぎます');
    }
    return true;
  });
  const nodes = [],
    edges = [],
    annotations = new Map();
  for (const c of visible) {
    if (!c.vertex) continue;
    const parent = byId.get(c.parent);
    if (parent?.edge) {
      if (!annotations.has(parent.id)) annotations.set(parent.id, []);
      annotations.get(parent.id).push(c.label);
      continue;
    }
    nodes.push({
      id: c.id,
      label: c.label,
      shape: c.shape,
      icon: c.icon,
      service: c.service,
      parent: parent?.vertex ? parent.id : null,
      layer: !parent?.vertex ? parent?.label : null,
      geometry: c.geometry,
    });
  }
  const ids = new Set(nodes.map((n) => n.id));
  for (const c of visible) {
    if (!c.edge) continue;
    const { startArrow, endArrow, dashed } = c.style;
    const start = !!startArrow && startArrow !== 'none';
    // mxGraph の標準 edge は終点に矢印。明示的な none は無方向として保持する。
    const end = endArrow !== 'none';
    edges.push({
      id: c.id,
      source: c.source,
      target: c.target,
      resolved: ids.has(c.source) && ids.has(c.target),
      dashed: dashed === '1',
      direction: start ? (end ? 'both' : 'reverse') : end ? 'forward' : 'none',
      label: [c.label, ...(annotations.get(c.id) || [])].filter(Boolean).join(' / '),
    });
  }
  return { name, nodes, edges };
}

export async function parseDrawio(text, Parser = globalThis.DOMParser) {
  const root = xml(text, Parser);
  if (root.nodeName === 'mxGraphModel') return [graph(root, 'Diagram 1')];
  if (root.nodeName !== 'mxfile') throw new Error('draw.io ファイルではありません');
  const diagrams = [];
  let total = 0;
  for (const d of Array.from(root.getElementsByTagName('diagram'))) {
    let model = d.getElementsByTagName('mxGraphModel')[0];
    if (!model) {
      const raw = d.textContent.trim();
      const data = raw.startsWith('<') ? raw : await inflate(raw);
      total += data.length;
      if (total > LIMIT) throw new Error('draw.io 展開サイズ超過');
      model = xml(data, Parser);
    }
    diagrams.push(graph(model, d.getAttribute('name') || `Diagram ${diagrams.length + 1}`));
  }
  if (!diagrams.length) throw new Error('draw.io の図がありません');
  return diagrams;
}

// PDF ページと図の番号は同一とは限らない。文書単位の付録として扱う。
export async function embeddedDiagrams(doc, env) {
  const results = [],
    seen = new Set();
  async function add(raw, origin) {
    let text = raw.trim();
    if (/^%3c/i.test(text)) text = decodeURIComponent(text);
    if (!/<(?:mxfile|mxGraphModel)\b/.test(text.slice(0, 1024)) || seen.has(text)) return;
    const diagrams = await parseDrawio(text, env.DOMParser);
    seen.add(text);
    results.push(...diagrams.map((d) => ({ ...d, origin })));
  }
  try {
    const meta = await doc.getMetadata?.();
    if (meta?.info?.Subject) await add(meta.info.Subject, 'PDF Subject');
  } catch (e) {
    env.warn?.(`PDF 件名の解析を省略: ${e.message}`);
  }
  try {
    const files = await doc.getAttachments?.();
    for (const [key, file] of files instanceof Map ? files : Object.entries(files || {})) {
      if (!/\.(drawio(?:\.(?:png|svg))?|xml|mxfile)$/i.test(file.filename || key)) continue;
      try {
        const data = file.content ?? (await doc.getAttachmentContent(key));
        if (data?.length) await add(await drawioSource(data, env.DOMParser), `添付: ${file.filename || key}`);
      } catch (e) {
        env.warn?.(`添付図の解析を省略: ${e.message}`);
      }
    }
  } catch (e) {
    env.warn?.(`PDF 添付の取得を省略: ${e.message}`);
  }
  return results;
}

const md = (value) =>
  String(value || '')
    .replace(/[\r\n]/g, ' ')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/([\\|`])/g, '\\$1');
const mermaid = (value) => value.replace(/[^\p{L}\p{N} ._:/-]/gu, (c) => `#${c.codePointAt(0)};`);
export function diagramMarkdown(d) {
  const ids = new Map(d.nodes.map((n, i) => [n.id, `N${i + 1}`]));
  const lines = [d.kind ? `### ${md(d.name)}（配置・接続は推定）` : `### draw.io: ${md(d.name)}`, ''];
  if (d.kind)
    lines.push('図形の位置・線・アイコンの類似度から復元した候補です。線の欠落や誤認識があります。', '');
  for (const notice of d.warnings || []) lines.push(`> ${md(notice)}`, '');
  if (d.origin) lines.push(`出典: ${md(d.origin)}（編集データ。PDF 表示内容との一致は未検証）`, '');
  lines.push('| ID | ラベル | 図形 / アイコン | 図面上の親 / レイヤー |', '| --- | --- | --- | --- |');
  const flow = ['```mermaid', 'flowchart TD'];
  const children = new Map();
  for (const node of d.nodes) {
    const parent = ids.has(node.parent) ? node.parent : null;
    if (!children.has(parent)) children.set(parent, []);
    children.get(parent).push(node);
  }
  for (const n of d.nodes) {
    const id = ids.get(n.id);
    const score = n.similarity ? `（類似度 ${n.similarity}）` : '';
    lines.push(
      `| ${id} | ${md(n.label)} | ${md(n.service || n.icon || n.shape)}${score} | ${ids.get(n.parent) || md(n.layer)} |`,
    );
  }
  function group(parent, indent) {
    for (const n of children.get(parent) || []) {
      const id = ids.get(n.id);
      const text = [id, n.service || n.icon, n.label].filter(Boolean).join(' ');
      if (children.has(n.id)) {
        flow.push(`${indent}subgraph ${id}["${mermaid(text)}"]`);
        group(n.id, indent + '  ');
        flow.push(`${indent}end`);
      } else flow.push(`${indent}${id}["${mermaid(text)}"]`);
    }
  }
  group(null, '  ');
  if (d.edges.length)
    lines.push('', '接続（矢印は図の表記。通信許可や実際の通信方向を意味するとは限りません）:', '');
  for (const e of d.edges) {
    const a = ids.get(e.source),
      b = ids.get(e.target);
    const arrow = { both: '↔', reverse: '←', forward: '→', none: '―' }[e.direction];
    const type = d.kind === 'raster' ? '画像から推定' : e.dashed ? '破線' : '実線';
    lines.push(`- ${a || '接続先不明'} ${arrow} ${b || '接続先不明'}（${type}）${md(e.label)}`);
    if (!e.resolved) continue;
    const [from, to] = e.direction === 'reverse' ? [b, a] : [a, b];
    const link = e.dashed
      ? { both: '<-.->', none: '-.-' }[e.direction] || '-.->'
      : { both: '<-->', none: '---' }[e.direction] || '-->';
    flow.push(`  ${from} ${link}${e.label ? `|"${mermaid(e.label)}"|` : ''} ${to}`);
  }
  if (d.nodes.length) lines.push('', ...flow, '```');
  return lines.join('\n');
}
