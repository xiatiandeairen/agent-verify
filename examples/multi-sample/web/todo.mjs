// The todo list logic, shared by the page and the tests.

export const openCount = (items) => items.filter((i) => !i.done).length;

export const visibleItems = (items, openOnly) => (openOnly ? items.filter((i) => !i.done) : items);

// `storage` is localStorage in the page; anything with getItem/setItem works.
export function createTodo(storage, key = 'multitodo') {
  const read = () => { try { return JSON.parse(storage.getItem(key)) || []; } catch { return []; } };
  let items = read();
  const save = () => storage.setItem(key, JSON.stringify(items));
  return {
    items: () => items,
    openCount: () => openCount(items),
    visible: (openOnly) => visibleItems(items, openOnly),
    add(title) {
      const t = title.trim();
      if (!t) return false;
      items = [...items, { id: crypto.randomUUID(), title: t, done: false }];
      save();
      return true;
    },
    toggle(index) {
      items = items.map((it, i) => (i === index ? { ...it, done: !it.done } : it));
      save();
    },
    remove(index) {
      items = items.filter((_, i) => i !== index);
      save();
    },
    clearDone() {
      items = items.filter((it) => !it.done);
      save();
    },
  };
}
