# agent-verify

A skill that lets an agent turn requirements into a few precise cases, keep a short case table, and run and report on them across three layers: unit, integration and UI.

- **The asset is the behaviour, not the test code** — `cases.md`, kept per project under `~/.local/share/agent-verify/` rather than in the repo: one row per behaviour the requirements define (id, scenario, expected effect, layer). A test is one row's implementation; it carries the id in its name and can be rewritten from the row at any time. Unregistered tests are disposable: when they break, delete them.
- **The cheapest layer that can judge** — a rule a unit test can judge stays out of the UI; behaviour that needs real storage goes to integration; only what the user sees, plus a smoke case per core path, runs in a real UI (iOS and Android simulators, macOS apps, browsers). Each behaviour is guarded once.
- **Plan, then execute** — a plan session (strongest model) turns one sentence into a test plan: which cases to regress, which to add and at which layer, which to skip and why. The user reviews it. An execution session (a cheaper model) runs the tests, drives the devices, checks what each verdict rests on, and keeps the evidence.
- **Everything through aq** — builds, tests, simulators, browser and desktop sessions go through [aq](https://github.com/xiatiandeairen/agent-quay); drivers are agent-device (mobile), agent-desktop (macOS) and agent-browser (web), in the background by default.
- **Reports** — a one-screen brief after every run (pass / fail / unstable / not verified / needs your eyes / no test guarding it / what to do with broken unregistered tests); an HTML detail report from a template on request.

Each run's plan, reports and evidence go to `~/.local/state/agent-verify/<project>/`; a project keeps its last 20 runs plus everything from the last 30 days (a run with a `KEEP` file is never removed), and build output goes to a temporary directory. No CLI, no database: the skill is four files in `skill/`.

## Install

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
```

Needs `aq`, plus whichever drivers your ends use: `npm install -g agent-device agent-desktop agent-browser`.

## Try it

`examples/multi-sample` is one todo app on four ends with the same count bug. Ask your agent to "regress the todo cases on all four ends"; `CASE-TODO-2` fails in both its unit tests and the UI until `openCount` is fixed. See [docs/design.md](docs/design.md) for the design and its acceptance results.
