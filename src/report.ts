// Acceptance report built from run records. Brief by default (one screen of
// text); --detail writes an HTML page with logs and screenshots under XDG state.
import { writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { loadConfig } from './config.ts';
import { commitTree, defaultBase, revParse, workTree } from './git.ts';
import { caseSignature, loadRegistry, type Case } from './registry.ts';
import { byCase, caseHash, scanTree, type TestRef } from './scan.ts';
import { current, repoState, stamp, validRed, type RunRecord } from './state.ts';

interface Row {
  c: Case;
  run?: RunRecord;
  red?: RunRecord;
  refs: TestRef[];
  isNew: boolean;
}

export interface Report {
  base: string;
  rows: Row[];
  deletedScratch: string[];
  untested: string[];
  pendingApproval: Case[];
  onlySimulator: boolean;
}

export function buildReport(root: string, base?: string): Report {
  const b = base ?? defaultBase(root);
  const baseTree = commitTree(root, b);
  const tree = workTree(root);
  const cfg = loadConfig(tree);
  const regB = loadRegistry(baseTree, cfg).cases;
  const reg = loadRegistry(tree, cfg).cases;
  const refsB = scanTree(baseTree, cfg);
  const refsT = scanTree(tree, cfg);
  const mapB = byCase(refsB);
  const mapT = byCase(refsT);
  const rows: Row[] = [];
  for (const c of reg.values()) {
    const old = regB.get(c.id);
    const h = caseHash(mapT.get(c.id));
    const touched = !old || caseSignature(old) !== caseSignature(c) || caseHash(mapB.get(c.id)) !== h;
    if (!touched) continue;
    rows.push({ c, refs: mapT.get(c.id) ?? [], isNew: !old, run: h ? current(root, c.id, 'run', h) : undefined, red: h ? validRed(root, c.id, h) : undefined });
  }
  rows.sort((x, y) => Number(y.c.acceptance) - Number(x.c.acceptance) || x.c.id.localeCompare(y.c.id));
  const nowScratch = new Set(refsT.filter((r) => r.scratch).map((r) => `${r.file}#${r.name}`));
  const deletedScratch = refsB.filter((r) => r.scratch && !nowScratch.has(`${r.file}#${r.name}`)).map((r) => `${r.file} › ${r.name}`);
  const untested = rows.filter((r) => r.c.status === 'active' && r.run?.result !== 'pass').map((r) => r.c.id);
  const pendingApproval = [...reg.values()].filter((c) => c.status === 'proposed' && c.acceptance);
  const onlySimulator = rows.some((r) => r.run?.destination?.startsWith('iOS Simulator'));
  return { base: revParse(root, b).slice(0, 8), rows, deletedScratch, untested, pendingApproval, onlySimulator };
}

const mark = (r?: RunRecord) => (!r ? '○ 未运行' : r.result === 'pass' ? '✅ 通过' : r.result === 'fail' ? '❌ 失败' : '⚠️ 未执行成功');

export function formatBrief(rep: Report): string {
  const failed = rep.rows.filter((r) => r.c.status === 'active' && r.run && r.run.result !== 'pass');
  const noRed = rep.rows.filter((r) => r.c.status === 'active' && !r.red);
  const ok = !failed.length && !rep.untested.length && !noRed.length && !rep.pendingApproval.length;
  const lines = [ok ? `结论：通过（相对 ${rep.base}，涉及 ${rep.rows.length} 条用例）` : `结论：未通过（相对 ${rep.base}）`];
  for (const r of rep.rows) {
    if (r.c.status !== 'active') continue;
    const red = r.red ? (r.red.weak ? '修复前红过（弱：编译失败）' : '修复前红过') : '缺红过记录';
    const ev = r.run?.evidence.length ? `，证据 ${r.run.evidence.length} 项` : '';
    lines.push(`${mark(r.run)}  ${r.c.acceptance ? '[验收] ' : ''}${r.c.intent}（${r.c.id}）  ${red}${ev}`);
  }
  if (rep.deletedScratch.length) lines.push(`删除临时测试 ${rep.deletedScratch.length} 条`);
  const todo: string[] = [];
  if (rep.pendingApproval.length) todo.push(`确认验收场景：${rep.pendingApproval.map((c) => `${c.id} ${c.intent}`).join('；')}`);
  if (todo.length) lines.push(`等你处理：${todo.join('；')}`);
  const gaps: string[] = [];
  if (rep.untested.length) gaps.push(`没有通过的运行记录：${rep.untested.join(', ')}`);
  if (noRed.length) gaps.push(`没有红过证据：${noRed.map((r) => r.c.id).join(', ')}`);
  if (rep.onlySimulator) gaps.push('只在模拟器上跑过，真机未验证');
  if (gaps.length) lines.push(`没测到：${gaps.join('；')}`);
  return lines.join('\n');
}

const esc = (s: string) => s.replace(/[&<>"]/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[ch]!);

export function writeDetail(root: string, rep: Report): string {
  const css = `:root{--bg:#fff;--fg:#1d1d1f;--mut:#6e6e73;--line:#e5e5ea;--ok:#1a7f37;--bad:#cf222e}
@media (prefers-color-scheme:dark){:root{--bg:#161618;--fg:#f2f2f7;--mut:#a1a1a6;--line:#38383a;--ok:#3fb950;--bad:#f85149}}
body{background:var(--bg);color:var(--fg);font:15px/1.55 -apple-system,system-ui,sans-serif;max-width:960px;margin:0 auto;padding:24px 16px}
h1{font-size:22px}h2{font-size:17px;margin-top:28px;border-top:1px solid var(--line);padding-top:16px}
.mut{color:var(--mut)}code{font-size:13px}pre{background:rgba(127,127,127,.1);padding:10px;overflow:auto;max-height:280px;font-size:12px}
img{max-width:220px;border:1px solid var(--line);border-radius:8px;margin:4px}table{border-collapse:collapse;width:100%}td,th{border-bottom:1px solid var(--line);padding:6px;text-align:left;vertical-align:top}`;
  const section = (r: Row) => {
    const recs = [r.red, r.run].filter(Boolean) as RunRecord[];
    return `<h2>${esc(r.c.id)} ${r.c.acceptance ? '· 验收场景' : ''}</h2>
<p>${esc(r.c.intent)}</p><p class="mut">层级 ${r.c.layer} · 状态 ${r.c.status}${r.c.requirement ? ' · 需求 ' + esc(r.c.requirement) : ''}</p>
<p>测试：${r.refs.map((t) => `<code>${esc(t.file)}:${t.line} ${esc(t.name)}</code>`).join('、') || '无'}</p>
<table><tr><th>记录</th><th>结果</th><th>代码</th><th>运行环境</th><th>说明</th></tr>
${recs.map((x) => `<tr><td>${x.kind === 'red' ? '修复前（红）' : '当前（运行）'}</td><td>${mark(x)}${x.weak ? '（弱）' : ''}</td><td><code>${x.commit.slice(0, 8)}${x.dirty ? '+未提交改动' : ''}</code></td><td>${esc(x.destination ?? x.runner)}</td><td>${esc(x.detail)}<br><span class="mut">${esc(x.startedAt)} · ${(x.durationMs / 1000).toFixed(1)}s</span></td></tr>`).join('')}
</table>
${recs.map((x) => (x.evidence.some((e) => !/\.(mp4|mov|xcresult)$/.test(e)) ? `<p>${x.kind === 'red' ? '修复前' : '当前'}截图：</p>` + x.evidence.filter((e) => !/\.(mp4|mov|xcresult)$/.test(e)).map((e) => `<a href="file://${esc(e)}"><img src="file://${esc(e)}" alt="${esc(basename(e))}"></a>`).join('') : '')).join('')}
${recs.map((x) => (x.log ? `<details><summary>${x.kind === 'red' ? '修复前' : '当前'}日志 <code>${esc(x.log)}</code></summary></details>` : '')).join('')}`;
  };
  const html = `<!doctype html><html lang="zh"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>验收报告</title><style>${css}</style></head><body>
<h1>验收报告</h1><pre>${esc(formatBrief(rep))}</pre>
${rep.rows.map(section).join('\n')}
${rep.deletedScratch.length ? `<h2>删除的临时测试</h2><ul>${rep.deletedScratch.map((d) => `<li><code>${esc(d)}</code></li>`).join('')}</ul>` : ''}
</body></html>`;
  const f = join(repoState(root, 'reports'), `${stamp()}.html`);
  writeFileSync(f, html);
  return f;
}
