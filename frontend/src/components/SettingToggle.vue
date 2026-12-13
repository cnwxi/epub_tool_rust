<script setup lang="ts">
const checked = defineModel<boolean>({ required: true });
</script>

<template>
  <label class="font-option toggle-option image-toggle-option">
    <span><slot /></span>
    <span class="toggle-switch">
      <input v-model="checked" type="checkbox" />
      <span class="toggle-switch-track" aria-hidden="true"></span>
    </span>
  </label>
</template>
