import type { SectionKey, TaskType } from "../types";

export type NavigationItem = {
  key: SectionKey;
  label: string;
  description: string;
};

export const sectionItems: NavigationItem[] = [
  { key: "overview", label: "功能概览", description: "按类别选择 EPUB 处理工具" },
  { key: "engine", label: "处理引擎", description: "查看 Rust 处理引擎状态" },
  { key: "reformat_epub", label: "文件重构", description: "整理目录、OPF 清单与引用" },
  { key: "decrypt_epub", label: "文件解密", description: "还原文件名混淆" },
  { key: "encrypt_epub", label: "文件加密", description: "生成文件名混淆版" },
  { key: "decrypt_font", label: "字体解密", description: "OCR 反混淆字体字形" },
  { key: "encrypt_font", label: "字体加密", description: "混淆内嵌字体字形" },
  { key: "image_compress", label: "图片压缩", description: "仅保留体积更小的图片" },
  { key: "webp_to_img", label: "WebP 转图片", description: "按透明度选用 JPEG 或 PNG" },
  { key: "image_to_webp", label: "图片转 WebP", description: "转换 JPG、PNG 和 BMP" },
  { key: "edit_metadata", label: "元数据编辑", description: "编辑书籍信息与封面" },
  { key: "chinese_convert", label: "简繁转换", description: "仅转换可见中文文本" },
  { key: "typeset", label: "书籍简排", description: "将 TXT 或 EPUB 重排为 EPUB 3" },
  { key: "create_comic_epub", label: "漫画制作", description: "将图片、ZIP 或 CBZ 制作为固定版式 EPUB" },
  { key: "settings", label: "设置", description: "更新、偏好与历史记录" },
  { key: "about", label: "关于", description: "版本、处理能力与路径" },
];

export const overviewTaskGroups: Array<{ label: string; taskTypes: TaskType[] }> = [
  { label: "文件处理", taskTypes: ["reformat_epub", "decrypt_epub", "encrypt_epub"] },
  { label: "字体处理", taskTypes: ["decrypt_font", "encrypt_font"] },
  { label: "资源处理", taskTypes: ["image_compress", "webp_to_img", "image_to_webp", "edit_metadata"] },
  { label: "书籍制作与转换", taskTypes: ["chinese_convert", "typeset", "create_comic_epub"] },
];

export const formatTaskType = (task: TaskType): string =>
  sectionItems.find(item => item.key === task)?.label ?? task;
