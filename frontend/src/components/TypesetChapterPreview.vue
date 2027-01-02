<script setup lang="ts">
import AppIcon from "./AppIcon.vue";
import { invoke } from "@tauri-apps/api/core";
import { createReader } from "../composables/previewReader";
import { computed, onScopeDispose, ref, shallowRef, watch } from "vue";
import { useTaskBridge } from "../composables/useTaskBridge";
import type { ChapterJson, ChapterPreviewJson, ChapterPreviewRequestJson, EngineRequestJson, EngineResponseJson } from "../generated/epub_tool/v2/engine_pb";

const props = defineProps<{ request: ChapterPreviewRequestJson; chapter?: ChapterJson; paused: boolean; stacked: boolean; compact: boolean }>();
defineEmits<{ collapse: [] }>();
const { isTauriRuntime } = useTaskBridge();
const error = ref("");
const pending = ref(false);
const fullscreen = defineModel<boolean>("fullscreen", { required: true });
const narrow = defineModel<boolean>("narrow", { required: true });

function previewDocument(preview: ChapterPreviewJson): string {
  const urls = new Map<string, string>();
  const formats: Record<string, string> = {
    jpg: "image/jpeg", png: "image/png", gif: "image/gif", webp: "image/webp", bmp: "image/bmp", ttf: "font/ttf", otf: "font/otf",
  };
  for (const asset of preview.assets ?? []) {
    if (!asset.name || !asset.data || !/^[A-Za-z0-9+/=_-]+$/.test(asset.data)) continue;
    const mime = formats[asset.name.split(".").pop() ?? ""];
    if (mime) urls.set(asset.name, `data:${mime};base64,${asset.data}`);
  }
  const css = (preview.css ?? "").replace(/url\((font\d+\.(?:ttf|otf))\)/g, (value, name: string) => {
    const url = urls.get(name);
    return url ? `url("${url}")` : value;
  });
  const html = (preview.html ?? "").replace(/(<img\b[^>]*?\bsrc=")((?:img\d+\.(?:jpg|png|gif|webp|bmp))|note\.png)"/g,
    (value, prefix: string, name: string) => urls.has(name) ? `${prefix}${urls.get(name)}"` : value);
  const language = (preview.language || "zh").replace(/[&"<>]/g, char => ({
    "&": "&amp;", '"': "&quot;", "<": "&lt;", ">": "&gt;",
  })[char]!);
  const csp = "default-src 'none'; img-src data:; font-src data:; style-src data: 'unsafe-inline'; base-uri 'none'; form-action 'none'";
  return `<!doctype html><html lang="${language}"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${csp}"><link rel="stylesheet" href="data:text/css;charset=utf-8,${encodeURIComponent(css)}"></head><body>${html}</body></html>`;
}

type Page = { id: number; html: string; omitted: number };
const current = shallowRef<Page>();
const incoming = shallowRef<Page>();
const pages = computed(() => [current.value, incoming.value].filter((page): page is Page => !!page));
const reader = shallowRef<ReturnType<typeof createReader>>();
const title = computed(() => props.chapter ? props.request.chapter?.title || "当前章节" : "示例章节");
let timer: number | undefined;
let revision = 0;
let rendering = false;
let ready = false;

function fail(id: number, cause: unknown) {
  if (id !== revision) return;
  error.value = cause instanceof Error ? cause.message : String(cause);
  incoming.value = undefined;
  pending.value = false;
}

async function loaded(frame: HTMLIFrameElement, page: Page) {
  if (page.id !== revision || page !== incoming.value) return;
  try {
    const doc = frame.contentDocument;
    if (!doc?.body || !doc.querySelector("link")?.sheet) throw Error("无法载入章节样式。");
    await doc.fonts.ready;
    if (page.id !== revision) return;
    const next = createReader(frame, () => { fullscreen.value = false; });
    if (reader.value) {
      next.resume(reader.value.position());
      reader.value.dispose();
    }
    reader.value = next;
    current.value = page;
    incoming.value = undefined;
    pending.value = false;
  } catch (cause) {
    fail(page.id, cause);
  }
}

function jump(event: Event) {
  const menu = event.target as HTMLSelectElement;
  reader.value?.jump(menu.value);
  menu.value = "";
}

async function render() {
  if (rendering || !ready || props.paused) return;
  const id = revision;
  ready = false;
  rendering = true;
  try {
    if (!isTauriRuntime()) throw Error("请在 Epub Tool 应用中查看实时预览。");
    const request: EngineRequestJson = {
      protocolVersion: "PROTOCOL_VERSION_V2",
      requestId: crypto.randomUUID(),
      chapterPreview: props.request,
    };
    const response = await invoke<EngineResponseJson>("preview_chapter", { request });
    if (id !== revision) return;
    const preview = response.chapterPreview;
    if (!preview?.html) throw Error("引擎未返回章节预览。");
    incoming.value = { id, html: previewDocument(preview), omitted: preview.omittedAssets ?? 0 };
  } catch (cause) {
    fail(id, cause);
  } finally {
    rendering = false;
    if (ready) void render();
  }
}

function schedule() {
  revision++;
  window.clearTimeout(timer);
  incoming.value = undefined;
  ready = false;
  pending.value = !props.paused;
  error.value = "";
  if (!props.paused) timer = window.setTimeout(() => {
    ready = true;
    void render();
  }, 300);
}

function clearPage() {
  reader.value?.dispose();
  reader.value = undefined;
  current.value = undefined;
}
watch([() => props.chapter, () => props.request.sourcePath, () => props.request.index], clearPage);
watch(() => [props.request, props.paused], schedule, { deep: true, immediate: true });
onScopeDispose(() => {
  revision++;
  ready = false;
  window.clearTimeout(timer);
  clearPage();
});
</script>

<template>
  <section class="panel chapter-preview" :class="{ maximized: fullscreen, compact }" aria-label="简排实时预览" :aria-busy="pending">
    <div class="panel-head preview-toolbar">
      <h2 :title="title">{{ title }}</h2>
      <div class="segmented-control typeset-modes" role="group" aria-label="预览宽度">
        <button type="button" :aria-pressed="!narrow" @click="narrow = false">宽屏</button>
        <button type="button" :aria-pressed="narrow" @click="narrow = true">窄屏</button>
      </div>
      <label class="ghost-btn compact-btn locate" title="定位预览内容">
        <AppIcon name="locate" :size="18" />
        <select aria-label="定位预览内容" :disabled="!reader" @change="jump">
          <option value="" disabled selected>定位预览内容</option>
          <option v-for="target in reader?.targets" :key="target">{{ target }}</option>
        </select>
      </label>
      <button class="ghost-btn compact-btn" type="button" :title="fullscreen ? '退出全屏' : '全屏预览'"
        :aria-label="fullscreen ? '退出全屏' : '全屏预览'" @click="fullscreen = !fullscreen">
        <AppIcon :name="fullscreen ? 'shrink' : 'expand'" :size="18" />
      </button>
      <button v-if="!fullscreen" type="button" class="ghost-btn compact-btn" aria-label="收起预览" title="收起预览" @click="$emit('collapse')">
        <AppIcon name="chevron-down" :class="stacked ? 'up' : 'right'" :size="18" />
      </button>
    </div>
    <div v-if="error" class="preview-error" role="alert">
      <span>{{ error }}</span>
      <button type="button" class="ghost-btn compact-btn" @click="schedule">重试预览</button>
    </div>
    <div class="preview-paper" :class="{ narrow }">
      <p v-if="!current && !error" class="muted" role="status">{{ paused ? "任务结束后更新预览。" : "正在生成预览…" }}</p>
      <!-- Parent-only DOM access for reading position. Scripts, navigation of the app and network resources stay blocked. -->
      <iframe v-for="page in pages" :key="page.id" :srcdoc="page.html" :class="{ staging: page !== current }"
        title="当前章节简排效果" sandbox="allow-same-origin" referrerpolicy="no-referrer"
        @load="loaded($event.target as HTMLIFrameElement, page)" />
    </div>
    <p v-if="current?.omitted && !compact" class="muted">预览省略了 {{ current.omitted }} 项超限图片或字体，导出不受影响。</p>
  </section>
</template>

<style scoped>
.chapter-preview {
  display: flex;
  flex-direction: column;
  container-type: inline-size;
  min-height: 0;
  padding: 0;
  overflow: hidden;
}
.maximized {
  position: fixed;
  z-index: 80;
  inset: var(--mobile-safe-top, 0px) var(--mobile-safe-right, 0px) var(--mobile-safe-bottom, 0px) var(--mobile-safe-left, 0px);
  border-radius: 0;
}
.preview-toolbar {
  flex-wrap: nowrap;
  gap: var(--layout-gap-1);
  padding: 0 var(--layout-pad-sm) 0 var(--layout-pad-md);
  min-height: 44px;
  margin: 0;
}
.preview-toolbar h2 {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.preview-toolbar .ghost-btn {
  width: var(--compact-height);
  padding: 0;
}
.locate { position: relative; }
.locate select {
  position: absolute;
  inset: 0;
  width: 100%;
  opacity: 0;
  cursor: pointer;
}
.locate:focus-within { outline: 2px solid var(--focus); }
.up { transform: rotate(180deg); }
.right { transform: rotate(-90deg); }
.preview-paper {
  position: relative;
  flex: 1;
  min-height: 0;
  border-top: 1px solid var(--border-subtle);
  background: var(--surface-muted);
}
.chapter-preview[aria-busy="true"] .preview-paper { border-color: var(--accent); }
.preview-paper iframe {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin-inline: auto;
  border: none;
  background: var(--preview-paper);
}
.preview-paper.narrow iframe { max-width: 360px; }
.staging { visibility: hidden; }
.chapter-preview .muted {
  margin: 0;
  padding: var(--layout-pad-sm);
  text-align: center;
}
.preview-error {
  display: flex;
  align-items: center;
  gap: var(--layout-gap-1);
  padding-inline: var(--layout-pad-sm);
  font-size: 13px;
  background: var(--danger-soft);
  color: var(--danger);
}
.preview-error span { flex: 1; max-height: 3em; overflow: auto; }
.segmented-control { padding: 2px; }
.segmented-control > button {
  position: relative;
  min-height: 28px;
  padding-block: 2px;
}
/* Extend the compact segments' tap area to the full toolbar height. */
.segmented-control > button::after {
  content: "";
  position: absolute;
  inset: -8px 0;
}
@container (max-width: 400px) {
  .preview-toolbar { padding: 0 var(--layout-gap-1); gap: 2px; }
  .preview-toolbar h2 { font-size: 13px; }
  .segmented-control > button { padding-inline: var(--layout-gap-1); }
}
.compact { flex-direction: row-reverse; flex-wrap: wrap; }
.compact .preview-error { flex-basis: 100%; order: 1; }
.compact .preview-toolbar { padding: 0; gap: 0; }
.compact .preview-toolbar :is(h2, .segmented-control, .locate) { display: none; }
.compact .preview-paper { border: none; }
@container (max-width: 315px) {
  .preview-toolbar h2 { font-size: 12px; }
  .preview-toolbar .ghost-btn { max-width: 40px; }
}
</style>
