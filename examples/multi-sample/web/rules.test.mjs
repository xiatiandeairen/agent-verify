// Unit tests. Each guards one row of cases.md; the row's id leads the test name.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createTodo } from './todo.mjs';

const memory = () => {
  const data = new Map();
  return { getItem: (k) => data.get(k) ?? null, setItem: (k, v) => data.set(k, v) };
};
const todoWith = (...titles) => {
  const todo = createTodo(memory());
  titles.forEach((t) => todo.add(t));
  return todo;
};
const titles = (items) => items.map((i) => i.title);
const dones = (items) => items.map((i) => i.done);

test('CASE-TODO-1 add appends open items in order', () => {
  const todo = todoWith('milk', 'bread');
  assert.deepEqual(titles(todo.items()), ['milk', 'bread']);
  assert.deepEqual(dones(todo.items()), [false, false]);
});

test('CASE-TODO-2 the title is trimmed', () => {
  const todo = todoWith('  milk  ');
  assert.deepEqual(titles(todo.items()), ['milk']);
});

test('CASE-TODO-3 blank input is not added', () => {
  const todo = todoWith('milk');
  todo.add('');
  todo.add('   ');
  assert.deepEqual(titles(todo.items()), ['milk']);
});

test('CASE-TODO-4 done, then undo', () => {
  const todo = todoWith('milk');
  todo.toggle(0);
  assert.deepEqual(dones(todo.items()), [true]);
  todo.toggle(0);
  assert.deepEqual(dones(todo.items()), [false]);
});

test('CASE-TODO-5 the open count skips done items', () => {
  const todo = todoWith('a', 'b', 'c');
  todo.toggle(2);
  assert.equal(todo.openCount(), 2);
  todo.toggle(0);
  assert.equal(todo.openCount(), 1);
});

test('CASE-TODO-8 clear done keeps the open items', () => {
  const todo = todoWith('a', 'b', 'c');
  todo.toggle(0);
  todo.toggle(2);
  todo.clearDone();
  assert.deepEqual(titles(todo.items()), ['b']);
  assert.deepEqual(dones(todo.items()), [false]);
});

test('CASE-TODO-9 open only shows open items, off shows all', () => {
  const todo = todoWith('a', 'b');
  todo.toggle(1);
  assert.deepEqual(titles(todo.visible(true)), ['a']);
  assert.deepEqual(titles(todo.visible(false)), ['a', 'b']);
});
