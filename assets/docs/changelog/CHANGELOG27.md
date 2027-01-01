# 2027 年更新日志

### 未发布

1. **元数据编辑支持多看适配。**<br>
   在「元数据编辑」中启用「应用多看元数据规则」后，工具会沿用或修改书籍 ID，写入 `duokan-book-id` 和 `DK-SONGTI` 正文字体声明。<br>
   *开发说明*　`Book` 增加多看适配字段，核心统一更新 OPF 的 `unique-identifier`、`dc:identifier` 和 `duokan-body-font`，并同步 EPUB 2 的 NCX 书籍 ID；保留原书 CSS 与其他标识符。当前正文字体元数据按 EPUB 2 样书写入 `name/content`，EPUB 3 的多看元数据格式尚未验证，且未同步更新 `refines` 对标识符的引用。<br>
