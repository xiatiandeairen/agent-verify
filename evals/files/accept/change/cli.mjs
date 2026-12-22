#!/usr/bin/env node
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { add, clearDone, done, openCount } from './core/list.mjs';

const file = process.env.TODO_FILE || 'todo.json';
const load = () => (existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : []);
const save = (items) => writeFileSync(file, JSON.stringify(items));

const [cmd, arg] = process.argv.slice(2);
const items = load();
if (cmd === 'add') save(add(items, arg || ''));
else if (cmd === 'done') save(done(items, Number(arg)));
else if (cmd === 'clear-done') save(clearDone(items));
else if (cmd === 'list') {
  items.forEach((it, i) => console.log(`${i + 1}. [${it.done ? 'x' : ' '}] ${it.title}`));
  console.log(`${openCount(items)} open`);
} else {
  console.log('usage: todo add <title> | done <n> | clear-done | list');
  process.exitCode = cmd ? 2 : 0;
}
