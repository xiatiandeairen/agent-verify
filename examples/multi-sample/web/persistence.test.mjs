// Integration tests: a second list reads the same localStorage, as a reload would.
import test, { beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { createTodo } from './todo.mjs';

beforeEach(() => localStorage.clear());

test('CASE-TODO-6 the list and done state survive a reload', () => {
  const todo = createTodo(localStorage);
  ['a', 'b', 'c'].forEach((t) => todo.add(t));
  todo.toggle(1);
  const reloaded = createTodo(localStorage).items();
  assert.deepEqual(reloaded.map((i) => i.title), ['a', 'b', 'c']);
  assert.deepEqual(reloaded.map((i) => i.done), [false, true, false]);
});

test('CASE-TODO-7 a deleted item stays gone after a reload', () => {
  const todo = createTodo(localStorage);
  ['a', 'b'].forEach((t) => todo.add(t));
  todo.remove(0);
  assert.deepEqual(createTodo(localStorage).items().map((i) => i.title), ['b']);
});
