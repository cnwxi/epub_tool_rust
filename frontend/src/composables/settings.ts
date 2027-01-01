import type { AppSettings, FontDecryptSettings } from "../types";

export const defaultSettings: AppSettings = {
  autoOpenOutputFolder: false,
  autoOpenLogFile: false,
  autoCheckUpdates: true,
  keepHistoryCount: 10,
  theme: "light",
};

export const FRONTEND_MIN_OCR_CONFIDENCE = 0;
export const FRONTEND_MAX_OCR_CONFIDENCE = 1;
export const defaultFontDecryptSettings: FontDecryptSettings = {
  ocrCharPolicy: "strict",
  minOcrConfidence: 0.8,
};

export const normalizeSettings = (value: unknown): AppSettings => {
  const raw =
    value && typeof value === "object"
      ? (value as Partial<AppSettings>)
      : {};

  return {
    autoOpenOutputFolder:
      typeof raw.autoOpenOutputFolder === "boolean"
        ? raw.autoOpenOutputFolder
        : defaultSettings.autoOpenOutputFolder,
    autoOpenLogFile:
      typeof raw.autoOpenLogFile === "boolean"
        ? raw.autoOpenLogFile
        : defaultSettings.autoOpenLogFile,
    autoCheckUpdates:
      typeof raw.autoCheckUpdates === "boolean"
        ? raw.autoCheckUpdates
        : defaultSettings.autoCheckUpdates,
    keepHistoryCount:
      typeof raw.keepHistoryCount === "number"
        ? raw.keepHistoryCount
        : defaultSettings.keepHistoryCount,
    theme:
      raw.theme === "light" || raw.theme === "dark" || raw.theme === "system"
        ? raw.theme
        : defaultSettings.theme,
  };
};

export const normalizeMinOcrConfidence = (value: unknown): number => {
  const numeric = Number(value);
  if (!Number.isFinite(numeric)) {
    return defaultFontDecryptSettings.minOcrConfidence;
  }
  return Math.max(FRONTEND_MIN_OCR_CONFIDENCE, Math.min(FRONTEND_MAX_OCR_CONFIDENCE, numeric));
};

export const normalizeFontDecryptSettings = (value: unknown): FontDecryptSettings => {
  const raw =
    value && typeof value === "object"
      ? (value as Partial<FontDecryptSettings>)
      : {};

  return {
    ocrCharPolicy: raw.ocrCharPolicy === "compatible" ? "compatible" : defaultFontDecryptSettings.ocrCharPolicy,
    minOcrConfidence: normalizeMinOcrConfidence(raw.minOcrConfidence),
  };
};
