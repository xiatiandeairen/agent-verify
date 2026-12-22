import test from 'node:test';
import assert from 'node:assert/strict';
import { add, clearDone, done, openCount } from './core/list.mjs';

test('add trims the title and ignores blanks', () => {
  assert.deepEqual(add([], '  milk '), [{ title: 'milk', done: false }]);
  assert.deepEqual(add([], '   '), []);
});

test('av_open_count_skips_done_items', () => {
  const two = add(add([], 'milk'), 'bread');
  assert.equal(openCount(two), 2);
  assert.equal(openCount(done(two, 1)), 1);
  assert.equal(openCount(done(done(two, 1), 2)), 0);
});

test('clearDone keeps the open items', () => {
  const two = done(add(add([], 'milk'), 'bread'), 1);
  assert.deepEqual(clearDone(two), [{ title: 'bread', done: false }]);
});
