import { onScopeDispose, reactive, toRaw } from "vue";
import type { Book } from "./useTypeset";

type Draft = { book: Book; index: number };

function openDrafts(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open("typeset", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("drafts");
    request.onerror = () => reject(request.error);
    request.onsuccess = () => resolve(request.result);
  });
}

export function useTypesetDrafts(books: Map<string, Book>) {
  const positions = reactive(new Map<string, number>());
  const state = reactive({
    paths: [] as string[],
    pending: false,
    ready: false,
    error: "",
  });
  const database = openDrafts();
  async function transaction<T>(
    mode: IDBTransactionMode,
    run: (store: IDBObjectStore) => IDBRequest<T>,
  ): Promise<T> {
    const db = await database;
    return new Promise((resolve, reject) => {
      const tx = db.transaction("drafts", mode);
      const request = run(tx.objectStore("drafts"));
      tx.oncomplete = () => resolve(request.result);
      tx.onabort = () => reject(tx.error);
    });
  }
  transaction("readonly", store => store.getAllKeys())
    .then(keys => {
      state.paths = keys.map(String);
    })
    .catch(() => { state.error = "无法打开本机草稿库，编辑内容仅在当前会话保留。"; })
    .finally(() => { state.ready = true; });

  let timer: number | undefined;
  let pending: { path: string; draft: Draft } | undefined;
  let writing = 0;
  async function flush() {
    window.clearTimeout(timer);
    if (!pending) return;
    const { path, draft } = pending;
    pending = undefined;
    writing++;
    try {
      await transaction("readwrite", store => store.put(draft, path));
      if (!state.paths.includes(path)) state.paths.push(path);
      state.error = "";
    } catch {
      state.error = "草稿保存失败，请检查本机存储空间后重试。";
    } finally {
      writing--;
      state.pending = !!pending || writing > 0;
    }
  }
  function save(path: string, book: Book, index: number) {
    if (pending && pending.path !== path) void flush();
    positions.set(path, index);
    // Store only the edited book. Vue proxies cannot be cloned by IndexedDB.
    pending = { path, draft: { book: toRaw(book), index } };
    state.pending = true;
    window.clearTimeout(timer);
    timer = window.setTimeout(flush, 350);
  }
  function onVisibility() {
    if (document.hidden) void flush();
  }
  window.addEventListener("pagehide", flush);
  document.addEventListener("visibilitychange", onVisibility);
  onScopeDispose(() => {
    window.removeEventListener("pagehide", flush);
    document.removeEventListener("visibilitychange", onVisibility);
    void flush();
    void database.then(db => db.close(), () => {});
  });
  async function restore(path: string) {
    await flush();
    const draft: Draft = await transaction("readonly", store => store.get(path));
    if (!draft?.book?.chapters?.length) throw Error("草稿为空或已损坏。");
    positions.set(path, draft.index);
    books.set(path, draft.book);
  }
  async function remove(path: string) {
    await flush();
    await transaction("readwrite", store => store.delete(path));
    state.paths = state.paths.filter(p => p !== path);
  }
  return { state, positions, save, flush, restore, remove };
}
