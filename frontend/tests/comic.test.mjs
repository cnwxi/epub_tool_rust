import test from "node:test";
import assert from "node:assert/strict";
import { newComic, validComic, movePage, pageName } from "../src/composables/comic.ts";

test("漫画按子目录及图片编号自然排序，章节随起始页移动", () => {
  const path = "C:\\Manga\\Vol.1.cbz";
  const pages = ["第10话/2.jpg", "第2话/10.jpg", "第2话/1.jpg"].map(member => ({ member, path, chapter: "" }));
  const book = newComic(path, pages);
  assert.equal(book.title, "Vol.1");
  assert.deepEqual(pages.map(pageName), ["1.jpg", "10.jpg", "2.jpg"]);
  assert.deepEqual(pages.map(p => p.chapter), ["第2话", "", "第10话"]);
  movePage(pages, 2, 0);
  assert.equal(pages[0].chapter, "第10话");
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
