# 2027 年更新日志

### 未发布

1. **多看元数据规则可以开启，也可以移除。**<br>
   在「元数据编辑」中开启「应用多看元数据规则」可沿用或修改书籍 ID。关闭后会移除多看标识和正文字体声明。原书已带多看规则时会保留书籍 ID 的值，其他标识符和 CSS 不受影响。<br>
   *开发说明*　结构化预览传入 `originalOpfXml`。关闭时恢复原有标准主标识符，原书使用 `duokan-book-id` 时改用未占用的 `book-id` 或带序号的名称。同步更新 `unique-identifier`、`dc:identifier`、本地 `refines` 引用及 NCX 的 `dtb:uid`，移除所有以 `name` 或 `property` 声明的 `duokan-body-font`。开关复用 `SettingToggle`。

2. **可以查看和直接编辑完整 OPF XML。**<br>
   展开「查看并编辑完整 OPF XML」即可查看包含 `package`、`metadata`、清单和阅读顺序的完整文件。结构化字段修改会更新 XML，XML 修改通过校验后会更新字段；无效草稿会保留并阻止任务执行。<br>
   *开发说明*　`Book` 增加 `opfXml` 与 `originalOpfXml`，`readBook.action` 增加 `parse_opf` 和 `preview_opf`。字段预览与导出共用 Rust `metadata::preview`，完整 XML 解析也在 Rust 侧完成。XML 草稿有效时作为最终元数据写回，保留 `package`、manifest、spine 及 EPUB 3 属性。XML 编辑器按树形结构显示并缩进，保存结构化修改时会序列化 XML，可能规范化声明、前缀与空白。<br>
