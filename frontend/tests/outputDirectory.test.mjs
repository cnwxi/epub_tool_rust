import assert from "node:assert/strict";
import test from "node:test";
import { changeAndroidOutputDirectory } from "../src/composables/outputDirectory.ts";

const a = { name: "A", uri: "content://a" };
const b = { name: "B", uri: "content://b" };

test("切换目录和恢复默认都等待写入成功后才释放旧授权", async () => {
  for (const next of [b, ""]) {
    const current = { typeset: a };
    const saved = Promise.withResolvers();
    const released = [];
    const change = changeAndroidOutputDirectory(current, "typeset", next, async updated => {
      assert.deepEqual(updated, { typeset: next });
      await saved.promise;
    }, async uri => released.push(uri));
    await Promise.resolve();
    assert.deepEqual(released, []);
    assert.deepEqual(current, { typeset: a });
    saved.resolve();
    await change;
    assert.deepEqual(released, [a.uri]);
  }
});

test("写入失败保留原配置和授权，仅回收未使用的新授权", async () => {
  for (const next of [b, "", a]) {
    const current = { typeset: a };
    const released = [];
    await assert.rejects(changeAndroidOutputDirectory(current, "typeset", next, async () => {
      throw new Error("保存失败");
    }, async uri => released.push(uri)), /保存失败/);
    assert.deepEqual(current, { typeset: a });
    assert.deepEqual(released, next === b ? [b.uri] : []);
  }
});

test("其他任务使用的授权在切换成功或失败时均保留", async () => {
  const current = { typeset: a, reformat_epub: { ...a }, encrypt_font: { ...b } };
  const released = [];
  const change = commit => changeAndroidOutputDirectory(
    current, "typeset", b, commit, async uri => released.push(uri),
  );
  await change(async () => {});
  await assert.rejects(change(async () => { throw new Error("保存失败"); }), /保存失败/);
  assert.deepEqual(released, []);
});
