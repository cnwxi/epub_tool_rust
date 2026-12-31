<script setup lang="ts">
import AppIcon from "./AppIcon.vue";

withDefaults(defineProps<{
  label: string;
  value?: string;
  icon?: string;
  level?: 1 | 2;
}>(), { level: 1 });
</script>

<template>
  <details class="typeset-section" :class="'typeset-section--l' + level">
    <summary class="section-head">
      <span v-if="level === 1 && icon" class="section-icon"><AppIcon :name="icon" :size="18" /></span>
      <span class="section-label">{{ label }}</span>
      <span v-if="value" class="section-value">{{ value }}</span>
      <AppIcon class="section-chevron" name="chevron-down" :size="level === 1 ? 16 : 14" :stroke-width="2" />
    </summary>
    <div class="section-body settings-stack">
      <slot />
    </div>
  </details>
</template>

<style scoped>
.typeset-section {
  min-width: 0;
}

.section-head {
  display: flex;
  align-items: center;
  font-weight: 600;
  list-style: none;
  cursor: pointer;
  -webkit-tap-highlight-color: transparent;
  -webkit-user-select: none;
  user-select: none;
}

.section-head::-webkit-details-marker {
  display: none;
}

.section-head:focus:not(:focus-visible) {
  outline: none;
}

.section-head:focus-visible {
  outline-offset: -2px;
}

.section-label {
  flex: 1;
  min-width: 0;
  grid-area: label;
}

.section-value {
  grid-area: value;
  color: var(--text-secondary);
  font-size: 12.5px;
  font-weight: 400;
}

.section-chevron {
  grid-area: chevron;
  color: var(--text-secondary);
  transform: rotate(-90deg);
  transition: transform 160ms ease;
}

.typeset-section[open] > .section-head .section-chevron {
  transform: rotate(0);
  color: var(--accent-dark);
}

.typeset-section--l1 {
  --inner-radius: calc(var(--layout-radius-md) - 1px);
  border: 1px solid var(--border-subtle);
  border-radius: var(--layout-radius-md);
  background: var(--surface-panel);
}

.typeset-section--l1 > .section-head {
  gap: var(--layout-gap-2);
  min-height: 52px;
  padding: var(--layout-gap-2) var(--layout-pad-md);
  border-radius: var(--inner-radius);
  font-size: 14px;
  transition: background-color 140ms ease;
}

.section-icon {
  grid-area: icon;
  display: grid;
  place-items: center;
  flex: none;
  width: 32px;
  height: 32px;
  border-radius: var(--inner-radius);
  background: var(--surface-muted);
  color: var(--accent-dark);
  transition: background 140ms ease;
}

.typeset-section--l1[open] > .section-head .section-icon,
.typeset-section--l1 > .section-head:active .section-icon {
  background: var(--accent-soft);
}

.typeset-section--l1 > .section-body {
  gap: var(--layout-gap-4);
  padding: var(--layout-pad-lg);
  border-top: 1px solid var(--border-subtle);
  border-radius: 0 0 var(--inner-radius) var(--inner-radius);
  background: var(--surface-muted);
}

.typeset-section--l2 {
  border-top: 1px solid var(--border-subtle);
}

.typeset-section--l2 > .section-head {
  min-height: 44px;
  padding: var(--layout-pad-sm) 0;
  gap: var(--layout-gap-1);
  border-radius: var(--layout-radius-sm);
  font-size: 13px;
}

.typeset-section--l2 .section-chevron {
  order: -1;
}

.typeset-section--l2 .section-value {
  font-size: 12px;
}

.typeset-section--l2 > .section-body {
  margin-left: 6px;
  padding: 2px 0 4px var(--layout-gap-4);
  border-left: 2px solid var(--accent-border);
}

@media (hover: hover) {
  .typeset-section--l1 > .section-head:hover {
    background-color: var(--surface-hover);
  }

  .typeset-section--l1 > .section-head:hover .section-icon {
    background: var(--accent-soft);
  }

  .section-head:hover .section-chevron,
  .typeset-section--l2 > .section-head:hover {
    color: var(--accent-dark);
  }
}

@container (max-width: 340px) {
  .typeset-section--l1 > .section-head {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-areas: "icon label chevron";
    row-gap: 0;
    padding: var(--layout-pad-sm);
  }

  .typeset-section--l1 > .section-head:has(.section-value) {
    grid-template-areas: "icon label chevron" "icon value chevron";
  }

  .section-value {
    font-size: 12px;
  }

  .typeset-section--l1 > .section-body {
    padding: var(--layout-pad-md);
  }
}
</style>
