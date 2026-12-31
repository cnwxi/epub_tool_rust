import type { SectionKey } from "./types";
import { isTaskType } from "./types";

const taskIconNames: Record<string, string> = {
  reformat_epub: "reformat",
  decrypt_epub: "decrypt",
  encrypt_epub: "encrypt",
  decrypt_font: "decrypt-font",
  encrypt_font: "encrypt-font",
  image_compress: "image-compress",
  webp_to_img: "webp-to-img",
  image_to_webp: "img-to-webp",
  edit_metadata: "metadata",
  chinese_convert: "chinese-convert",
  typeset: "typeset",
};

export const sectionIconName = (section: SectionKey): string => {
  if (isTaskType(section)) {
    return taskIconNames[section] ?? "tools";
  }
  switch (section) {
    case "overview":
      return "overview";
    case "engine":
      return "engine";
    case "settings":
      return "settings";
    case "about":
      return "about";
    default:
      return "tools";
  }
};
