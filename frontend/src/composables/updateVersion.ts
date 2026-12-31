export const normalizeVersion = (value: string): string => value.trim().replace(/^v/i, "");

export const compareVersions = (left: string, right: string): number => {
  const leftParts = normalizeVersion(left)
    .split(/[^0-9]+/)
    .filter(Boolean)
    .map((item) => Number.parseInt(item, 10));
  const rightParts = normalizeVersion(right)
    .split(/[^0-9]+/)
    .filter(Boolean)
    .map((item) => Number.parseInt(item, 10));
  const length = Math.max(leftParts.length, rightParts.length);

  for (let index = 0; index < length; index += 1) {
    const leftValue = leftParts[index] ?? 0;
    const rightValue = rightParts[index] ?? 0;
    if (leftValue > rightValue) {
      return 1;
    }
    if (leftValue < rightValue) {
      return -1;
    }
  }

  return 0;
};

// jsDelivr 返回所有标签。正式版使用年.月.日，可带同日修订号（如 -1）。
const releaseVersionPattern = /^\d+\.\d+\.\d+(?:-\d+)?$/;

export const latestFallbackVersion = (
  entries: readonly { version?: string }[],
): string | undefined => {
  const versions = entries
    .map((entry) => normalizeVersion(entry.version ?? ""))
    .filter((version) => releaseVersionPattern.test(version))
    .sort(compareVersions);
  return versions[versions.length - 1];
};
