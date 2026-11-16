// Project config: agent-verify.yaml at the repo root. Everything has a default,
// so a project only writes what differs.
import { matchesGlob } from 'node:path';
import { parse } from 'yaml';
import type { Tree } from './git.ts';

export interface Config {
  casesDir: string;
  /** Swift test sources that must be tagged (unless scratch). */
  tests: string[];
  /** E2E flow files (Maestro YAML subset run by agent-device). */
  flows: string[];
  /** Scratch tests: never registered, delete when they fail. */
  scratch: string[];
  xcode: { project?: string; workspace?: string; scheme?: string; bundleId?: string; app?: string };
}

export const DEFAULTS: Config = {
  casesDir: 'cases',
  tests: ['**/*Tests/**/*.swift'],
  flows: ['e2e/**/*.yaml', 'e2e/**/*.yml'],
  scratch: ['**/Scratch/**'],
  xcode: {},
};

export function loadConfig(tree: Tree): Config {
  const raw = tree.read('agent-verify.yaml');
  const user = raw ? (parse(raw) ?? {}) : {};
  return { ...DEFAULTS, ...user, xcode: { ...DEFAULTS.xcode, ...(user.xcode ?? {}) } };
}

export const matchAny = (p: string, globs: string[]) => globs.some((g) => matchesGlob(p, g));

export function isScratch(cfg: Config, p: string) {
  return matchAny(p, cfg.scratch);
}
