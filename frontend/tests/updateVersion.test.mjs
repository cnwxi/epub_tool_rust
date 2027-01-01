import assert from "node:assert/strict";
import test from "node:test";
import { compareVersions, fetchLatestVersion, latestFallbackVersion } from "../src/composables/updateVersion.ts";

test("备用接口识别同日修订，按数字比较迭代次数", () => {
  const entries = [{ version: "26.12.31" }, { version: "v26.12.31-1" }];
  const first = latestFallbackVersion(entries);
  assert.equal(first, "26.12.31-1");
  assert.ok(compareVersions(first, "26.12.31") > 0);
  entries.push({ version: "26.12.31-10" }, { version: "26.12.31-2" });
  assert.equal(latestFallbackVersion(entries), "26.12.31-10");
  assert.ok(compareVersions("26.12.31-2", first) > 0);
  assert.equal(compareVersions(first, "v26.12.31-1"), 0);
});

test("备用接口先比较日期，新日期的首版高于旧日期的修订版", () => {
  assert.equal(latestFallbackVersion([
    { version: " V27.1.1 " },
    { version: "26.12.31-10" },
  ]), "27.1.1");
});

test("备用接口排除预发布版、依赖标签和不符合日期版本格式的标签", () => {
  const ignored = [
    { version: "26.12.31-alpha1" },
    { version: "27.1.1-beta.2" },
    { version: "deps-onnxruntime-android-1.24.3" },
    { version: "27.1" },
    { version: "27.1.1.2" },
    { version: "27.1.1-1-2" },
    {},
  ];
  assert.equal(latestFallbackVersion(ignored), undefined);
  assert.equal(latestFallbackVersion([...ignored, { version: "26.12.30" }]), "26.12.30");
});

test("更新检查只返回版本号，忽略接口提供的版本专属链接", async (t) => {
  const request = t.mock.method(globalThis, "fetch", async () =>
    Response.json({ tag_name: "v27.1.1-2", html_url: "https://example.org/releases/tag/v27.1.1-2" }),
  );
  assert.equal(await fetchLatestVersion(), "27.1.1-2");
  assert.equal(request.mock.callCount(), 1);
});

test("主接口不可用时，备用接口同样只返回版本号", async (t) => {
  const request = t.mock.method(globalThis, "fetch", async () =>
    Response.json({ versions: [{ version: "v27.1.1" }, { version: "v27.1.1-1" }] }),
  );
  request.mock.mockImplementationOnce(async () => new Response(null, { status: 403 }));
  assert.equal(await fetchLatestVersion(), "27.1.1-1");
  assert.equal(request.mock.callCount(), 2);
});
