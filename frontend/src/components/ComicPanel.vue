<script setup lang="ts">
import { computed, ref, toRaw, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { movePage, pageName, previewFiles, validComic, type ComicBook } from "../composables/comic";
import SettingToggle from "./SettingToggle.vue";
import SettingSelect from "./SettingSelect.vue";
import SettingSlider from "./SettingSlider.vue";

const props = defineProps<{ book: ComicBook; running: boolean; canMerge: boolean }>();
defineEmits<{ merge: []; append: [] }>();
const index = ref(0);
const pages = computed(() => props.book.pages);
const current = computed(() => pages.value[index.value]);
const preview = ref<string[]>([]);
const wide = ref(false);
const pageList = ref<HTMLElement>();
const nextPage = computed(() => props.book.spread && index.value > 0 ? pages.value[index.value + 1] : undefined);
function revealCurrent() {
  const list = pageList.value;
  const row = list?.children[index.value] as HTMLElement | undefined;
  if (!list || !row) return;
  const { top, bottom } = row.getBoundingClientRect();
  const bounds = list.getBoundingClientRect();
  if (top < bounds.top || bottom > bounds.bottom) {
    list.scrollTop += (top + bottom - bounds.top - bounds.bottom) / 2;
  }
}
watch([index, current], revealCurrent, { flush: "post" });
const error = ref("");
const drag = ref(-1);
const confirmMerge = ref(false);
const widths = [0, 800, 1080, 1440, 1600, 2048].map(value => ({ value, label: value ? value + " px" : "原始宽度" }));
const compressed = computed({
  get: () => props.book.jpegQuality > 0,
  set: enabled => { props.book.jpegQuality = enabled ? 85 : 0; },
});

watch([current, nextPage], ([page, next], _, cleanup) => {
  preview.value = [];
  error.value = "";
  wide.value = false;
  let active = true;
  const urls: string[] = [];
  const timer = window.setTimeout(async () => {
    for (const item of [page, next]) {
      if (!item || !active) break;
      try {
        const blob = previewFiles.get(toRaw(item)) ??
          new Blob([await invoke<ArrayBuffer>("comic_preview", { page: item })], { type: "image/png" });
        if (!active) break;
        const img = new Image();
        img.src = URL.createObjectURL(blob);
        urls.push(img.src);
        await img.decode();
        if (!active) break;
        const landscape = img.naturalWidth > img.naturalHeight;
        if (landscape && item !== page) break;
        preview.value.push(img.src);
        if (landscape) {
          wide.value = true;
          break;
        }
      } catch (reason) {
        if (active) error.value = String(reason);
        break;
      }
    }
  }, 100);
  cleanup(() => {
    active = false;
    clearTimeout(timer);
    urls.forEach(url => URL.revokeObjectURL(url));
  });
}, { immediate: true });

function move(from: number, to: number) {
  if (props.running || from < 0) return;
  movePage(pages.value, from, to);
  index.value = to;
}
function remove() {
  const old = index.value;
  index.value = Math.min(old, pages.value.length - 2);
  pages.value.splice(old, 1);
}
</script>

<template>
  <article class="panel content-animated-block">
    <fieldset class="typeset-fields comic-fields" :disabled="running" aria-labelledby="comic-heading">
      <div class="panel-head comic-head">
        <h2 id="comic-heading">漫画页面 <span class="status-tag">{{ pages.length }} 张</span></h2>
        <div class="panel-actions">
          <button class="secondary-btn compact-btn" @click="$emit('append')">追加素材</button>
          <button class="secondary-btn compact-btn" @click="pages.reverse(); index = pages.length - 1 - index">反转顺序</button>
          <button v-if="canMerge" class="secondary-btn compact-btn" @click="confirmMerge = !confirmMerge">合并队列</button>
        </div>
      </div>
      <div v-if="canMerge && confirmMerge" class="actions">
        <p class="muted">按队列顺序合为一本，仅保留当前书籍的书名和设置。</p>
        <button class="primary-btn" @click="$emit('merge'); index = 0; confirmMerge = false">确认合并</button>
        <button class="ghost-btn" @click="confirmMerge = false">取消</button>
      </div>
      <div class="editor">
        <div class="column-title order-title">
          页面顺序
          <button class="locate" @click="revealCurrent">定位当前</button>
        </div>
        <div ref="pageList" class="pages" :style="{ '--digits': Math.max(2, String(pages.length).length) + 'ch' }" aria-label="页面顺序">
          <button v-for="(page, i) in pages" :key="i" :draggable="!running" :aria-pressed="index === i"
            :title="pageName(page)" @click="index = i"
            @dragstart="drag = i" @dragend="drag = -1" @dragover.prevent @drop.prevent.stop="move(drag, i)">
            <span>{{ i + 1 }}</span><strong>{{ pageName(page) }}</strong>
            <small v-if="!i">封面</small><small v-if="page.chapter">{{ page.chapter }}</small>
          </button>
        </div>
        <div class="page-actions">
          <button class="secondary-btn" :disabled="!index" @click="move(index, index - 1)">上移</button>
          <button class="secondary-btn" :disabled="index === pages.length - 1" @click="move(index, index + 1)">下移</button>
          <button class="secondary-btn" :disabled="!index" @click="move(index, 0)">移至封面</button>
          <button class="ghost-btn danger-action" :disabled="pages.length === 1" @click="remove">移除本页</button>
        </div>
        <div class="column-title preview-title">
          <span>第 {{ index + 1 }} 张</span>
          <strong :title="current.member || current.path">{{ pageName(current) }}</strong>
        </div>
        <div class="preview" :class="{ reverse: book.rtl, split: wide && book.splitWide }">
          <img v-for="(url, n) in preview" :key="url" :src="url" :alt="pageName(pages[index + n])" />
          <span v-if="!preview.length" class="muted">{{ error || '正在加载原图预览…' }}</span>
        </div>
        <label class="chapter">
          章节名
          <input v-model="current.chapter" placeholder="从本页分章，留空则不分章" />
        </label>
      </div>
      <p v-if="book.spread || (book.splitWide && wide)" class="muted">
        {{ wide && book.splitWide ? (book.rtl ? '先读右半页，再读左半页' : '先读左半页，再读右半页') : '从选中图片预览相邻页面，实际配对以阅读器为准。' }}
      </p>
    </fieldset>
  </article>
  <article class="panel content-animated-block">
    <div class="panel-head"><h2>本书设置</h2><span class="status-tag">EPUB 3 · 固定版式</span></div>
    <fieldset class="typeset-fields" :disabled="running">
      <div class="grid">
        <label>书名<input v-model="book.title" required /></label>
        <label>作者<input v-model="book.author" placeholder="选填" /></label>
        <label>语言<input v-model.trim="book.language" placeholder="zh-CN、ja、en" /></label>
      </div>
      <p v-if="!validComic(book)" class="muted" role="alert">请填写书名和有效的语言代码。</p>
      <details>
        <summary>出版社与简介</summary>
        <label>出版社<input v-model="book.publisher" /></label>
        <label>简介<textarea v-model="book.description" rows="3" /></label>
      </details>
      <SettingToggle v-model="book.rtl" description="关闭时从左向右翻页">从右向左阅读</SettingToggle>
      <SettingToggle v-model="book.spread" description="允许阅读器并排显示两页，封面与未拆分的横图单独显示">双页展开</SettingToggle>
      <SettingToggle v-model="book.splitWide" description="包括封面在内，所有横图均从中间分割，按阅读方向排列">拆分横图</SettingToggle>
      <SettingSelect v-model="book.maxWidth" label="单页最大宽度" :options="widths" />
      <SettingToggle v-model="compressed" description="关闭时保留原图，裁切、旋转或缩小后使用 PNG">转为 JPEG</SettingToggle>
      <SettingSlider v-if="compressed" v-model="book.jpegQuality" label="JPEG 质量" :display-value="String(book.jpegQuality)" :fill-percent="book.jpegQuality" />
    </fieldset>
  </article>
</template>

<style scoped>
.comic-head { margin: 0; }
.comic-head h2 { display: flex; align-items: center; gap: 8px; }
.editor {
  display: grid;
  grid-template-columns: minmax(298px, 4fr) minmax(0, 5fr);
  grid-template-areas: "order title" "pages preview" "controls chapter";
  gap: var(--layout-gap-2) var(--layout-gap-3);
}
.column-title {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  min-height: 26px;
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 600;
}
.order-title { grid-area: order; gap: 16px; }
.locate { border: 0; padding: 4px 0; background: transparent; color: var(--accent-dark); font: inherit; cursor: pointer; }
.locate:hover { text-decoration: underline; }
.preview-title { grid-area: title; }
.preview-title span { white-space: nowrap; font-variant-numeric: tabular-nums; }
.preview-title strong { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; color: var(--text-primary); }
.pages { grid-area: pages; }
.pages button > span { flex: 0 0 var(--digits); text-align: right; font-variant-numeric: tabular-nums; }
.page-actions { grid-area: controls; display: grid; grid-template-columns: 3fr 3fr 4fr 4fr; gap: 6px; }
.page-actions button { padding-inline: 2px; font-size: 13px; white-space: nowrap; }
.preview { grid-area: preview; }
.editor label.chapter { grid-area: chapter; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 10px; }
.pages, .preview { height: 300px; border: 1px solid var(--border-subtle); border-radius: var(--control-radius); overflow: auto; }
.pages button { display: flex; width: 100%; padding: 10px; gap: 8px; color: var(--text-secondary); background: transparent; border: 0; align-items: center; }
.pages button:hover { background: var(--surface-hover); }
.pages button[aria-pressed=true] { color: var(--accent-dark); background: var(--accent-soft); box-shadow: inset 3px 0 var(--accent-border); }
.pages button strong, small { text-overflow: ellipsis; overflow: hidden; white-space: nowrap; }
.pages button strong { flex: 1; text-align: left; }
small { max-width: 35%; }
.preview.reverse { flex-direction: row-reverse; }
.preview.split::after { content: ""; position: absolute; inset: 0 50% 0 auto; border-right: 2px dashed var(--accent-border); }
.preview { position: relative; display: flex; align-items: center; justify-content: center; background: var(--surface-muted); overflow-wrap: anywhere; }
.preview img { min-width: 0; flex: 1; width: 100%; height: 298px; object-fit: contain; }
summary { cursor: pointer; font-size: 13px; color: var(--text-secondary); }
details label { margin-top: 10px; }
@container (max-width: 590px) {
  .editor {
    grid-template-columns: minmax(0, 1fr);
    grid-template-areas: "order" "pages" "controls" "title" "preview" "chapter";
  }
  .preview-title { margin-top: 4px; }
  .pages { height: 148px; }
  .preview { height: 220px; }
  .preview img { height: 218px; }
}
@container (max-width: 460px) {
  .comic-head .panel-actions { width: 100%; margin: 0; }
  .comic-head .panel-actions button { flex: 1 1 0; padding-inline: 4px; }
}
@container (max-width: 282px) {
  .page-actions { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
</style>
