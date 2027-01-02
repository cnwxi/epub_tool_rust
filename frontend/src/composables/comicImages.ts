import { toRaw, type ObjectDirective } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { previewFiles, type ComicPage } from "./comic";

export async function loadComicImage(page: ComicPage) {
  const blob = previewFiles.get(toRaw(page)) ??
    new Blob([await invoke<ArrayBuffer>("comic_preview", { page })], { type: "image/png" });
  const image = new Image();
  image.src = URL.createObjectURL(blob);
  try {
    await image.decode();
    return image;
  } catch (error) {
    URL.revokeObjectURL(image.src);
    throw error;
  }
}

// The native engine serializes image reads. Queue at most one thumbnail there
// so jumping to another page never waits behind an entire chapter.
const pending = new Map<HTMLImageElement, ComicPage>();
const sources = new WeakMap<HTMLImageElement, ComicPage>();
const visible = new WeakSet<HTMLImageElement>();
const cache = new Map<ComicPage, string>();
let loading = false;
async function drain() {
  if (loading) return;
  loading = true;
  for (const [element, page] of pending) {
    pending.delete(element);
    try {
      let src = cache.get(page);
      if (!src) {
        const image = await loadComicImage(page);
        try {
          const canvas = document.createElement("canvas");
          const ratio = Math.min(200 / image.naturalWidth, 240 / image.naturalHeight, 1);
          canvas.width = Math.max(1, Math.round(image.naturalWidth * ratio));
          canvas.height = Math.max(1, Math.round(image.naturalHeight * ratio));
          canvas.getContext("2d")!.drawImage(image, 0, 0, canvas.width, canvas.height);
          src = canvas.toDataURL("image/jpeg", 0.78);
          cache.set(page, src);
          if (cache.size > 96) cache.delete(cache.keys().next().value!);
        } finally {
          URL.revokeObjectURL(image.src);
        }
      }
      if (visible.has(element) && sources.get(element) === page) {
        element.alt = "";
        element.src = src;
      }
    } catch {
      if (sources.get(element) === page) element.alt = "加载失败";
    }
  }
  loading = false;
}

const observer = new IntersectionObserver(entries => {
  for (const entry of entries) {
    const el = entry.target as HTMLImageElement;
    const page = sources.get(el);
    if (entry.isIntersecting && page) {
      visible.add(el);
      pending.set(el, page);
    } else {
      visible.delete(el);
      pending.delete(el);
      el.removeAttribute("src");
    }
  }
  void drain();
}, { rootMargin: "100px" });

export const vThumbnail: ObjectDirective<HTMLImageElement, ComicPage> = {
  mounted(el, { value }) {
    sources.set(el, value);
    observer.observe(el);
  },
  unmounted(el) {
    observer.unobserve(el);
    pending.delete(el);
    sources.delete(el);
  },
};
