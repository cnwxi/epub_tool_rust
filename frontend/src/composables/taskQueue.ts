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
