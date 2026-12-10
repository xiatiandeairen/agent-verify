# agent-verify

A skill plus a small CLI that turn the constraints you set for a project into machine checks, prove that each check actually works, and hand you an acceptance report at delivery. Every verdict in the report comes from a check or from you, never from the agent that wrote the code.

- **Constraints live in the repo**: `.agents/verify/constraints/<area>/<name>.yaml`, one file per constraint (`when`, `expect`, `why`, and how it is verified: `lint`, `test`, `script`, `ui-test`, `e2e`, or `human`). Checks written for constraints go in `.agents/verify/checks/`; the project's own tests and lint configs stay where they are. Format: [skill/land.md](skill/land.md).
- **Samples prove the check**: each machine-checked constraint has sample patches next to it (should block, should pass, scope, edge cases, known bypasses). `av prove <constraint>` applies each one to a copy of the project, runs the check three times and records a proof keyed by a fingerprint; change the constraint, the check or a sample and the proof is void.
- **Acceptance at delivery**: `av accept start` re-proves what changed, runs every cheap check and the costly ones picked for this change; `av accept finish` writes a one-screen summary and a full HTML report ("met", "not met", "for you to look at", with evidence). Steps: [skill/accept.md](skill/accept.md).
- **`av status`** shows where every constraint stands: proved, void, unproven, human, gaps, and how often each one blocked.

`av` never calls a model or the network. Proofs live in `~/.cache/agent-verify/<project>/`, run records and reports in `~/.local/state/agent-verify/<project>/`, evidence you approved in `~/.local/share/agent-verify/<project>/`.

## Install

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
cargo install --path cli
```

Needs `git`, plus the tools your checks call. Checks that need a device borrow and return it themselves (on this setup through [aq](https://github.com/xiatiandeairen/agent-quay)).

## Try it

`examples/multi-sample` is one todo app on four ends with three constraints in `examples/multi-sample/.agents/verify/`. From that directory run `av prove arch/logic-no-ui` and `av status`. Then break `openCount` in `web/todo.mjs` and run `av accept start "count fix"`: `todo/open-count` blocks.
