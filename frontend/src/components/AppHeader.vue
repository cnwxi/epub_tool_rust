<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";

import AppIcon from "./AppIcon.vue";
import { sectionIconName } from "../icons";
import type { EngineStatus, SectionKey, TaskType } from "../types";
import { isTaskType } from "../types";

type NavItem = { key: SectionKey; label: string; description: string };
type NavGroup = { label: string; description: string; items: NavItem[] };

const props = defineProps<{
  active: SectionKey;
  items: NavItem[];
  groups: NavGroup[];
  engineStatus: EngineStatus;
  engineStatusLabel: string;
}>();

const emit = defineEmits<{
  (event: "select", value: SectionKey): void;
}>();

const toolsMenuOpen = ref(false);
const mobileMenuOpen = ref(false);
const toolsMenuRef = ref<HTMLElement | null>(null);
const mobileMenuRef = ref<HTMLElement | null>(null);
const mobileToggleRef = ref<HTMLButtonElement | null>(null);

const overviewItem = computed(() =>
  props.items.find((item) => item.key === "overview"),
);
const utilityItems = computed(() =>
  props.items.filter((item) => item.key === "settings" || item.key === "about"),
);
const activeTaskLabel = computed(() => {
  if (!isTaskType(props.active)) return "";
  return props.items.find((item) => item.key === props.active)?.label ?? "";
});
const engineStateLabel = computed(() =>
  props.engineStatusLabel.replace(/^处理引擎/, "") || props.engineStatusLabel,
);

const selectSection = (section: SectionKey) => {
  toolsMenuOpen.value = false;
  mobileMenuOpen.value = false;
  emit("select", section);
};

const closeMenus = () => {
  toolsMenuOpen.value = false;
  mobileMenuOpen.value = false;
};

const handlePointerDown = (event: PointerEvent) => {
  const target = event.target;
  if (!(target instanceof Node)) return;
  if (!toolsMenuRef.value?.contains(target)) {
    toolsMenuOpen.value = false;
  }
  if (
    mobileMenuOpen.value
    && !mobileMenuRef.value?.contains(target)
    && !mobileToggleRef.value?.contains(target)
  ) {
    mobileMenuOpen.value = false;
  }
};

const handleKeydown = (event: KeyboardEvent) => {
  if (event.key !== "Escape") return;
  if (toolsMenuOpen.value || mobileMenuOpen.value) {
    closeMenus();
    mobileToggleRef.value?.focus({ preventScroll: true });
  }
};

onMounted(() => {
  document.addEventListener("pointerdown", handlePointerDown);
  document.addEventListener("keydown", handleKeydown);
});

onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", handlePointerDown);
  document.removeEventListener("keydown", handleKeydown);
});

watch(
  () => props.active,
  () => {
    toolsMenuOpen.value = false;
    mobileMenuOpen.value = false;
  },
);
</script>

<template>
  <header class="app-header">
    <div class="app-header-inner">
      <button class="brand-button" type="button" @click="selectSection('overview')">
        <span class="brand-mark" aria-hidden="true">
          <AppIcon name="typeset" :size="19" :stroke-width="1.8" />
        </span>
        <span class="brand-copy">
          <strong>Epub Tool</strong>
          <span>EPUB 批量工作台</span>
        </span>
      </button>

      <nav class="header-nav" aria-label="主导航">
        <button v-if="overviewItem" class="header-nav-item"
          :class="{ active: active === overviewItem.key }" type="button"
          :aria-current="active === overviewItem.key ? 'page' : undefined"
          @click="selectSection(overviewItem.key)">
          <AppIcon :name="sectionIconName('overview')" :size="17" />
          <span>{{ overviewItem.label }}</span>
        </button>

        <div ref="toolsMenuRef" class="header-tools-menu">
          <button class="header-nav-item header-tools-trigger"
            :class="{ active: isTaskType(active), open: toolsMenuOpen }" type="button"
            aria-haspopup="menu" :aria-expanded="toolsMenuOpen"
            @click="toolsMenuOpen = !toolsMenuOpen">
            <AppIcon name="tools" :size="17" />
            <span>{{ activeTaskLabel || "工具" }}</span>
            <AppIcon name="chevron-down" :size="14" class="header-chevron" />
          </button>
          <div v-if="toolsMenuOpen" class="header-tools-popover" role="menu" aria-label="选择处理工具">
            <div v-for="group in groups" :key="group.label" class="tools-popover-group" role="group"
              :aria-label="group.label">
              <p class="tools-popover-label">{{ group.label }}</p>
              <button v-for="item in group.items" :key="item.key" class="tools-popover-item"
                :class="{ active: item.key === active }" role="menuitemradio"
                :aria-checked="item.key === active" type="button" @click="selectSection(item.key)">
                <span class="tools-popover-icon">
                  <AppIcon :name="sectionIconName(item.key)" :size="17" />
                </span>
                <span class="tools-popover-copy">
                  <strong>{{ item.label }}</strong>
                  <small>{{ item.description }}</small>
                </span>
              </button>
            </div>
          </div>
        </div>

        <button class="header-nav-item" :class="{ active: active === 'engine' }" type="button"
          :aria-current="active === 'engine' ? 'page' : undefined" @click="selectSection('engine')">
          <AppIcon :name="sectionIconName('engine')" :size="17" />
          <span>处理引擎</span>
        </button>
      </nav>

      <div class="header-actions">
        <button class="engine-pill" :class="`state-${engineStatus.state}`" type="button"
          :title="`${engineStatusLabel}：${engineStatus.message}`" @click="selectSection('engine')">
          <span class="engine-pill-dot" aria-hidden="true"></span>
          <span class="engine-pill-label">{{ engineStateLabel }}</span>
        </button>
        <button class="header-icon-button" :class="{ active: active === 'settings' }" type="button"
          aria-label="设置" title="设置" :aria-current="active === 'settings' ? 'page' : undefined"
          @click="selectSection('settings')">
          <AppIcon :name="sectionIconName('settings')" :size="18" />
        </button>
        <button class="header-icon-button" :class="{ active: active === 'about' }" type="button"
          aria-label="关于" title="关于" :aria-current="active === 'about' ? 'page' : undefined"
          @click="selectSection('about')">
          <AppIcon :name="sectionIconName('about')" :size="18" />
        </button>
        <button ref="mobileToggleRef" class="header-icon-button mobile-menu-button" type="button"
          :aria-label="mobileMenuOpen ? '关闭导航菜单' : '打开导航菜单'" :aria-expanded="mobileMenuOpen"
          aria-controls="mobile-navigation" @click="mobileMenuOpen = !mobileMenuOpen">
          <AppIcon :name="mobileMenuOpen ? 'close' : 'menu'" :size="20" />
        </button>
      </div>
    </div>

    <div v-if="mobileMenuOpen" id="mobile-navigation" ref="mobileMenuRef" class="mobile-nav-panel">
      <button v-if="overviewItem" class="mobile-nav-item" :class="{ active: active === overviewItem.key }"
        type="button" @click="selectSection(overviewItem.key)">
        <AppIcon :name="sectionIconName(overviewItem.key)" :size="18" />
        <span>{{ overviewItem.label }}</span>
      </button>
      <div v-for="group in groups" :key="group.label" class="mobile-nav-group">
        <p class="tools-popover-label">{{ group.label }}</p>
        <button v-for="item in group.items" :key="item.key" class="mobile-nav-item"
          :class="{ active: item.key === active }" type="button" @click="selectSection(item.key)">
          <AppIcon :name="sectionIconName(item.key)" :size="18" />
          <span>{{ item.label }}</span>
        </button>
      </div>
      <div class="mobile-nav-group">
        <p class="tools-popover-label">系统</p>
        <button class="mobile-nav-item" :class="{ active: active === 'engine' }" type="button"
          @click="selectSection('engine')">
          <AppIcon :name="sectionIconName('engine')" :size="18" />
          <span>处理引擎</span>
        </button>
        <button v-for="item in utilityItems" :key="item.key" class="mobile-nav-item"
          :class="{ active: item.key === active }" type="button" @click="selectSection(item.key)">
          <AppIcon :name="sectionIconName(item.key)" :size="18" />
          <span>{{ item.label }}</span>
        </button>
      </div>
    </div>
  </header>
</template>
