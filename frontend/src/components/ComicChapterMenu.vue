<script setup lang="ts">
import { computed } from "vue";
import SettingSelect from "./SettingSelect.vue";

const props = defineProps<{ chapters: { i: number; title: string }[] }>();
const index = defineModel<number>({ required: true });
const options = computed(() =>
  props.chapters.map(({ i, title }) => ({ label: (i + 1) + " · " + title, value: i })),
);
</script>

<template>
  <SettingSelect v-if="chapters.length" v-model="index" toolbar class="chapter-menu"
    label="跳转章节" :options="options" />
</template>

<style scoped>
.chapter-menu {
  width: min(100%, 230px);
}
@container (max-width: 790px) {
  .chapter-menu { width: 100%; }
}
</style>
