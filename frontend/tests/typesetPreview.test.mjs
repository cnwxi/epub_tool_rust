import assert from "node:assert/strict";
import test from "node:test";
import { dividerSize, previewLayout, previewPreferences } from "../src/composables/typesetPreview.ts";
import { createReader } from "../src/composables/previewReader.ts";

test("扣除分隔条后，左编辑右预览和上预览下编辑均默认按 2 比 3 分配", () => {
  const defaults = previewPreferences();
  for (const width of [650, 812, 1142]) {
    const wide = previewLayout(width, 600, defaults);
    assert.equal(wide.extent, width - dividerSize);
    assert.equal(wide.ratio, 60);
  }
  const narrow = previewLayout(358, 620, defaults);
  assert.equal(narrow.extent, 620 - dividerSize);
  assert.equal(narrow.ratio, 40);
});

test("简排分屏按实际宽度切换，分别保留宽度和高度", () => {
  const prefs = previewPreferences({ width: 50, height: 42, collapsed: true, narrow: true });
  assert.deepEqual(prefs, { width: 50, height: 42, collapsed: true, narrow: true });
  assert.equal(previewLayout(358, 620, prefs).ratio, 42);
  assert.equal(previewLayout(1000, 420, prefs).ratio, 50);
  assert.equal(previewLayout(668, 268, prefs).stacked, false);
  assert.equal(previewLayout(588, 223, previewPreferences()).ratio, 40);
  const keyboard = previewLayout(358, 260, prefs, true);
  assert.ok(keyboard.compact && keyboard.stacked);
  assert.ok(keyboard.ratio < prefs.height);
  assert.equal(previewLayout(358, 620, prefs).ratio, 42);
});

test("分隔条不会挤走编辑区，损坏的显示偏好不会隐藏预览", () => {
  const prefs = previewPreferences({ width: 95, height: 90, narrow: "true", collapsed: "false" });
  assert.equal(prefs.collapsed, false);
  assert.equal(prefs.narrow, false);
  for (const [width, height] of [[650, 220], [900, 530], [1440, 960], [390, 520], [480, 370]]) {
    const { extent, ratio, stacked } = previewLayout(width, height, prefs);
    assert.ok(extent * (1 - ratio / 100) >= (stacked ? 180 : Math.min(extent * 0.4, 340)) - 0.01);
  }
  assert.deepEqual(previewPreferences({ height: Infinity, width: "100" }), previewPreferences());
});

// Supply layout measurements just as an iframe would, without requiring a browser in CI.
function chapter(lines, lineHeight, scrollTop = 0, texts = []) {
  const root = {
    scrollHeight: lines * lineHeight, clientHeight: 100,
    get scrollTop() { return scrollTop; },
    set scrollTop(value) { scrollTop = Math.max(0, Math.min(value, this.scrollHeight - this.clientHeight)); },
  };
  const paragraphs = Array.from({ length: lines }, (_, i) => ({
    textContent: texts[i],
    getBoundingClientRect() {
      const top = i * lineHeight - root.scrollTop;
      return { top, height: lineHeight, bottom: top + lineHeight };
    },
  }));
  const listeners = {};
  const contentDocument = {
    documentElement: root,
    querySelectorAll: selector => selector.includes(".chapter > p") ? paragraphs : [],
    addEventListener: (name, listener) => { listeners[name] = listener; },
  };
  const frame = { contentDocument, clientWidth: 400, clientHeight: 100 };
  const reader = createReader(frame, () => {});
  listeners.scroll();
  return { reader, root, scroll: listeners.scroll };
}

test("章末多个目标共用滚动位置时依次定位并回到开头，手动滚动后从当前位置继续", (t) => {
  const original = globalThis.ResizeObserver;
  t.after(() => { globalThis.ResizeObserver = original; });
  globalThis.ResizeObserver = class { observe() {} disconnect() {} };
  const { reader, root, scroll } = chapter(6, 40);
  for (const expected of [40, 80, 120, 140, 140, 0]) {
    reader.jump("正文");
    scroll();
    assert.equal(root.scrollTop, expected);
  }
  root.scrollTop = 90;
  scroll();
  reader.jump("正文");
  assert.equal(root.scrollTop, 120);
});

test("预览重排保留段落和段内相对位置，段落消失时按阅读进度恢复", (t) => {
  const original = globalThis.ResizeObserver;
  t.after(() => { globalThis.ResizeObserver = original; });
  globalThis.ResizeObserver = class { observe() {} disconnect() {} };
  const before = chapter(30, 40, 410);
  const after = chapter(30, 80);
  assert.deepEqual(before.reader.targets, ["正文"]);
  after.reader.resume(before.reader.position());
  assert.equal(after.root.scrollTop, 820);
  const shorter = chapter(8, 40);
  shorter.reader.resume(before.reader.position());
  assert.equal(Math.round(shorter.root.scrollTop), 82);
  after.reader.resume(chapter(30, 40).reader.position());
  assert.equal(after.root.scrollTop, 0);
});

test("前文增删后跟随原段落，重复文本优先选择最近位置", (t) => {
  const original = globalThis.ResizeObserver;
  t.after(() => { globalThis.ResizeObserver = original; });
  globalThis.ResizeObserver = class { observe() {} disconnect() {} };
  const lines = Array.from({ length: 30 }, (_, i) => String(i));
  const before = chapter(lines.length, 40, 410, lines);
  for (const [texts, expected] of [
    [["甲", "乙", "丙", ...lines], 530],
    [lines.slice(4), 250],
    [["10", ...lines], 450],
    [lines.map(line => line === "10" ? "已修改" : line), 410],
  ]) {
    const after = chapter(texts.length, 40, 0, texts);
    after.reader.resume(before.reader.position());
    assert.equal(after.root.scrollTop, expected);
  }
});
