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

export function movePage(pages: ComicPage[], from: number, to: number) {
  if (from < 0 || from >= pages.length || to < 0 || to >= pages.length) return;
  pages.splice(to, 0, ...pages.splice(from, 1));
}

// Browser development mode has File objects but no local filesystem paths.
export const previewFiles = new WeakMap<ComicPage, File>();
