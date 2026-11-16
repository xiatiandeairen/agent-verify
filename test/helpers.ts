// Black-box helpers: a throwaway git repo, isolated from the machine's git
// config and XDG state, driven through the real CLI and real git hooks.
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const CLI = fileURLToPath(new URL('../bin/agent-verify.js', import.meta.url));

export interface Repo {
  dir: string;
  home: string;
  env: NodeJS.ProcessEnv;
  write(p: string, s: string): void;
  read(p: string): string;
  rm(p: string): void;
  git(...a: string[]): { code: number | null; out: string };
  av(...a: string[]): { code: number | null; out: string };
  commit(msg: string): { code: number | null; out: string };
  cleanup(): void;
}

export function makeRepo(files: Record<string, string> = {}): Repo {
  const home = mkdtempSync(join(tmpdir(), 'av-test-'));
  const dir = join(home, 'proj');
  mkdirSync(dir);
  const gitcfg = join(home, 'gitconfig');
  writeFileSync(gitcfg, '[user]\n\tname = t\n\temail = t@example.invalid\n[init]\n\tdefaultBranch = main\n');
  const env = {
    ...process.env,
    GIT_CONFIG_GLOBAL: gitcfg,
    GIT_CONFIG_NOSYSTEM: '1',
    XDG_STATE_HOME: join(home, 'state'),
    XDG_CACHE_HOME: join(home, 'cache'),
    AGENT_VERIFY_QUEUE: 'none',
  };
  const run = (cmd: string, args: string[], cwd = dir) => {
    const r = spawnSync(cmd, args, { cwd, env, encoding: 'utf8' });
    return { code: r.status, out: (r.stdout ?? '') + (r.stderr ?? '') };
  };
  const repo: Repo = {
    dir,
    home,
    env,
    write(p, s) {
      mkdirSync(dirname(join(dir, p)), { recursive: true });
      writeFileSync(join(dir, p), s);
    },
    read: (p) => readFileSync(join(dir, p), 'utf8'),
    rm: (p) => rmSync(join(dir, p), { force: true }),
    git: (...a) => run('git', a),
    av: (...a) => run(process.execPath, [CLI, ...a]),
    commit(msg) {
      run('git', ['add', '-A']);
      return run('git', ['commit', '-q', '-m', msg]);
    },
    cleanup: () => rmSync(home, { recursive: true, force: true }),
  };
  run('git', ['init', '-q']);
  for (const [p, s] of Object.entries(files)) repo.write(p, s);
  return repo;
}

/** A small non-Xcode project whose cases run through `cmd`. */
export const CONFIG = `tests: ["tests/**"]\nscratch: ["tests/scratch/**"]\n`;
export const ORDER_TEST = `#!/bin/sh\n# case: CASE-ORDER-1\ngrep -q dedupe src/order.txt\n`;
export const caseYaml = (status = 'active', extra = '') =>
  `cases:\n  - id: CASE-ORDER-1\n    intent: 连点两次只生成一单\n    layer: integration\n    status: ${status}\n    acceptance: true\n    cmd: sh tests/order.sh\n${extra}`;
