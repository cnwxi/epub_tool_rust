<script setup lang="ts">
defineProps<{
  typeset?: boolean;
  isActive: boolean;
  fileCount: number;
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
        <h2>{{ (isActive ? "松开以添加 " : "添加 ") + (typeset ? "TXT 或 EPUB" : "EPUB") }}</h2>
        <p class="muted">
          {{ typeset ? "支持多本书共用版式，可在队列中选择单本编辑。" : supportsDirectoryScan ? "拖入 EPUB 或文件夹，也可以选择文件或扫描目录。" : "从文件选择器添加一本或多本 EPUB。" }}
        </p>
      </div>
    </div>
    <div class="dropzone-actions">
      <button class="secondary-btn" type="button" @click="emit('pick-files')">
        选择文件
      </button>
      <button v-if="supportsDirectoryScan" class="secondary-btn" type="button" @click="emit('scan-directory')">
        扫描目录
      </button>
      <button class="secondary-btn" type="button" :disabled="fileCount === 0" @click="emit('clear')">
        清空队列
      </button>
    </div>
  </section>
</template>
