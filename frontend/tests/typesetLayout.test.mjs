import assert from "node:assert/strict";
import test from "node:test";
import { initialLayout } from "../src/composables/typesetLayout.ts";

test("关闭首字放大时不应用位置和缩进", () => {
  assert.deepEqual(initialLayout(0, "raised", 2), {
    dropSize: 0, initialRaised: false, initialIndent: 0,
  });
});

test("下沉和上浮都按正文单位保留缩进，字号不影响缩进宽度", () => {
  for (const position of ["dropped", "raised"]) {
    for (const size of [2.5, 4]) {
      for (const indent of [0, 1.5, 2]) {
        assert.deepEqual(initialLayout(size, position, indent), {
          dropSize: size, initialRaised: position === "raised", initialIndent: indent,
        });
      }
    }
  }
});
