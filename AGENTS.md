# Repository Guidelines

本文件为 Codex 在当前仓库中工作时提供仓库级指引。

## 项目概览

Epub Tool 是面向 EPUB 批量处理的桌面与 Android 应用，技术栈为 Tauri 2、Vue 3、TypeScript 与 Rust。Windows、macOS、Linux、Android 均在应用进程内执行同一个 Rust 业务核心。

当前任务类型：

- `reformat_epub`
- `decrypt_epub`
- `encrypt_epub`
- `encrypt_font`
- `decrypt_font`
- `webp_to_img`
- `image_compress`
- `image_to_webp`
- `chinese_convert`
- `edit_metadata`

## 常用命令

```bash
# 安装依赖
npm ci
npm --prefix frontend ci

# 完整桌面开发环境
npm run tauri:dev

# 仅前端；没有 Tauri Runtime，不能执行任务
npm run dev

# 应用 Rust 单元与适配回归测试
cargo test --locked --manifest-path src-tauri/Cargo.toml

# 共享核心：桌面及无字体配置
cargo test --locked --manifest-path epub_tool_core/Cargo.toml
cargo test --locked --manifest-path epub_tool_core/Cargo.toml --no-default-features

# Rust 维护工具测试
cargo test --locked --manifest-path xtask/Cargo.toml

# 协议生成与漂移检查
npm run protocol:generate
npm run protocol:check

# 前端类型检查和构建
npm run build

# 使用 Rust/ONNX Runtime 校验已提交 OCR 模型
npm run build:verify-ocr-model
npm run build:verify-ocr-model:int8

# 当前桌面平台生产打包
npm run tauri:build

```

Node 版本见 `.nvmrc`。

## 架构

### 数据流

```text
Vue / generated TypeScript protobuf types
  -> Tauri IPC EngineRequest
  -> engine_adapter（wire -> typed core）
  -> TaskSpec / TaskOptions
  -> in-process EngineRuntime
  -> epub_tool_core::run
  -> typed TaskEvent / TaskResult
  -> engine_adapter（typed core -> wire）
  -> EngineEvent / EngineResponse
```

### 目录职责

- `frontend/`：Vue 单页应用、任务队列、设置、历史记录和生成的 TypeScript 协议类型。
- `proto/epub_tool/v2/engine.proto`：Tauri IPC wire contract 的唯一来源。
- `epub_tool_core/`：同仓库的共享 Rust crate，由应用通过 Cargo `path` 依赖，提供类型化任务 contract 与 EPUB 核心。
- `src-tauri/src/runtime/`：全平台进程内运行时、平台能力、路径与核心资源配置。
- `xtask/`：Android 构建与图标生成、OCR 模型校验、macOS ONNX Runtime 准备、桌面构建和发布维护工具。
- `src-tauri/bundle-resources/`：OCR 模型与 OpenCC 运行资源。
- `assets/docs/`：按用途分类的架构、开发构建、功能说明和更新日志。

### 核心约束

- Protobuf 只属于 IPC 边界。业务服务不得接收 wire message、动态 JSON 或 Tauri 类型。
- 新任务必须在 `epub_tool_core` 中实现统一 `EpubTask`，通过 `TaskSpec`/`TaskOptions` 输入并产生 `TaskEvent`/`TaskResult`。
- 所有平台必须通过 `spawn_blocking` 调用同一个进程内 `EngineRuntime`，不得新增任务子进程、sidecar 或动态适配层。
- `epub_tool_core` 的 `backend/font/font_style.rs` 中的 Stylo 是生产环境唯一的 CSS 选择器、级联与计算样式引擎。不得添加第二套 cascade、旧规则 fallback 或按节点静默降级。
- 字体扫描、加密和解密必须复用 `FontEncryptionPlan` 及其字符级字体分配结果。
- 字体管线必须保留 family stack、weight、style、stretch、`unicode-range`、多 `src`、来源顺序、继承、变量、`!important` 与复杂选择器语义。
- TTF、OTF、WOFF、WOFF2 必须以原容器格式读取、改写 cmap 并回写。
- OCR 低置信度或非单字结果不得猜测替换；必须保留状态码、置信度、Top-K 候选与字形图片供复核。
- CSS/OPF 中已解密字体引用的清理只能消费字体决策结果，不得自行决定元素或字符使用哪个字体。
- `EpubWorkspace` 默认只让 CSS、XHTML/HTML 与不超过 2 MiB 的小型结构化 XML（OPF、NCX、container/encryption XML、SVG）常驻内存；图片、字体、大文本和其他资产必须通过按需读取或临时 spool 流式处理，禁止在加载阶段把整包资产解压进内存。

## 前端构建

- `frontend/tsconfig.json` 必须保持 `"module": "ESNext"` 和 `"moduleResolution": "bundler"`，这是 Vite + Vue 的正确配置。
- 禁止改回 `"module": "Node16"` / `"NodeNext"`。TypeScript 在该模式下不把 `.vue` 视为 ESM，`vue-tsc` 会按 CommonJS 检查，`import.meta` 会报 `TS1470: The 'import.meta' meta-property is not allowed in files which will build into CommonJS output`。该错误会让桌面 `build:bundle-assets` 和 Android `build:mobile-assets` 在 CI 的 `beforeBuildCommand` 全部失败。
- `import.meta.env`（含 `MODE === "mobile"`）只写在 `.ts` 文件中，例如 `frontend/src/composables/useTaskBridge.ts` 的 `isMobileFrontendMode`。不要写进 `.vue` 的 `<script setup>`。
- 前端类型或构建相关改动后至少执行 `npm --prefix frontend run build`；若涉及 mobile mode 或 Android 资源，再执行 `npm --prefix frontend run build:mobile`。


## 平台与发布

| 平台 | 架构 / ABI | 运行方式 | 字体 OCR | CI 产物 |
| --- | --- | --- | --- | --- |
| Windows | x64、arm64 | 进程内 | 启用 | NSIS |
| macOS | x64、arm64 | 进程内 | 启用 | app、DMG |
| Linux | x64、arm64 | 进程内 | 启用 | deb、rpm |
| Android | arm64-v8a、armeabi-v7a、x86_64、x86 | 进程内 | 启用（int8 模型，NNAPI/XNNPACK，CPU 回退） | APK |

## Android 集成

- 桌面和 Android 共用根目录 `frontend/`、`src-tauri/`、`proto/` 与 `xtask/`，不得维护第二个应用入口或 Android 子项目。
- `npm run tauri:android:init` 初始化原生工程；`npm run tauri:android:dev` 开发，`npm run tauri:android:build -- aarch64 --apk --ci` 构建。工具链配置见 `assets/docs/development/LOCAL_DEVELOPMENT.md`。
- `PlatformFiles` 负责 Android URI 暂存与导出、桌面路径与目录操作；核心不接收 URI 或 Tauri 类型。
- Android 启用 core 的 `font` feature，打包 `PP-OCRv6_small_rec_int8_onnx`；首次运行将模型与 OpenCC 资源解包到应用数据目录，OCR 会话优先尝试 NNAPI、其次 XNNPACK，失败时回退 CPU。界面根据能力隐藏目录扫描和路径打开入口。
- Android 的 ONNX Runtime 使用项目依赖预发布 `deps-onnxruntime-android-1.24.3` 中官方 `onnxruntime-android:1.24.3` AAR 的四个 ABI `libonnxruntime.so`：`xtask` 只从该 prerelease 下载并校验到 `src-tauri/.android-runtime/`，`src-tauri/build.rs` 按 `TARGET` 输出链接参数并同步到 `jniLibs`；`mobile-build`/`mobile-dev` 会自动准备，也可运行 `npm run tauri:android:prepare`。Android 归档已校验 SHA-256 并发布在该 prerelease，更新时用 `gh release upload` 同步资产，构建链路不访问 Maven Central；不要恢复 `ort-sys` 的 Android 预编译下载（只覆盖 `aarch64-linux-android`）。`xtask` 还会为生成的 Gradle 工程注入 Google Maven Central 与阿里云镜像，避免 Maven Central 429 阻断 APK 组装。
- 生成目录 `src-tauri/gen/android/` 不提交，构建不依赖原 Android 仓库。
- `src-tauri/tauri.conf.json` 的 `version` 必须与 `src-tauri/Cargo.toml` 的版本一致；Android 不使用 Cargo 版本回退，缺少该字段会生成 `versionName=1.0`。

## 行为约定

- 输出名默认是 `{stem}_{task_type}.epub`。
- 简体转繁体使用 `_chinese_convert_tc.epub`，繁体转简体使用 `_chinese_convert_sc.epub`。
- 输入名已经包含当前任务后缀时跳过，不重复处理。
- `task.started` 是首个任务事件，`task.finished` 是最后一个事件并携带完整结果。
- `app-state.json` 已被忽略；损坏时备份为 `.corrupt-{timestamp}` 后重置。
- 文件加解密只处理 EPUB 内文件名与资源引用混淆，不处理 DRM。

## 参数与设置迁移

- 变更参数或设置格式时，必须在同一次变更中完成所有相关模块的迁移，同步更新测试和文档，并移除旧实现。
- 设置读写和导入导出只支持当前格式。不得新增或保留兼容开关、旧字段别名、旧格式转换、回退读取等兼容逻辑。

## 功能扩展与文案

- 新增任务时同步修改 proto 枚举/options、`engine_adapter`、`TaskType`、`task_for`、前端导航/配置、输出后缀、集成测试和文档。
- 关于页使用动态任务数量与稳定能力概括，不写固定任务数量。
- 任务专属参数放在对应任务页面；关于页只描述统一工作流、协议和扩展方式。
- 不得重新引入解释器后端、生成代码或脚本依赖；开发、测试、构建、CI、打包与发布链路保持 Rust/Node 工具链。

## 更新日志编写规则

- 根据当前分支相对发布基线的实际行为变化整理，合并同一功能的多次修改。每个版本以 5～10 个重点为目标，不足 5 条不凑数；次要修复并入相关条目，避免逐提交罗列。优先写升级前必须采取的操作及不操作的后果，再写主要功能和修复。
- 更新日志按年保存为 `assets/docs/changelog/CHANGELOGYY.md`，`YY` 取版本号第一段，例如 `26.12.31` 写入 `CHANGELOG26.md`。年度文件按发布时间倒序排列，同时供普通用户和开发者阅读。每个版本使用 Markdown 有序列表，从 `1. ` 开始连续编号，编号和空格放在粗体标记之外，每条先单独一行用粗体概括用户能感知的变化，再用下一行作为一段日常语言说明使用入口、操作或影响。界面名称与应用一致，代码标识符和实现细节放在下一行的 `*开发说明*` 中。
- 仅移动端或仅桌面端的更新，在粗体标题开头分别加 `[移动端]` 或 `[桌面端]`。两端共用的更新不加标签。按实际适用平台判断，宽屏、窄屏和横屏本身不代表特定平台。
- 每个条目分行书写：粗体标题单独一行并以 `<br>` 换行；用户说明作为一段另起一行，末尾使用 `<br>`；开发说明另起一行，缩进到与用户说明左侧对齐，条目之间空一行。以下示例分别展示移动端专属更新和两端共用的更新。

```markdown
1. **[移动端] 处理完一本就自动保存一本。**<br>
   默认保存在「下载 → EpubTool」。即使某本书保存失败，也会继续处理下一本。Android 9 及以下首次保存时需授予存储权限。<br>
   *开发说明*　平台通过 `TaskReporter::publish_output` 逐本保存，写入成功后才报告该书处理成功。

2. **简排首字可以下沉，也可以上浮。**<br>
   在「首字放大」中选择位置。<br>
   *开发说明*　预览与导出共用 `initial_raised` 设置。
```

- 用户说明突出实际体验和操作结果；开发说明不必压成一句话，应写清改了什么、为什么这样改、关键标识符和影响范围，必要时补充迁移步骤、兼容性与验证结果，不要只重复用户说明或只留下泛泛概括。更完整的推导和设计资料可另见专项文档，但更新日志本身要能独立说明这项改动。
- 涉及共享核心时，在应用日志的开发说明中写明调用方可感知的接口、参数、行为变化和必要的迁移步骤；不单独维护核心更新日志。
- 最新年度文件顶部保留 `### 未发布` 和「暂无待发布更新。」占位；有待发布改动时把条目写在这里。发布前将「未发布」内容合入对应版本，版本标题单独一行，格式为 `### 26.12.31`，同日修订版沿用当天标题；发版后把「未发布」重置为占位，不写空编号。
- 新一年度的第一个版本创建 `assets/docs/changelog/CHANGELOGYY.md`。如果「未发布」条目在上一年度文件中，此时只迁移这部分未发布条目；已经发布的版本区块不跨文件移动、不改写、不重复收录。
- CI 根据版本号第一段直接读取 `assets/docs/changelog/CHANGELOGYY.md`，从对应版本标题提取到下一个 Markdown 标题。文件或版本缺失时终止发布，并核对提取结果完整且不含其他版本。

## 验证要求

适用时执行：

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo fmt --manifest-path epub_tool_core/Cargo.toml -- --check
cargo fmt --manifest-path xtask/Cargo.toml -- --check
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path epub_tool_core/Cargo.toml
cargo test --locked --manifest-path epub_tool_core/Cargo.toml --no-default-features
cargo test --locked --manifest-path xtask/Cargo.toml
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --manifest-path xtask/Cargo.toml --all-targets -- -D warnings
npm run protocol:check
npm run build
npm --prefix frontend run build:mobile
npm run build:verify-ocr-model
```

桌面安装包仍需在目标系统上做启动、任务执行、输出、日志和真实 EPUB 回归；代码签名、公证和商店发布未执行时必须明确说明。

测试中的 `runtime/files/staging` 在宿主机执行 Android 使用的实际流暂存函数；不需要伪造 `cfg(mobile)`。核心集成回归位于 `epub_tool_core/tests/core_regression.rs`。Android 合并时的验证记录见 `assets/docs/archive/validation/ANDROID_MERGE_VALIDATION.md`。

## Conventional Commits

- 提交信息遵循 Conventional Commits 格式：`<type>(<scope>): <description>`。
- 提交描述优先使用中文；`type` 和 `scope` 保留 Conventional Commits 的英文约定。
- 提交标题应简洁说明行为变化，避免只描述修改了哪些文件。

## Codex 执行规范

- 当前在 `main` 分支时，开发新功能或修复问题前必须新建开发分支。
- 当前已在 `main` 以外的开发分支时，除非用户明确要求新建分支，否则在当前分支上修改并提交。
- 判断开发分支的主要更新方向时，优先查看提交标题（`git log --oneline main..HEAD`），并用 `git status --short` 留意未提交的改动。仅在提交信息不足以判断方向或未提交的改动可能改变判断时，再查看相对 `main` 的变更统计，必要时按文件查看差异。
- 若分支名已不能准确反映主要更新方向，须重命名本地分支。仅当原分支已推送时，才同步重命名远程分支并确认上游跟踪关系。未推送的分支只在本地改名，不主动推送。
- 未经用户明确要求，不得创建 PR 或合并到 main 分支。
- 用户明确要求合并 PR 时，统一使用压缩合并（Squash and merge）。
