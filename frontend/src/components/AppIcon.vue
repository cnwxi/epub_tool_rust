<script setup lang="ts">
import { computed } from "vue";

type IconDefinition = {
  paths: string[];
  fill?: boolean;
};

const icons: Record<string, IconDefinition> = {
  overview: {
    paths: ["M4 4h6v6H4z", "M14 4h6v6h-6z", "M4 14h6v6H4z", "M14 14h6v6h-6z"],
  },
  tools: {
    paths: ["M4 7h9", "M17 7h3", "M4 17h3", "M11 17h9", "M15 4v6", "M9 14v6"],
  },
  engine: {
    paths: [
      "M7 7h10v10H7z",
      "M9 3v4",
      "M15 3v4",
      "M9 17v4",
      "M15 17v4",
      "M3 9h4",
      "M3 15h4",
      "M17 9h4",
      "M17 15h4",
      "M10 10h4v4h-4z",
    ],
  },
  settings: {
    paths: [
      "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
      "M12 3v2.2",
      "M12 18.8V21",
      "M3 12h2.2",
      "M18.8 12H21",
      "M5.6 5.6l1.6 1.6",
      "M16.8 16.8l1.6 1.6",
      "M18.4 5.6l-1.6 1.6",
      "M7.2 16.8l-1.6 1.6",
    ],
  },
  about: {
    paths: ["M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z", "M12 11v5", "M12 8h.01"],
  },
  play: {
    paths: ["M8 5v14l11-7-11-7Z"],
    fill: true,
  },
  folder: {
    paths: ["M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z"],
  },
  upload: {
    paths: ["M12 15V4", "m8 8 4-4 4 4", "M4 14v5a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-5"],
  },
  queue: {
    paths: ["M8 6h12", "M8 12h12", "M8 18h12", "M4 6h.01", "M4 12h.01", "M4 18h.01"],
  },
  result: {
    paths: ["M4 19V5", "M4 19h16", "m8 15 3-4 3 3 4-6"],
  },
  log: {
    paths: ["M4 5h16v14H4z", "m8 10 2.5 2L8 14", "M13 14h3"],
  },
  reformat: {
    paths: ["M4 4h6v6H4z", "M14 14h6v6h-6z", "M7 10v4a2 2 0 0 0 2 2h5"],
  },
  decrypt: {
    paths: ["M6 11h12v9H6z", "M8 11V8a4 4 0 0 1 7.5-2", "M12 15v2"],
  },
  encrypt: {
    paths: ["M6 11h12v9H6z", "M8 11V8a4 4 0 0 1 8 0v3", "M12 15v2"],
  },
  "decrypt-font": {
    paths: ["m4 19 4.5-11L13 19", "M5.6 15.5h5.8", "m15 14 2 2 4-4"],
  },
  "encrypt-font": {
    paths: ["m3 19 4.5-11L12 19", "M4.6 15.5h5.8", "M15 12h6v7h-6z", "M16.5 12V10a1.5 1.5 0 0 1 3 0v2"],
  },
  cover: {
    paths: ["M6 3h13v18H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z", "M8 3v18", "M11 8h5", "M11 11h3"],
  },
  image: {
    paths: [
      "M4 5h16v14H4z",
      "M8.5 10a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3Z",
      "m4 16 5-4 4 3 3-2 4 3",
    ],
  },
  "webp-to-img": {
    paths: [
      "M4 5h11v14H4z",
      "M8 10a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3Z",
      "m4 16 4-3 3 2",
      "M17 12h4",
      "m19 10 2 2-2 2",
    ],
  },
  "img-to-webp": {
    paths: [
      "M9 5h11v14H9z",
      "M13 10a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3Z",
      "m9 16 4-3 3 2",
      "M7 12H3",
      "m5 10-2 2 2 2",
    ],
  },
  "image-compress": {
    paths: ["M4 5h16v14H4z", "M9 9l3 3 3-3", "M9 15l3-3 3 3", "m16 14 3 3-3 3"],
  },
  metadata: {
    paths: ["M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3V4Z", "M5 17a3 3 0 0 1 3-3h11", "M9 8h6"],
  },
  "chinese-convert": {
    paths: ["M4 7h9", "M8.5 4v3", "M6 7c.5 3 2.5 5 5 6", "M10 7c-.5 3-2.5 5-5 6", "m14 20 3.5-9 3.5 9", "M15.3 17h4.4"],
  },
  type: {
    paths: ["M4 6V4h11v2", "M9.5 4v16", "M6 20h7", "M14 12v-2h7v2", "M17.5 10v10", "M16 20h3"],
  },
  typeset: {
    paths: [
      "M4 5h7a2 2 0 0 1 2 2v12H6a2 2 0 0 1-2-2V5Z",
      "M20 5h-5a2 2 0 0 0-2 2v12h5a2 2 0 0 0 2-2V5Z",
      "M8 9h2",
      "M14 9h2",
    ],
  },
  "chevron-down": {
    paths: ["m6 9 6 6 6-6"],
  },
  search: {
    paths: ["M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14Z", "m20 20-4-4"],
  },
  menu: {
    paths: ["M4 7h16", "M4 12h16", "M4 17h16"],
  },
  close: {
    paths: ["m6 6 12 12", "M18 6 6 18"],
  },
  check: {
    paths: ["m5 12 4 4 10-10"],
  },
  alert: {
    paths: ["M12 4 3 20h18L12 4Z", "M12 10v4", "M12 17h.01"],
  },
  refresh: {
    paths: ["M20 12a8 8 0 1 1-2.3-5.7", "M20 4v5h-5"],
  },
  "external-link": {
    paths: ["M10 5H5a1 1 0 0 0-1 1v13a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-5", "M13 4h7v7", "M20 4 10 14"],
  },
  trash: {
    paths: ["M5 7h14", "M9 7V4h6v3", "M7 7l1 13h8l1-13", "M10 11v5", "M14 11v5"],
  },
  plus: {
    paths: ["M12 5v14", "M5 12h14"],
  },
  file: {
    paths: ["M6 3h8l4 4v14H6z", "M14 3v4h4"],
  },
};

const props = withDefaults(
  defineProps<{
    name: string;
    size?: number;
    strokeWidth?: number;
  }>(),
  {
    size: 20,
    strokeWidth: 1.7,
  },
);

const icon = computed(() => icons[props.name] ?? icons.file);
</script>

<template>
  <svg
    class="app-icon"
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    :fill="icon.fill ? 'currentColor' : 'none'"
    :stroke="icon.fill ? 'none' : 'currentColor'"
    :stroke-width="strokeWidth"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    focusable="false"
  >
    <path v-for="(d, index) in icon.paths" :key="index" :d="d" />
  </svg>
</template>

<style scoped>
.app-icon {
  display: block;
  flex: 0 0 auto;
}
</style>
