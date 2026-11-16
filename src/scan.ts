// Finds test declarations and their `case:` tags.
//   Swift (XCTest and Swift Testing):   // case: CASE-ORDER-007   (comment right above the test)
//   E2E flows (Maestro YAML):           # case: CASE-ORDER-008    (comment in the flow header)
// Line-based heuristics, not a Swift parser: braces inside multi-line string
// literals can confuse body detection.
import { createHash } from 'node:crypto';
import type { Config } from './config.ts';
import { isScratch, matchAny } from './config.ts';
import type { Tree } from './git.ts';

export interface TestRef {
  ids: string[];
  file: string;
  line: number; // declaration start (1-based)
  kind: 'xctest' | 'swift-testing' | 'flow' | 'file';
  name: string;
  suite?: string;
  target?: string;
  /** xcodebuild -only-testing identifier */
  onlyTesting?: string;
  hash: string;
  skipped: boolean;
  scratch: boolean;
}

const sha = (s: string) => createHash('sha256').update(s).digest('hex');
const TAG_SWIFT = /^\s*\/\/\s*case:\s*(.+?)\s*$/;
const TAG_FLOW = /^\s*#\s*case:\s*(.+?)\s*$/;
const splitIds = (s: string) => s.split(/[,\s]+/).filter(Boolean);

/** Code part of a line: string literals and // comments removed. */
function codeOf(line: string): string {
  return line.replace(/"(?:\\.|[^"\\])*"/g, '""').replace(/\/\/.*$/, '');
}

export function scanSwift(file: string, src: string, scratch: boolean): TestRef[] {
  const lines = src.split('\n');
  const code = lines.map(codeOf);
  const target = file.split('/').find((seg) => /Tests$/.test(seg));
  const refs: TestRef[] = [];
  const stack: { name: string; depth: number }[] = [];
  let depth = 0;
  let pendingTest = -1; // line index of an @Test attribute waiting for its func
  for (let i = 0; i < lines.length; i++) {
    const c = code[i];
    const type = c.match(/\b(?:class|struct|actor|enum|extension)\s+([A-Za-z_]\w*)/);
    if (/@Test\b/.test(c)) pendingTest = i;
    const fn = c.match(/\bfunc\s+([A-Za-z_]\w*)\s*\(/);
    if (fn && stack.length) {
      const isSwiftTesting = pendingTest >= 0 && i - pendingTest <= 8;
      const isXCTest = !isSwiftTesting && /^test/.test(fn[1]);
      if (isSwiftTesting || isXCTest) {
        let start = isSwiftTesting ? pendingTest : i;
        while (start > 0 && /^\s*@/.test(lines[start - 1])) start--;
        const ids: string[] = [];
        for (let j = start - 1; j >= 0; j--) {
          if (/^\s*@/.test(lines[j])) continue;
          const m = lines[j].match(TAG_SWIFT);
          if (m) {
            ids.push(...splitIds(m[1]));
            continue;
          }
          if (/^\s*\/\//.test(lines[j])) continue;
          break;
        }
        const end = bodyEnd(code, i);
        const text = lines.slice(start, end + 1).map((l) => l.trimEnd()).join('\n');
        const suite = stack[stack.length - 1].name;
        refs.push({
          ids,
          file,
          line: start + 1,
          kind: isSwiftTesting ? 'swift-testing' : 'xctest',
          name: fn[1],
          suite,
          target,
          onlyTesting: target ? `${target}/${suite}/${fn[1]}${isSwiftTesting ? '()' : ''}` : undefined,
          hash: sha(text),
          skipped: /XCTSkip|\.disabled\b|\.enabled\s*\(\s*if:/.test(text),
          scratch,
        });
      }
      pendingTest = -1;
    }
    const before = depth;
    for (const ch of c) {
      if (ch === '{') depth++;
      else if (ch === '}') depth--;
    }
    while (stack.length && depth <= stack[stack.length - 1].depth) stack.pop();
    if (type && depth > before) stack.push({ name: type[1], depth: before });
  }
  return refs;
}

function bodyEnd(code: string[], from: number): number {
  let depth = 0;
  let opened = false;
  for (let i = from; i < code.length; i++) {
    for (const ch of code[i]) {
      if (ch === '{') {
        depth++;
        opened = true;
      } else if (ch === '}') depth--;
    }
    if (opened && depth <= 0) return i;
  }
  return code.length - 1;
}

export function scanFlow(file: string, src: string, scratch: boolean): TestRef {
  const ids = src
    .split('\n')
    .flatMap((l) => {
      const m = l.match(TAG_FLOW);
      return m ? splitIds(m[1]) : [];
    });
  const name = file.split('/').pop()!.replace(/\.ya?ml$/, '');
  return { ids, file, line: 1, kind: 'flow', name, hash: sha(src), skipped: false, scratch };
}

/**
 * Any other test file (shell, Python, JS... run through a case's `cmd`):
 * file-level tag `# case: ID` or `// case: ID`; the whole file is the test.
 */
export function scanFile(file: string, src: string, scratch: boolean): TestRef {
  const ids = src.split('\n').flatMap((l) => {
    const m = l.match(/^\s*(?:#|\/\/)\s*case:\s*(.+?)\s*$/);
    return m ? splitIds(m[1]) : [];
  });
  return { ids, file, line: 1, kind: 'file', name: file.split('/').pop()!, hash: sha(src), skipped: false, scratch };
}

export function scanTree(tree: Tree, cfg: Config, only?: Set<string>): TestRef[] {
  const out: TestRef[] = [];
  for (const p of tree.list()) {
    if (only && !only.has(p)) continue;
    const scratch = isScratch(cfg, p);
    if (p.endsWith('.swift') && (matchAny(p, cfg.tests) || scratch)) out.push(...scanSwift(p, tree.read(p) ?? '', scratch));
    else if (matchAny(p, cfg.flows)) out.push(scanFlow(p, tree.read(p) ?? '', scratch));
    else if (matchAny(p, cfg.tests) || scratch) out.push(scanFile(p, tree.read(p) ?? '', scratch));
  }
  return out;
}

/** Refs grouped by case id. */
export function byCase(refs: TestRef[]): Map<string, TestRef[]> {
  const m = new Map<string, TestRef[]>();
  for (const r of refs) for (const id of r.ids) m.set(id, [...(m.get(id) ?? []), r]);
  return m;
}

/** One hash per case over all its tests; any edit to any of them changes it. */
export function caseHash(refs: TestRef[] | undefined): string {
  if (!refs?.length) return '';
  return sha(refs.map((r) => `${r.file}#${r.name}:${r.hash}`).sort().join('\n'));
}
