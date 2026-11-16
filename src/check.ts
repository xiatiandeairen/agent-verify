// Commit gate. Compares HEAD with the index (--staged, used by the hook) or the
// working tree, and reports:
//   SCHEMA  registry file is malformed
//   R1      a non-scratch test in a changed file has no `case:` tag
//   R2      a tag names a case that isn't registered (or tags a scratch test)
//   R3      an active case is new/changed but has no valid red record
//   R4      a registered active case changed or was removed without a `Case-Change:` trailer
//   R5      a tagged test is skipped while its case isn't quarantined; quarantine without `until`
import type { Config } from './config.ts';
import { loadConfig, matchAny } from './config.ts';
import { commitTree, indexTree, workTree, type Tree } from './git.ts';
import { caseSignature, loadRegistry, type Case, type Problem } from './registry.ts';
import { byCase, caseHash, scanTree } from './scan.ts';
import { validRed } from './state.ts';

export interface CheckResult {
  problems: Problem[];
  proposedAcceptance: Case[];
  changedCases: string[];
}

export function parseCaseChanges(msg: string): Map<string, string> {
  const m = new Map<string, string>();
  for (const line of msg.split('\n')) {
    const x = line.match(/^Case-Change:\s*(\S+)\s+(.*\S)\s*$/);
    if (x) m.set(x[1], x[2]);
  }
  return m;
}

function relevant(cfg: Config, p: string) {
  return p.startsWith(cfg.casesDir + '/') || matchAny(p, [...cfg.tests, ...cfg.scratch, ...cfg.flows]);
}

function changedFiles(base: Tree, tgt: Tree, cfg: Config): Set<string> {
  const out = new Set<string>();
  for (const p of tgt.list()) if (relevant(cfg, p) && base.read(p) !== tgt.read(p)) out.add(p);
  return out;
}

export function check(root: string, opts: { staged?: boolean; message?: string }): CheckResult {
  const base = commitTree(root, 'HEAD');
  const tgt = opts.staged ? indexTree(root) : workTree(root);
  const cfg = loadConfig(tgt);
  const regB = loadRegistry(base, cfg);
  const regT = loadRegistry(tgt, cfg);
  const refsB = scanTree(base, cfg);
  const refsT = scanTree(tgt, cfg);
  const mapB = byCase(refsB);
  const mapT = byCase(refsT);
  const changed = changedFiles(base, tgt, cfg);
  const problems: Problem[] = [...regT.problems];
  const add = (rule: string, file: string, line: number, message: string, fix: string, level: 'error' | 'warn' = 'error') =>
    problems.push({ rule, file, line, message, fix, level });

  for (const r of refsT) {
    if (!changed.has(r.file)) continue;
    if (r.scratch) {
      if (r.ids.length) add('R2', r.file, r.line, `临时测试 ${r.name} 挂了用例 ${r.ids.join(',')}`, '临时测试不登记；要长期保留就移出 Scratch 目录');
      continue;
    }
    if (!r.ids.length) {
      add('R1', r.file, r.line, `测试 ${r.name} 没有用例标签`, r.kind === 'flow' ? '在流程头部加 `# case: <编号>`，或移进 Scratch 目录' : '在测试上方加 `// case: <编号>` 并登记到 cases/，或移进 Scratch 目录');
      continue;
    }
    for (const id of r.ids)
      if (!regT.cases.has(id)) add('R2', r.file, r.line, `测试 ${r.name} 引用了未登记的用例 ${id}`, `在 ${cfg.casesDir}/ 里登记 ${id}，或改正编号`);
  }

  const changedCases = new Set<string>();
  for (const c of regT.cases.values()) {
    const hT = caseHash(mapT.get(c.id));
    const b = regB.cases.get(c.id);
    if (!b || caseSignature(b) !== caseSignature(c) || caseHash(mapB.get(c.id)) !== hT) changedCases.add(c.id);
    if (c.status === 'active') {
      if (!hT) {
        add('R3', c.file, c.line, `${c.id} 是 active，但没有任何测试挂着它`, '给测试加 `// case:` 标签，或把状态改回 proposed');
        continue;
      }
      const needsRed = b?.status !== 'active' || caseHash(mapB.get(c.id)) !== hT;
      if (needsRed && !validRed(root, c.id, hT))
        add('R3', c.file, c.line, `${c.id} 没有有效的红过记录（测试是新的或改过）`, `运行 agent-verify red ${c.id}，证明它在改动前的代码上会失败`);
    }
    for (const r of mapT.get(c.id) ?? [])
      if (r.skipped && c.status !== 'quarantined')
        add('R5', r.file, r.line, `${r.name} 被跳过，但 ${c.id} 不是 quarantined`, '跳过即隔离：把用例改为 quarantined 并写 until 到期日（需 Case-Change）');
  }

  const trailers = opts.message === undefined ? undefined : parseCaseChanges(opts.message);
  for (const b of regB.cases.values()) {
    if (b.status !== 'active') continue;
    const t = regT.cases.get(b.id);
    const testsChanged = caseHash(mapT.get(b.id)) !== caseHash(mapB.get(b.id));
    if (t && caseSignature(t) === caseSignature(b) && !testsChanged) continue;
    const what = !t ? '被删除' : testsChanged ? '的测试被修改或删除' : '的登记内容被修改';
    const fix = `提交信息加一行 \`Case-Change: ${b.id} <理由>\`，并在合并前由独立 reviewer 确认`;
    if (trailers === undefined) add('R4', t?.file ?? b.file, t?.line ?? b.line, `已登记用例 ${b.id} ${what}，提交时需要理由`, fix, 'warn');
    else if (!trailers.has(b.id)) add('R4', t?.file ?? b.file, t?.line ?? b.line, `已登记用例 ${b.id} ${what}，但提交信息没写理由`, fix);
  }
  if (trailers)
    for (const id of trailers.keys())
      if (!regB.cases.has(id) && !regT.cases.has(id)) add('R4', '(commit message)', 0, `Case-Change 里的 ${id} 不是已登记用例`, '检查编号', 'warn');

  const proposedAcceptance = [...regT.cases.values()].filter((c) => c.status === 'proposed' && c.acceptance);
  return { problems, proposedAcceptance, changedCases: [...changedCases] };
}

export function formatCheck(r: CheckResult): string {
  const out: string[] = [];
  const errors = r.problems.filter((p) => p.level === 'error');
  const warns = r.problems.filter((p) => p.level === 'warn');
  out.push(errors.length ? `agent-verify: ${errors.length} 个问题必须先处理` : 'agent-verify: 检查通过');
  for (const p of [...errors, ...warns]) {
    out.push(`  ${p.level === 'error' ? '✗' : '!'} [${p.rule}] ${p.file}${p.line ? ':' + p.line : ''}  ${p.message}`);
    out.push(`      → ${p.fix}`);
  }
  if (r.proposedAcceptance.length) {
    out.push(`  等用户确认的验收场景（${r.proposedAcceptance.length}）：`);
    for (const c of r.proposedAcceptance) out.push(`    - ${c.id}  ${c.intent}`);
  }
  return out.join('\n');
}
