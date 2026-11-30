import type { Page } from '@playwright/test';

/** Everything the origin keeps in `localStorage`, `sessionStorage`, IndexedDB and Cache Storage, as one text. */
export async function storageDump(page: Page): Promise<string> {
  return page.evaluate(async () => {
    const parts: string[] = [];
    for (const store of [localStorage, sessionStorage]) {
      for (let i = 0; i < store.length; i++) {
        const key = store.key(i) ?? '';
        parts.push(key, store.getItem(key) ?? '');
      }
    }
    const done = <T>(r: IDBRequest<T>) =>
      new Promise<T>((resolve, reject) => {
        r.onsuccess = () => resolve(r.result);
        r.onerror = () => reject(r.error);
      });
    for (const info of await indexedDB.databases()) {
      if (!info.name) continue;
      const db = await done(indexedDB.open(info.name));
      for (const name of Array.from(db.objectStoreNames))
        parts.push(
          name,
          JSON.stringify(await done(db.transaction(name).objectStore(name).getAll())),
        );
      db.close();
    }
    for (const key of await caches.keys()) {
      const cache = await caches.open(key);
      for (const req of await cache.keys()) {
        const answer = await cache.match(req);
        parts.push(req.url, answer ? await answer.text() : '');
      }
    }
    return parts.join('\n');
  });
}
