// Thin git helpers plus a "tree" abstraction so check can compare
// HEAD, the index (staged) and the working tree with the same code.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { isAbsolute, join, resolve } from 'node:path';

export function git(cwd: string, args: string[], allowFail = false): string {
  const r = spawnSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 256 << 20 });
  if (r.status !== 0) {
    if (allowFail) return '';
    throw new Error(`git ${args.join(' ')}: ${(r.stderr || '').trim()}`);
  }
  return r.stdout;
}

export function repoRoot(cwd: string): string {
  return git(cwd, ['rev-parse', '--show-toplevel']).trim();
}

/** Shared by all worktrees of one repository. */
export function commonDir(root: string): string {
  const d = git(root, ['rev-parse', '--git-common-dir']).trim();
  return realpathSync(isAbsolute(d) ? d : resolve(root, d));
}

export function hasCommit(root: string, rev = 'HEAD'): boolean {
  return git(root, ['rev-parse', '--verify', '--quiet', `${rev}^{commit}`], true).trim() !== '';
}

export function revParse(root: string, rev: string): string {
  return git(root, ['rev-parse', `${rev}^{commit}`]).trim();
}

export interface Tree {
  name: string;
  list(): string[];
  read(path: string): string | null;
}

export function commitTree(root: string, rev: string): Tree {
  if (!hasCommit(root, rev)) return { name: rev, list: () => [], read: () => null };
  return {
    name: rev,
    list: () => git(root, ['ls-tree', '-r', '--name-only', '-z', rev]).split('\0').filter(Boolean),
    read: (p) => {
      const r = spawnSync('git', ['show', `${rev}:${p}`], { cwd: root, encoding: 'utf8', maxBuffer: 256 << 20 });
      return r.status === 0 ? r.stdout : null;
    },
  };
}

export function indexTree(root: string): Tree {
  return {
    name: 'index',
    list: () => git(root, ['ls-files', '-z']).split('\0').filter(Boolean),
    read: (p) => {
      const r = spawnSync('git', ['show', `:${p}`], { cwd: root, encoding: 'utf8', maxBuffer: 256 << 20 });
      return r.status === 0 ? r.stdout : null;
    },
  };
}

export function workTree(root: string): Tree {
  return {
    name: 'worktree',
    list: () =>
      git(root, ['ls-files', '-z', '--cached', '--others', '--exclude-standard'])
        .split('\0')
        .filter((p) => p && existsSync(join(root, p)) && statSync(join(root, p)).isFile()),
    read: (p) => {
      const f = join(root, p);
      return existsSync(f) ? readFileSync(f, 'utf8') : null;
    },
  };
}

/**
 * Base commit for reports: merge-base with main/master on a side branch;
 * otherwise HEAD while there are uncommitted changes, or HEAD~1 once they are committed.
 */
export function defaultBase(root: string): string {
  const head = git(root, ['rev-parse', 'HEAD'], true).trim();
  for (const main of ['main', 'master']) {
    if (!hasCommit(root, main)) continue;
    const mb = git(root, ['merge-base', 'HEAD', main], true).trim();
    if (mb && mb !== head) return mb;
  }
  const clean = git(root, ['status', '--porcelain'], true).trim() === '';
  return clean && hasCommit(root, 'HEAD~1') ? 'HEAD~1' : 'HEAD';
}
