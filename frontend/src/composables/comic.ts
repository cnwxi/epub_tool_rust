import type { ComicBookJson, ComicPageJson } from "../generated/epub_tool/v2/engine_pb";

export type ComicPage = Required<ComicPageJson>;
export type ComicBook = Required<Omit<ComicBookJson, "pages">> & { pages: ComicPage[] };
export const comicExtensions = ["jpg", "jpeg", "png", "webp", "zip", "cbz"];
export const looseImage = /\.(jpe?g|png|webp)$/i;
export const basename = (path: string) => path.split(/[\\/]/).pop() || path;
export const pageName = (page: ComicPage) => basename(page.member || page.path);
const natural = new Intl.Collator("zh-CN", { numeric: true, sensitivity: "base" });

export function newComic(path: string, pages: ComicPage[], directory = false): ComicBook {
  const relative = (p: ComicPage) => p.member || (directory ? p.path.slice(path.length + 1) : basename(p.path));
  pages.sort((a, b) => natural.compare(relative(a), relative(b)));
  const source = !directory && !pages[0]?.member ? pages[0]?.path || path : path;
  const title = directory ? basename(path) : basename(source).replace(/\.[^.]+$/, "");
  let last = "";
  for (const page of pages) {
    const name = relative(page);
    const folder = name.slice(0, Math.max(0, name.length - basename(name).length - 1));
    if (folder && folder !== last) page.chapter = basename(folder);
    last = folder;
  }
  return { title, pages, language: "zh-CN", author: "", publisher: "", description: "",
    spread: false, rtl: false, splitWide: false, jpegQuality: 0, maxWidth: 0 };
}

export function validComic(book?: ComicBook) {
  return book && book.title.trim() && book.pages.length && /^[a-z]{2,8}(-[a-z0-9]{1,8})*$/i.test(book.language);
}

// Browser development mode has File objects but no local filesystem paths.
export const previewFiles = new WeakMap<ComicPage, File>();

export type DraftBook = { path: string; comic: ComicBook };

export function readComicDraft(json: string): DraftBook[] {
  const books: DraftBook[] = JSON.parse(json);
  const paths = new Set<string>();
  if (!Array.isArray(books)) throw Error("漫画草稿格式错误");
  for (const { path, comic: b } of books) {
    if (typeof path !== "string" || !path.trim() || paths.has(path) ||
      ![b.title, b.language, b.author, b.publisher, b.description].every(v => typeof v === "string") ||
      ![b.rtl, b.spread, b.splitWide].every(v => typeof v === "boolean") ||
      !Number.isInteger(b.jpegQuality) || b.jpegQuality < 0 || b.jpegQuality > 100 ||
      !Number.isInteger(b.maxWidth) || b.maxWidth < 0 ||
      !Array.isArray(b.pages) || !b.pages.length || b.pages.some(p =>
        typeof p.path !== "string" || !p.path || typeof p.member !== "string" || typeof p.chapter !== "string")) {
      throw Error("漫画草稿内容不完整");
    }
    paths.add(path);
  }
  return books;
}

// A drop targets the final position of the dragged page. Keep the selection in book order.
export function reorderPages<T>(pages: T[], selected: Set<T>, from: number, to: number) {
  if (from === to || from < 0 || to < 0 || from >= pages.length || to >= pages.length || !selected.has(pages[from]) || selected.has(pages[to])) return pages;
  const moving = pages.filter(p => selected.has(p));
  const rest = pages.filter(p => !selected.has(p));
  const at = rest.indexOf(pages[to]) + Number(from < to);
  return [...rest.slice(0, at), ...moving, ...rest.slice(at)];
}

export function shiftPages<T>(pages: T[], selected: Set<T>, direction: 1 | -1) {
  const result = pages.slice();
  for (let i = direction === 1 ? pages.length - 2 : 1; i >= 0 && i < pages.length; i -= direction) {
    const j = i + direction;
    if (selected.has(result[i]) && !selected.has(result[j])) {
      [result[i], result[j]] = [result[j], result[i]];
    }
  }
  return result;
}
