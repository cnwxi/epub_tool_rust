import test from "node:test";
import assert from "node:assert/strict";
import { effectScope } from "vue";
import { useDraftSave } from "../src/composables/useDraftSave.ts";

test("草稿合并连续编辑，切到后台或卸载时仅写入待保存的更改", t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  globalThis.window = Object.assign(new EventTarget(), { setTimeout, clearTimeout });
  globalThis.document = new EventTarget();
  const scope = effectScope();
  t.after(() => {
    scope.stop();
    delete globalThis.window;
    delete globalThis.document;
  });

  const write = t.mock.fn();
  const { schedule, saveNow } = scope.run(() => useDraftSave(write, 250));
  schedule();
  t.mock.timers.tick(200);
  schedule();
  t.mock.timers.tick(249);
  assert.equal(write.mock.callCount(), 0);
  t.mock.timers.tick(1);
  assert.equal(write.mock.callCount(), 1);

  schedule();
  document.dispatchEvent(new Event("visibilitychange"));
  assert.equal(write.mock.callCount(), 1);
  document.hidden = true;
  document.dispatchEvent(new Event("visibilitychange"));
  window.dispatchEvent(new Event("pagehide"));
  assert.equal(write.mock.callCount(), 2);

  schedule();
  window.dispatchEvent(new Event("pagehide"));
  assert.equal(write.mock.callCount(), 3);
  saveNow();
  schedule();
  scope.stop();
  t.mock.timers.tick(500);
  assert.equal(write.mock.callCount(), 5);
});
