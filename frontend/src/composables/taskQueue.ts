import { computed, type Ref } from "vue";
import type { QueuedFile, TaskType } from "../types";

export function filterQueue(
  files: QueuedFile[],
  selected: string,
  keep: (file: QueuedFile) => boolean,
) {
  const remaining: QueuedFile[] = [];
  let index = 0;
  for (const file of files) {
    // The same slot holds the next surviving file if the selection is removed.
    if (file.path === selected) index = remaining.length;
    if (keep(file)) remaining.push(file);
  }
  const current = remaining[index] ?? remaining[index - 1];
  return { files: remaining, selected: current?.path ?? "" };
}

// Only guard manual edits. Task events still remove completed books while running.
export function useQueueRemoval(
  files: Ref<QueuedFile[]>,
  selected: Ref<string>,
  isLocked: () => boolean,
  release: (file: QueuedFile) => void,
  schedulePrune: () => void,
) {
  const removalLocked = computed(isLocked);
  function remove(path?: string) {
    if (removalLocked.value) return;
    const queue = filterQueue(files.value, selected.value, file => {
      if (path !== undefined && file.path !== path) return true;
      release(file);
      return false;
    });
    files.value = queue.files;
    selected.value = queue.selected;
    schedulePrune();
  }
  return { removalLocked, removeFile: (path: string) => remove(path), clearFiles: () => remove() };
}

type BookTask = Exclude<TaskType, "create_comic_epub">;

// Keep the destination fixed while native file staging or directory scanning runs.
export async function importBookPaths(
  task: BookTask,
  resolve: (includeTxt: boolean) => Promise<string[]>,
  enqueue: (task: BookTask, paths: string[]) => void,
) {
  const paths = await resolve(task === "typeset");
  enqueue(task, paths);
}
