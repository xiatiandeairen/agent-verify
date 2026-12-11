# agent-verify

A skill plus a small CLI: the rules you set for a project become checks kept in the repo, and before each delivery the agent runs them, records every result with evidence, gets an independent review, and hands you a short report.

- **Rules live in the repo**: one directory per rule, `.agents/verify/constraints/<area>/<name>/`, holding `rule.yaml` (the rule, why it exists, how it is checked: `lint`, `compile`, `unit`, `integration`, `white-box`, `ui-test`, `e2e`, `script` or `human`, plus optional preparation and when to skip, update or remove it), the rule's own check script, and sample patches that test the check itself. Format: [skill/land.md](skill/land.md).
- **The agent runs, `av` records**: before delivery the agent runs every rule that applies, fixing code until each passes. `av start` hands out a run id and the rule list, `av record` logs each result with evidence (pass, skipped with a reason, needs your look with advice, or can't run), `av review` stores an independent reviewer's verdict, and `av end` refuses to finish until every rule is recorded, then prints a short report (`--html` for a page). Steps: [skill/run.md](skill/run.md).

`av` makes no judgment of its own and never calls a model. Run records live in `~/.local/state/agent-verify/<project>/runs/<id>/`.

## Install

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
cargo install --path cli
```

Needs `git`, plus the tools your checks call. Checks that need a device borrow and return it themselves (on this setup through [aq](https://github.com/xiatiandeairen/agent-quay)).

## Try it

`examples/multi-sample` is one todo app on four ends with seven rules in `examples/multi-sample/.agents/verify/`. From that directory run `av start` to see them, record a few results with `av record`, add a review with `av review`, and finish with `av end`.
