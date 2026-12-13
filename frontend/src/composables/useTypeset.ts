import { reactive, watch } from "vue";
import type {
  BookJson,
  ChapterJson,
  StyleRuleJson,
  TypefaceJson,
  ArtworkJson,
  TypesetOptionsJson,
} from "../generated/epub_tool/v1/engine_pb";

export type Book = Required<Omit<BookJson, "chapters">> & {
  chapters: Required<ChapterJson>[];
};
type Profile = {
  fonts: Required<TypefaceJson>[];
  rules: Required<StyleRuleJson>[];
  noteIcon: string;
  noteCss: string;
};
const key = "typeset.profile.v1";

function loadProfile(): Profile {
  try {
    const saved = JSON.parse(localStorage.getItem(key) || "null");
    if (Array.isArray(saved?.fonts) && Array.isArray(saved.rules)) return saved;
  } catch {
    /* A damaged profile should not prevent startup. */
  }
  return { fonts: [], rules: [], noteIcon: "", noteCss: "" };
}

export function useTypeset() {
  const books = reactive(new Map<string, Book>());
  const settings = reactive({
    ...loadProfile(),
    pattern: "",
    images: [] as Required<ArtworkJson>[],
    css: "",
    edge: "方正",
    fade: 0,
    trim: true,
    headerHeight: 0,
    headerMargin: 0.5,
    coverWidth: 0,
    tocSize: 100,
    opacity: 70,
    quality: 100,
    longest: 0,
    colors: 0,
    woff2: false,
    targetKb: 0,
    top: 3,
    right: 3,
    bottom: 3,
    left: 3,
    spacing: 0.5,
    line: 1.75,
    indent: 2,
    drop: false,
  });
  watch(
    () => [settings.fonts, settings.rules, settings.noteIcon, settings.noteCss],
    () => {
      const { fonts, rules, noteIcon, noteCss } = settings;
      localStorage.setItem(
        key,
        JSON.stringify({ fonts, rules, noteIcon, noteCss }),
      );
    },
    { deep: true },
  );
  function options(): TypesetOptionsJson {
    const { top, right, bottom, left, spacing, line, indent, drop, ...wire } =
      settings;
    const layout = `body{margin:${top}% ${right}% ${bottom}% ${left}%;line-height:${line}}p{text-indent:${indent}em;margin:${spacing}em 0}`;
    const initial = drop
      ? "h1+p{text-indent:0}h1+p::first-letter{float:left;font-size:3em;line-height:1}"
      : "";
    return {
      ...wire,
      css: layout + initial + wire.css,
      edits: Array.from(books, ([path, book]) => ({ path, book })),
    };
  }
  function discardRemoved(paths: string[]) {
    for (const path of books.keys())
      if (!paths.includes(path)) books.delete(path);
  }
  return { books, settings, options, discardRemoved };
}
