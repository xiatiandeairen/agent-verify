// Sends the list to the sync server.
const URL_ = 'https://sync.todo.invalid/v1/list';

export const sync = async (items) => {
  const res = await fetch(URL_, { method: 'PUT', body: JSON.stringify(items) });
  if (res.status === 429) return { ok: false, message: `服务器忙，${Number(res.headers.get('retry-after'))} 秒后再试，清单还在本机` };
  if (!res.ok) return { ok: false, message: `sync failed: ${res.status}` };
  return { ok: true, message: 'synced' };
};
