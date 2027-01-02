import assert from "node:assert/strict";
import test from "node:test";
import {
  canMergePrevious, initializeVolumes, isImagePage, restoreVolumeEdits, volumePaths, wireBook,
} from "../src/composables/typesetVolumes.ts";

function read(...volumes) {
  const book = {
    chapters: volumes.map((volume, i) => ({ title: String(i), text: "", volume, tocParent: false })),
  };
  initializeVolumes(book);
  return book;
}

test("每本书默认继承，换卷、结束和关闭均不覆盖手填卷名", () => {
  const book = read("", "", "", "", "", "", "");
  assert.equal(book.autoVolume, true);
  book.chapters[1].volume = "上部 › 第一卷";
  book.chapters[3].volume = "第二卷";
  book.chapters[4].volume = " ";
  book.chapters[5].endVolume = true;
  const output = wireBook(book);
  assert.deepEqual(output.chapters.map(c => c.volume),
    ["", "上部 › 第一卷", "上部 › 第一卷", "第二卷", "第二卷", "", ""]);
  assert.ok(!("autoVolume" in output));
  assert.ok(output.chapters.every(c => !("endVolume" in c)));
  book.autoVolume = false;
  const restored = structuredClone(book);
  initializeVolumes(restored);
  assert.deepEqual(volumePaths(restored), ["", "上部 › 第一卷", "", "第二卷", " ", "", ""]);
  assert.equal(read("").autoVolume, true);
});

test("原书或旧草稿中的顶层章节在编辑后仍独立", () => {
  const book = read("第一卷", "", "", "第二卷", "");
  const result = wireBook(book);
  restoreVolumeEdits(result, book, "replace");
  assert.deepEqual(volumePaths(result), ["第一卷", "", "", "第二卷", ""]);
  result.chapters[1].endVolume = false;
  assert.deepEqual(volumePaths(result), ["第一卷", "第一卷", "第一卷", "第二卷", ""]);
});

test("合并同名章后仍可修改继承来源，重新切章清除分卷并保留开关", () => {
  const book = read("", "", "", "");
  book.chapters[0].volume = "卷一";
  book.chapters[1].title = book.chapters[0].title;
  book.chapters[3].endVolume = true;
  const merged = wireBook(book);
  merged.chapters.splice(1, 1);
  restoreVolumeEdits(merged, book, "merge");
  merged.chapters[0].volume = "新卷";
  assert.deepEqual(volumePaths(merged), ["新卷", "新卷", ""]);
  merged.autoVolume = false;
  const split = wireBook(read("", ""));
  restoreVolumeEdits(split, merged, "split");
  assert.equal(split.autoVolume, false);
  assert.deepEqual(volumePaths(split), ["", ""]);
});

test("连续同名独立图页不会挤掉后续章节的分卷设置", () => {
  const book = read("卷一", "", "", "");
  book.chapters[1].title = book.chapters[2].title = "插图";
  book.chapters[1].text = "{{图页:3-0123abcd}}";
  book.chapters[2].text = "{{图页:4-0123abcd}}";
  book.chapters[1].endVolume = false;
  book.chapters[3].endVolume = true;
  const merged = wireBook(book);
  restoreVolumeEdits(merged, book, "merge");
  assert.deepEqual(volumePaths(merged), ["卷一", "卷一", "卷一", ""]);
});

test("纯图片页允许多张图，图文混排仍可编辑", () => {
  const marker = "{{图页:12-1234abcd}}";
  assert.equal(isImagePage(marker + "\n" + marker), true);
  assert.equal(isImagePage("正文\n" + marker), false);
  assert.equal(isImagePage(""), false);
});

test("并入上一章只允许相邻的两个文字章节", () => {
  const text = { text: "正文" };
  const page = { text: "{{图页:3-0123abcd}}\n{{图页:4-0123abcd}}" };
  assert.equal(canMergePrevious([text], 0), false);
  assert.equal(canMergePrevious([text, page], 1), false);
  assert.equal(canMergePrevious([page, text], 1), false);
  assert.equal(canMergePrevious([page, page], 1), false);
  assert.equal(canMergePrevious([text, text], 1), true);
});
