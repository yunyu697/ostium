#!/usr/bin/env node
// UI 文本 / 圆角令牌审计：只读扫描 Vue/CSS 里的硬编码值，不改代码。
// 用法：node scripts/ui_token_audit.mjs [--json]
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const root = resolve(process.cwd(), "landscape-webui/src");
// 16 只登记给卡片标题（n-card-header__main）；脚本按数值放行，位置是否符合由评审看。
const allowedFont = new Set(["10", "11", "12", "13", "15", "16", "17", "20", "24", "30"]);
const allowedRadius = new Set(["0", "4", "8", "10", "14", "999", "50%", "9999px"]);
const files = [];

function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.(vue|css)$/.test(name)) files.push(path);
  }
}
walk(root);

const findings = [];
const counts = { font: {}, radius: {} };
for (const file of files) {
  const lines = readFileSync(file, "utf8").split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    for (const m of line.matchAll(/font-size:\s*([\d.]+)px/g)) {
      const value = m[1];
      counts.font[value] = (counts.font[value] ?? 0) + 1;
      if (!allowedFont.has(value)) {
        findings.push({
          kind: "font-size",
          value: `${value}px`,
          file: relative(root, file),
          line: i + 1,
          source: line.trim(),
        });
      }
    }
    for (const m of line.matchAll(/border-radius:\s*([^;}{]+)/g)) {
      const raw = m[1].trim();
      const px = raw.match(/^([\d.]+)px$/);
      if (!px) continue;
      const value = px[1];
      counts.radius[value] = (counts.radius[value] ?? 0) + 1;
      if (!allowedRadius.has(value)) {
        findings.push({
          kind: "border-radius",
          value: `${value}px`,
          file: relative(root, file),
          line: i + 1,
          source: line.trim(),
        });
      }
    }
  }
}

const byKind = findings.reduce((acc, f) => ((acc[f.kind] ??= []).push(f), acc), {});
const summary = {
  scannedFiles: files.length,
  totalViolations: findings.length,
  fontVariants: Object.keys(counts.font).sort((a, b) => Number(a) - Number(b)),
  radiusVariants: Object.keys(counts.radius).sort((a, b) => Number(a) - Number(b)),
  fontCounts: counts.font,
  radiusCounts: counts.radius,
  byKind: Object.fromEntries(
    Object.entries(byKind).map(([k, v]) => [
      k,
      {
        count: v.length,
        topFiles: Object.entries(
          v.reduce((acc, f) => ((acc[f.file] = (acc[f.file] ?? 0) + 1), acc), {}),
        )
          .sort((a, b) => b[1] - a[1])
          .slice(0, 8),
      },
    ]),
  ),
};

if (process.argv.includes("--json")) {
  console.log(JSON.stringify({ summary, findings }, null, 2));
} else {
  console.log(`扫描文件：${summary.scannedFiles}`);
  console.log(`违规硬编码：${summary.totalViolations}`);
  console.log(`字号档位：${summary.fontVariants.join(", ")}`);
  console.log(`圆角档位：${summary.radiusVariants.join(", ")}`);
  for (const [kind, info] of Object.entries(summary.byKind)) {
    console.log(`\n[${kind}] ${info.count} 处`);
    for (const [file, n] of info.topFiles) console.log(`  ${n}  ${file}`);
  }
  console.log("\n全部明细：node scripts/ui_token_audit.mjs --json");
}
