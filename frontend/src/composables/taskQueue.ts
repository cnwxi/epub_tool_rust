import type { QueuedFile } from "../types";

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
