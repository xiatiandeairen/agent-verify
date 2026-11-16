// The case registry: cases/<area>.yaml, one file per functional area.
// It records intent and status only. It never records test file paths;
// tests point at cases through `case:` tags, so refactors don't touch it.
import { LineCounter, parseDocument, isMap, isSeq } from 'yaml';
import type { Config } from './config.ts';
import type { Tree } from './git.ts';

export const LAYERS = ['contract', 'integration', 'e2e'] as const;
export const STATUSES = ['proposed', 'active', 'quarantined'] as const;
export type Layer = (typeof LAYERS)[number];
export type Status = (typeof STATUSES)[number];

export interface Case {
  id: string;
  intent: string;
  layer: Layer;
  status: Status;
  acceptance: boolean;
  requirement?: string;
  /** Required when quarantined: YYYY-MM-DD after which it must be fixed or removed. */
  until?: string;
  /** Explicit command for non-Xcode projects (e.g. `make test-order`); run via sh -c. */
  cmd?: string;
  file: string;
  line: number;
}

export interface Problem {
  rule: string; // SCHEMA, R1..R5
  file: string;
  line: number;
  message: string;
  fix: string;
  level: 'error' | 'warn';
}

export const ID_RE = /^[A-Z][A-Z0-9]*(?:-[A-Z0-9]+)*-\d+$/;
const KNOWN = new Set(['id', 'intent', 'layer', 'status', 'acceptance', 'requirement', 'until', 'cmd']);

export function loadRegistry(tree: Tree, cfg: Config): { cases: Map<string, Case>; problems: Problem[] } {
  const cases = new Map<string, Case>();
  const problems: Problem[] = [];
  const dir = cfg.casesDir.replace(/\/$/, '') + '/';
  const files = tree.list().filter((p) => p.startsWith(dir) && /\.ya?ml$/.test(p)).sort();
  for (const file of files) {
    const src = tree.read(file) ?? '';
    const lc = new LineCounter();
    const doc = parseDocument(src, { lineCounter: lc });
    const err = (line: number, message: string, fix: string) =>
      problems.push({ rule: 'SCHEMA', file, line, message, fix, level: 'error' });
    if (doc.errors.length) {
      for (const e of doc.errors) err(lc.linePos(e.pos[0]).line, `YAML 解析失败：${e.message.split('\n')[0]}`, '修正 YAML 语法');
      continue;
    }
    const list = isMap(doc.contents) ? doc.contents.get('cases', true) : null;
    if (!isSeq(list)) {
      err(1, '缺少顶层 cases: 列表', '写成 `cases:` 下的列表，每项一条用例');
      continue;
    }
    for (const item of list.items) {
      const line = item && (item as any).range ? lc.linePos((item as any).range[0]).line : 1;
      if (!isMap(item)) {
        err(line, '用例必须是键值对象', '每条用例写成 `- id: ...` 的对象');
        continue;
      }
      const o = item.toJSON() as Record<string, unknown>;
      const id = String(o.id ?? '');
      for (const k of Object.keys(o)) if (!KNOWN.has(k)) err(line, `${id || '用例'}：未知字段 ${k}`, `可用字段：${[...KNOWN].join(', ')}`);
      if (!ID_RE.test(id)) {
        err(line, `用例编号 "${id}" 不合法`, '编号形如 CASE-ORDER-007：大写字母段 + 数字结尾');
        continue;
      }
      if (cases.has(id)) {
        err(line, `${id} 重复登记（另一处在 ${cases.get(id)!.file}:${cases.get(id)!.line}）`, '一个编号只登记一次');
        continue;
      }
      if (typeof o.intent !== 'string' || !o.intent.trim()) err(line, `${id}：缺少 intent`, '写一句这条用例守护的行为（为什么存在）');
      if (!LAYERS.includes(o.layer as Layer)) err(line, `${id}：layer 必须是 ${LAYERS.join(' / ')}`, '按测在哪一层填写');
      const status = (o.status ?? 'proposed') as Status;
      if (!STATUSES.includes(status)) err(line, `${id}：status 必须是 ${STATUSES.join(' / ')}`, '新用例用 proposed');
      if (status === 'quarantined') {
        if (typeof o.until !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(o.until))
          problems.push({ rule: 'R5', file, line, level: 'error', message: `${id}：隔离（quarantined）缺少到期日 until`, fix: '加 `until: YYYY-MM-DD`，到期前修好或删除' });
        else if (o.until < new Date().toISOString().slice(0, 10))
          problems.push({ rule: 'R5', file, line, level: 'warn', message: `${id}：隔离已于 ${o.until} 到期`, fix: '修好后改回 active，或删除用例（需 Case-Change）' });
      }
      cases.set(id, {
        id,
        intent: String(o.intent ?? ''),
        layer: o.layer as Layer,
        status,
        acceptance: o.acceptance === true,
        requirement: o.requirement === undefined ? undefined : String(o.requirement),
        until: o.until === undefined ? undefined : String(o.until),
        cmd: typeof o.cmd === 'string' ? o.cmd : undefined,
        file,
        line,
      });
    }
  }
  return { cases, problems };
}

/** Fields whose change alters what the case guards. */
export function caseSignature(c: Case): string {
  return JSON.stringify([c.intent, c.layer, c.status, c.acceptance, c.requirement ?? '', c.until ?? '', c.cmd ?? '']);
}
