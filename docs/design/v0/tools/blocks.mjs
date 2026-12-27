import puppeteer from 'puppeteer-core';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const CHROME = 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const HTML = process.env.HTML || process.argv[2];
if (!HTML) { console.error('usage: HTML=<html path> node blocks.mjs   (或 node blocks.mjs <html>)'); process.exit(2); }
const url = pathToFileURL(path.resolve(HTML)).href;

const b = await puppeteer.launch({
  executablePath: CHROME, headless: 'new',
  args: ['--no-sandbox', '--disable-gpu', '--hide-scrollbars', '--force-device-scale-factor=1'],
});
const p = await b.newPage();
await p.setViewport({ width: 2600, height: 1520, deviceScaleFactor: 1 });
await p.goto(url, { waitUntil: 'load' });
await new Promise(r => setTimeout(r, 300));

const rows = await p.evaluate(() => {
  const out = [];
  const near = (a, bb, tol = 1) => a - tol <= bb && a + tol >= bb;
  for (const s of document.querySelectorAll('.screen')) {
    const id = s.id || '(no-id)';
    const main = s.querySelector('.main');
    const tree = s.querySelector('.tree');
    if (main && tree) {
      const mt = tree.getBoundingClientRect(), mm = main.getBoundingClientRect();
      if (mt.right > mm.left + 1) out.push({ id, k: 'press-tree', msg: `树右 ${Math.round(mt.right)} > 主区左 ${Math.round(mm.left)}` });
    }
    if (main) {
      const mr = main.getBoundingClientRect();
      for (const c of [...main.children]) {
        if (c.classList.contains('top')) continue;
        if (c.classList.contains('brick')) continue;
        if (c.matches('[data-col]')) continue;
        if (getComputedStyle(c).position === 'absolute') continue; // 浮层/抽屉本来就盖在主区上，不算裸块
        if (c.querySelector('.brick')) continue;
        const t = (c.textContent || '').trim().replace(/\s+/g, ' ');
        if (t.length === 0) continue;
        const q = c.getBoundingClientRect();
        out.push({ id, k: 'naked', msg: `裸块 @${Math.round(q.left - mr.left)},${Math.round(q.top - mr.top)} "${t.slice(0, 34)}"` });
      }
    }
    for (const br of s.querySelectorAll('.brick')) {
      const par = br.parentElement;
      if (!par) continue;
      const q = br.getBoundingClientRect(), pq = par.getBoundingClientRect();
      if (pq.width === 0 || pq.height === 0) continue;
      const over = [];
      if (q.right > pq.right + 1) over.push('右超 ' + Math.round(q.right - pq.right));
      if (q.left < pq.left - 1) over.push('左超 ' + Math.round(pq.left - q.left));
      if (q.bottom > pq.bottom + 1) over.push('下超 ' + Math.round(q.bottom - pq.bottom));
      if (over.length) out.push({ id, k: 'overflow', msg: `砖越出父容器：${over.join(' / ')} · "${(br.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 26)}"` });
    }
  }
  return out;
});

const byId = {};
for (const r of rows) (byId[r.id] ||= []).push(r);
const ids = await p.evaluate(() => [...document.querySelectorAll('.screen')].map(e => e.id));
for (const id of ids) {
  const list = byId[id] || [];
  console.log(`${id}: ${list.length === 0 ? '✓ D7 通过' : '✗ ' + list.length + ' 处'}`);
  for (const r of list) console.log(`   [${r.k}] ${r.msg}`);
}
const total = rows.length;
console.log(`合计 ${total} 处问题`);
await b.close();
process.exit(total === 0 ? 0 : 1);
