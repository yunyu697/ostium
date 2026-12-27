#!/usr/bin/env node
/* 稿→码一致性闸（第三步地基）
 *
 * 比什么：设计稿 docs/design/v0/v0.css（真源） 与 落地变量
 *        landscape-webui/src/styles/v0-tokens.css + v0-metrics.css 的同一批值。
 * 为什么：换壳时最容易出的错是"稿改了、码没跟"或"码里手改了、稿没跟"，
 *        这类偏差肉眼看单屏截图看不出来，只能靠数值比对。
 * 跑法：node docs/design/v0/tools/parity.mjs   （退出码 0 = 全一致，1 = 有不一致）
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../../..');
const DESIGN = path.join(root, 'docs/design/v0/v0.css');
const TOKENS = path.join(root, 'landscape-webui/src/styles/v0-tokens.css');
const METRICS = path.join(root, 'landscape-webui/src/styles/v0-metrics.css');

const read = (p) => {
  if (!fs.existsSync(p)) {
    console.error(`缺文件：${path.relative(root, p)}`);
    process.exit(1);
  }
  return fs.readFileSync(p, 'utf8');
};

const design = read(DESIGN);
const tokens = read(TOKENS);
const metrics = read(METRICS);

const pull = (src, re, label) => {
  const m = src.match(re);
  if (!m) return { label, value: null };
  return { label, value: m[1] };
};

// #fff 与 #ffffff 是同一个颜色，比较前统一展开，否则闸会因写法差异误报
const hex = (v) => {
  if (!v) return null;
  const s = v.toLowerCase();
  if (s.length === 4) return '#' + s[1] + s[1] + s[2] + s[2] + s[3] + s[3];
  return s;
};

// 稿侧：颜色取 v0.css 首个 :root 块
const block = design.slice(design.indexOf(':root'), design.indexOf('}', design.indexOf(':root')) + 1);
const colors = [...block.matchAll(/--([\w-]+):\s*(#[0-9a-fA-F]{3,8})/g)].map((m) => ({ key: m[1], value: m[2].toLowerCase() }));

const cases = [
  // [显示名, 稿侧正则, 码侧变量名, 码侧文件]
  ['左树宽', /\.tree\{width:(\d+)px/, '--v0-rail-w', 'metrics'],
  ['树牌高 / 顶条高', /\.brand\{height:(\d+)px/, '--v0-brand-h', 'metrics'],
  ['砖圆角', /\.brick\{[^}]*border-radius:(\d+)px/, '--v0-r-brick', 'tokens'],
  ['chip 高', /\.chip\{[^}]*height:(\d+)px/, '--v0-chip-h', 'metrics'],
  ['树条目高', /\.obj\{[^}]*height:(\d+)px/, '--v0-row-tree', 'metrics'],
  ['次按钮高', /\.btn\{[^}]*height:(\d+)px/, '--v0-ctrl-sm', 'metrics'],
  ['主按钮高', /\.btn\.lg\{height:(\d+)px/, '--v0-ctrl-md', 'metrics'],
  ['抽屉宽', /\.drawer\{width:(\d+)px/, '--v0-drawer-w', 'metrics'],
  ['面板宽', /\.panel\{width:(\d+)px/, '--v0-panel-w', 'metrics'],
  ['面板栏头高', /\.panel \.ph\{height:(\d+)px/, '--v0-panel-head-h', 'metrics'],
  ['面板底栏高', /\.panel \.pf\{height:(\d+)px/, '--v0-panel-foot-h', 'metrics'],
  ['砖内表头高', /\.tblh\{[^}]*height:(\d+)px/, '--v0-thead-sm', 'metrics'],
  ['微柱区高', /\.micro\{[^}]*height:(\d+)px/, '--v0-micro-h', 'metrics'],
  ['比例条高', /\.rowbar \.tr\{[^}]*height:(\d+)px/, '--v0-bar-h', 'metrics'],
];

const rows = [];
let bad = 0;

for (const c of colors) {
  const code = pull(tokens, new RegExp(`--v0-${c.key}:\\s*(#[0-9a-fA-F]{3,8})`), c.key);
  const ok = hex(code.value) !== null && hex(code.value) === hex(c.value);
  if (!ok) bad++;
  rows.push({ item: `色 --${c.key}`, design: c.value, code: code.value ?? '—', ok });
}

for (const [label, re, varName, side] of cases) {
  const d = pull(design, re, label);
  const src = side === 'tokens' ? tokens : metrics;
  const code = pull(src, new RegExp(`${varName}:\\s*(\\d+)px`), varName);
  const ok = d.value !== null && code.value !== null && d.value === code.value;
  if (!ok) bad++;
  rows.push({ item: `${label}（${varName}）`, design: d.value === null ? '正则未命中' : `${d.value}px`, code: code.value === null ? '未声明' : `${code.value}px`, ok });
}

const w = (s, n) => String(s).padEnd(n, ' ');
console.log(w('项目', 34) + w('稿', 16) + w('码', 16) + '结果');
for (const r of rows) {
  console.log(w(r.item, 34) + w(r.design, 16) + w(r.code, 16) + (r.ok ? '一致' : '不一致'));
}
console.log(bad === 0 ? `\n✓ 稿码一致（${rows.length} 项）` : `\n✗ ${bad} 项不一致（共 ${rows.length} 项）`);
process.exit(bad === 0 ? 0 : 1);
