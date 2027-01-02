import { onScopeDispose } from "vue";

export function useDraftSave(write: () => void | Promise<void>, delay: number) {
  let timer: number | undefined;

  function saveNow() {
    window.clearTimeout(timer);
    timer = undefined;
    return write();
  }

  function schedule() {
    window.clearTimeout(timer);
    timer = window.setTimeout(saveNow, delay);
  }

  function flush() {
    if (timer !== undefined) return saveNow();
  }

  function onVisibility() {
    if (document.hidden) void flush();
  }

  window.addEventListener("pagehide", flush);
  document.addEventListener("visibilitychange", onVisibility);
  onScopeDispose(() => {
    window.removeEventListener("pagehide", flush);
    document.removeEventListener("visibilitychange", onVisibility);
    void flush();
  });

  return { schedule, flush, saveNow };
}
