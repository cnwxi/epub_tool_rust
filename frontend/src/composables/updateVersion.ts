const RELEASES_API_URL = "https://api.github.com/repos/cnwxi/epub_tool_rust/releases/latest";
const FALLBACK_RELEASES_API_URL =
  "https://data.jsdelivr.com/v1/packages/gh/cnwxi/epub_tool_rust";
const UPDATE_REQUEST_TIMEOUT_MS = 4_000;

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

const fetchWithTimeout = async (
  input: RequestInfo | URL,
  init?: RequestInit,
): Promise<Response> =>
  fetch(input, {
    ...init,
    signal: AbortSignal.timeout(UPDATE_REQUEST_TIMEOUT_MS),
  });

const fetchGithubVersion = async (): Promise<string> => {
  const response = await fetchWithTimeout(RELEASES_API_URL, {
    headers: {
      Accept: "application/vnd.github+json",
      "X-GitHub-Api-Version": "2022-11-28",
    },
  });
  if (!response.ok) {
    throw new Error(
      response.status === 403
        ? "GitHub 更新接口当前不可用或已触发频率限制。"
        : `更新检查失败（${response.status}）`,
    );
  }

  const payload = (await response.json()) as {
    tag_name?: string;
    name?: string;
  };
  const version = normalizeVersion(payload.tag_name || payload.name || "");
  if (!version) {
    throw new Error("GitHub Release 缺少版本号");
  }
  return version;
};

const fetchFallbackVersion = async (): Promise<string> => {
  const response = await fetchWithTimeout(FALLBACK_RELEASES_API_URL, {
    headers: { Accept: "application/json" },
  });
  if (!response.ok) {
    throw new Error(`备用更新接口失败（${response.status}）`);
  }

  const payload = (await response.json()) as {
    versions?: Array<{ version?: string }>;
  };
  const latest = latestFallbackVersion(payload.versions ?? []);
  if (!latest) {
    throw new Error("备用更新接口没有可用版本");
  }
  return latest;
};

export const fetchLatestVersion = (): Promise<string> =>
  fetchGithubVersion().catch(() => fetchFallbackVersion());
