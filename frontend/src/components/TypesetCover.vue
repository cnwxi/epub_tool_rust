<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useTaskBridge } from "../composables/useTaskBridge";
import type { Artwork } from "../composables/useTypeset";
import TypesetSection from "./TypesetSection.vue";

const props = defineProps<{ cover?: Artwork; path?: string; removed: boolean }>();
defineEmits<{ choose: []; remove: []; restore: [] }>();

const { readImagePreview } = useTaskBridge();
const expanded = ref(false);
const original = ref("");
const replacement = ref("");
const epub = computed(() => !!props.path && /\.epub$/i.test(props.path));
const status = ref<"unknown" | "missing" | "large" | "ready" | "error">("unknown");
const inherits = computed(() => epub.value && !props.cover && !props.removed && status.value !== "missing");
const preview = computed(() => props.cover ? replacement.value : inherits.value ? original.value : "");
const failed = ref(false);
const label = computed(() => {
  if (props.cover) return "已设置";
  if (props.removed) return "已移除";
  if (!inherits.value) return "未设置";
  return status.value === "unknown" ? "自动继承" : "原书封面";
});
type ImageData = { bytes: number[]; mimeType: string };
function imageUrl({ bytes, mimeType }: ImageData) {
  return URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: mimeType }));
}
watch(() => expanded.value && epub.value && props.path, async (path, _, onCleanup) => {
  if (!path) return;
  let cancelled = false;
  onCleanup(() => {
    cancelled = true;
    if (original.value) URL.revokeObjectURL(original.value);
    original.value = "";
  });
  try {
    const result = await invoke<{ preview: ImageData | null; tooLarge: boolean }>("read_epub_cover_preview", { path });
    if (cancelled) return;
    if (result.preview) original.value = imageUrl(result.preview);
    status.value = result.preview ? "ready" : result.tooLarge ? "large" : "missing";
  } catch {
    if (!cancelled) status.value = "error";
  }
});
watch(() => expanded.value && props.cover, async (cover, _, onCleanup) => {
  if (!cover) return;
  let cancelled = false;
  onCleanup(() => {
    cancelled = true;
    if (replacement.value) URL.revokeObjectURL(replacement.value);
    replacement.value = "";
  });
  try {
    const data = await readImagePreview(cover.path);
    if (!cancelled) replacement.value = imageUrl(data);
  } catch {
    if (!cancelled) failed.value = true;
  }
});
watch([preview, () => props.cover, expanded], () => { failed.value = false; }, { flush: "sync" });
</script>

<template>
  <TypesetSection
    label="封面设置" icon="cover" :value="label"
    @toggle="expanded = ($event.currentTarget as HTMLDetailsElement).open"
  >
    <div class="cover-row">
      <div v-if="cover || inherits" class="metadata-cover-preview">
        <img v-if="preview && !failed" :src="preview" alt="本书封面预览" @error="failed = true" />
        <span v-else-if="inherits && status === 'large'" class="metadata-cover-empty">封面过大，仅导出</span>
        <span v-else class="metadata-cover-empty">{{ failed || (inherits && status === "error") ? "无法预览" : "正在读取…" }}</span>
      </div>
      <div class="metadata-cover-actions">
        <strong v-if="cover">{{ cover.path.split(/[\\/]/).pop() }}</strong>
        <strong v-else-if="inherits">原书封面</strong>
        <p v-else-if="removed" class="muted">此书将不带封面导出。</p>
        <p class="muted">封面最大宽度可在「批量设置」的「图片布局与尺寸」中调整。</p>
        <div class="actions">
          <button class="secondary-btn" @click="$emit('choose')">{{ cover || inherits ? "更换封面" : "添加封面" }}</button>
          <button v-if="cover || inherits" class="ghost-btn" @click="$emit('remove')">移除封面</button>
          <button v-if="epub && (cover || removed) && status !== 'missing'" class="ghost-btn" @click="$emit('restore')">恢复原封面</button>
        </div>
      </div>
    </div>
  </TypesetSection>
</template>

<style scoped>
.cover-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--layout-gap-4);
}

.metadata-cover-actions strong {
  font-size: 13.5px;
  overflow-wrap: anywhere;
}

.metadata-cover-preview {
  grid-template: minmax(0, 1fr) / minmax(0, 1fr);
}
</style>
