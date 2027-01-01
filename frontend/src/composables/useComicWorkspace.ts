import { onBeforeUnmount, ref, shallowRef, watch, type Ref } from "vue";
import type { QueuedFile } from "../types";
import { readComicDraft, type ComicBook } from "./comic";

const key = "comic-workspace";
type Snapshot = { books: { path: string; comic: ComicBook; chapters: string[] }[]; selected: string };

export function useComicWorkspace(
  queue: Ref<QueuedFile[]>, selected: Ref<string>, native: boolean,
  createFile: (path: string, book: ComicBook) => QueuedFile,
  processing: () => boolean,
) {
  const status = ref("");
  const error = ref("");
  const past = shallowRef<Snapshot[]>([]);
  const future = shallowRef<Snapshot[]>([]);
  let timer = 0;
  let restoring = false;
  let lastInput: Element | null = null;
  function endEdit() {
    lastInput = null;
  }

  if (native) {
    try {
      const saved = localStorage.getItem(key);
      if (saved) {
        queue.value = readComicDraft(saved).map(({ path, comic }) => createFile(path, comic));
        selected.value = queue.value[0]?.path ?? "";
        status.value = "已恢复草稿";
      }
    } catch {
      error.value = "无法读取漫画草稿。请重新导入素材，新编辑会覆盖旧草稿。";
    }
  }

  function save() {
    clearTimeout(timer);
    timer = 0;
    if (!native) return;
    try {
      const books = queue.value.map(({ path, comic }) => ({ path, comic }));
      if (books.length) localStorage.setItem(key, JSON.stringify(books));
      else localStorage.removeItem(key);
      status.value = books.length ? "草稿已保存" : "";
      error.value = "";
    } catch {
      status.value = "";
      error.value = "漫画草稿保存失败，退出后可能丢失更改。请检查本机存储空间。";
    }
  }
  function flush() {
    if (timer) save();
  }
  function background() {
    if (document.hidden) flush();
  }
  document.addEventListener("focusout", endEdit);
  window.addEventListener("pagehide", flush);
  document.addEventListener("visibilitychange", background);
  onBeforeUnmount(() => {
    flush();
    document.removeEventListener("focusout", endEdit);
    window.removeEventListener("pagehide", flush);
    document.removeEventListener("visibilitychange", background);
  });

  // Page paths and archive members never change. Share page identities (including
  // browser File handles) and copy only their mutable chapter names.
  function snapshot(): Snapshot {
    return {
      selected: selected.value,
      books: queue.value.map(({ path, comic }) => ({
        path, comic: { ...comic!, pages: comic!.pages.slice() },
        chapters: comic!.pages.map(p => p.chapter),
      })),
    };
  }
  let previous = snapshot();
  watch(selected, path => {
    if (previous.books.some(b => b.path === path)) previous.selected = path;
  });
  watch(queue, () => {
    const input = document.activeElement;
    const editing = input instanceof HTMLTextAreaElement || input instanceof HTMLInputElement &&
      ["text", "range", "number"].includes(input.type);
    if (processing()) {
      past.value = [];
      future.value = [];
    } else if (!restoring) {
      if (!editing || input !== lastInput) past.value = [...past.value.slice(-29), previous];
      future.value = [];
    }
    lastInput = editing && !restoring ? input : null;
    restoring = false;
    previous = snapshot();
    if (native) {
      status.value = "草稿保存中…";
      clearTimeout(timer);
      timer = window.setTimeout(save, 250);
    }
  }, { deep: true });

  function travel(redo: boolean) {
    const [source, destination] = redo ? [future, past] : [past, future];
    const target = source.value[source.value.length - 1];
    if (!target || restoring || processing()) return;
    destination.value = [...destination.value, previous];
    source.value = source.value.slice(0, -1);
    restoring = true;
    queue.value = target.books.map(({ path, comic, chapters }) => {
      comic.pages.forEach((page, i) => { page.chapter = chapters[i]; });
      return createFile(path, comic);
    });
    selected.value = target.books.some(book => book.path === target.selected)
      ? target.selected : target.books[0]?.path ?? "";
  }
  function retain(paths: Set<string>) {
    for (const state of [...past.value, ...future.value]) {
      for (const book of state.books) {
        paths.add(book.path);
        book.comic.pages.forEach(page => paths.add(page.path));
      }
    }
  }
  return { status, error, past, future, travel, retain, save };
}
