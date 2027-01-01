# 2027 年更新日志

### 未发布

1. **多看元数据规则可以开启，也可以移除。**<br>
   在「元数据编辑」的「阅读器设置」下展开「多看元数据规则」，开启「应用多看元数据规则」可沿用或修改书籍 ID。关闭后会移除多看标识和正文字体声明。原书已带多看规则时会保留书籍 ID 的值，其他标识符和 CSS 不受影响。<br>
   *开发说明*　结构化预览传入 `originalOpfXml`。关闭时恢复原有标准主标识符，原书使用 `duokan-book-id` 时改用未占用的 `book-id` 或带序号的名称。同步更新 `unique-identifier`、`dc:identifier`、本地 `refines` 引用及 NCX 的 `dtb:uid`，移除所有以 `name` 或 `property` 声明的 `duokan-body-font`。开关复用 `SettingToggle`。

2. **元数据按用途分组，也可以直接编辑完整 OPF XML。**<br>
   「字段编辑」默认展开「基本信息与简介」，出版信息和其他字段可按需展开。打开「显示字段名与属性」可核对原始属性。切换到「OPF XML」可直接修改完整文件，两种视图会同步更新。校验失败时可继续修改或恢复上次有效内容，通过校验后才能开始处理。<br>
   *开发说明*　`Book` 增加 `opfXml` 与 `originalOpfXml`，`readBook.action` 增加 `parse_opf` 和 `preview_opf`。字段预览与导出共用 Rust `metadata::preview`，完整 XML 解析也在 Rust 侧完成。XML 草稿有效时作为最终元数据写回，保留 `package`、manifest、spine 及 EPUB 3 属性。XML 编辑器按树形结构显示并缩进，保存结构化修改时会序列化 XML，可能规范化声明、前缀与空白。

3. **功能概览和设置更紧凑，窄屏和触屏上的控件更容易点按。**<br>
   概览的累计数紧邻圆环，成功、跳过、失败的计数与占比分列居中。「本书字体」和「刷新」保持同一行，书名只显示一次。设置页将版本信息和操作分栏显示，「发布说明」和「下载新版」都打开 GitHub 最新发布页。「关于」只列一次默认输出目录，单独设置过的目录按功能列出。开关和下拉框样式统一，队列的「移除」、数字框和滑块更容易点按，深色下的状态文字也更清晰。<br>
   *开发说明*　移除重复的分类抬头与页面说明，统计计数、占比与圆环直接读取 `taskAggregateStats`。更新检查只读取版本号，所有发布页入口共用 `/releases/latest`，本地不再保存版本专属链接。表单复用 `SettingToggle`、`SettingSelect` 和 `SettingSlider`。通过 `--control-height` 与 `--compact-height` 统一窄屏和粗指针下的最小高度，队列和执行结果复用 `.status-tag`。深色主按钮悬停文字对比度由 3.90∶1 提高到 5.45∶1。
