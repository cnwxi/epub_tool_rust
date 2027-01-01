<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { pageName, reorderPages, shiftPages, validComic, type ComicPage, type ComicBook } from "../composables/comic";
import { vThumbnail } from "../composables/comicImages";
import ComicSettings from "./ComicSettings.vue";
import ComicChapterMenu from "./ComicChapterMenu.vue";
import ComicPreview from "./ComicPreview.vue";

const props = defineProps<{ book: ComicBook; running: boolean }>();
defineEmits<{ append: [] }>();
const index = ref(0);
const pages = computed(() => props.book.pages);
const current = computed(() => pages.value[index.value]);
const chapters = computed(() => pages.value.flatMap((page, i) =>
  page.chapter.trim() ? [{ i, title: page.chapter }] : []));
const fields = ref<HTMLElement>();
const pageList = ref<HTMLElement>();
const narrow = ref(false);
const mode = ref("页面整理");
const reading = computed(() => mode.value === "阅读预览");
const observer = new ResizeObserver(([entry]) => {
  narrow.value = entry.contentRect.width < 790;
  if (!narrow.value && mode.value === "本书设置") mode.value = "页面整理";
});
onMounted(() => observer.observe(fields.value!));
onBeforeUnmount(() => observer.disconnect());

const ids = new WeakMap<ComicPage, number>();
let serial = 0;
function pageId(page: ComicPage) {
  if (!ids.has(page)) ids.set(page, ++serial);
  return ids.get(page)!;
}
function revealCurrent() {
  const list = pageList.value;
  const row = list?.children[index.value];
  if (!list || !row) return;
  const { top, bottom } = row.getBoundingClientRect();
  const bounds = list.getBoundingClientRect();
  if (top < bounds.top || bottom > bounds.bottom) {
    list.scrollTop += (top + bottom - bounds.top - bounds.bottom) / 2;
  }
}
watch([index, current, mode, narrow], revealCurrent, { flush: "post" });
const drag = ref(-1);
const target = ref(-1);
const multi = ref(false);
const marked = ref(new Set<ComicPage>());
const selected = computed(() => multi.value ? marked.value : new Set([current.value]));
function resetSelection() {
  multi.value = false;
  marked.value.clear();
}
watch(() => props.book, (book, old) => {
  // Undo and redo replace the book. Follow the image across reorders.
  const at = book.pages.indexOf(old.pages[index.value]);
  index.value = at >= 0 ? at : Math.min(index.value, book.pages.length - 1);
  resetSelection();
  drag.value = target.value = -1;
});
watch(mode, resetSelection);
function choose(i: number, event: MouseEvent) {
  if (event.shiftKey || event.ctrlKey || event.metaKey) {
    if (!multi.value) marked.value.add(current.value);
    multi.value = true;
  }
  if (multi.value) {
    const page = pages.value[i];
    if (event.shiftKey) {
      for (let j = Math.min(index.value, i); j <= Math.max(index.value, i); j++) marked.value.add(pages.value[j]);
    } else if (marked.value.has(page)) marked.value.delete(page);
    else marked.value.add(page);
  }
  index.value = i;
}
function replace(list: ComicPage[], focus = current.value) {
  const at = list.indexOf(focus);
  index.value = at < 0 ? Math.min(index.value, list.length - 1) : at;
  props.book.pages = list;
}
function remove() {
  if (!selected.value.size || selected.value.size === pages.value.length) return;
  replace(pages.value.filter(p => !selected.value.has(p)));
  resetSelection();
}
function canShift(direction: -1 | 1) {
  return pages.value.some((page, i) => selected.value.has(page) &&
    pages.value[i + direction] && !selected.value.has(pages.value[i + direction]));
}
function shift(direction: -1 | 1) {
  replace(shiftPages(pages.value, selected.value, direction));
}
function start(event: PointerEvent, i: number) {
  if (props.running || event.button !== 0 || !event.isPrimary) return;
  event.preventDefault();
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  drag.value = i;
}
function track(event: PointerEvent) {
  if (drag.value < 0 || !pageList.value) return;
  const list = pageList.value;
  const bounds = list.getBoundingClientRect();
  if (event.clientY < bounds.top + 24) list.scrollTop -= 12;
  if (event.clientY > bounds.bottom - 24) list.scrollTop += 12;
  const row = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>("[data-row]");
  target.value = row && list.contains(row) ? Number(row.dataset.row) : -1;
}
function drop() {
  const page = pages.value[drag.value];
  if (!props.running && page && target.value >= 0 && target.value !== drag.value) {
    if (!selected.value.has(page)) resetSelection();
    const moving = multi.value ? marked.value : new Set([page]);
    replace(reorderPages(pages.value, moving, drag.value, target.value), page);
  }
  drag.value = target.value = -1;
}
</script>

<template>
  <article class="panel content-animated-block">
    <div class="panel-head">
      <h2 id="comic-heading">单本编辑</h2>
      <span class="status-tag">EPUB 3 · 固定版式</span>
    </div>
    <fieldset ref="fields" class="typeset-fields comic-fields" :disabled="running" aria-labelledby="comic-heading">
      <div class="typeset-current">
        <span class="status-tag current">当前</span>
        <strong :title="book.title">{{ book.title || '未命名' }}</strong>
        <span class="muted">{{ pages.length }} 张 · {{ chapters.length }} 个章节标记</span>
        <div class="panel-actions">
          <button class="secondary-btn compact-btn" @click="$emit('append')">追加素材</button>
          <button class="secondary-btn compact-btn" :disabled="pages.length < 2"
            @click="replace(pages.slice().reverse())">反转顺序</button>
        </div>
      </div>
      <div class="segmented-control typeset-modes" :class="{ narrow }" role="group" aria-label="漫画编辑方式">
        <button v-for="item in (narrow ? ['页面整理','阅读预览','本书设置'] : ['页面整理','阅读预览'])"
          :key="item" :aria-pressed="mode === item" @click="mode = item">{{ item }}</button>
      </div>
      <p v-if="!validComic(book)" class="problem" role="alert">请在「本书设置」中检查书名和语言。</p>
      <template v-if="mode === '本书设置'">
        <ComicSettings :book="book" />
      </template>
      <template v-else>
        <div class="editor" :class="{ narrow, reading }">
          <div v-if="!reading" class="organizer">
            <div class="order-title">
              <strong>{{ multi ? '已选 ' + marked.size + ' 张' : '页面顺序' }}</strong>
              <button class="ghost-btn compact-btn" @click="revealCurrent">定位当前</button>
              <button class="ghost-btn compact-btn" :aria-pressed="multi"
                @click="multi ? resetSelection() : (multi = true, marked.add(current))">{{ multi ? '完成' : '多选' }}</button>
            </div>
            <div ref="pageList" class="pages" aria-label="页面顺序">
              <div v-for="(page, i) in pages" :key="pageId(page)" :data-row="i" class="row"
                :class="{ active: selected.has(page), before: target === i && drag > i, after: target === i && drag < i }">
                <span class="handle" title="拖动调整顺序" aria-hidden="true"
                  @pointerdown="start($event, i)" @pointermove="track" @pointerup="drop"
                  @lostpointercapture="drag = target = -1">⠿</span>
                <button :aria-label="(i + 1) + ' · ' + pageName(page)" :aria-pressed="selected.has(page)" :aria-current="index === i ? 'page' : undefined"
                  :title="pageName(page)" @click="choose(i, $event)">
                  <img v-thumbnail="page" alt="" draggable="false" />
                  <span class="description">
                    <strong>{{ i + 1 }}<template v-if="!narrow">　{{ pageName(page) }}</template></strong>
                    <small v-if="!i || page.chapter">{{ [!i && '封面', page.chapter].filter(Boolean).join(' · ') }}</small>
                  </span>
                </button>
              </div>
            </div>
            <div class="page-actions">
              <button class="secondary-btn" :disabled="!canShift(-1)" @click="shift(-1)">上移</button>
              <button class="secondary-btn" :disabled="!canShift(1)" @click="shift(1)">下移</button>
              <button v-if="!multi" class="secondary-btn" :disabled="!index"
                @click="replace([current, ...pages.filter(p => p !== current)])">移至封面</button>
              <button v-else class="secondary-btn" @click="marked.size === pages.length ? marked.clear() : marked = new Set(pages)">
                {{ marked.size === pages.length ? '全不选' : '全选' }}
              </button>
              <button class="ghost-btn danger-action" :disabled="!selected.size || selected.size === pages.length"
                @click="remove">{{ multi ? '批量移除' : '移除本页' }}</button>
            </div>
          </div>
          <ComicPreview v-if="reading || !narrow" v-model="index" :book="book" :reading="reading">
            <template #navigation>
              <ComicChapterMenu v-model="index" :chapters="chapters" />
            </template>
            <label class="chapter">章节名<input v-model="current.chapter" placeholder="从本页分章，留空则不分章" /></label>
          </ComicPreview>
          <label v-else-if="!multi" class="chapter">第 {{ index + 1 }} 张<input v-model="current.chapter" aria-label="章节名" placeholder="输入章节名，留空不分章" /></label>
        </div>
        <ComicChapterMenu v-if="narrow && !reading" v-model="index" :chapters="chapters" />
        <span v-if="reading" class="muted">从当前图片预览，实际双页配对以阅读器为准。预览不模拟压缩画质。</span>
      </template>
    </fieldset>
  </article>
  <article v-if="!narrow" class="panel content-animated-block">
    <div class="panel-head"><h2>本书设置</h2></div>
    <fieldset class="typeset-fields" :disabled="running">
      <ComicSettings :book="book" />
    </fieldset>
  </article>
</template>

<style scoped>
.typeset-current { flex-wrap: wrap; }
.typeset-current strong, .description > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.typeset-current strong { flex: 1; }
.typeset-current .muted { font-size: 13px; }
.typeset-fields :deep(.section-value) { overflow-wrap: anywhere; }
.typeset-modes.narrow { grid-template-columns: repeat(3, minmax(0, 1fr)); }
.editor {
  --view-height: clamp(340px, 54vh, 860px);
  display: grid;
  grid-template-columns: minmax(306px, 30%) minmax(0, 1fr);
  gap: var(--layout-gap-4);
}
.editor.reading, .editor.narrow { grid-template-columns: minmax(0, 1fr); }
.editor.reading { --view-height: clamp(320px, 65vh, 1040px); }
.organizer { display: grid; grid-template-rows: auto var(--view-height) auto; gap: var(--layout-gap-2); min-width: 0; }
.order-title { display: flex; align-items: center; gap: 6px; font-size: 13px; }
.order-title strong { flex: 1; }
.order-title, .editor :deep(.bar) { min-height: var(--control-height); }
.editor:not(.narrow) .organizer, .editor:not(.narrow) :deep(.viewer) { grid-template-rows: var(--control-height) var(--view-height) auto; }
.pages { overflow: auto; border: 1px solid var(--border-subtle); border-radius: var(--control-radius); scrollbar-width: thin; }
.row { position: relative; display: flex; align-items: center; min-width: 0; color: var(--text-secondary); }
.row + .row { border-top: 1px solid var(--border-subtle); }
.row:hover { background: var(--surface-hover); }
.row.active { background: var(--accent-soft); color: var(--accent-dark); box-shadow: inset 3px 0 var(--accent-border); }
.row.before { box-shadow: inset 0 3px var(--accent-dark); }
.row.after { box-shadow: inset 0 -3px var(--accent-dark); }
.handle { padding: 14px 8px; cursor: grab; touch-action: none; user-select: none; font-size: 18px; }
.handle:active { cursor: grabbing; }
.row button {
  display: flex; flex: 1; min-width: 0; align-items: center; gap: 12px; background: transparent;
  padding: 8px 10px 8px 0; border: none; color: inherit; text-align: left; font-size: 13px;
}
.row img { width: 40px; height: 54px; object-fit: contain; background: var(--surface-muted); border-radius: 3px; font-size: 11px; }
.description { display: grid; min-width: 0; gap: 4px; }
.description small { color: var(--accent-dark); font-size: 12px; }
.page-actions { display: grid; grid-template-columns: 3fr 3fr 4fr 4fr; gap: 5px; }
.page-actions button { padding-inline: 2px; font-size: 13px; }
.editor label.chapter { grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 10px; }
.narrow .pages { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(28%, 104px), 1fr)); align-content: start; gap: 6px; padding: 6px; }
.narrow .row { border: 1px solid var(--border-subtle); border-radius: var(--control-radius); }
.narrow .row.active { box-shadow: inset 0 0 0 2px var(--accent-border); }
.narrow .row.before { box-shadow: inset 3px 0 var(--accent-dark); }
.narrow .row.after { box-shadow: inset -3px 0 var(--accent-dark); }
.narrow .row button { flex-direction: column; padding: 6px; gap: 6px; }
.narrow .row img { width: 100%; height: clamp(82px, 27vw, 148px); }
.narrow .handle { position: absolute; top: 3px; left: 3px; padding: 4px 6px; border-radius: 4px; background: var(--surface-panel); }
.narrow .description { width: 100%; text-align: center; min-height: 35px; }
@container (max-width: 600px) {
  .typeset-current .panel-actions { margin: 0; width: 100%; }
  .typeset-current button { flex: 1; }
}
@container (max-width: 290px) {
  .page-actions { grid-template-columns: 1fr 1fr 1.8fr 1.8fr; }
  .page-actions button { font-size: 12px; }
  .typeset-modes button { padding-inline: 1px; font-size: 12px; }
}
</style>
