// Machine-local records, kept out of the repo per the XDG Base Directory spec:
//   $XDG_STATE_HOME/agent-verify/<repo-key>/runs/<case>/<time>-<kind>.json   run + red records
//   $XDG_STATE_HOME/agent-verify/<repo-key>/evidence/...                     logs, screenshots, xcresult
//   $XDG_STATE_HOME/agent-verify/<repo-key>/reports/...                      detailed HTML reports
// <repo-key> derives from the git common dir, so all worktrees of a repo share it.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { commonDir } from './git.ts';

export interface RunRecord {
  id: string;
  kind: 'red' | 'run';
  /** fail/pass of the case's tests; error = could not execute (nothing ran, tool missing). */
  result: 'fail' | 'pass' | 'error';
  /** red only: failure came from build errors, not an assertion. */
  weak: boolean;
  /** caseHash of the tests at run time; a later edit makes the record stale. */
  hash: string;
  commit: string;
  dirty: boolean;
  startedAt: string;
  durationMs: number;
  runner: string;
  destination?: string;
  testsRun?: number;
  command: string[];
  exitCode: number | null;
  detail: string;
  log?: string;
  evidence: string[];
}

export function stateHome(): string {
  const x = process.env.XDG_STATE_HOME;
  return x && x.startsWith('/') ? x : join(homedir(), '.local', 'state');
}

export function repoKey(root: string): string {
  const cd = commonDir(root);
  const name = basename(cd === join(root, '.git') ? root : dirname(cd)).replace(/[^\w.-]/g, '_');
  return `${name}-${createHash('sha256').update(cd).digest('hex').slice(0, 10)}`;
}

export function repoState(root: string, ...sub: string[]): string {
  const d = join(stateHome(), 'agent-verify', repoKey(root), ...sub);
  mkdirSync(d, { recursive: true });
  return d;
}

/** Sortable and unique across concurrent agent-verify processes. */
export const stamp = () => `${new Date().toISOString().replace(/[:.]/g, '-')}-${process.pid}-${Math.random().toString(36).slice(2, 6)}`;

export function newEvidenceDir(root: string, id: string, kind: string): string {
  return repoState(root, 'evidence', id, `${stamp()}-${kind}`);
}

export function writeRecord(root: string, rec: RunRecord): string {
  const f = join(repoState(root, 'runs', rec.id), `${stamp()}-${rec.kind}.json`);
  writeFileSync(f, JSON.stringify(rec, null, 2));
  return f;
}

export function records(root: string, id: string): RunRecord[] {
  const d = join(stateHome(), 'agent-verify', repoKey(root), 'runs', id);
  if (!existsSync(d)) return [];
  return readdirSync(d)
    .filter((f) => f.endsWith('.json'))
    .sort()
    .map((f) => JSON.parse(readFileSync(join(d, f), 'utf8')) as RunRecord);
}

/** Latest record of a kind whose hash still matches the current tests. */
export function current(root: string, id: string, kind: 'red' | 'run', hash: string): RunRecord | undefined {
  return records(root, id)
    .filter((r) => r.kind === kind && r.hash === hash)
    .pop();
}

/** A red record proves the case: it failed on the base code, with these exact tests. */
export function validRed(root: string, id: string, hash: string): RunRecord | undefined {
  return records(root, id)
    .filter((r) => r.kind === 'red' && r.result === 'fail' && r.hash === hash)
    .pop();
}
