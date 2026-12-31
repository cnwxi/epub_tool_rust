import type { TaskOutputDirectoryMap, TaskType } from "../types";

function usesDirectory(directories: TaskOutputDirectoryMap, uri: string) {
  return Object.values(directories).some(value => typeof value === "object" && value.uri === uri);
}

export async function changeAndroidOutputDirectory(
  current: TaskOutputDirectoryMap,
  task: TaskType,
  next: TaskOutputDirectoryMap[TaskType],
  commit: (directories: TaskOutputDirectoryMap) => Promise<void>,
  release: (uri: string) => Promise<void>,
) {
  const previous = current[task];
  const updated = { ...current, [task]: next };
  try {
    await commit(updated);
  } catch (error) {
    // The system picker has already persisted the new grant.
    if (typeof next === "object" && !usesDirectory(current, next.uri)) {
      await release(next.uri).catch(() => undefined);
    }
    throw error;
  }
  if (typeof previous === "object" && !usesDirectory(updated, previous.uri)) {
    await release(previous.uri);
  }
}
