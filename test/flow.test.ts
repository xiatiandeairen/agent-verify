// Inner cases for the registry, red records, commit gate and report.
// Numbers match docs/design.md (A1.1 ...).
import assert from 'node:assert/strict';
import { chmodSync, existsSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { spawn } from 'node:child_process';
import { afterEach, test } from 'node:test';
import { CLI } from './helpers.ts';
import { CONFIG, caseYaml, makeRepo, ORDER_TEST, type Repo } from './helpers.ts';

let repo: Repo;
afterEach(() => repo?.cleanup());

/** Base commit with the bug, hooks installed. */
function buggyBase(): Repo {
  const r = makeRepo({ 'agent-verify.yaml': CONFIG, 'src/order.txt': 'bug\n', 'README.md': 'x\n' });
  assert.equal(r.commit('chore: base').code, 0);
  assert.equal(r.av('hooks', 'install').code, 0);
  return r;
}

test('run and red in a repo without commits explain that a commit is needed', () => {
  repo = makeRepo({ 'agent-verify.yaml': CONFIG, 'cases/order.yaml': caseYaml(), 'tests/order.sh': ORDER_TEST });
  for (const cmd of ['run', 'red']) {
    const r = repo.av(cmd, 'CASE-ORDER-1');
    assert.equal(r.code, 2);
    assert.match(r.out, /仓库还没有提交/);
    assert.doesNotMatch(r.out, /fatal:/);
  }
});

test('A1.1 registry entry without intent is rejected with file:line', () => {
  repo = buggyBase();
  repo.write('cases/order.yaml', 'cases:\n  - id: CASE-ORDER-1\n    layer: integration\n');
  const r = repo.av('check');
  assert.equal(r.code, 1);
  assert.match(r.out, /\[SCHEMA\] cases\/order\.yaml:2 .*缺少 intent/);
});

test('A1 proposed acceptance cases are listed for the user to confirm', () => {
  repo = buggyBase();
  repo.write('cases/order.yaml', caseYaml('proposed'));
  const r = repo.av('check');
  assert.equal(r.code, 0);
  assert.match(r.out, /等用户确认的验收场景（1）[\s\S]*CASE-ORDER-1 {2}连点两次只生成一单/);
});

test('A2 red on buggy base records proof; activation then passes the gate', () => {
  repo = buggyBase();
  repo.write('cases/order.yaml', caseYaml());
  repo.write('tests/order.sh', ORDER_TEST);
  assert.match(repo.av('check').out, /\[R3\].*CASE-ORDER-1 没有有效的红过记录/);
  const red = repo.av('red', 'CASE-ORDER-1');
  assert.equal(red.code, 0, red.out);
  assert.match(red.out, /已红过/);
  repo.write('src/order.txt', 'dedupe\n');
  assert.equal(repo.av('run', 'CASE-ORDER-1').code, 0);
  const c = repo.commit('fix: dedupe double submit');
  assert.equal(c.code, 0, c.out);
  // After committing on main, the default report covers the last commit.
  assert.match(repo.av('report').out, /^结论：通过（相对 \w+，涉及 1 条用例）/);
});

test('A2 a test that also passes on the base is not accepted as red', () => {
  repo = buggyBase();
  repo.write('cases/order.yaml', caseYaml());
  repo.write('tests/order.sh', '#!/bin/sh\n# case: CASE-ORDER-1\ntrue\n');
  const red = repo.av('red', 'CASE-ORDER-1');
  assert.equal(red.code, 1);
  assert.match(red.out, /抓不到问题/);
  const c = repo.commit('feat: add order case');
  assert.notEqual(c.code, 0);
  assert.match(c.out, /\[R3\]/);
});

test('A2.1 editing the test after red invalidates the record', () => {
  repo = buggyBase();
  repo.write('cases/order.yaml', caseYaml());
  repo.write('tests/order.sh', ORDER_TEST);
  assert.equal(repo.av('red', 'CASE-ORDER-1').code, 0);
  repo.write('tests/order.sh', ORDER_TEST + 'echo extra\n');
  assert.match(repo.av('check').out, /\[R3\].*CASE-ORDER-1/);
});

test('A2.3 records live under XDG_STATE_HOME and are shared by worktrees', () => {
  repo = buggyBase();
  repo.write('cases/order.yaml', caseYaml());
  repo.write('tests/order.sh', ORDER_TEST);
  assert.equal(repo.av('red', 'CASE-ORDER-1').code, 0);
  const stateRoot = join(repo.home, 'state', 'agent-verify');
  assert.ok(existsSync(stateRoot));
  assert.equal(existsSync(join(repo.dir, '.verify')), false);
  assert.equal(repo.git('status', '--porcelain').out.includes('state'), false);
  repo.write('src/order.txt', 'dedupe\n');
  assert.equal(repo.commit('fix: dedupe').code, 0);
  // A second worktree of the same repo sees the same records.
  const wt = join(repo.home, 'wt2');
  assert.equal(repo.git('worktree', 'add', '-q', wt).code, 0);
  assert.equal(readdirSync(stateRoot).length, 1);
  const r = repo.git('-C', wt, 'status');
  assert.equal(r.code, 0);
});

test('A3 R1 untagged test outside scratch is rejected; scratch test passes', () => {
  repo = buggyBase();
  repo.write('tests/helper.sh', 'true\n');
  let c = repo.commit('test: helper');
  assert.notEqual(c.code, 0);
  assert.match(c.out, /\[R1\] tests\/helper\.sh/);
  repo.git('reset', '-q');
  repo.rm('tests/helper.sh');
  repo.write('tests/scratch/try.sh', 'true\n');
  c = repo.commit('test: scratch');
  assert.equal(c.code, 0, c.out);
});

test('A3 R2 tag with unknown case id is rejected', () => {
  repo = buggyBase();
  repo.write('tests/order.sh', ORDER_TEST.replace('CASE-ORDER-1', 'CASE-ORDER-9'));
  const c = repo.commit('test: order');
  assert.notEqual(c.code, 0);
  assert.match(c.out, /\[R2\].*CASE-ORDER-9/);
});

function activeCaseCommitted(): Repo {
  const r = buggyBase();
  r.write('cases/order.yaml', caseYaml());
  r.write('tests/order.sh', ORDER_TEST);
  assert.equal(r.av('red', 'CASE-ORDER-1').code, 0);
  r.write('src/order.txt', 'dedupe\n');
  assert.equal(r.commit('fix: dedupe').code, 0);
  return r;
}

test('A3.2 changing a registered case needs a Case-Change trailer', () => {
  repo = activeCaseCommitted();
  repo.write('tests/order.sh', ORDER_TEST.replace('dedupe', 'dedup'));
  let c = repo.commit('test: loosen order check');
  assert.notEqual(c.code, 0);
  assert.match(c.out, /\[R4\].*CASE-ORDER-1.*没写理由/);
  // With a reason it still needs a fresh red (tests changed) ...
  c = repo.commit('test: rename marker\n\nCase-Change: CASE-ORDER-1 marker renamed with the requirement');
  assert.match(c.out, /\[R3\]/);
  // HEAD already has the fix, so prove the new test against the code before it.
  assert.equal(repo.av('red', 'CASE-ORDER-1', '--base', 'HEAD~1').code, 0);
  // ... and with both it goes through.
  c = repo.commit('test: rename marker\n\nCase-Change: CASE-ORDER-1 marker renamed with the requirement');
  assert.equal(c.code, 0, c.out);
});

test('A3.2 deleting a registered case needs a Case-Change trailer', () => {
  repo = activeCaseCommitted();
  repo.rm('tests/order.sh');
  repo.write('cases/order.yaml', 'cases: []\n');
  let c = repo.commit('chore: drop order case');
  assert.match(c.out, /\[R4\].*CASE-ORDER-1 被删除/);
  c = repo.commit('chore: drop order case\n\nCase-Change: CASE-ORDER-1 feature removed');
  assert.equal(c.code, 0, c.out);
});

test('A3 R5 quarantine needs an expiry date', () => {
  repo = activeCaseCommitted();
  repo.write('cases/order.yaml', caseYaml('quarantined'));
  const c = repo.commit('chore: quarantine\n\nCase-Change: CASE-ORDER-1 flaky on CI');
  assert.match(c.out, /\[R5\].*until/);
  repo.write('cases/order.yaml', caseYaml('quarantined', '    until: 2099-01-01\n'));
  assert.equal(repo.commit('chore: quarantine\n\nCase-Change: CASE-ORDER-1 flaky on CI').code, 0);
});

test('A3 hooks keep running the hook that was configured before', () => {
  repo = makeRepo({ 'agent-verify.yaml': CONFIG, 'a.txt': '1\n' });
  const prev = join(repo.home, 'prevhooks');
  repo.write('../prevhooks/commit-msg', '#!/bin/sh\ngrep -q "^feat\\|^fix\\|^chore\\|^test" "$1" || { echo "prev hook: bad type"; exit 1; }\n');
  repo.git('config', 'core.hooksPath', prev);
  chmodSync(join(prev, 'commit-msg'), 0o755);
  assert.equal(repo.av('hooks', 'install').code, 0);
  const bad = repo.commit('oops no type');
  assert.notEqual(bad.code, 0);
  assert.match(bad.out, /prev hook: bad type/);
  assert.equal(repo.commit('chore: ok').code, 0);
});

test('A5 brief report: result, red evidence, deleted scratch tests, gaps', () => {
  repo = buggyBase();
  repo.write('tests/scratch/a.sh', 'true\n');
  repo.write('tests/scratch/b.sh', 'true\n');
  assert.equal(repo.commit('test: scratch').code, 0);
  const base = repo.git('rev-parse', 'HEAD').out.trim();
  repo.rm('tests/scratch/a.sh');
  repo.rm('tests/scratch/b.sh');
  repo.write('cases/order.yaml', caseYaml());
  repo.write('tests/order.sh', ORDER_TEST);
  assert.equal(repo.av('red', 'CASE-ORDER-1').code, 0);
  let rep = repo.av('report', '--base', base).out;
  assert.match(rep, /结论：未通过/);
  assert.match(rep, /没有通过的运行记录：CASE-ORDER-1/);
  repo.write('src/order.txt', 'dedupe\n');
  assert.equal(repo.av('run').code, 0);
  rep = repo.av('report', '--base', base).out;
  assert.match(rep, /^结论：通过/);
  assert.match(rep, /✅ 通过 {2}\[验收\] 连点两次只生成一单（CASE-ORDER-1） {2}修复前红过/);
  assert.match(rep, /删除临时测试 2 条/);
  const detail = repo.av('report', '--base', base, '--detail').out;
  const html = detail.match(/详细报告：(.+\.html)/)?.[1];
  assert.ok(html && existsSync(html) && html.startsWith(join(repo.home, 'state')));
});

test('A4.2 concurrent runs keep separate evidence and records', async () => {
  repo = activeCaseCommitted();
  const once = () =>
    new Promise<number>((res) => spawn(process.execPath, [CLI, 'run', 'CASE-ORDER-1'], { cwd: repo.dir, env: repo.env }).on('exit', (c) => res(c ?? -1)));
  assert.deepEqual(await Promise.all([once(), once(), once()]), [0, 0, 0]);
  const runs = readdirSync(join(repo.home, 'state', 'agent-verify'));
  const dir = join(repo.home, 'state', 'agent-verify', runs[0]);
  assert.equal(readdirSync(join(dir, 'runs', 'CASE-ORDER-1')).filter((f) => f.endsWith('-run.json')).length, 3);
  assert.equal(readdirSync(join(dir, 'evidence', 'CASE-ORDER-1')).filter((f) => f.includes('-run')).length, 3);
});
