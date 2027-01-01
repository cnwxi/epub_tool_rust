# Epub Tool Rust

<p align="center">
  <img src="./assets/img/icon.ico" alt="Epub Tool Icon" width="120">
</p>

<p align="center">
  <a href="https://github.com/cnwxi/epub_tool_rust/releases/latest"><img src="https://img.shields.io/github/v/release/cnwxi/epub_tool_rust" alt="GitHub Releases"></a>
  <a href="https://github.com/cnwxi/epub_tool_rust/stargazers"><img src="https://img.shields.io/github/stars/cnwxi/epub_tool_rust" alt="GitHub stars"></a>
  <a href="https://github.com/cnwxi/epub_tool_rust/network/members"><img src="https://img.shields.io/github/forks/cnwxi/epub_tool_rust" alt="GitHub forks"><a>
  <a href="https://github.com/cnwxi/homebrew-tap"><img src="https://img.shields.io/badge/homebrew-cnwxi%2Ftap-FBB040" alt="Homebrew Tap"></a>
</p>

一个面向 EPUB 批量处理的桌面与 Android 工具，采用 `Tauri 2 + Vue 3 + TypeScript + Rust`。桌面与 Android 共用同一套应用代码和 Rust 任务核心。开发、测试、构建和发布使用 Rust/Node 工具链。文件解密/加密功能处理的是 EPUB 内文件名与资源引用混淆，不提供 [DRM 内容解密](https://github.com/Satsuoni/DeDRM_tools)。

<p align="center">
  <a href="./assets/img/desktop.png"><img src="./assets/img/desktop.png" alt="桌面端功能概览（浅色模式）" width="36%"></a>
  <a href="./assets/img/mobile.png"><img src="./assets/img/mobile.png" alt="Android 功能概览（浅色模式）" width="11.45%"></a>
  <a href="./assets/img/desktop-dark.png"><img src="./assets/img/desktop-dark.png" alt="桌面端书籍简排（深色模式）" width="36%"></a>
  <a href="./assets/img/mobile-dark.png"><img src="./assets/img/mobile-dark.png" alt="Android 书籍简排（深色模式）" width="11.45%"></a>
</p>

## 支持的处理能力：

- `reformat_epub`：重构 EPUB 目录结构、OPF 清单与资源引用，标准化文件布局
- `decrypt_epub`：还原 EPUB 内文件名与资源引用混淆，不提供 DRM 内容解密
- `encrypt_epub`：生成文件名与资源引用混淆版 EPUB
- `encrypt_font`：按每本 EPUB 单独选择字体 family，对内嵌字体与正文映射执行字形混淆
- `decrypt_font`：按每本 EPUB 单独选择字体 family，渲染混淆字形，经内置 ONNX OCR 识别后回写正文，并用可见占位符标记低置信度字符
- `image_compress`：压缩 EPUB 内 JPEG、PNG 与 WebP 图片，仅保留体积更小的结果；可选将无透明通道 PNG 转为 JPEG，或将仍保留为 PNG 的图片降色至 256 色
- `webp_to_img`：将 EPUB 内透明 WebP 转为 PNG、非透明 WebP 转为 JPEG，并同步更新清单和内容引用
- `image_to_webp`：将 EPUB 内 JPG、PNG、BMP 转为 WebP，并同步更新清单和内容引用；旧版阅读器可能不支持 WebP
- `edit_metadata`：逐本查看并编辑 EPUB `<metadata>` 中的全部条目，保留原顺序和属性；可选更换封面并同步更新封面资源引用
- `chinese_convert`：使用 OpenCC 双向转换可见简体/繁体中文文本，保留资源路径、ID、CSS 与脚本内容
- `create_comic_epub`：从散图、ZIP、CBZ 或桌面图片目录制作固定版式 EPUB 3，支持排序分章、横图拆分、双页展开和从右向左阅读（详见[漫画制作](assets/docs/features/COMIC.md)）
- `typeset`：将 TXT 或 EPUB 文字重排为新书，支持分卷、清理、字体子集、脚注、章头图和插图；默认保留原 EPUB 的封面和纯图片页，图文混排中的图片可从原书素材库添加，样式按简排设置重新生成（详见[书籍简排](assets/docs/features/TYPESET.md)）

## 当前实现

桌面与 Android 复用统一任务协议、进程内运行时和 Rust 业务核心。平台差异只集中在权限与文件适配层，桌面端直接负责目录扫描、路径打开和输出文件访问。

字体扫描、加密和解密共用 `EPUB/XHTML/CSS → Stylo computed style → FontRequest → FontFaceResolver → 字符级字体分配` 流水线。Stylo 是唯一生产 CSS 选择器、级联与计算样式路径；字体容器支持 TTF、OTF、WOFF、WOFF2。桌面携带 float ONNX 模型，Android 携带 int8 ONNX 模型并优先使用 NNAPI/XNNPACK、失败时回退 CPU；低置信度结果会保留 Top-K 候选、置信度和字形图片供复核，不会猜测替换。

平台覆盖：

| 平台 | 架构 / ABI | 任务运行方式 | 构建状态 |
| --- | --- | --- | --- |
| Windows | x64、arm64 | 进程内 | NSIS |
| macOS | x64、arm64 | 进程内 | app、DMG |
| Linux | x64、arm64 | 进程内 | deb、rpm |
| Android | arm64-v8a、armeabi-v7a、x86_64、x86 | 进程内 | APK |

## 安装

### macOS（Homebrew）

```bash
brew tap cnwxi/tap
brew install --cask epub-tool-newui
```

更新：

```bash
brew upgrade --cask epub-tool-newui
```

### 手动下载

1. 从 [Releases](https://github.com/cnwxi/epub_tool_rust/releases/latest) 下载对应系统的安装包或 Android APK。
2. 安装并启动应用。

## 使用方式

1. 从「功能概览」或顶部工具菜单选择功能。
2. 拖入 EPUB、选择文件，或扫描目录收集 `.epub`。
3. 根据当前任务选择输出目录。
4. 根据任务配置专属参数：字体任务需选择每本书的目标字体 family；图片任务可调整质量；元数据编辑可逐本修改 OPF metadata 并可选更换封面；`chinese_convert` 可选择转换方向。
5. 点击「开始处理」，在结果区查看摘要、失败原因、跳过原因，并按需打开输出目录或日志文件。

Android 使用系统文件选择器导入 EPUB。处理结果默认直接保存到「下载/EpubTool」，无需选择目录；Android 9 及以下首次保存时需授予存储权限。如需更换，可在「输出设置」中为单个任务选择其他文件夹，或随时恢复默认。清空历史不会删除已保存的书。Android 不支持目录扫描和直接打开路径，支持字体扫描、字体加密与 OCR 字体解密。封面选择、图像转换、简繁转换与文件处理共用桌面任务管线。

## 日志与输出

- 开发环境默认写入仓库根目录的 `log.txt`
- 打包版默认写入系统应用日志目录
- 在「关于」查看默认输出目录和各功能自定义的目录。桌面端还可查看日志和设置文件路径。
- 任务完成后可按设置自动打开输出目录或日志文件

常见日志目录：

- Windows：`%LOCALAPPDATA%\com.cnwxi.epubtool.newui\logs\log.txt`
- macOS：`~/Library/Logs/com.cnwxi.epubtool.newui/log.txt`
- Linux：`~/.local/share/com.cnwxi.epubtool.newui/logs/log.txt`

## 本地开发与编译

Android 初始化、开发和构建命令为：

```bash
npm run tauri:android:init -- --ci
npm run tauri:android:dev
npm run tauri:android:build -- aarch64 --split-per-abi --apk --ci
```

详见 [本地开发指南](./assets/docs/development/LOCAL_DEVELOPMENT.md)。其中包括 Android、Linux、macOS、Windows 的
系统依赖，Node.js 与 Rust 环境配置、应用启动、Rust 测试、安装包构建、OCR 资源校验及
`cargo metadata` 报错排查。

## 仓库结构

- `frontend/`：Vue 3 跨平台前端
- `src-tauri/`：Tauri 壳层、平台运行时、ONNX/OpenCC 资源与打包配置
- [`epub_tool_core/`](./epub_tool_core/)：同仓库的共享 Rust EPUB 核心 crate，应用通过 Cargo `path` 直接依赖
- `xtask/`：Android 构建与图标生成、OCR 模型校验、macOS ONNX Runtime 准备、桌面构建和发布维护工具
- `proto/`：Tauri IPC Protobuf wire contract
- `assets/docs/`：架构、开发构建、功能说明、更新日志与历史归档
- `assets/img/`：README、前端与应用打包共用图像资源
- `fixtures/`：本地测试样本与验证素材（默认不提交）

## 文档索引

- [`assets/docs/README.md`](./assets/docs/README.md)：文档总览
- [`assets/docs/architecture/ARCHITECTURE.md`](./assets/docs/architecture/ARCHITECTURE.md)：统一核心、字体流水线与平台边界
- [`assets/docs/architecture/TASK_PROTOCOL.md`](./assets/docs/architecture/TASK_PROTOCOL.md)：前端与 Rust 任务协议
- [`assets/docs/development/LOCAL_DEVELOPMENT.md`](./assets/docs/development/LOCAL_DEVELOPMENT.md)：本地开发环境、启动、打包与排查
- [`assets/docs/development/BUILD_AND_BUNDLE.md`](./assets/docs/development/BUILD_AND_BUNDLE.md)：本地构建、打包与发布说明
- [`assets/docs/development/UI_DESIGN_GUIDELINES.md`](./assets/docs/development/UI_DESIGN_GUIDELINES.md)：界面布局、配色、动效和验收要求
- [`assets/docs/features/TYPESET.md`](./assets/docs/features/TYPESET.md)：书籍简排的编辑、版式与导出规则
- [书籍简排默认 CSS 模板](./assets/docs/features/typeset-default.css) · [自定义追加 CSS 教程](./assets/docs/features/TYPESET_CSS.md)

## 常见排查

- 处理失败时，先看“最近一次执行摘要”中的失败原因、跳过原因，再看“处理日志”
- 如果书籍结构异常，可先执行“文件重构”再继续其他流程
- `encrypt_font` 只处理 EPUB 内已嵌入的字体，不处理系统字体
- `decrypt_font` 只使用内置 ONNX OCR 模型，不依赖系统 OCR 工具或运行时联网下载
- `decrypt_epub` 只还原文件名与资源引用混淆；如果 EPUB 内容本身被 DRM 或加密资源保护，工具无法还原明文
- `image_to_webp` 的输出在 EPUB 2 或较旧的阅读器中可能无法显示
- 元数据编辑（`edit_metadata`）输出为 `{stem}_edit_metadata.epub`，输入文件名已有该后缀时跳过。单独更换封面也使用此后缀。
- 如果 `content.opf` 等关键文件缺失或异常，相关任务可能直接失败
- 反馈问题时，可使用 [问题反馈模板](https://github.com/cnwxi/epub_tool/issues/new?template=bug_report.yml)，建议同时提供：
  - 当前任务类型
  - 问题描述
  - 样本文件
  - `log.txt`

## 更新日志

- [更新日志](./assets/docs/changelog/)

## 鸣谢

- [遥遥心航](https://tieba.baidu.com/home/main?id=tb.1.7f262ae1.5_dXQ2Jp0F0MH9YJtgM2Ew)：提供原始 EPUB 重构与文件名/资源引用处理实现的参考。
- [lgernier](https://github.com/lgernierO)：提供本项目早期代码备份，并参与早期命令行整合、构建流程及 EPUB 处理脚本改进。
- [fontObfuscator](https://github.com/solarhell/fontObfuscator)：为内嵌字体字形混淆与还原能力提供参考。
- [epub-gadget](https://github.com/wangyyyqw/epub-gadget)：图片压缩、图片格式转换、更换封面和简繁转换等处理能力的复用来源。
- [kasaki-book-typesetting](https://github.com/kasaki-7/kasaki-book-typesetting)：书籍简排功能的设计参考，未复用该项目的素材。
