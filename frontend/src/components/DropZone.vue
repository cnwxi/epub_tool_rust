<script setup lang="ts">
import AppIcon from "./AppIcon.vue";

defineProps<{
  typeset?: boolean;
  comic?: boolean;
  isActive: boolean;
  fileCount: number;
  removalLocked: boolean;
  supportsDirectoryScan: boolean;
}>();

const emit = defineEmits<{
  (event: "pick-files"): void;
  (event: "scan-directory"): void;
  (event: "clear"): void;
  (event: "drag-state", active: boolean): void;
  (event: "drop-files", files: File[]): void;
}>();

const handleDragEnter = () => {
  emit("drag-state", true);
};

const handleDragLeave = (event: DragEvent) => {
  const nextTarget = event.relatedTarget;
  if (nextTarget instanceof Node && event.currentTarget instanceof Node) {
    if (event.currentTarget.contains(nextTarget)) {
      return;
    }
  }
  emit("drag-state", false);
};

const handleDrop = (event: DragEvent) => {
  emit("drag-state", false);
  emit("drop-files", Array.from(event.dataTransfer?.files ?? []));
};
</script>

<template>
  <section
    class="dropzone content-animated-block"
    :class="{ active: isActive }"
    @dragenter.prevent="handleDragEnter"
    @dragleave.prevent="handleDragLeave"
    @dragover.prevent="handleDragEnter"
    @drop.prevent="handleDrop"
  >
    <div class="dropzone-copy">
      <span class="dropzone-icon" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor"
          stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">
          <path d="M12 15V4m-4 4 4-4 4 4M4 14v5a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-5" />
        </svg>
      </span>
      <div>
        <h2>{{ (isActive ? "松开以添加 " : "添加 ") + (comic ? "图片、ZIP 或 CBZ" : typeset ? "TXT 或 EPUB" : "EPUB") }}</h2>
        <p class="muted">
          <slot>{{ supportsDirectoryScan ? "可拖入文件或文件夹" : "可多选" }}</slot>
        </p>
      </div>
    </div>
    <div class="dropzone-actions">
      <button class="secondary-btn task-action" type="button" @click="emit('pick-files')">
        <AppIcon name="file" :size="16" />
        选择文件
      </button>
      <button v-if="supportsDirectoryScan" class="secondary-btn task-action" type="button" @click="emit('scan-directory')">
        <AppIcon name="search" :size="16" />
        扫描目录
      </button>
      <button class="secondary-btn task-action" type="button" :disabled="removalLocked || fileCount === 0" @click="emit('clear')">
        <AppIcon name="trash" :size="16" />
        清空队列
      </button>
    </div>
  </section>
</template>
