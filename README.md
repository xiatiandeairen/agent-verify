# agent-verify

A skill plus a small CLI that keep a project's constraints as data: the behaviours the requirements define and the code rules the project follows (dependency direction, module responsibilities, API conventions, patterns). Constraints evolve with the intents behind them, stay structurally sound, and are verified at the cheapest stage that can judge them.

- **Constraints live in the repo** — `.agents/verify/`, one YAML file per record, on the same branch as the code. Intents (principles, requirements, decisions) are the parents; constraints are written as `when` → `expect` with a scope and the guards that check them (stage × means: build, lint, unit, integration, e2e, llm, manual). Format: [skill/schema.md](skill/schema.md).
- **Scopes are declared by the project** — `scopes/<name>.yaml` maps a name to path globs; the tool never reads a build system. A directory move means editing one scope file.
- **`av` keeps the dataset sound** — `av check` (ids, references, scopes, refinement inside its parent, suspect links when a parent or source changes, unreviewed edits, guards), `av find <path|scope|id|words>` (what applies here, with parent chain and descendants), `av review <id> [--tree]` (record a confirmation). It never calls a model; semantic judgement (loosening, contradictions, duplicates) is the skill's job.
- **Plan, then execute** — a plan session (strongest model) turns one sentence into a test plan over the dataset; the user reviews it; an execution session (a cheaper model) runs tests and drives devices through [aq](https://github.com/xiatiandeairen/agent-quay), and reports.

Per-machine environment (test commands, build quirks) lives in `~/.local/share/agent-verify/<project>/env.md`; each run's plan, reports and evidence go to `~/.local/state/agent-verify/<project>/`.

## Install

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
cargo install --path cli
```

Needs `aq`, plus whichever drivers your ends use: `npm install -g agent-device agent-desktop agent-browser`.

## Try it

`examples/multi-sample` is one todo app on four ends with the same count bug, and its constraints are in `examples/multi-sample/.agents/verify/`. Run `av check` there, then ask your agent to "regress the todo constraints on all four ends"; `todo/CASE-TODO-2` fails until `openCount` is fixed. Migrating an old `cases.md`: `tools/migrate-cases.py`.
