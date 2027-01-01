import type { SectionKey, TaskType } from "./types";
import { isTaskType } from "./types";

const taskIconNames: Record<TaskType, string> = {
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
  create_comic_epub: "comic",
  typeset: "typeset",
};

export const sectionIconName = (section: SectionKey): string =>
  isTaskType(section) ? taskIconNames[section] : section;
