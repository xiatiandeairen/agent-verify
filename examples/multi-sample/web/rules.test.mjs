// Unit tests for the list rules in todo.mjs.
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

test('R1 add appends open items in order', () => {
  const todo = todoWith('milk', 'bread');
  assert.deepEqual(titles(todo.items()), ['milk', 'bread']);
  assert.deepEqual(dones(todo.items()), [false, false]);
});

test('R2 the title is trimmed', () => {
  const todo = todoWith('  milk  ');
  assert.deepEqual(titles(todo.items()), ['milk']);
});

test('R3 blank input is not added', () => {
  const todo = todoWith('milk');
  todo.add('');
  todo.add('   ');
  assert.deepEqual(titles(todo.items()), ['milk']);
});

test('R4 R5 done, then undo', () => {
  const todo = todoWith('milk');
  todo.toggle(0);
  assert.deepEqual(dones(todo.items()), [true]);
  todo.toggle(0);
  assert.deepEqual(dones(todo.items()), [false]);
});

test('av_todo_open_count_skips_done_items', () => {
  const todo = todoWith('a', 'b', 'c');
  todo.toggle(2);
  assert.equal(todo.openCount(), 2);
  todo.toggle(0);
  assert.equal(todo.openCount(), 1);
  todo.toggle(1);
  assert.equal(todo.openCount(), 0);
});

test('R9 clear done keeps the open items', () => {
  const todo = todoWith('a', 'b', 'c');
  todo.toggle(0);
  todo.toggle(2);
  todo.clearDone();
  assert.deepEqual(titles(todo.items()), ['b']);
  assert.deepEqual(dones(todo.items()), [false]);
});

test('R10 open only shows open items, off shows all', () => {
  const todo = todoWith('a', 'b');
  todo.toggle(1);
  assert.deepEqual(titles(todo.visible(true)), ['a']);
  assert.deepEqual(titles(todo.visible(false)), ['a', 'b']);
});
