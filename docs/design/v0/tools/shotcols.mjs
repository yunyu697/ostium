import puppeteer from 'puppeteer-core';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const CHROME = 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const HTML = process.argv[2];
const OUT = process.argv[3];
const url = pathToFileURL(path.resolve(HTML)).href;

const b = await puppeteer.launch({
  executablePath: CHROME, headless: 'new',
  args: ['--no-sandbox', '--disable-gpu', '--hide-scrollbars', '--force-device-scale-factor=1'],
});
const p = await b.newPage();
await p.setViewport({ width: 2600, height: 1520, deviceScaleFactor: 1 });
await p.goto(url, { waitUntil: 'load' });
await new Promise(r => setTimeout(r, 300));

const ids = await p.evaluate(() => [...document.querySelectorAll('.screen')].map(e => e.id));
for (const id of ids) {
  const el = await p.$('#' + id);
  await el.screenshot({ path: path.join(OUT, id + '.png') });
  const m = await p.evaluate((i) => {
    const s = document.getElementById(i);
    const r = s.getBoundingClientRect();
    // 内容纵向覆盖：所有有实质面积的元素取最大 bottom
    let maxBot = 0;
    s.querySelectorAll('*').forEach(e => {
      const q = e.getBoundingClientRect();
      if (q.width < 60 || q.height < 12) return;
      if (q.width >= r.width * 0.999 && q.height >= r.height * 0.999) return;
      maxBot = Math.max(maxBot, q.bottom - r.top);
    });
    // 顶层栏剖面：data-col
    const cols = [...s.querySelectorAll('[data-col]')].map(e => {
      const q = e.getBoundingClientRect();
      return {
        k: e.dataset.col,
        n: e.dataset.name || '',
        x: Math.round(q.left - r.left),
        w: Math.round(q.width),
        pct: +(q.width / r.width * 100).toFixed(1),
      };
    }).sort((a, c) => a.x - c.x);
    return {
      w: Math.round(r.width), h: Math.round(r.height),
      used: Math.round(maxBot),
      sw: s.scrollWidth, sh: s.scrollHeight,
      cols,
    };
  }, id);
  console.log(`${id}: ${m.w}x${m.h} 内容用到 y=${m.used} 内部 scroll ${m.sw}x${m.sh}`);
  m.cols.forEach(c => console.log(`   ${c.k}${c.n ? ' (' + c.n + ')' : ''}  x=${c.x} w=${c.w} ${c.pct}%`));
}
await b.close();
