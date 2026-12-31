import assert from "node:assert/strict";
import test from "node:test";
import { paragraphCss } from "../src/composables/typesetLayout.ts";

test("下沉首字默认顶格，普通段落保留正文缩进和段距", () => {
  assert.equal(paragraphCss(2, 0.5, false), "p{text-indent:2em;margin:0.5em 0}");
});

test("保留缩进只在下沉首字前按段落字号留白，支持小数和零缩进", () => {
  const css = paragraphCss(1.5, 0.3, true);
  assert.equal(css, paragraphCss(1.5, 0.3, false)
    + 'p.opening:before{content:"";float:left;width:1.5em;height:1em}');
  assert.equal(paragraphCss(0, 0.5, true), paragraphCss(0, 0.5, false));
});
