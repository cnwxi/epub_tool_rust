<script setup lang="ts">
import { ref, watch } from "vue";
import { useTaskBridge } from "../composables/useTaskBridge";
import type { Artwork } from "../composables/useTypeset";
import TypesetSection from "./TypesetSection.vue";

const props = defineProps<{ cover?: Artwork }>();
defineEmits<{ choose: []; remove: [image: Artwork] }>();

const { readImagePreview } = useTaskBridge();
const expanded = ref(false);
const preview = ref("");
const failed = ref(false);

watch(() => expanded.value && props.cover, async (cover, _, onCleanup) => {
  failed.value = false;
  if (!cover) return;

  let cancelled = false;
  onCleanup(() => {
    cancelled = true;
    if (preview.value) {
      URL.revokeObjectURL(preview.value);
      preview.value = "";
    }
  });
  try {
    const { bytes, mimeType } = await readImagePreview(cover.path);
    if (cancelled) return;
    preview.value = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: mimeType }));
  } catch {
    if (!cancelled) failed.value = true;
  }
}, { flush: "sync" });
</script>

<template>
  <TypesetSection
    label="封面设置" icon="cover" :value="cover ? '已设置' : '未设置'"
    @toggle="expanded = ($event.currentTarget as HTMLDetailsElement).open"
  >
    <div class="cover-row">
      <div v-if="cover" class="metadata-cover-preview">
        <img v-if="preview && !failed" :src="preview" alt="本书封面预览" @error="failed = true" />
        <span v-else class="metadata-cover-empty">{{ failed ? "无法预览" : "正在读取…" }}</span>
      </div>
      <div class="metadata-cover-actions">
        <strong v-if="cover">{{ cover.path.split(/[\\/]/).pop() }}</strong>
        <p class="muted">封面最大宽度可在「批量设置」的「图片布局与尺寸」中调整。</p>
        <div class="actions">
          <button class="secondary-btn" @click="$emit('choose')">{{ cover ? "更换封面" : "添加封面" }}</button>
          <button v-if="cover" class="ghost-btn" @click="$emit('remove', cover)">移除封面</button>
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
