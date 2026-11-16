// A3.1 Swift scanning: tags on XCTest and Swift Testing, -only-testing ids,
// body-scoped hashes, skip detection. Plus R5 skip-without-quarantine.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { afterEach, test } from 'node:test';
import { scanSwift } from '../src/scan.ts';
import { makeRepo, type Repo } from './helpers.ts';

const SRC = `import XCTest
import Testing
@testable import Shop

final class OrderTests: XCTestCase {
    // case: CASE-ORDER-7
    func testDoubleSubmitCreatesOneOrder() throws {
        let s = OrderService()
        s.submit("a"); s.submit("a")
        XCTAssertEqual(s.orders.count, 1, "brace in string { ok")
    }

    func testHelperUntagged() {
        XCTAssertTrue(true)
    }
}

@Suite struct PriceRules {
    // case: CASE-PRICE-3, CASE-PRICE-4
    @Test("discounts stack")
    func discountsStack() {
        #expect(Price.apply([0.1, 0.1], to: 100) == 81)
    }

    // case: CASE-PRICE-5
    @Test(.disabled("flaky"))
    func rounding() {}
}
`;

test('A3.1 XCTest and Swift Testing tags, ids and only-testing identifiers', () => {
  const refs = scanSwift('ShopTests/OrderTests.swift', SRC, false);
  const by = Object.fromEntries(refs.map((r) => [r.name, r]));
  assert.deepEqual(Object.keys(by).sort(), ['discountsStack', 'rounding', 'testDoubleSubmitCreatesOneOrder', 'testHelperUntagged']);
  assert.deepEqual(by.testDoubleSubmitCreatesOneOrder.ids, ['CASE-ORDER-7']);
  assert.equal(by.testDoubleSubmitCreatesOneOrder.onlyTesting, 'ShopTests/OrderTests/testDoubleSubmitCreatesOneOrder');
  assert.deepEqual(by.testHelperUntagged.ids, []);
  assert.deepEqual(by.discountsStack.ids, ['CASE-PRICE-3', 'CASE-PRICE-4']);
  assert.equal(by.discountsStack.kind, 'swift-testing');
  assert.equal(by.discountsStack.onlyTesting, 'ShopTests/PriceRules/discountsStack()');
  assert.equal(by.rounding.skipped, true);
  assert.equal(by.discountsStack.skipped, false);
});

test('A3.1 hash changes only when that test body changes', () => {
  const h = (s: string) => Object.fromEntries(scanSwift('ShopTests/OrderTests.swift', s, false).map((r) => [r.name, r.hash]));
  const a = h(SRC);
  const b = h(SRC.replace('#expect(Price.apply([0.1, 0.1], to: 100) == 81)', '#expect(Price.apply([0.1, 0.1], to: 100) == 80)'));
  assert.notEqual(a.discountsStack, b.discountsStack);
  assert.equal(a.testDoubleSubmitCreatesOneOrder, b.testDoubleSubmitCreatesOneOrder);
});

let repo: Repo;
afterEach(() => repo?.cleanup());

test('A3 R5 a skipped tagged test whose case is active is rejected', () => {
  repo = makeRepo({ 'README.md': 'x\n' });
  assert.equal(repo.commit('chore: base').code, 0);
  assert.equal(repo.av('hooks', 'install').code, 0);
  repo.write('cases/price.yaml', 'cases:\n  - id: CASE-PRICE-5\n    intent: 金额四舍五入到分\n    layer: contract\n    status: proposed\n');
  repo.write('ShopTests/PriceTests.swift', SRC.slice(SRC.indexOf('@Suite')));
  const r = repo.av('check');
  assert.match(r.out, /\[R2\].*CASE-PRICE-3/);
  repo.write('cases/price.yaml', 'cases:\n  - id: CASE-PRICE-5\n    intent: 金额四舍五入到分\n    layer: contract\n    status: active\n');
  assert.match(repo.av('check').out, /\[R5\].*rounding 被跳过/);
});

test('A2.3 a second worktree reads the same red records', () => {
  repo = makeRepo({ 'agent-verify.yaml': 'tests: ["tests/**"]\n', 'src/order.txt': 'bug\n' });
  assert.equal(repo.commit('chore: base').code, 0);
  repo.write('cases/order.yaml', 'cases:\n  - id: CASE-ORDER-1\n    intent: 只生成一单\n    layer: integration\n    status: active\n    cmd: sh tests/order.sh\n');
  repo.write('tests/order.sh', '# case: CASE-ORDER-1\ngrep -q dedupe src/order.txt\n');
  assert.equal(repo.av('red', 'CASE-ORDER-1').code, 0);
  repo.write('src/order.txt', 'dedupe\n');
  assert.equal(repo.commit('fix: dedupe').code, 0);
  const wt = join(repo.home, 'wt2');
  assert.equal(repo.git('worktree', 'add', '-q', '--detach', wt).code, 0);
  const r = spawnSync(process.execPath, [join(import.meta.dirname, '..', 'bin', 'agent-verify.js'), 'report', '--base', 'HEAD~1'], { cwd: wt, env: repo.env, encoding: 'utf8' });
  assert.match(r.stdout, /修复前红过/);
});
