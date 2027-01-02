import { usePersistentState } from "./usePersistentState";
import { previewPreferences } from "./typesetPreview";
import { wireBook } from "./typesetVolumes";
import { initialLayout, type InitialPosition } from "./typesetLayout";
import { computed, reactive, ref, watch } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { useTaskBridge } from "./useTaskBridge";
import { useTypesetDrafts } from "./useTypesetDrafts";
import type {
  BookJson,
  ChapterJson,
  StyleRuleJson,
  TypefaceJson,
  ArtworkJson,
  TypesetOptionsJson,
} from "../generated/epub_tool/v2/engine_pb";

export type Book = Required<Omit<BookJson, "chapters">> & {
  autoVolume?: boolean;
  chapters: (Required<ChapterJson> & { endVolume?: boolean })[];
};
export type Artwork = Required<ArtworkJson>;
export type ImagePlacement = Pick<Artwork, "role" | "anchor" | "chapters" | "paragraph">;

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
  const preview = usePersistentState("typeset.preview", previewPreferences(), previewPreferences);
  const chapter = reactive({ selected: "", custom: "" });
  const books = reactive(new Map<string, Book>());
  const imagesByPath = reactive(new Map<string, Artwork[]>());
  const removedCovers = reactive(new Set<string>());
  const drafts = useTypesetDrafts(books, imagesByPath, removedCovers);
  function hasEdit(path: string) {
    return books.has(path) || imagesByPath.has(path) || removedCovers.has(path);
  }
  const profile = reactive({
    error: "",
    ads: [
      { name: "网址", pattern: String.raw`(?i)https?://|www\.`, enabled: true },
      { name: "本站推广", pattern: "本站首发|本书来自|最新网址|请记住本站", enabled: true },
      { name: "关注推广", pattern: "微信公众号|扫码关注|关注公众号", enabled: true },
      { name: "下载推广", pattern: "下载本站|手机用户请浏览|无弹窗阅读", enabled: true },
    ],
  });
  const settings = reactive({
    fonts: [] as Required<TypefaceJson>[],
    rules: [] as (Required<StyleRuleJson> & { disabled?: boolean })[],
    noteIcon: "",
    noteCss: "",
    get pattern() {
      return chapter.selected === "custom" ? chapter.custom : chapter.selected;
    },
    css: "",
    edge: "方正",
    fade: 0,
    trim: true,
    headerHeight: 500,
    headerWidth: 1080,
    tocBackgroundWidth: 880,
    fullWidth: 1024,
    fullHeight: 2048,
    inlineWidth: 1080,
    cropFull: false,
    cropHeader: false,
    headerRotation: 1,
    headerTop: 0,
    headerLeft: 0,
    headerRight: 0,
    tocPageSize: 0,
    tocBackgroundInterval: 1,
    fullPageAfter: true,
    inlineBefore: false,
    dropSize: 3,
    dropSlot: "",
    dropColor: "",
    noteSize: 0.85,
    noteBold: false,
    noteItalic: false,
    titleSize: 1.5,
    titleBold: true,
    noteSlot: "",
    noteColor: "",
    headerMargin: 0.5,
    coverWidth: 1200,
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
    line: 1.5,
    indent: 2,
    drop: false,
    initialPosition: "dropped" as InitialPosition,
    dropKeepIndent: false,
  });
  const busy = ref(false);
  const slot = ref("body");
  const { stageSourceForTask } = useTaskBridge();
  async function pickAsset(kind: "font" | "image", mobile: boolean) {
    const selected = await open({
      multiple: false,
      filters: [
        kind === "font"
          ? { name: "字体", extensions: ["ttf", "otf"] }
          : { name: "图片", extensions: ["jpg", "jpeg", "png", "webp"] },
      ],
    });
    if (!selected) return;
    return mobile ? stageSourceForTask(selected, kind) : selected;
  }
  async function addFont(mobile: boolean) {
    const path = await pickAsset("font", mobile);
    if (!path) return;
    const used = settings.fonts.find(f => f.slot === slot.value);
    if (used) used.path = path;
    else settings.fonts.push({ slot: slot.value, path });
  }
  function addImage(source: string, placement: ImagePlacement, path: string, sourceKey = "") {
    const current = imagesByPath.get(source) ?? [];
    const images = placement.role === "cover" ? current.filter(image => image.role !== "cover") : [...current];
    images.push({
      ...placement,
      path,
      sourceKey,
      width: 100,
      align: "none",
      every: 0,
      placement: "",
    });
    if (placement.role === "cover") removedCovers.delete(source);
    imagesByPath.set(source, images);
  }

  const profileKey = "typeset.profile.v2";
  function saveProfile() {
    try {
      localStorage.setItem(profileKey, JSON.stringify({ settings, chapter, ads: profile.ads }));
      profile.error = "";
    } catch {
      profile.error = "无法保存简排配置，请检查本机存储空间。";
    }
  }
  try {
    const saved = JSON.parse(localStorage.getItem(profileKey) || "null");
    if (saved && typeof saved === "object" && !Array.isArray(saved)) {
      for (const [name, value] of Object.entries(settings)) {
        const stored = saved.settings?.[name];
        if (name === "pattern") continue;
        if (Array.isArray(value)
          ? Array.isArray(stored) && stored.every(item => item && typeof item === "object")
          : typeof value === typeof stored) {
          Object.assign(settings, { [name]: stored });
        }
      }
      if (typeof saved.chapter?.selected === "string" && typeof saved.chapter.custom === "string") {
        chapter.selected = saved.chapter.selected;
        chapter.custom = saved.chapter.custom;
      }
      if (Array.isArray(saved.ads) && saved.ads.every((rule: typeof profile.ads[number]) =>
        typeof rule?.name === "string" && typeof rule.pattern === "string" && typeof rule.enabled === "boolean",
      )) profile.ads = saved.ads;

      // Drop obsolete fields even if the user never edits the loaded profile.
      if (Object.keys(saved).some(key => !["settings", "chapter", "ads"].includes(key))
        || Object.keys(saved.settings ?? {}).some(key => !Object.prototype.hasOwnProperty.call(settings, key))) {
        saveProfile();
      }
    }
  } catch {
    profile.error = "读取简排配置失败，已使用默认设置。";
  }
  watch([settings, chapter, () => profile.ads], saveProfile, { deep: true });
  type PresetSettings = Omit<typeof settings, "pattern">;
  type Preset = { name: string; settings: Partial<PresetSettings> };
  const presetKey = "typeset.presets.v1";
  const entries = ref<Preset[]>([]);
  const presetError = ref("");
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(presetKey) ?? "[]");
    if (!Array.isArray(saved)) throw Error("预设格式无效");
    entries.value = saved.filter(item =>
      typeof item?.name === "string" && item.name.trim() && item.settings && typeof item.settings === "object",
    );
  } catch {
    presetError.value = "无法读取本机简排预设。";
  }
  const fontPaths = computed(() => entries.value.flatMap(preset =>
    Array.isArray(preset.settings.fonts)
      ? preset.settings.fonts.flatMap(font => typeof font?.path === "string" ? [font.path] : [])
      : [],
  ));
  function storePresets(next: Preset[]): boolean {
    try {
      localStorage.setItem(presetKey, JSON.stringify(next));
      entries.value = next;
      presetError.value = "";
      return true;
    } catch {
      presetError.value = "无法保存简排预设，请检查本机存储空间。";
      return false;
    }
  }
  function savePreset(name: string, update = false): boolean {
    const title = name.trim();
    if (!title) return false;
    const exists = entries.value.some(item => item.name === title);
    if (exists !== update) {
      presetError.value = exists ? "已有同名预设，可选择更新该预设。" : "预设已不存在。";
      return false;
    }
    const { pattern: _pattern, ...configuration } = settings;
    const preset = { name: title, settings: JSON.parse(JSON.stringify(configuration)) as PresetSettings };
    return storePresets(update
      ? entries.value.map(item => item.name === title ? preset : item)
      : [...entries.value, preset]);
  }
  function applyPreset(name: string): boolean {
    const preset = entries.value.find(item => item.name === name);
    if (!preset) return false;
    for (const [key, current] of Object.entries(settings)) {
      if (key === "pattern") continue;
      const saved = preset.settings[key as keyof PresetSettings];
      if (Array.isArray(current)
        ? Array.isArray(saved) && saved.every(value => value && typeof value === "object")
        : typeof saved === typeof current) {
        Object.assign(settings, { [key]: JSON.parse(JSON.stringify(saved)) });
      }
    }
    presetError.value = "";
    return true;
  }
  function removePreset(name: string): boolean {
    return storePresets(entries.value.filter(item => item.name !== name));
  }
  function options(paths: string[]): TypesetOptionsJson {
    const {
      top, right, bottom, left, spacing, line, indent, drop, dropSize, initialPosition,
      dropKeepIndent, titleSize, titleBold, noteBold, noteItalic, ...wire
    } = settings;
    const layout = `body{line-height:${line}}.chapter,.book-matter,nav{margin:${top}% ${right}% ${bottom}% ${left}%}`
      + `p{text-indent:${indent}em;margin:${spacing}em 0}`;
    return {
      ...wire,
      ...initialLayout(drop ? dropSize : 0, initialPosition, dropKeepIndent ? indent : 0),
      rules: wire.rules.filter(r => !r.disabled).map(({disabled, ...rule}) => rule),
      noteCss: `font-weight:${noteBold ? "bold" : "normal"};font-style:${noteItalic ? "italic" : "normal"};` + wire.noteCss,
      css: layout + `h1{font-size:${titleSize || 1.5}em;font-weight:${titleBold ? "bold" : "normal"}}` + wire.css,
      edits: paths.filter(hasEdit).map(path => ({
        path, removeCover: removedCovers.has(path), book: wireBook(books.get(path)), images: imagesByPath.get(path),
      })),
    };
  }
  function discardRemoved(paths: string[]) {
    const queued = new Set(paths);
    for (const path of new Set([...books.keys(), ...imagesByPath.keys(), ...removedCovers]))
      if (!queued.has(path)) {
        removedCovers.delete(path);
        imagesByPath.delete(path);
        books.delete(path);
        drafts.positions.delete(path);
      }
  }
  const presets = { entries, fontPaths, error: presetError, save: savePreset, apply: applyPreset, remove: removePreset };
  return { preview, books, imagesByPath, removedCovers, hasEdit, settings, chapter, busy, slot, addFont, pickAsset, addImage, options, discardRemoved, drafts, profile, presets };
}
