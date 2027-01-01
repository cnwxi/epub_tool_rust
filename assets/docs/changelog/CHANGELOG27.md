# 2027 年更新日志

### 未发布

1. **完整 OPF 优先，其他元数据功能平级处理。**<br>
   「封面」「查看并编辑完整 OPF XML」「多看规则」和元数据字段按此顺序排列。编辑完整 OPF 后，其他功能读取这份 OPF 更新预览；关闭多看规则会还原它应用过的标识符和正文声明。<br>
   *开发说明*　完整 OPF 是后续预览与导出的工作基线。`metadata::preview` 和最终更新共用 OPF；多看规则关闭时依据读取时的 OPF 恢复 `unique-identifier`、对应 `dc:identifier` 及原有 `duokan-body-font`，并移除新增声明。回归检查覆盖开启、修改 ID、关闭后恢复原值。<br>
2. **元数据编辑支持多看适配。**<br>
   在「元数据编辑」中启用「应用多看元数据规则」后，工具会沿用或修改书籍 ID，写入 `duokan-book-id` 和 `DK-SONGTI` 正文字体声明。<br>
   *开发说明*　`Book` 增加多看适配字段，核心统一更新 OPF 的 `unique-identifier`、`dc:identifier` 和 `duokan-body-font`，并同步 EPUB 2 的 NCX 书籍 ID；保留原书 CSS 与其他标识符。当前正文字体元数据按 EPUB 2 样书写入 `name/content`，EPUB 3 的多看元数据格式尚未验证，且未同步更新 `refines` 对标识符的引用。<br>
3. **可以查看和直接编辑完整 OPF XML。**<br>
   展开「查看并编辑完整 OPF XML」即可查看包含 `package`、`metadata`、清单和阅读顺序的完整文件。结构化字段修改会更新 XML，XML 修改通过校验后会更新字段；无效草稿会保留并阻止任务执行。<br>
   *开发说明*　`Book` 增加 `opfXml` 与 `originalOpfXml`，`readBook.action` 增加 `parse_opf` 和 `preview_opf`。字段预览与导出共用 Rust `metadata::preview`，完整 XML 解析也在 Rust 侧完成。XML 草稿有效时作为最终元数据写回，保留 `package`、manifest、spine 及 EPUB 3 属性。XML 编辑器按树形结构显示并缩进，保存结构化修改时会序列化 XML，可能规范化声明、前缀与空白。<br>
