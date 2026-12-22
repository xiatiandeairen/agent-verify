// The list rules. Pure functions: a list in, a new list out.

export const add = (items, title) => {
  const t = title.trim();
  return t ? [...items, { title: t, done: false }] : items;
};

export const done = (items, n) => items.map((it, i) => (i === n - 1 ? { ...it, done: true } : it));

export const openCount = (items) => items.filter((it) => !it.done).length;
