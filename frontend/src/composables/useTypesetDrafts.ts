import { initializeVolumes } from "./typesetVolumes";
import { onScopeDispose, reactive, toRaw } from "vue";
import type { Artwork, Book } from "./useTypeset";

type Draft = { removeCover: boolean; book?: Book; index: number; images?: Artwork[] };

function openDrafts(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open("typeset", 2);
    request.onupgradeneeded = (event) => {
      if (event.oldVersion < 1) request.result.createObjectStore("drafts");
      // Keep cache references accessible without deserializing every book on startup.
      request.result.createObjectStore("assets");
    };
    request.onerror = () => reject(request.error);
    request.onsuccess = () => resolve(request.result);
  });
}

export function useTypesetDrafts(books: Map<string, Book>, imagesByPath: Map<string, Artwork[]>, removedCovers: Set<string>) {
  const assetPaths = new Map<string, string[]>();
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
    run: (store: IDBObjectStore, assets: IDBObjectStore) => IDBRequest<T>,
  ): Promise<T> {
    const db = await database;
    return new Promise((resolve, reject) => {
      const tx = db.transaction(["drafts", "assets"], mode);
      const request = run(tx.objectStore("drafts"), tx.objectStore("assets"));
      tx.oncomplete = () => resolve(request.result);
      tx.onabort = () => reject(tx.error);
    });
  }
  transaction("readonly", (store, assets) => {
    const refs = assets.getAll();
    refs.onsuccess = () => {
      for (const { path, paths } of refs.result) assetPaths.set(path, paths);
    };
    return store.getAllKeys();
  })
    .then(keys => { state.paths = keys.map(String); })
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
      const paths = draft.images?.filter(image => !image.sourceKey).map(image => image.path) ?? [];
      if (!draft.book && !draft.images?.length && !draft.removeCover) {
        await deleteDraft(path);
      } else {
        await transaction("readwrite", (store, assets) => {
          if (paths.length) assets.put({ path, paths }, path);
          else assets.delete(path);
          return store.put(draft, path);
        });
        assetPaths.set(path, paths);
        if (!state.paths.includes(path)) state.paths.push(path);
      }
      state.error = "";
    } catch {
      state.error = "草稿保存失败，请检查本机存储空间后重试。";
    } finally {
      writing--;
      state.pending = !!pending || writing > 0;
    }
  }
  function save(path: string, book: Book | undefined, index: number) {
    if (pending && pending.path !== path) void flush();
    positions.set(path, index);
    // Store only the edited book. Vue proxies cannot be cloned by IndexedDB.
    const images = imagesByPath.get(path)?.map(image => ({ ...image }));
    pending = { path, draft: { removeCover: removedCovers.has(path), book: toRaw(book), index, images } };
    state.pending = true;
    window.clearTimeout(timer);
    timer = window.setTimeout(flush, 350);
  }
  function rememberPosition(path: string, book: Book, index: number) {
    // A deleted draft stays open in the editor. Navigation alone must not recreate it.
    positions.set(path, index);
    if (pending?.path === path) pending.draft.index = index;
    else if (state.paths.includes(path)) save(path, book, index);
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
    if (!draft?.book?.chapters?.length && !draft?.images?.length && !draft?.removeCover) throw Error("草稿为空或已损坏。");
    positions.set(path, draft.index);
    if (draft.book) {
      initializeVolumes(draft.book);
      books.set(path, draft.book);
    }
    if (draft.removeCover) removedCovers.add(path);
    else removedCovers.delete(path);
    if (draft.images?.length) imagesByPath.set(path, draft.images);
    else imagesByPath.delete(path);
  }
  async function deleteDraft(path: string) {
    await transaction("readwrite", (store, assets) => {
      assets.delete(path);
      return store.delete(path);
    });
    assetPaths.delete(path);
    state.paths = state.paths.filter(p => p !== path);
  }
  async function remove(path: string) {
    await flush();
    await deleteDraft(path);
  }
  return { state, positions, assetPaths, save, rememberPosition, flush, restore, remove };
}
