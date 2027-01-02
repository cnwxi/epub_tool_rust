# Engine Task Protocol

`proto/epub_tool/v2/engine.proto` 是 Tauri IPC wire contract 的唯一来源。规范 JSON 映射使用 lower camel case；不兼容变更通过新的 proto package version 演进。

```bash
npm run protocol:generate
npm run protocol:check
```

`protocol:generate` 生成前端 TypeScript 类型；Rust 在 Cargo build script 中从同一 proto 生成 wire types。生成流程固定 Buf CLI 和远程插件版本。

## 分层

```text
EngineRequest / EngineEvent / EngineResponse (protobuf wire)
                   |
             engine_adapter
                   |
TaskSpec / TaskOptions / TaskEvent / TaskResult (typed Rust core)
```

`engine_adapter` 是唯一 wire/core 转换边界。业务任务不接收 Protobuf message、Tauri command 参数或动态 JSON。所有平台的进程内运行时直接调用相同 core，不做 wire -> 动态 JSON -> wire 往返。

## 请求

```json
{
  "protocolVersion": "PROTOCOL_VERSION_V2",
  "requestId": "request-uuid",
  "runTask": {
    "taskId": "task-uuid",
    "taskType": "TASK_TYPE_REFORMAT_EPUB",
    "inputFiles": ["/absolute/book.epub"],
    "outputDir": "/absolute/output",
    "options": { "empty": {} }
  }
}
```

`EngineRequest.operation` 支持 `runTask`、`readBook`、`chapterPreview` 和 `scanFonts`。`protocolVersion` 必须是 `PROTOCOL_VERSION_V2`；`requestId` 必须在每个事件与终止响应中回显。

桌面端的 `runTask.outputDir` 是可选的本地目录。Android 端省略该字段时保存到 `Download/EpubTool`，传值时必须是用户已授权的 SAF 目录树 URI。平台层将该字段替换为批次临时目录，再交给 `engine_adapter`。每本书写入目标目录成功后，`task.file.finished.outputPath` 和 `TaskResult.outputs` 返回系统实际保存的文件名。保存失败计入该书的 `errors`，批次继续处理后续文件。

任务枚举：

- `TASK_TYPE_REFORMAT_EPUB`
- `TASK_TYPE_DECRYPT_EPUB`
- `TASK_TYPE_ENCRYPT_EPUB`
- `TASK_TYPE_ENCRYPT_FONT`
- `TASK_TYPE_DECRYPT_FONT`
- `TASK_TYPE_WEBP_TO_IMG`
- `TASK_TYPE_IMAGE_COMPRESS`
- `TASK_TYPE_IMAGE_TO_WEBP`
- `TASK_TYPE_CHINESE_CONVERT`
- `TASK_TYPE_TYPESET`（11）
- `TASK_TYPE_EDIT_METADATA`（10）

## Options oneof

- 无参数任务：`{ "empty": {} }`
- 字体任务：`font.targetFontFamiliesByFile`、`targetFontFamilies`、`ocrCharPolicy`、`minOcrConfidence`
- 图片压缩：`imageCompress.jpegQuality`、`webpQuality`、`pngToJpg`、`pngQuantize`
- 图片格式转换：`imageConversion.quality`、`pngQuantize`
- 简繁转换：`chineseConvert.direction`，值为 `s2t` 或 `t2s`
- 元数据编辑：`editMetadata.metadataByFile`，按输入 EPUB 路径提供独立字段，`readBook.action = "metadata"` 返回完整 `opfXml`、读取时的 `originalOpfXml`、原始 `metadataXml` 和按文档顺序排列的 `metadataEntries`。`parse_opf` 校验完整 OPF 并刷新结构化字段，`preview_opf` 用相同核心编辑规则生成结构化字段的 XML 预览。完整 XML 与 OPF 读取基线必须一致，导出使用最后一次有效的完整 OPF；`duokanEnabled` 可启用多看主标识符及正文字体声明，`duokanBookId` 可覆盖沿用的原标识符值。结构化预览传入 `originalOpfXml`，关闭时恢复原标准主标识符或为原有多看标识符选用未占用的 `book-id`（冲突时加序号），同步本地 `refines` 引用并清除全部 `duokan-body-font` 声明；封面可选使用 `editMetadata.coverPathByFile`。

`targetFontFamiliesByFile` 的 map value 是 `FontFamilies`，JSON 形式为 `{ "values": ["Family"] }`。任务类型和 option kind 不匹配时 adapter 直接拒绝请求，不让无效组合进入核心。

## 流事件

```json
{
  "protocolVersion": "PROTOCOL_VERSION_V2",
  "requestId": "request-uuid",
  "taskEvent": {
    "event": "task.file.started",
    "taskId": "task-uuid",
    "status": "running",
    "progress": 0,
    "message": "开始处理 book.epub",
    "currentFile": "/absolute/book.epub",
    "currentIndex": 1,
    "totalFiles": 1,
    "outputPath": "/absolute/output/book_reformat_epub.epub",
    "level": "info"
  }
}
```

稳定事件序列：

1. `task.started`
2. 每个文件的 `task.file.started`
3. 零个或多个 `task.log`
4. 每个文件的 `task.file.finished`
5. `task.finished`

最后一个事件携带完整 `TaskResult`。单文件失败与跳过分别进入 `errors`、`skipped`；`summary` 包含 `total`、`success`、`failed`、`skipped`。`status` 为 `success`、`partial` 或 `error`。

`progress` 始终表示整个批量任务的 `0..100` 进度。核心任务可通过类型化文件内进度更新推进 `task.log`；运行时按当前文件索引折算为总体进度并保证不回退。字体 OCR 在首个字符、每 100 个字符及最后一个字符更新进度，OCR 阶段最高到当前文件的 99%，文件改写和写盘完成后的 `task.file.finished` 才到达该文件终点。

字体扫描用 `fontScanProgress` 流式返回每本 EPUB 的 `fontFamilies` 或结构化错误，终止响应使用 `fontScanResult`。

## 响应与错误

`EngineResponse.payload` 是：

- `taskResult`
- `fontScanResult`
- `book`
- `error`

协议/参数错误使用结构化 `EngineError`；任务处理错误按输入文件进入 `TaskResult.errors`。适配层当前使用的错误类别包括 `INVALID_ARGUMENT`、`IO_ERROR`、`DEPENDENCY_ERROR` 和 `INTERNAL`。

## 书籍简排

`read_book` 命令接收 `readBook`，返回 `book`。首次读取提供本地 `path` 和可选切章正则 `pattern`。后续操作传入当前 `book`，通过 `action` 选择 `split`、`merge`、`normalize`、`scan` 或 `replace`。扫描结果只含匹配行。

`preview_chapter` 命令接收当前章节、序号、语言、书籍配图和完整批量 `TypesetOptions`，返回与导出共用排版规则的章节 HTML、CSS 及所用插图和脚注图标。字体文件随选中字体槽内嵌，单次预览的图片与字体响应总量限制为 12 MiB，超额资产报告为省略项。前端使用独立 iframe，sandbox 只设置 `allow-same-origin`，供父页面读取段落位置和恢复滚动。预览禁止脚本和外部资源，图片与字体仅使用内嵌数据。新页面载入并完成字体布局后才替换同章旧画面。

执行使用 `runTask.options.typeset`。空对象按默认版式导出。`edits` 按输入路径关联 `book` 和 `images`。只指定图片时省略 `book`，由核心按需读取正文。封面、插图与目录背景只通过 `edits[].images` 传入。未配图的书保持无图。`fonts`、`rules`、版式和压缩参数按批共享。图片角色为 `cover`、`header`、`toc`、`inline` 或 `full`。详见[简排说明](../features/TYPESET.md)。
