// Executes cases and writes run/red records.
//   cmd case            → sh -c <cmd>
//   XCTest/Swift Testing → xcodebuild test -only-testing:... on a simulator
//   E2E flow            → agent-device test <flow> --maestro on the same simulator
// Heavy work goes through aq (queue + device lending) when it is installed;
// AGENT_VERIFY_QUEUE=none runs directly (used by agent-verify's own tests).
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { loadConfig, type Config } from './config.ts';
import { git, hasCommit, revParse, workTree } from './git.ts';
import { loadRegistry, type Case } from './registry.ts';
import { byCase, caseHash, scanTree, type TestRef } from './scan.ts';
import { newEvidenceDir, repoKey, stamp, writeRecord, type RunRecord } from './state.ts';

interface Exec {
  code: number | null;
  out: string;
  log?: string;
}

const useAq = () => process.env.AGENT_VERIFY_QUEUE !== 'none' && spawnSync('sh', ['-c', 'command -v aq']).status === 0;

function execDirect(cmd: string[], cwd: string, logFile: string): Exec {
  const r = spawnSync(cmd[0], cmd.slice(1), { cwd, encoding: 'utf8', maxBuffer: 512 << 20 });
  const out = (r.stdout ?? '') + (r.stderr ?? '') + (r.error ? String(r.error) : '');
  writeFileSync(logFile, out);
  return { code: r.status, out, log: logFile };
}

/** aq run: queue the command, wait for a terminal status, read its log. */
function execAq(cmd: string[], cwd: string, logFile: string): Exec {
  const parse = (s: string) => {
    const line = s.trim().split('\n').filter(Boolean).pop() ?? '{}';
    try {
      return JSON.parse(line);
    } catch {
      return { status: 'error', message: s };
    }
  };
  let st = parse(spawnSync('aq', ['run', '--fresh', '--wait', '60', '--', ...cmd], { cwd, encoding: 'utf8' }).stdout ?? '');
  while (st.status === 'queued' || st.status === 'running')
    st = parse(spawnSync('aq', ['status', st.id, '--wait', '300'], { encoding: 'utf8' }).stdout ?? '');
  const out = st.log && existsSync(st.log) ? readFileSync(st.log, 'utf8') : JSON.stringify(st);
  writeFileSync(logFile, out);
  const code = st.status === 'ok' ? 0 : typeof st.exit_code === 'number' ? st.exit_code : null;
  return { code, out, log: logFile };
}

const exec = (cmd: string[], cwd: string, logFile: string) => (useAq() ? execAq(cmd, cwd, logFile) : execDirect(cmd, cwd, logFile));

/** Borrow one iOS simulator for the whole invocation. */
class Device {
  holdId?: string;
  udid?: string;
  acquire(): string {
    if (this.udid) return this.udid;
    if (process.env.AGENT_VERIFY_UDID) return (this.udid = process.env.AGENT_VERIFY_UDID);
    if (!useAq()) throw new Error('需要模拟器：安装 aq，或用 AGENT_VERIFY_UDID 指定一台');
    let st = JSON.parse(spawnSync('aq', ['hold', 'ios-sim', '--wait', '100'], { encoding: 'utf8' }).stdout.trim().split('\n').pop() || '{}');
    while (st.status === 'waiting') st = JSON.parse(spawnSync('aq', ['status', st.id, '--wait', '300'], { encoding: 'utf8' }).stdout.trim().split('\n').pop() || '{}');
    if (st.status !== 'held') throw new Error(`aq hold 失败：${JSON.stringify(st)}`);
    this.holdId = st.id;
    this.udid = st.devices?.[0]?.id;
    if (!this.udid) throw new Error(`aq 没有返回设备：${JSON.stringify(st)}`);
    return this.udid;
  }
  release() {
    if (this.holdId) spawnSync('aq', ['release', this.holdId], { encoding: 'utf8' });
    this.holdId = this.udid = undefined;
  }
}

function xcodeArgs(cfg: Config): string[] {
  if (cfg.xcode.workspace) return ['-workspace', cfg.xcode.workspace, '-scheme', cfg.xcode.scheme ?? ''];
  if (cfg.xcode.project) return ['-project', cfg.xcode.project, '-scheme', cfg.xcode.scheme ?? ''];
  throw new Error('agent-verify.yaml 缺少 xcode.project 或 xcode.workspace');
}

function cacheDir(root: string, ...sub: string[]) {
  const base = process.env.XDG_CACHE_HOME?.startsWith('/') ? process.env.XDG_CACHE_HOME : join(homedir(), '.cache');
  const d = join(base, 'agent-verify', repoKey(root), ...sub);
  mkdirSync(d, { recursive: true });
  return d;
}

function listFiles(dir: string, re: RegExp): string[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { recursive: true })
    .map(String)
    .filter((f) => re.test(f) && statSync(join(dir, f)).isFile())
    .map((f) => join(dir, f));
}

/** Screenshots and videos; agent-device names screenshots without an extension, so sniff the bytes. */
function mediaFiles(dir: string): string[] {
  return listFiles(dir, /./).filter((f) => {
    if (/\.(png|jpg|jpeg|mp4|mov)$/i.test(f)) return true;
    const b = readFileSync(f).subarray(0, 8);
    return b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47; // PNG
  });
}

interface Outcome {
  result: RunRecord['result'];
  weak: boolean;
  testsRun?: number;
  detail: string;
  exec: Exec;
  command: string[];
  runner: string;
  destination?: string;
  evidence: string[];
}

function runXcode(cfg: Config, dir: string, refs: TestRef[], dev: Device, ev: string): Outcome {
  const udid = dev.acquire();
  const bundle = join(ev, 'result.xcresult');
  const command = ['xcodebuild', 'test', ...xcodeArgs(cfg), '-destination', `id=${udid}`, '-resultBundlePath', bundle, ...refs.map((r) => `-only-testing:${r.onlyTesting}`)];
  const e = exec(command, dir, join(ev, 'xcodebuild.log'));
  const xc = [...e.out.matchAll(/Executed (\d+) tests?/g)].map((m) => +m[1]);
  const st = [...e.out.matchAll(/Test run with (\d+) tests?/g)].map((m) => +m[1]);
  const testsRun = Math.max(0, ...xc, ...st);
  const buildFailed = /\*\* (TEST )?BUILD FAILED \*\*|error: .*\n(.|\n)*\*\* TEST BUILD FAILED/.test(e.out) || (/ error: /.test(e.out) && testsRun === 0 && e.code !== 0);
  let result: RunRecord['result'];
  let detail: string;
  if (e.code === 0 && testsRun > 0) [result, detail] = ['pass', `${testsRun} 个测试通过`];
  else if (buildFailed) [result, detail] = ['fail', '编译失败（测试没有运行）'];
  else if (testsRun === 0) [result, detail] = ['error', '没有任何测试被执行：检查 -only-testing 标识和 scheme'];
  else [result, detail] = ['fail', `${testsRun} 个测试中有失败`];
  return { result, weak: buildFailed, testsRun, detail, exec: e, command, runner: 'xcodebuild', destination: `iOS Simulator ${udid}`, evidence: existsSync(bundle) ? [bundle] : [] };
}

function runFlows(cfg: Config, dir: string, refs: TestRef[], dev: Device, ev: string, dd: string): Outcome {
  const udid = dev.acquire();
  const app = cfg.xcode.app;
  const notes: string[] = [];
  if (app && cfg.xcode.bundleId) {
    // Build and install the app under test from this tree, so the flow exercises this code.
    const build = exec(['xcodebuild', 'build', ...xcodeArgs(cfg), '-destination', `id=${udid}`, '-derivedDataPath', dd], dir, join(ev, 'build.log'));
    const appPath = listFiles(join(dd, 'Build', 'Products'), new RegExp(`(^|/)${app}\\.app/Info\\.plist$`)).map((p) => dirname(p))[0];
    if (build.code !== 0 || !appPath)
      return { result: 'fail', weak: true, detail: '被测 App 编译失败', exec: build, command: ['xcodebuild', 'build'], runner: 'agent-device', destination: `iOS Simulator ${udid}`, evidence: [] };
    const inst = spawnSync('xcrun', ['simctl', 'install', udid, appPath], { encoding: 'utf8' });
    if (inst.status !== 0) notes.push(`安装失败：${inst.stderr}`);
  }
  const junit = join(ev, 'junit.xml');
  const command = ['agent-device', 'test', ...refs.map((r) => join(dir, r.file)), '--maestro', '--platform', 'ios', '--udid', udid, '--artifacts-dir', join(ev, 'artifacts'), '--reporter', `junit:${junit}`];
  // cwd = evidence dir: takeScreenshot also writes a copy into the cwd, which must not land in the repo.
  const e = execDirect(command, ev, join(ev, 'agent-device.log')); // simulator already lent by aq
  const x = existsSync(junit) ? readFileSync(junit, 'utf8') : '';
  const tests = +(x.match(/<testsuites?[^>]*\btests="(\d+)"/)?.[1] ?? 0);
  const failures = +(x.match(/<testsuites?[^>]*\bfailures="(\d+)"/)?.[1] ?? 0) + +(x.match(/<testsuites?[^>]*\berrors="(\d+)"/)?.[1] ?? 0);
  const evidence = mediaFiles(join(ev, 'artifacts'));
  let result: RunRecord['result'];
  let detail: string;
  if (!tests) [result, detail] = ['error', `agent-device 没有产出测试结果（退出码 ${e.code}）`];
  else if (failures || e.code !== 0) [result, detail] = ['fail', `${tests} 个流程中 ${failures || '有'} 个失败`];
  else [result, detail] = ['pass', `${tests} 个流程通过`];
  if (notes.length) detail += `；${notes.join('；')}`;
  return { result, weak: false, testsRun: tests, detail, exec: e, command, runner: 'agent-device', destination: `iOS Simulator ${udid}`, evidence };
}

function runCmd(c: Case, dir: string, ev: string): Outcome {
  const command = ['sh', '-c', c.cmd!];
  const e = exec(command, dir, join(ev, 'cmd.log'));
  const result = e.code === 0 ? 'pass' : e.code === null || e.code === 126 || e.code === 127 ? 'error' : 'fail';
  return { result, weak: false, detail: `退出码 ${e.code}`, exec: e, command, runner: 'cmd', evidence: [] };
}

export interface RunOptions {
  red?: boolean;
  /** red: code to prove failure against (default HEAD). */
  base?: string;
}

/**
 * run: execute cases on the working tree.
 * red: copy the case's current test files onto a temporary worktree of <base>
 *      and execute there; it must fail for the record to count.
 */
export function runCases(root: string, ids: string[], opts: RunOptions = {}): RunRecord[] {
  // Records are bound to a commit, and red checks out one: without HEAD there is nothing to bind to.
  if (!hasCommit(root)) throw new Error('仓库还没有提交：运行记录要绑定提交号，红过要在提交上建 worktree。先提交一次再运行');
  const tree = workTree(root);
  const cfg = loadConfig(tree);
  const { cases } = loadRegistry(tree, cfg);
  const refsByCase = byCase(scanTree(tree, cfg));
  const selected = ids.length ? ids : [...cases.values()].filter((c) => c.status === 'active').map((c) => c.id);
  const dev = new Device();
  const out: RunRecord[] = [];
  const dirty = git(root, ['status', '--porcelain']).trim() !== '';
  const head = revParse(root, 'HEAD');
  try {
    for (const id of selected) {
      const c = cases.get(id);
      if (!c) throw new Error(`${id} 没有登记在 ${cfg.casesDir}/`);
      const refs = (refsByCase.get(id) ?? []).filter((r) => !r.scratch);
      if (!refs.length) throw new Error(`${id} 没有任何测试挂着（缺少 case: 标签）`);
      const kind = opts.red ? 'red' : 'run';
      const ev = newEvidenceDir(root, id, kind);
      let dir = root;
      let commit = head;
      let wt: string | undefined;
      if (opts.red) {
        commit = revParse(root, opts.base ?? 'HEAD');
        wt = join(cacheDir(root, 'worktrees'), `${id}-${stamp()}`);
        git(root, ['worktree', 'add', '--detach', wt, commit]);
        for (const r of refs) {
          mkdirSync(dirname(join(wt, r.file)), { recursive: true });
          copyFileSync(join(root, r.file), join(wt, r.file));
        }
        dir = wt;
      }
      const t0 = Date.now();
      let o: Outcome;
      try {
        if (c.cmd) o = runCmd(c, dir, ev);
        else if (refs.some((r) => r.kind === 'flow')) {
          const dd = cacheDir(root, 'DerivedData', `${id}-${stamp()}`);
          try {
            o = runFlows(cfg, dir, refs.filter((r) => r.kind === 'flow'), dev, ev, dd);
          } finally {
            rmSync(dd, { recursive: true, force: true });
          }
        }
        else if (refs.every((r) => r.onlyTesting)) o = runXcode(cfg, dir, refs, dev, ev);
        else throw new Error(`${id} 的测试不是 Swift 测试或 E2E 流程，需要在登记表里写 cmd`);
      } finally {
        if (wt) {
          git(root, ['worktree', 'remove', '--force', wt], true);
          rmSync(wt, { recursive: true, force: true });
        }
      }
      const rec: RunRecord = {
        id,
        kind,
        result: o.result,
        weak: opts.red ? o.weak : false,
        hash: caseHash(refs),
        commit,
        dirty: opts.red ? false : dirty,
        startedAt: new Date(t0).toISOString(),
        durationMs: Date.now() - t0,
        runner: o.runner,
        destination: o.destination,
        testsRun: o.testsRun,
        command: o.command,
        exitCode: o.exec.code,
        detail: o.detail,
        log: o.exec.log,
        evidence: o.evidence,
      };
      writeRecord(root, rec);
      out.push(rec);
    }
  } finally {
    dev.release();
  }
  return out;
}
