import assert from "node:assert/strict";
import test from "node:test";
import {
  defaultFontDecryptSettings,
  defaultSettings,
  normalizeFontDecryptSettings,
  normalizeSettings,
} from "../src/composables/settings.ts";

test("设置只读取当前字段并为缺失值提供默认值", () => {
  assert.deepEqual(normalizeSettings({ autoCheckUpdate: false, autoOpenFirstOutput: true }), defaultSettings);
  assert.deepEqual(normalizeSettings({ autoCheckUpdates: false, autoOpenOutputFolder: true }), {
    ...defaultSettings,
    autoCheckUpdates: false,
    autoOpenOutputFolder: true,
  });
});

test("字体设置只接受当前字段并限制 OCR 置信度", () => {
  assert.deepEqual(normalizeFontDecryptSettings({
    ocr_char_policy: "compatible",
    min_ocr_confidence: 0.2,
  }), defaultFontDecryptSettings);
  assert.deepEqual(normalizeFontDecryptSettings({
    ocrCharPolicy: "compatible",
    minOcrConfidence: 2,
  }), { ocrCharPolicy: "compatible", minOcrConfidence: 1 });
});
