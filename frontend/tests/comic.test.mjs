import test from "node:test";
import assert from "node:assert/strict";
import { newComic, validComic, reorderPages, shiftPages, readComicDraft, pageName } from "../src/composables/comic.ts";

test("漫画按子目录及图片编号自然排序，章节随起始页移动", () => {
  const path = "C:\\Manga\\Vol.1.cbz";
  const pages = ["第10话/2.jpg", "第2话/10.jpg", "第2话/1.jpg"].map(member => ({ member, path, chapter: "" }));
  const book = newComic(path, pages);
  assert.equal(book.title, "Vol.1");
  assert.deepEqual(pages.map(pageName), ["1.jpg", "10.jpg", "2.jpg"]);
  assert.deepEqual(pages.map(p => p.chapter), ["第2话", "", "第10话"]);
  const sorted = reorderPages(pages, new Set([pages[2]]), 2, 0);
  assert.equal(sorted[0].chapter, "第10话");
  assert.equal(validComic(book), true);
  book.language = "   ";
  assert.ok(!validComic(book));
});

test("散图忽略暂存目录，目录素材按相对路径分章", () => {
  const pages = ["/cache/1/12.png", "/cache/2/3.png"].map(path => ({ path, member: "", chapter: "" }));
  const book = newComic(pages[0].path, pages);
  assert.deepEqual(book.pages.map(pageName), ["3.png", "12.png"]);
  assert.ok(book.pages.every(p => !p.chapter));
  const folder = newComic("/cache", pages, true);
  assert.deepEqual(folder.pages.map(p => p.chapter), ["1", "2"]);
});

test("拖动多张图片保留书中顺序，落到选区或列表外不改变页序", () => {
  const pages = [1, 2, 3, 4, 5, 6];
  const selected = new Set([4, 2]);
  assert.deepEqual(reorderPages(pages, selected, 1, 4), [1, 3, 5, 2, 4, 6]);
  assert.deepEqual(reorderPages(pages, selected, 3, 0), [2, 4, 1, 3, 5, 6]);
  assert.equal(reorderPages(pages, selected, 1, 3), pages);
  assert.equal(reorderPages(pages, selected, 1, -1), pages);
});

test("移动连续选区与离散选区时，边界处的选中页不会翻转", () => {
  const pages = [1, 2, 3, 4, 5, 6];
  const selected = new Set([1, 3, 4, 6]);
  assert.deepEqual(shiftPages(pages, selected, -1), [1, 3, 4, 2, 6, 5]);
  assert.deepEqual(shiftPages(pages, selected, 1), [2, 1, 5, 3, 4, 6]);
  assert.deepEqual(pages, [1, 2, 3, 4, 5, 6]);
});

test("草稿保留未填写完的书名、章节和拆页选项，拒绝损坏或重复的队列项", () => {
  const path = "/sample.cbz";
  const comic = newComic(path, [{ path, member: "卷一/01.png", chapter: "" }]);
  Object.assign(comic, { title: "", rtl: true, splitWide: true, jpegQuality: 90 });
  const item = { path, comic };
  const read = books => readComicDraft(JSON.stringify(books));
  assert.deepEqual(read([item]), [item]);
  assert.throws(() => read([item, item]));
  assert.throws(() => read([{ path, comic: { ...comic, pages: [] } }]));
  assert.throws(() => read([{ path, comic: { ...comic, jpegQuality: 101 } }]));
  assert.throws(() => read([{ path, comic: { ...comic, pages: [{ path }] } }]));
});
