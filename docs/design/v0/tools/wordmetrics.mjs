import puppeteer from 'puppeteer-core';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const CHROME = 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const HTML = process.argv[2];
const url = pathToFileURL(path.resolve(HTML)).href;

const STATE_WORDS = ['运行', '已连接', '待机', '未启用', '已停止', '生效', '已停用', '在线', '离线', '已回滚', '可撤回'];
const IMPL_WORDS = ['PPPoE', 'MTU', 'DHCP', 'socks', 'external-controller', 'config.yaml', 'compose', 'SMART', 'eBPF', 'NAS'];

const b = await puppeteer.launch({
  executablePath: CHROME, headless: 'new',
  args: ['--no-sandbox', '--disable-gpu', '--hide-scrollbars', '--force-device-scale-factor=1'],
});
const p = await b.newPage();
await p.setViewport({ width: 2600, height: 1520, deviceScaleFactor: 1 });
await p.goto(url, { waitUntil: 'load' });
await new Promise(r => setTimeout(r, 250));

const ids = await p.evaluate(() => [...document.querySelectorAll('.screen')].map(e => e.id));
console.log('screen\tnumericNodes\ttotalNodes\tnumRatio\tstateWords\timplWords\tobjects(data-col)');
for (const id of ids) {
  const m = await p.evaluate((i, sw, iw) => {
    const s = document.getElementById(i);
    const texts = [...s.querySelectorAll('*')].filter(e => e.children.length === 0 && e.textContent.trim());
    const norm = texts.map(e => e.textContent.trim());
    const numeric = norm.filter(t => /[0-9]/.test(t)).length;
    let state = 0, impl = 0;
    norm.forEach(t => {
      if (sw.some(w => t.includes(w))) state++;
      if (iw.some(w => t.includes(w))) impl++;
    });
    return {
      numeric, total: norm.length,
      state, impl,
      cols: s.querySelectorAll('[data-col]').length,
      pills: s.querySelectorAll('.pill, .badge').length,
    };
  }, id, STATE_WORDS, IMPL_WORDS);
  console.log(`${id}\t${m.numeric}\t${m.total}\t${(m.numeric / m.total * 100).toFixed(0)}%\t${m.state}\t${m.impl}\t${m.cols}`);
}
await b.close();
