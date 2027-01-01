<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";

type Entry = [key: string, name: string];
const props = defineProps<{ path: string; label: string }>();
const emit = defineEmits<{ choose: [key: string, name: string]; close: [] }>();
const dialog = ref<HTMLDialogElement>();
const entries = ref<Entry[]>([]);
const status = ref("正在读取原书图片…");
const page = ref(0);
const size = 12;
const current = computed(() => entries.value.slice(page.value * size, (page.value + 1) * size));
const selected = ref<Entry>();
const urls = ref<Record<string, string>>({});
const enlarged = ref("");

onMounted(async () => {
  dialog.value?.showModal();
  try {
    entries.value = await invoke<Entry[]>("list_epub_images", { path: props.path });
    status.value = entries.value.length ? "" : "原书中没有可用的位图。";
  } catch (e) {
    status.value = String(e);
  }
});

async function preview(key: string, large: boolean) {
  const bytes = await invoke<ArrayBuffer>("preview_epub_image", { path: props.path, key, large });
  return URL.createObjectURL(new Blob([bytes]));
}

// Decode one thumbnail at a time and release the previous page on navigation.
watch(current, async (items, _, cleanup) => {
  let stopped = false;
  urls.value = {};
  cleanup(() => {
    stopped = true;
    for (const url of Object.values(urls.value)) if (url) URL.revokeObjectURL(url);
  });
  for (const [key] of items) {
    const url = await preview(key, false).catch(() => "");
    if (stopped) {
      if (url) URL.revokeObjectURL(url);
      return;
    }
    urls.value[key] = url;
  }
});
watch(selected, async (entry, _, cleanup) => {
  if (!entry) return;
  let stopped = false;
  cleanup(() => {
    stopped = true;
    if (enlarged.value) URL.revokeObjectURL(enlarged.value);
    enlarged.value = "";
  });
  const url = await preview(entry[0], true).catch(() => "");
  if (stopped) URL.revokeObjectURL(url);
  else enlarged.value = url;
});
</script>

<template>
  <dialog ref="dialog" aria-labelledby="library-title" @cancel.prevent="selected ? selected = undefined : emit('close')">
    <header>
      <strong id="library-title">原书素材库 · {{ label }}</strong>
      <button class="ghost-btn" @click="emit('close')">关闭</button>
    </header>
    <p v-if="status" class="muted">{{ status }}</p>
    <template v-else-if="selected">
      <img v-if="enlarged || urls[selected[0]]" class="large" :src="enlarged || urls[selected[0]]" :alt="selected[1]" />
      <p v-else class="muted">{{ urls[selected[0]] === '' ? '暂时无法预览' : '正在读取…' }}</p>
      <p class="muted">{{ selected[1] }}</p>
      <footer>
        <button class="ghost-btn" @click="selected = undefined">返回</button>
        <button class="primary-btn" @click="emit('choose', selected[0], selected[1])">用作{{ label }}</button>
      </footer>
    </template>
    <template v-else>
      <div class="tiles">
        <button v-for="item in current" :key="item[0]" :title="item[1]" @click="selected = item">
          <img v-if="urls[item[0]]" :src="urls[item[0]]" alt="" />
          <span v-else class="placeholder">{{ urls[item[0]] === '' ? '无法预览' : '…' }}</span>
          <span>{{ item[1].split('/').pop() }}</span>
        </button>
      </div>
      <footer v-if="entries.length > size">
        <button class="ghost-btn" :disabled="!page" @click="page--">上一页</button>
        <span>{{ page + 1 }} / {{ Math.ceil(entries.length / size) }}</span>
        <button class="ghost-btn" :disabled="(page + 1) * size >= entries.length" @click="page++">下一页</button>
      </footer>
    </template>
  </dialog>
</template>

<style scoped>
dialog {
  width: min(620px, 94vw);
  max-height: 86dvh;
  margin: auto;
  padding: 16px;
  border: none;
  border-radius: 16px;
  background: var(--surface-panel);
  color: var(--text-primary);
  overflow-wrap: anywhere;
}
dialog::backdrop { background: rgb(0 0 0 / 45%); }
header, footer { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
header { margin-bottom: 12px; }
footer { margin-top: 12px; }
.tiles { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
.tiles button { padding: 6px; border: 0; border-radius: 10px; background: var(--surface-muted); color: inherit; }
.tiles button:hover { background: var(--surface-hover); }
.tiles span { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
img, .placeholder { width: 100%; height: clamp(64px, 12dvh, 108px); object-fit: contain; }
.large { height: 52dvh; }
@media (max-width: 480px) { .tiles { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
</style>
