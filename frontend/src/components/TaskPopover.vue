<script setup lang="ts">
import { ref, watch } from "vue";
import AppIcon from "./AppIcon.vue";

const props = defineProps<{
  panelId: string;
  label: string;
  icon: string;
  open: boolean;
}>();
const emit = defineEmits<{
  toggle: [];
  close: [];
}>();
const trigger = ref<HTMLButtonElement | null>(null);
const panel = ref<HTMLElement | null>(null);

watch(() => props.open, (open, _, onCleanup) => {
  const button = trigger.value;
  const popover = panel.value;
  const workspace = button?.closest(".workspace-shell");
  const bar = button?.closest(".task-command-bar");
  if (!open || !button || !popover || !workspace || !bar) return;

  const position = () => {
    const anchor = button.getBoundingClientRect();
    const area = workspace.getBoundingClientRect();
    const toolbar = bar.getBoundingClientRect();
    const above = anchor.top - area.top;
    const below = area.bottom - anchor.bottom;
    const gap = 8;
    const edge = 12;
    const style = popover.style;
    style.top = below >= above ? `${anchor.bottom + gap}px` : "auto";
    style.bottom = above > below ? `${window.innerHeight - anchor.top + gap}px` : "auto";
    style.maxHeight = `${Math.max(0, Math.max(above, below) - gap - edge)}px`;
    style.setProperty("--trigger-right", `${window.innerWidth - anchor.right}px`);
    style.setProperty("--bar-center", `${toolbar.left + toolbar.width / 2}px`);
    style.setProperty("--bar-width", `${toolbar.width}px`);
  };
  const dismissOutside = (event: PointerEvent) => {
    const path = event.composedPath();
    if (!path.includes(button) && !path.includes(popover)) emit("close");
  };
  const dismissEscape = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    emit("close");
    button.focus({ preventScroll: true });
  };

  position();
  const observer = new ResizeObserver(position);
  observer.observe(workspace);
  observer.observe(bar);
  observer.observe(button);
  workspace.addEventListener("scroll", position);
  document.addEventListener("pointerdown", dismissOutside);
  document.addEventListener("keydown", dismissEscape);
  onCleanup(() => {
    observer.disconnect();
    workspace.removeEventListener("scroll", position);
    document.removeEventListener("pointerdown", dismissOutside);
    document.removeEventListener("keydown", dismissEscape);
  });
}, { flush: "post" });
</script>

<template>
  <button ref="trigger" type="button" class="secondary-btn task-action"
    :aria-controls="panelId" :aria-expanded="open" @click="emit('toggle')">
    <AppIcon :name="icon" :size="16" />
    <span>{{ label }}</span>
  </button>
  <section v-if="open" :id="panelId" ref="panel" class="task-popover" :aria-label="label">
    <slot />
  </section>
</template>
