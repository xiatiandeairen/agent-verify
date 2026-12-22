# agent-verify 核心场景

| 场景 | 情形 → 现在的效果 | 入口 |
| --- | --- | --- |
| 定一条约束 | 用户对 agent 说一条要长期守的约束 → 项目里多出 `.agents/verify/constraints/<领域>/<名字>/`，含 `constraint.yaml` 和必要的检查脚本、样例 | 对 agent 说"定成约束"（skill） |
| 交付前验证 | agent 改完代码后执行一次验证 → 每条约束都有通过、跳过、要人看或跑不了的结果，附证据，交付以 `av end` 的简报收尾 | `av start` → 必跑的 `required.py` 一次跑完、可选的逐条跑 → `av record` → `av review` → `av end` |
| 漏登记被拦 | 有约束没登记或没有审视结论就结束 → `av end` 退出码 3，列出缺哪条，不出报告 | `av end <编号>` |
| 约束文件写错 | `constraint.yaml` 格式不对 → `av start` 退出码 3，列出全部问题，什么也不建 | `av start` |
| 要人判断 | 有 human 约束、spec-review 拿不准的，或 agent 判断不了的 → `av end` 退出码 2，简报里列出要用户定的项和建议 | `av record --look --advice`，`av end` |
| 回看一次执行 | 用户想看某次验证的结果和证据 → 打开 `report.html`，自带图片和日志，可单独打开 | `av end <编号> --html` |
| 新项目第一次用 | 项目还没有 `.agents/verify/` 时要求交付前验证 → skill 先接入，建好目录和这次要验的约束 | 对 agent 说"交付前验证一下" |
