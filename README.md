# agent-verify

Test cases as a trusted asset for projects built by many AI agents.

- **Registry** — `cases/<area>.yaml` lists what the project guarantees: intent, layer, status. Tests point at cases with a `case:` tag; the registry never records test paths, so refactors don't touch it.
- **Red first** — `agent-verify red <id>` runs the case's current tests against the code before the change. It must fail, or the test can't catch anything. The record is bound to a hash of the tests.
- **Commit gate** — a git `commit-msg` hook rejects untagged tests, unknown ids, active cases without a red record, changes to registered cases without a `Case-Change:` reason, and skips without quarantine.
- **Reports** — `agent-verify report` prints a one-screen acceptance summary; `--detail` writes an HTML page with screenshots and logs.
- **Drivers** — XCTest/Swift Testing via `xcodebuild`, E2E flows (Maestro YAML subset) via [agent-device](https://github.com/callstackincubator/agent-device), anything else via a `cmd`. Desktop and browser tests are `cmd` scripts driving [agent-desktop](https://github.com/vercel-labs/agent-desktop) and [agent-browser](https://github.com/vercel-labs/agent-browser), which run in the background without taking the user's cursor or focus. Simulators and builds are queued through `aq` when it is installed.

Scratch tests (under any `Scratch/` directory) are allowed, never registered, and deleted when they fail.

## Install

```bash
npm install -g .                   # from a clone; Node >= 23.6 (not on npm yet)
agent-verify hooks install         # in the project repo; keeps existing hooks running
```

For E2E: `npm install -g agent-device@0.21.37` (mobile); desktop and browser scripts also need `npm install -g agent-desktop@1.3.1 agent-browser@0.43.0`.

## Use

```bash
agent-verify check                 # registry, tags, red records, case changes
agent-verify red CASE-ORDER-7      # prove the test fails on the code before the fix
agent-verify run                   # run all active cases
agent-verify report [--detail]     # acceptance report
```

Machine-local state follows XDG: records, evidence and reports in `$XDG_STATE_HOME/agent-verify/`, temporary worktrees in `$XDG_CACHE_HOME/agent-verify/`.

The agent-facing workflow is in [skill/SKILL.md](skill/SKILL.md); the design in [docs/design.md](docs/design.md); a runnable iOS example in [examples/ios-sample](examples/ios-sample).
