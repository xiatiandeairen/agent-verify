# OrderDemo

A minimal SwiftUI app with a deliberate bug: tapping "Place order" twice creates two orders. Use it to try the agent-verify flow end to end.

```bash
cp -R examples/ios-sample /tmp/order-demo && cd /tmp/order-demo
git init -q -b main && git add -A && git commit -qm "chore: base with double-submit bug"
agent-verify hooks install
```

Then follow [skill/SKILL.md](../../skill/SKILL.md): register `CASE-ORDER-7` (integration) and `CASE-ORDER-8` (e2e, acceptance) in `cases/order.yaml`, tag an XCTest and an `e2e/*.yaml` flow, `agent-verify red`, fix `OrderService.submit`, `agent-verify run`, commit, `agent-verify report --detail`. [docs/field-test.md](../../docs/field-test.md) records one such run.

The project uses Xcode synchronized folders (`type: syncedFolder` in `project.yml`, regenerate with `xcodegen`), so new test files are picked up without editing the project — `red` relies on that.
