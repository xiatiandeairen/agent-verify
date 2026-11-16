#!/usr/bin/env node
import { readFileSync } from 'node:fs';
import { check, formatCheck } from './check.ts';
import { repoRoot } from './git.ts';
import { installHooks } from './hooks.ts';
import { buildReport, formatBrief, writeDetail } from './report.ts';
import { runCases } from './runner.ts';

const USAGE = `agent-verify <command>

  check [--staged] [--msg-file <f>] [--json]   检查登记表、标签、红过记录和用例改动（hook 用 --staged）
  red <case-id>... [--base <rev>]             在改动前的代码（默认 HEAD）上运行用例，必须失败才留下红过记录
  run [<case-id>...]                          在当前代码上运行用例（默认全部 active）
  report [--base <rev>] [--detail]            验收报告：默认简要文本；--detail 生成 HTML
  hooks install                               给当前仓库装提交检查（保留原有 hook）
`;

function flag(args: string[], name: string): string | undefined {
  const i = args.indexOf(name);
  if (i < 0) return undefined;
  const v = args[i + 1];
  args.splice(i, 2);
  return v;
}
function bool(args: string[], name: string): boolean {
  const i = args.indexOf(name);
  if (i >= 0) args.splice(i, 1);
  return i >= 0;
}

function main(argv: string[]): number {
  const [cmd, ...args] = argv;
  const root = repoRoot(process.cwd());
  switch (cmd) {
    case 'check': {
      const staged = bool(args, '--staged');
      const json = bool(args, '--json');
      const mf = flag(args, '--msg-file');
      const r = check(root, { staged, message: mf ? readFileSync(mf, 'utf8') : undefined });
      console.log(json ? JSON.stringify(r, null, 2) : formatCheck(r));
      return r.problems.some((p) => p.level === 'error') ? 1 : 0;
    }
    case 'red':
    case 'run': {
      const base = flag(args, '--base');
      if (cmd === 'red' && !args.length) {
        console.error('red 需要至少一个用例编号');
        return 2;
      }
      const recs = runCases(root, args, { red: cmd === 'red', base });
      let bad = 0;
      for (const r of recs) {
        const good = cmd === 'red' ? r.result === 'fail' : r.result === 'pass';
        if (!good) bad++;
        const verdict =
          cmd === 'red'
            ? r.result === 'fail'
              ? `✅ 已红过${r.weak ? '（弱证据：编译失败而非断言失败）' : ''}`
              : r.result === 'pass'
                ? '✗ 在改动前的代码上也通过了：这条测试抓不到问题，不算红过'
                : '✗ 没有执行成功，不算红过'
            : r.result === 'pass'
              ? '✅ 通过'
              : r.result === 'fail'
                ? '✗ 失败'
                : '✗ 没有执行成功';
        console.log(`${r.id}  ${verdict}  ${r.detail}\n    日志 ${r.log}${r.evidence.length ? `\n    证据 ${r.evidence.length} 项，在 ${r.evidence[0].split('/').slice(0, -1).join('/')}` : ''}`);
      }
      return bad ? 1 : 0;
    }
    case 'report': {
      const base = flag(args, '--base');
      const rep = buildReport(root, base);
      console.log(formatBrief(rep));
      if (bool(args, '--detail')) console.log(`\n详细报告：${writeDetail(root, rep)}`);
      return 0;
    }
    case 'hooks': {
      if (args[0] !== 'install') break;
      const { dir, previous } = installHooks(root);
      console.log(`已安装：core.hooksPath → ${dir}\n原有 hook 继续执行：${previous}`);
      return 0;
    }
  }
  console.log(USAGE);
  return cmd ? 2 : 0;
}

try {
  process.exitCode = main(process.argv.slice(2));
} catch (e) {
  console.error(`agent-verify: ${(e as Error).message}`);
  process.exitCode = 2;
}
