<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { dividerSize, previewLayout, previewPreferences, sampleChapter } from "../composables/typesetPreview";
import { volumePaths, wireChapter } from "../composables/typesetVolumes";
import type { useTypeset } from "../composables/useTypeset";
import type { ChapterPreviewRequestJson } from "../generated/epub_tool/v2/engine_pb";
import TypesetChapterPreview from "./TypesetChapterPreview.vue";

const props = defineProps<{ studio: ReturnType<typeof useTypeset>; path?: string; running: boolean }>();
const { preview, busy, books, drafts, imagesByPath } = props.studio;
const book = computed(() => props.path ? books.get(props.path) : undefined);
const index = computed(() => drafts.positions.get(props.path ?? "") ?? 0);
const chapter = computed(() => book.value?.chapters[index.value]);
const volume = computed(() => book.value ? volumePaths(book.value)[index.value] : "");
const request = computed<ChapterPreviewRequestJson>(() => ({
  sourcePath: props.path,
  index: chapter.value ? index.value : 0,
  chapter: chapter.value ? wireChapter(chapter.value, volume.value) : sampleChapter,
  language: book.value?.languages.find(language => language.trim()),
  options: props.studio.options([]),
  artwork: props.path ? imagesByPath.get(props.path) : undefined,
}));

const split = ref<HTMLElement>();
const dock = ref<HTMLElement>();
const top = ref(0);
const available = ref(0);
const gap = ref(0);
const fullscreen = ref(false);
const width = ref(0);
const height = ref(0);
const typing = ref(false);
const layout = computed(() => previewLayout(width.value, height.value, preview.value, typing.value));
const dragging = ref<number>();
const ratio = computed(() => dragging.value ?? layout.value.ratio);
const stacked = computed(() => layout.value.stacked);
const compact = computed(() => layout.value.compact && !fullscreen.value);

const resizable = computed(() => layout.value.min < layout.value.max);
const dockSize = computed(() => layout.value.extent * ratio.value / 100 + dividerSize);
const dockHeight = computed(() => stacked.value ? dockSize.value : available.value);

function resize(event: PointerEvent) {
  const handle = event.currentTarget as HTMLElement;
  if (!handle.hasPointerCapture(event.pointerId) || !dock.value) return;
  const rect = dock.value.getBoundingClientRect();
  const distance = stacked.value ? event.clientY - rect.top : rect.right - event.clientX;
  const { min, max, extent } = layout.value;
  dragging.value = Math.max(min, Math.min(max, (distance - dividerSize / 2) / extent * 100));
}
function commit(value: number) {
  const { min, max } = layout.value;
  preview.value[stacked.value ? "height" : "width"] = Math.max(min, Math.min(max, value));
  dragging.value = undefined;
}
function resetSize() {
  const key = stacked.value ? "height" : "width";
  preview.value[key] = previewPreferences()[key];
}
function keyboardResize(event: KeyboardEvent) {
  const keys = stacked.value ? ["ArrowUp", "ArrowDown"] : ["ArrowRight", "ArrowLeft"];
  const direction = keys.indexOf(event.key);
  if (direction < 0) return;
  event.preventDefault();
  commit(ratio.value + (direction ? 3 : -3));
}
watch(stacked, () => { dragging.value = undefined; });

let observer: ResizeObserver;
let shell: HTMLElement;
let workspace: HTMLElement;
let command: HTMLElement;

// The input area rolls out of view, leaving the command bar and preview pinned.
function measure() {
  const area = workspace.getBoundingClientRect();
  const rect = split.value!.getBoundingClientRect();
  const previous = height.value;
  gap.value = parseFloat(getComputedStyle(split.value!.parentElement!).rowGap);
  top.value = command.getBoundingClientRect().height;
  width.value = rect.width;
  height.value = Math.max(0, area.height - top.value - gap.value);
  const field = document.activeElement;
  if (height.value < previous && split.value?.contains(field) && field?.matches("input, textarea")) {
    void nextTick(() => field.scrollIntoView({ block: "nearest" }));
  }
  fitDock();
}
function fitDock() {
  if (stacked.value) return;
  const remaining = workspace.getBoundingClientRect().bottom - split.value!.getBoundingClientRect().top;
  available.value = Math.min(height.value, Math.max(160, remaining - gap.value));
}
watch([top, stacked, dockHeight, () => preview.value.collapsed], () => {
  const pinned = stacked.value && !preview.value.collapsed ? dockHeight.value : 0;
  workspace.style.scrollPaddingTop = top.value + pinned + "px";
});

function fitViewport() {
  const viewport = window.visualViewport;
  if (viewport && viewport.scale === 1) {
    shell.classList.toggle("typeset-short", viewport.height < 550);
    shell.style.setProperty("--typeset-viewport", viewport.height + "px");
  }
}
function escape(event: KeyboardEvent) {
  if (event.key === "Escape") fullscreen.value = false;
}
onMounted(() => {
  shell = split.value!.closest(".app-shell")!;
  workspace = split.value!.closest(".workspace-shell")!;
  command = workspace.querySelector(".task-command-dock")!;
  fitViewport();
  window.visualViewport?.addEventListener("resize", fitViewport);
  window.addEventListener("keydown", escape);
  workspace.addEventListener("scroll", fitDock);
  observer = new ResizeObserver(measure);
  observer.observe(workspace);
  observer.observe(command);
  observer.observe(split.value!);
  measure();
});
onBeforeUnmount(() => {
  observer.disconnect();
  workspace.removeEventListener("scroll", fitDock);
  workspace.style.removeProperty("scroll-padding-top");
  window.visualViewport?.removeEventListener("resize", fitViewport);
  window.removeEventListener("keydown", escape);
  shell.classList.remove("typeset-short");
  shell.style.removeProperty("--typeset-viewport");
});
</script>

<template>
  <div ref="split" class="typeset-split" :class="{ stacked, compact, fullscreen }"
    :style="{ '--dock-top': top + 'px', '--divider': dividerSize + 'px' }">
    <div class="workbench-main typeset-editor" :inert="fullscreen"
      @focusin="typing = ($event.target as Element).matches('input, textarea')" @focusout="typing = false">
      <slot />
    </div>
    <div v-show="!preview.collapsed" ref="dock" class="preview-dock"
      :style="{ width: stacked ? '100%' : dockSize + 'px', height: dockHeight + 'px' }">
      <div v-if="!fullscreen && resizable" class="split-handle" role="separator" tabindex="0"
        title="拖动调整预览大小，双击恢复默认比例" @dblclick="resetSize" @keydown.enter.prevent="resetSize"
        :aria-label="stacked ? '调整预览高度' : '调整预览宽度'" :aria-orientation="stacked ? 'horizontal' : 'vertical'"
        :aria-valuenow="Math.round(ratio)" :aria-valuemin="Math.round(layout.min)" :aria-valuemax="Math.round(layout.max)"
        @pointerdown.prevent="($event.currentTarget as HTMLElement).setPointerCapture($event.pointerId)"
        @pointermove="resize" @lostpointercapture="dragging !== undefined && commit(dragging)" @keydown="keyboardResize" />
      <TypesetChapterPreview :request="request" :chapter="chapter"
        :paused="running || busy || preview.collapsed" :stacked="stacked" :compact="compact"
        v-model:narrow="preview.narrow" v-model:fullscreen="fullscreen" @collapse="preview.collapsed = true" />
    </div>
  </div>
</template>

<style scoped>
.typeset-split {
  display: flex;
  align-items: flex-start;
  min-width: 0;
}
.typeset-editor { flex: 1; isolation: isolate; }
.preview-dock {
  display: flex;
  position: sticky;
  top: var(--dock-top);
  background: var(--surface-canvas);
}
.stacked { flex-direction: column-reverse; align-items: stretch; }
.stacked .preview-dock { flex-direction: column-reverse; z-index: 10; }
.fullscreen .preview-dock { position: static; z-index: auto; }
.split-handle {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 var(--divider);
  cursor: col-resize;
  touch-action: none;
  user-select: none;
  outline-offset: -3px;
}
.split-handle::before {
  content: "";
  width: 3px;
  height: var(--compact-height);
  border-radius: var(--layout-radius-sm);
  background: var(--border-control);
}
/* Keep the grab area generous without widening the gutter. */
.split-handle::after {
  content: "";
  position: absolute;
  inset: 0 -7px;
  z-index: 1;
}
.stacked .split-handle { cursor: row-resize; }
.stacked .split-handle::before { width: var(--compact-height); height: 3px; }
.stacked .split-handle::after { inset: -7px 0; }
.split-handle:is(:hover, :focus-visible, :active)::before { background: var(--accent); }
.preview-dock :deep(.chapter-preview) { flex: 1; }
.compact .preview-dock:not(:has(.split-handle)) { padding-bottom: var(--divider); }
.fullscreen .typeset-editor { visibility: hidden; }
</style>
