<script setup lang="ts" generic="T extends string | number">
import { computed, nextTick, ref, useId, watch } from "vue";

const props = defineProps<{
  label: string;
  options: { label: string; value: T; description?: string; icon?: string }[];
  editable?: boolean;
  toolbar?: boolean;
}>();
const model = defineModel<T>({ required: true });
const id = useId();
const trigger = ref<HTMLElement>();
const menu = ref<HTMLElement>();
const open = ref(false);
const above = ref(false);
const active = ref(0);
const current = computed(() =>
  props.options.findIndex((item) => item.value === model.value),
);

// Preview panels clip overflow, so toolbar menus use viewport coordinates.
const menuStyle = ref<Record<string, string>>();
function positionMenu() {
  if (!trigger.value) return;
  const rect = trigger.value.getBoundingClientRect();
  const below = window.innerHeight - rect.bottom;
  above.value = below < 300 && rect.top > below;
  if (!props.toolbar) return;
  const width = Math.min(Math.max(rect.width, 180), window.innerWidth - 16);
  menuStyle.value = {
    position: "fixed",
    width: width + "px",
    left: Math.max(8, Math.min(rect.left, window.innerWidth - width - 8)) + "px",
    top: above.value ? "auto" : rect.bottom + 6 + "px",
    bottom: above.value ? window.innerHeight - rect.top + 6 + "px" : "auto",
    maxHeight: Math.min(300, window.innerHeight * 0.4, (above.value ? rect.top : below) - 14) + "px",
  };
}
watch(open, (visible, _, cleanup) => {
  if (!visible || !props.toolbar) return;
  window.addEventListener("resize", positionMenu);
  window.addEventListener("scroll", positionMenu, true);
  cleanup(() => {
    window.removeEventListener("resize", positionMenu);
    window.removeEventListener("scroll", positionMenu, true);
  });
});
watch(() => props.toolbar && props.options, close);

function close() {
  open.value = false;
}
function choose(index: number) {
  const item = props.options[index];
  if (item) model.value = item.value;
  close();
  trigger.value?.focus({ preventScroll: true });
}
async function show(index = current.value) {
  if (!props.options.length || !trigger.value) return;
  trigger.value.focus({ preventScroll: true });
  positionMenu();
  open.value = true;
  active.value = Math.max(0, Math.min(index, props.options.length - 1));
  await nextTick();
  const target = menu.value?.children[active.value] as HTMLElement | undefined;
  target?.scrollIntoView({ block: "nearest" });
}
function keydown(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape" && open.value) {
    event.stopPropagation();
    close();
  } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    show(
      open.value
        ? active.value + (event.key === "ArrowDown" ? 1 : -1)
        : current.value,
    );
  } else if (open.value && event.key === "Enter") choose(active.value);
  else if (open.value && !props.editable && event.key === "Home") show(0);
  else if (open.value && !props.editable && event.key === "End")
    show(props.options.length - 1);
  else return;
  event.preventDefault();
}
function typeSlot(event: Event) {
  model.value = (event.target as HTMLInputElement).value as T;
  close();
}
</script>
<template>
  <div class="font-setting-field setting-select" :class="{ toolbar }">
    <span v-if="!toolbar" :id="id + '-label'">{{ label }}</span>
    <div
      class="font-select"
      :class="{ open }"
      @keydown="keydown"
      @focusout="close"
    >
      <component
        :is="editable ? 'input' : 'button'"
        ref="trigger"
        :type="editable ? 'text' : 'button'"
        :class="$slots.trigger ? 'ghost-btn compact-btn icon-trigger' : 'font-select-trigger'"
        :title="toolbar ? label : undefined"
        role="combobox"
        aria-haspopup="listbox"
        :aria-label="toolbar ? label : undefined"
        :aria-labelledby="toolbar ? undefined : id + '-label'"
        :aria-expanded="open"
        :aria-controls="open ? id : undefined"
        :aria-activedescendant="open ? id + '-' + active : undefined"
        :value="model"
        :disabled="!editable && !options.length"
        autocomplete="off"
        @input="typeSlot"
        @click="open ? close() : show()"
      >
        <slot v-if="$slots.trigger" name="trigger" />
        <template v-else-if="!editable">
          <img v-if="options[current]?.icon" class="option-icon" :src="options[current].icon" alt="" />
          <span>{{ options[current]?.label ?? (toolbar ? label : "请选择") }}</span>
          <span class="font-select-chevron" aria-hidden="true"></span>
        </template>
      </component>
      <span
        v-if="editable"
        class="font-select-chevron slot-chevron"
        aria-hidden="true"
      ></span>
      <Teleport to="body" :disabled="!toolbar">
        <div
          v-if="open"
          ref="menu"
          :id="id"
          class="font-select-menu"
          :style="toolbar ? menuStyle : undefined"
          :class="{ above }"
          role="listbox"
          :aria-label="toolbar ? label : undefined"
          :aria-labelledby="toolbar ? undefined : id + '-label'"
        >
          <button
            v-for="(item, i) in options"
            :id="id + '-' + i"
            :key="item.value"
            type="button"
            role="option"
            tabindex="-1"
            :aria-selected="current === i"
            class="font-select-option"
            :class="{ selected: current === i, highlight: active === i }"
            @mousedown.prevent
            @click="choose(i)"
          >
            <img v-if="item.icon" class="option-icon" :src="item.icon" alt="" />
            <span class="font-select-option-copy">
              <strong>{{ item.label }}</strong>
              <small v-if="item.description">{{ item.description }}</small>
            </span>
            <span class="font-select-option-mark" aria-hidden="true"></span>
          </button>
        </div>
      </Teleport>
    </div>
  </div>
</template>
<style scoped>
.icon-trigger {
  width: var(--compact-height);
  padding: 0;
}
.toolbar .font-select-trigger > span:first-child {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.setting-select,
.font-select-trigger > span:first-child {
  min-width: 0;
}
.option-icon {
  flex: none;
  width: 28px;
  height: 28px;
  box-sizing: border-box;
  padding: 2px;
  border-radius: 5px;
  background: white;
  object-fit: contain;
}
.option-icon + span {
  margin-inline-end: auto;
  min-width: 0;
  overflow-wrap: anywhere;
}
.font-select-menu {
  max-height: min(40vh, 300px);
  overflow-y: auto;
  overscroll-behavior: contain;
  grid-template-columns: minmax(0, 1fr);
}
.above {
  top: auto;
  bottom: calc(100% + 6px);
}
.highlight:not(.selected) {
  background: var(--surface-hover);
}
.slot-chevron {
  position: absolute;
  top: calc(50% - 4px);
  right: 14px;
  pointer-events: none;
}
.font-select input.font-select-trigger {
  padding-right: 36px;
  cursor: text;
}
.font-select-trigger > span:first-child,
.font-select-option-copy {
  overflow-wrap: anywhere;
}
</style>
