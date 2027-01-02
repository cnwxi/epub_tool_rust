import test from "node:test";
import assert from "node:assert/strict";
import { filterQueue } from "../src/composables/taskQueue.ts";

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
