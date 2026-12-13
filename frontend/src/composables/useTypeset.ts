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

const number = "[零〇一二三四五六七八九十百千万两0-9０-９]+";
export const chapterRules = [
  { label: "自动识别（推荐）", pattern: "" },
  { label: "章节 · 第一章、第 12 章", pattern: "^第\\s*" + number + "\\s*章" },
  { label: "章回 · 第一回、第十二回", pattern: "^第\\s*" + number + "\\s*回" },
  {
    label: "分卷 · 第一卷、卷二",
    pattern: "^(?:第\\s*" + number + "\\s*卷|卷\\s*" + number + ")",
  },
  { label: "小节 · 第一节、第 3 节", pattern: "^第\\s*" + number + "\\s*节" },
  {
    label: "数字标题 · 01、启程",
    pattern: "^[0-9０-９]{1,5}(?:[、.．:：]|\\s+)",
  },
  {
    label: "中文编号 · 一、初见",
    pattern: "^[零〇一二三四五六七八九十百千万两]+[、.．:：]",
  },
  { label: "纯数字行 · 001", pattern: "^[0-9０-９]{1,5}$" },
  {
    label: "英文 · Chapter 1、Chapter IV",
    pattern: "(?i)^chapter\\s+(?:[0-9]+|[ivxlcdm]+)\\b",
  },
];

export function useTypeset() {
  const chapter = reactive({ selected: "", custom: "" });
  const books = reactive(new Map<string, Book>());
  const settings = reactive({
    ...loadProfile(),
    get pattern() {
      return chapter.selected === "custom" ? chapter.custom : chapter.selected;
    },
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
  return { books, settings, chapter, options, discardRemoved };
}
