<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import type { ComicBook } from "../composables/comic";
import { pageName } from "../composables/comic";
import { loadComicImage } from "../composables/comicImages";

const props = defineProps<{ book: ComicBook; reading: boolean }>();
const index = defineModel<number>({ required: true });
const current = computed(() => props.book.pages[index.value]);
const next = computed(() => props.reading && props.book.spread && index.value > 0
  ? props.book.pages[index.value + 1] : undefined);
type Picture = { src: string; name: string; width: number; height: number };
const pictures = ref<Picture[]>([]);
const loading = ref(false);
const error = ref("");
const zoom = ref(100);
const viewport = ref<HTMLElement>();
const half = ref(0);
const split = computed(() => props.reading && props.book.splitWide && landscape.value);
const landscape = computed(() => pictures.value.length && pictures.value[0].width > pictures.value[0].height);
const paired = computed(() => pictures.value.length === 2 ||
  (split.value && index.value > 0 && props.book.spread && !half.value &&
    pictures.value[0].width <= 2 * pictures.value[0].height));
const right = computed(() => props.book.rtl !== Boolean(half.value));
const history: { index: number; half: number }[] = [];
let navigating = false;
let fromEnd = false;
const last = computed(() => index.value + (pictures.value.length || 1) >= props.book.pages.length &&
  (!split.value || paired.value || half.value === 1));

function turn(step: number) {
  if (loading.value || (step > 0 && last.value) || (step < 0 && !index.value && !half.value)) return;
  navigating = true;
  if (step > 0) {
    history.push({ index: index.value, half: half.value });
    if (split.value && !paired.value && !half.value) half.value = 1;
    else {
      half.value = 0;
      index.value += pictures.value.length || 1;
    }
  } else {
    const previous = history.pop();
    if (previous) {
      half.value = previous.half;
      index.value = previous.index;
    } else if (half.value) half.value = 0;
    else {
      fromEnd = true;
      index.value--;
    }
  }
  void nextTick(() => { navigating = false; });
}

watch([index, () => props.reading, () => props.book, () => props.book.pages, () => props.book.spread, () => props.book.splitWide, () => props.book.rtl], () => {
  if (!navigating) {
    history.length = 0;
    half.value = 0;
    fromEnd = false;
  }
}, { flush: "sync" });
watch([current, next, () => props.reading, () => props.book.spread, () => props.book.splitWide], ([page, adjacent], _, cleanup) => {
  loading.value = true;
  pictures.value = [];
  error.value = "";
  let active = true;
  const end = fromEnd;
  fromEnd = false;
  const urls: string[] = [];
  const timer = window.setTimeout(async () => {
    for (const item of [page, adjacent]) {
      if (!active || !item || (end && item === adjacent)) break;
      try {
        const image = await loadComicImage(item);
        if (!active) { URL.revokeObjectURL(image.src); break; }
        urls.push(image.src);
        const { naturalWidth: width, naturalHeight: height } = image;
        if (width > height && item === adjacent) break;
        pictures.value.push({ src: image.src, name: pageName(item), width, height });
        if (width > height) {
          if (end && split.value && !paired.value) half.value = 1;
          break;
        }
      } catch (reason) {
        if (active && !pictures.value.length) error.value = String(reason);
        break;
      }
    }
    if (active) loading.value = false;
  }, 60);
  cleanup(() => {
    active = false;
    clearTimeout(timer);
    void nextTick(() => urls.forEach(url => URL.revokeObjectURL(url)));
  });
}, { immediate: true });
watch([index, half], () => {
  if (viewport.value) viewport.value.scrollTop = viewport.value.scrollLeft = 0;
}, { flush: "post" });
watch(zoom, (value, old) => {
  const el = viewport.value;
  if (!el) return;
  const factor = value / old;
  const x = (el.scrollLeft + el.clientWidth / 2) * factor - el.clientWidth / 2;
  const y = (el.scrollTop + el.clientHeight / 2) * factor - el.clientHeight / 2;
  void nextTick(() => el.scrollTo(x, y));
});

function crop(pic: Picture) {
  const middle = Math.floor(pic.width / 2);
  if (!split.value || paired.value) return { x: 0, width: pic.width };
  return right.value ? { x: middle, width: pic.width - middle } : { x: 0, width: middle };
}
let touch: Touch | undefined;
function swipe(event: TouchEvent) {
  if (!touch || zoom.value > 100) return;
  const dx = event.changedTouches[0].clientX - touch.clientX;
  const dy = event.changedTouches[0].clientY - touch.clientY;
  touch = undefined;
  if (Math.abs(dx) > Math.max(50, Math.abs(dy) * 2)) {
    turn((dx < 0) !== (props.reading && props.book.rtl) ? 1 : -1);
  }
}
function jump(event: Event) {
  const input = event.target as HTMLInputElement;
  const page = Math.max(1, Math.min(props.book.pages.length, Math.trunc(Number(input.value))));
  index.value = page - 1;
  input.value = String(page);
}
function key(event: KeyboardEvent) {
  if (event.target instanceof HTMLInputElement || !["ArrowLeft", "ArrowRight"].includes(event.key)) return;
  event.preventDefault();
  turn((event.key === "ArrowRight") !== (props.reading && props.book.rtl) ? 1 : -1);
}
</script>

<template>
  <div class="viewer" @keydown="key">
    <div class="bar">
      <button class="ghost-btn compact-btn" :disabled="loading || (!index && !half)" @click="turn(-1)">上一张</button>
      <label>
        <input aria-label="跳转到图片" type="number" :min="1" :max="book.pages.length" :value="index + 1"
          @change="jump"
          @keydown.enter="($event.target as HTMLInputElement).blur()" />
      </label>
      <span>/ {{ book.pages.length }}</span>
      <button class="ghost-btn compact-btn" :disabled="loading || last" @click="turn(1)">下一张</button>
      <slot name="navigation" />
      <div class="zoom">
        <button class="ghost-btn compact-btn" aria-label="缩小" :disabled="zoom <= 50" @click="zoom -= 25">−</button>
        <button class="ghost-btn compact-btn" aria-label="适应窗口" @click="zoom = 100">{{ zoom }}%</button>
        <button class="ghost-btn compact-btn" aria-label="放大" :disabled="zoom >= 300" @click="zoom += 25">＋</button>
      </div>
    </div>
    <div ref="viewport" class="preview" tabindex="0"
      @touchstart.passive="touch = $event.touches.length === 1 ? $event.touches[0] : undefined"
      @touchend.passive="swipe" aria-label="图片预览，使用左右方向键翻页">
      <div class="canvas" :class="{ reverse: book.rtl }" :style="{ width: zoom + '%', height: zoom + '%' }">
        <span v-if="!pictures.length" class="muted">{{ error || '正在加载预览…' }}</span>
        <svg v-for="(pic, n) in pictures" :key="pic.src" role="img" :aria-label="pic.name"
          :viewBox="[0, 0, crop(pic).width, pic.height].join(' ')"
          :preserveAspectRatio="pictures.length === 1 ? 'xMidYMid meet' : (Boolean(n) !== book.rtl ? 'xMinYMid meet' : 'xMaxYMid meet')">
          <svg :width="crop(pic).width" :height="pic.height" overflow="hidden">
            <image :href="pic.src" :x="-crop(pic).x" :width="pic.width" :height="pic.height" />
          </svg>
        </svg>
      </div>
    </div>
    <div v-if="reading" class="caption" role="status">
      {{ pictures.map(p => p.name).join(' · ') }}
      {{ split && !paired ? (right ? ' · 右半页' : ' · 左半页') : '' }}
      · {{ book.rtl ? '从右向左' : '从左向右' }} · {{ paired ? '双页' : '单页' }}
    </div>
    <slot v-else />
  </div>
</template>

<style scoped>
.viewer { display: grid; min-width: 0; grid-template-rows: auto var(--view-height) auto; gap: var(--layout-gap-2); }
.bar, .zoom { display: flex; align-items: center; gap: 4px; }
.bar { min-width: 0; }
.bar > :not(.chapter-menu) { flex-shrink: 0; }
.bar :deep(.chapter-menu) { margin-inline: auto; }
.bar :deep(.chapter-menu) + .zoom { margin-left: 0; }
.bar, .caption { font-size: 13px; color: var(--text-secondary); }
.caption { text-align: center; overflow-wrap: anywhere; }
.bar button { padding: 4px 8px; }
.bar input { width: 5.5em; min-height: 32px; padding: 4px 6px; text-align: center; }
.zoom { margin-left: auto; }
.zoom button { min-width: 32px; }
.preview { display: grid; grid-template: 100% / 100%; overflow: auto; border-radius: var(--control-radius); border: 1px solid var(--border-subtle); background: var(--surface-muted); }
.canvas { display: flex; margin: auto; align-items: center; justify-content: center; overflow-wrap: anywhere; }
.canvas.reverse { flex-direction: row-reverse; }
.canvas > svg { flex: 1; min-width: 0; height: 100%; }
@container (max-width: 480px) {
  .bar { flex-wrap: wrap; justify-content: center; }
  .bar :deep(.chapter-menu) { order: 3; flex-basis: 100%; max-width: none; }
  .zoom { width: 100%; justify-content: center; margin: 0; }
}
</style>
