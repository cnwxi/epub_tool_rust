<script setup lang="ts">
defineProps<{ description?: string; disabled?: boolean }>();
const checked = defineModel<boolean>({ required: true });
</script>

<template>
  <label class="toggle-option">
    <span class="toggle-copy">
      <span><slot /></span>
      <small v-if="description">{{ description }}</small>
    </span>
    <span class="toggle-switch">
      <input v-model="checked" :disabled="disabled" type="checkbox" />
      <span class="toggle-switch-track" aria-hidden="true"></span>
    </span>
  </label>
</template>
