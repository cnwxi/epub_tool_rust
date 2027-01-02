<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { onScopeDispose, ref, watch } from "vue";
import type { ChapterPreviewJson, ChapterPreviewRequestJson, EngineRequestJson, EngineResponseJson } from "../generated/epub_tool/v2/engine_pb";

const props = defineProps<{ request: ChapterPreviewRequestJson; paused: boolean }>();
const documentHtml = ref("");
const error = ref("");
const pending = ref(false);
const omitted = ref(0);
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

let timer: number | undefined;
let revision = 0;
let rendering = false;
let ready = false;

async function render() {
  if (rendering || !ready || props.paused) return;
  const current = revision;
  ready = false;
  rendering = true;
  try {
    const request: EngineRequestJson = {
      protocolVersion: "PROTOCOL_VERSION_V2",
      requestId: crypto.randomUUID(),
      chapterPreview: props.request,
    };
    const response = await invoke<EngineResponseJson>("preview_chapter", { request });
    if (current !== revision) return;
    if (!response.chapterPreview) throw Error("引擎未返回章节预览。");
    documentHtml.value = previewDocument(response.chapterPreview);
    omitted.value = response.chapterPreview.omittedAssets ?? 0;
  } catch (cause) {
    if (current === revision) {
      error.value = cause instanceof Error ? cause.message : String(cause);
      documentHtml.value = "";
      omitted.value = 0;
    }
  } finally {
    rendering = false;
    if (current === revision) pending.value = false;
    if (ready) void render();
  }
}

function schedule() {
  revision++;
  window.clearTimeout(timer);
  ready = false;
  pending.value = !props.paused;
  error.value = "";
  if (!props.paused) timer = window.setTimeout(() => {
    ready = true;
    void render();
  }, 300);
}

watch(() => [props.request, props.paused], schedule, { deep: true, immediate: true });
onScopeDispose(() => {
  revision++;
  ready = false;
  window.clearTimeout(timer);
});
</script>

<template>
  <section class="chapter-preview settings-stack" aria-label="简排实时预览" :aria-busy="pending">
    <div class="segmented-control typeset-modes" role="group" aria-label="预览宽度">
      <button type="button" :aria-pressed="!narrow" @click="narrow = false">宽屏</button>
      <button type="button" :aria-pressed="narrow" @click="narrow = true">窄屏</button>
    </div>
    <p class="muted">实际分页、字体回退和压缩效果可能与预览不同。</p>
    <p v-if="pending" class="muted" role="status">正在更新预览…</p>
    <p v-else-if="paused && !documentHtml" class="muted" role="status">任务结束后更新预览。</p>
    <p v-if="error" class="problem" role="alert">{{ error }}</p>
    <button v-if="error" type="button" class="secondary-btn" @click="schedule">重试预览</button>
    <p v-if="omitted" class="muted">部分图片或字体超过预览传输上限，共省略 {{ omitted }} 项。导出仍按当前配置处理。</p>
    <iframe
      v-if="documentHtml"
      :srcdoc="documentHtml"
      class="chapter-preview-page"
      :class="{ narrow }"
      title="当前章节简排效果"
      sandbox=""
      referrerpolicy="no-referrer"
    />
  </section>
</template>

<style scoped>
.chapter-preview-page {
  display: block;
  box-sizing: border-box;
  width: 100%;
  height: clamp(22rem, 55vh, 37rem);
  margin-inline: auto;
  border: 1px solid var(--border-control);
  border-radius: 0.5rem;
  background: var(--preview-paper);
}
.chapter-preview-page.narrow {
  max-width: 360px;
}
</style>
