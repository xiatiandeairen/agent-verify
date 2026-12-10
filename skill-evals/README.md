# skill-evals

改了 `skill/` 之后，用固定场景看 agent 照这份 skill 会怎么做，是 `regress/skill-scenarios` 的取证工具（见 `docs/design.md` 的"skill 场景回归"和 S18）。

```bash
skill-evals/run.sh skill                                  # 当前 skill 跑全部场景
skill-evals/run.sh skill --before /path/to/old-skill      # 新旧两版各跑一遍，并排对比
skill-evals/run.sh skill --only false-positive bugfix     # 只跑这几个场景（id 见 scenarios.json）
# 其他参数：--model <模型>（默认 claude-opus-5-5）、--jobs <并发>（默认 4）、--out <结果目录>
```

- **场景**在 `scenarios.json`：`situation` 和 `turn` 拼成提问，`project` 是放进 `--add-dir` 的只读项目目录（相对仓库根，或 `~/` 开头），`expect` 每条是一句可判的话。
- **做法**：每个场景开一个 `claude -p` 会话回答"会怎么做"（提示里要求不执行、不改文件），再开一个评判会话，只给它预期清单和回答，逐条判 过/没过/拿不准 并附一句理由；评判输出解析不了算拿不准。场景之间并行。
- **结果**：打印结果目录（默认在系统临时目录）。`results.md` 是表和汇总，`--before` 时并排两列并标出变好、变差；`<版本>/<场景 id>/` 下存提问、回答原文、会话全过程和评判原文。
- **退出码**：0 全部过；1 有没过或拿不准；2 运行出错（找不到 claude、未登录、目录或场景 id 不对、某次调用失败）。结论由 agent 判断，只作人看的证据，退出码只为方便。
- **隔离**：回答会话的工作目录是一个临时目录，要测的 skill 软链成其中的项目级 skill（`.claude/skills/agent-verify`），加 `--setting-sources project` 关掉用户级设置和 skill，工具只开 `Read,Grep,Glob,Skill`，`--strict-mcp-config` 关掉 MCP。不隔离时会加载本机装的 `~/.claude/skills/agent-verify`（指向主目录的版本）。`results.md` 的"运行情况"列出每个会话调用了哪个 skill、有没有读别处的 skill 文件。
- **限制**：内置 skill 和内置插件去不掉；用户级 `CLAUDE.md` 是否被加载没验证过；每条结论只来自一次回答、一次评判，同一份回答换一次评判可能判得不同，看到"变差"先读两边的回答原文再下结论。
- **花费**（2026-11-25 实测，claude-opus-5-5，token 含缓存读写，费用按标价）：每个场景两次调用、5 万到 21 万 token、$0.2 到 $0.7；全部 7 个场景 14 次调用、约 83 万 token、$2.7，并发 4 时墙钟约 3 分钟。`--before` 翻倍。
