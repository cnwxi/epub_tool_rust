import test from "node:test";
import assert from "node:assert/strict";
import { filterQueue, importBookPaths } from "../src/composables/taskQueue.ts";

test("批量移除后保留选中项和文件顺序，选中项移除时优先选后一本", () => {
  const files = ["a", "b", "c", "d", "e"].map(path => ({ path }));
  const filter = selected => filterQueue(files, selected, file => ["b", "d"].includes(file.path));
  assert.deepEqual(filter("b"), { files: [files[1], files[3]], selected: "b" });
  assert.equal(filter("d").selected, "d");
  assert.equal(filter("c").selected, "d");
  assert.equal(filter("e").selected, "d");
  assert.equal(filter("missing").selected, "b");
  assert.deepEqual(filterQueue(files, "b", () => false), { files: [], selected: "" });
});

test("文件暂存和目录扫描期间切换到漫画制作，结果仍进入原任务", async () => {
  for (const task of ["typeset", "reformat_epub"]) {
    let active = task;
    const queues = { [task]: [], create_comic_epub: [] };
    const { promise, resolve } = Promise.withResolvers();
    const pending = importBookPaths(active, includeTxt => {
      assert.equal(includeTxt, task === "typeset");
      return promise;
    }, (target, paths) => queues[target].push(...paths));
    active = "create_comic_epub";
    resolve(["book.epub"]);
    await pending;
    assert.deepEqual(queues[active], []);
    assert.deepEqual(queues[task], ["book.epub"]);
  }
});
