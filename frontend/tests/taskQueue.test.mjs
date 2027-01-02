import test from "node:test";
import assert from "node:assert/strict";
import { ref } from "vue";
import { filterQueue, importBookPaths, useQueueRemoval } from "../src/composables/taskQueue.ts";

test("漫画队列锁定时不能手动移除或清空，处理完成后仍可编辑失败项", () => {
  const files = ref(["a", "b", "c"].map(path => ({ path, comic: { title: path } })));
  const selected = ref("b");
  const busy = ref(true);
  const released = [];
  let prunes = 0;
  const { removalLocked, removeFile, clearFiles } = useQueueRemoval(
    files, selected, () => busy.value, file => released.push(file.path), () => prunes++,
  );

  const original = files.value;
  assert.equal(removalLocked.value, true);
  removeFile("b");
  clearFiles();
  assert.equal(files.value, original);
  assert.equal(selected.value, "b");
  assert.deepEqual(released, []);
  assert.equal(prunes, 0);

  // Successful books leave the queue through task events, even while locked.
  const result = filterQueue(files.value, selected.value, file => file.path !== "a");
  files.value = result.files;
  selected.value = result.selected;
  clearFiles();
  assert.deepEqual(files.value.map(file => file.comic.title), ["b", "c"]);

  busy.value = false;
  assert.equal(removalLocked.value, false);
  removeFile("b");
  assert.equal(selected.value, "c");
  clearFiles();
  assert.deepEqual(files.value, []);
  assert.equal(selected.value, "");
  assert.deepEqual(released, ["b", "c"]);
  assert.equal(prunes, 2);
});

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
