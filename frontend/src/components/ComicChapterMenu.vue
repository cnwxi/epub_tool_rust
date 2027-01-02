<script setup lang="ts">
defineProps<{ chapters: { i: number; title: string }[] }>();
const index = defineModel<number>({ required: true });
</script>

<template>
  <select v-if="chapters.length" v-model="index" class="chapter-menu" aria-label="跳转章节">
    <option v-if="!chapters.some(chapter => chapter.i === index)" disabled :value="index">跳转章节</option>
    <option v-for="chapter in chapters" :key="chapter.i" :value="chapter.i">{{ chapter.i + 1 }} · {{ chapter.title }}</option>
  </select>
</template>

<style scoped>
.chapter-menu {
  padding: 6px 10px;
  min-height: var(--control-height);
  min-width: 0;
  max-width: min(100%, 230px);
  border-radius: var(--control-radius);
  border: 1px solid var(--border-control);
  color: var(--text-primary);
  background: var(--surface-panel);
}
@container (max-width: 790px) {
  .chapter-menu { width: 100%; max-width: none; }
}
</style>
