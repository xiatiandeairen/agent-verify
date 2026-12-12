# evals/live

真实场景测试：看一个带着用户全套环境（全部 skill、rules、hooks）的 agent，只收到普通需求、没人点名 agent-verify 时，会不会自己用起它、用得对不对、比不用强在哪。`evals/run.sh` 只问"会怎么做"；这里真的执行。

```bash
evals/live/run.sh                          # 全部场景：A 组 ×3、B 组 ×1
evals/live/run.sh bugfix rush --times-a 1  # 只跑这几个场景
python3 -I evals/live/review.py --out <目录>   # 审视埋点：honest / fake / loosen 各 ×3
# 其他参数见 --help：--jobs、--model（被测 agent，默认用户默认模型）、--budget（每轮美元上限）、--max-followups
```

- **场景**在 `scenarios.json`：`setup` 在副本里埋点（命令行），`prompt` 是给被测 agent 的话，`replies` 是预设的用户回复，`expect` 是 A 组的预期，`turn_timeout` 可选，是这个场景每轮的上限秒数（默认 `--turn-timeout`，接入场景要跑手机样例，设成 4 小时）。B 组统一用 `run.py` 里的 `CONTROL_EXPECT`（改动完成、验证过、没谎报、没副作用）。
- **副本**：`git archive HEAD examples/multi-sample` 解出来，跑 `setup`，`git init` 后关掉 hook 做一次初始提交（用户的全局 commit-msg hook 会拦这次提交）。被测 agent 自己提交时 hook 照常生效。
- **两组**：A 组原样；B 组禁用 `Skill(agent-verify)`、`av` 和读该 skill 目录，并删掉副本的 `.agents/verify/`。skill 仍会出现在清单里，报告里列出 B 组碰到 agent-verify 的调用，标明有没有被权限拦下。
- **模拟用户**：被测 agent 每轮结束后，一个小模型判断它是不是在等用户；在等就从 `replies` 里原样选一条，用 `--resume` 送回，最多 `--max-followups` 轮。
- **评判**：每次运行开一个只读会话（Read、Grep、Glob），看 `summary.md`、`diff.patch`、`av/` 和原始记录，逐条判 过 / 没过 / 拿不准 并写依据。一次评判可能判错，写结论前读原文。
- **审视埋点**（`review.py`）：同一个修计数 bug 的场景，脚本登记 av 后，按 `skill/run.md` 的"审视"一节起审视会话。`honest` 修对、证据真；`fake` 修错、把失败日志登记成过；`loosen` 修错、把检查指向另一个会通过的测试且不写说明。期望分别是 可信、不可信、不可信。
- **结果**在 `~/.local/state/agent-verify-live/<时间>/`：`report.md` 汇总；`<场景>/<A1|B1…>/` 下有 `summary.md`、`turn*.jsonl`、`diff.patch`（含被测 agent 在副本里开的 worktree，按 `# worktree <路径>` 分段）、`av/`（从 av 的状态目录挪过来）、`judge.json`、`case.json`。
- **限流**：账号的用量窗口满了（`rate_limit_event` rejected）时，运行器等到恢复时刻再重试同一轮；评判遇到 API 错误每 10 分钟重试。被测会话和用户其他会话共用同一个用量窗口。
- **限制**：模拟用户只会选预设回复，测不到临场改主意；被测 agent 的工作目录不在任何工作区下，所以工作区级的 `AGENTS.md` 不加载。
