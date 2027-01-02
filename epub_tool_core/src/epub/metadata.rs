//! Keep OPF order and identity: multiple properties can refine different targets.
use crate::book::{Book, MetadataEntry};
use roxmltree::{Document, Node};

const DC: &str = "http://purl.org/dc/elements/1.1/";

fn entry(node: Node<'_, '_>) -> MetadataEntry {
    let tag = node.tag_name();
    let xml = node.document().input_text();
    let key = if tag.namespace() == Some(DC) {
        format!("dc:{}", tag.name())
    } else if node.has_tag_name("meta") {
        node.attribute("property")
            .or_else(|| node.attribute("name"))
            .unwrap_or("meta")
            .into()
    } else {
        tag.name().into()
    };
    let content = node.attribute("content");
    let locked = node.has_tag_name("link")
        || node.attribute("name") == Some("cover")
        || node.children().any(|c| !c.is_text())
        || (content.is_none() && xml[node.range()].ends_with("/>"));
    MetadataEntry {
        key,
        value: content
            .or_else(|| node.attribute("href"))
            .or_else(|| node.text())
            .unwrap_or_default()
            .into(),
        attributes: node
            .attributes()
            .map(|a| &xml[a.range()])
            .collect::<Vec<_>>()
            .join(" "),
        locked,
        removed: false,
    }
}

fn read(doc: &Document<'_>) -> Book {
    let Some(meta) = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("metadata"))
    else {
        return Book::default();
    };
    let package = doc.root_element();
    let unique_id = package.attribute("unique-identifier").unwrap_or_default();
    let identifier = meta.children().find(|node| {
        node.has_tag_name((DC, "identifier")) && node.attribute("id") == Some(unique_id)
    });
    let duokan_meta = meta.children().any(is_duokan_font);
    Book {
        duokan_enabled: unique_id == "duokan-book-id"
            || meta.children().any(|node| {
                node.has_tag_name((DC, "identifier"))
                    && node.attribute("id") == Some("duokan-book-id")
            })
            || duokan_meta,
        duokan_book_id: identifier
            .and_then(|node| node.text())
            .unwrap_or_default()
            .into(),
        metadata_xml: doc.input_text()[meta.range()].into(),
        metadata_entries: meta
            .children()
            .filter(Node::is_element)
            .map(entry)
            .collect(),
        ..Default::default()
    }
}

fn validate_package(doc: &Document<'_>) -> Result<(), String> {
    let root = doc.root_element();
    if !root.has_tag_name("package")
        || root
            .children()
            .filter(|n| n.has_tag_name("metadata"))
            .count()
            != 1
    {
        return Err("OPF 必须包含 package 根节点和唯一的 metadata 子节点".into());
    }
    Ok(())
}

pub(crate) fn read_source(path: &std::path::Path) -> Result<Book, String> {
    let ws = super::EpubWorkspace::open_lazy(path)?;
    let mut book = parse_opf(ws.read_opf_xml()?)?;
    book.original_opf_xml = book.opf_xml.clone();
    Ok(book)
}

pub(crate) fn parse_opf(xml: String) -> Result<Book, String> {
    let doc = Document::parse(&xml).map_err(|error| error.to_string())?;
    validate_package(&doc)?;
    let mut book = read(&doc);
    book.opf_xml = xml;
    Ok(book)
}

fn is_duokan_font(node: Node<'_, '_>) -> bool {
    node.has_tag_name("meta")
        && (node.attribute("name") == Some("duokan-body-font")
            || node.attribute("property") == Some("duokan-body-font"))
}

type XmlEdits = Vec<(std::ops::Range<usize>, String)>;

fn rename_identifier(identifier: Node<'_, '_>, new_id: &str, edits: &mut XmlEdits) {
    let doc = identifier.document();
    if let Some(attr) = identifier.attribute_node("id") {
        edits.push((attr.range_value(), escape(new_id)));
        let target = format!("#{}", attr.value());
        for reference in doc
            .descendants()
            .filter_map(|node| node.attribute_node("refines"))
        {
            if reference.value() == target
                && !edits
                    .iter()
                    .any(|(range, _)| range.contains(&reference.range().start))
            {
                edits.push((reference.range_value(), format!("#{}", escape(new_id))));
            }
        }
    } else {
        let xml = doc.input_text();
        let offset = identifier.range().start
            + xml[identifier.range()]
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap();
        edits.push((offset..offset, format!(r#" id="{}""#, escape(new_id))));
    }
}

fn remove_duokan(
    meta: Node<'_, '_>,
    original_xml: &str,
    edits: &mut XmlEdits,
) -> Result<(), String> {
    let doc = meta.document();
    let package = doc.root_element();
    let old_unique = package.attribute("unique-identifier").unwrap_or_default();
    for font in meta.children().filter(|node| is_duokan_font(*node)) {
        edits.push((font.range(), String::new()));
    }
    let duokan = meta.children().find(|node| {
        node.has_tag_name((DC, "identifier")) && node.attribute("id") == Some("duokan-book-id")
    });
    if let Some(identifier) = duokan {
        // Only a standard source can supply the previous XML ID.
        let original = (!original_xml.is_empty())
            .then(|| Document::parse(original_xml))
            .transpose()
            .map_err(|error| error.to_string())?;
        let previous = original.as_ref().and_then(|doc| {
            let root = doc.root_element();
            let id = root.attribute("unique-identifier")?;
            root.children()
                .find(|n| n.has_tag_name("metadata"))?
                .children()
                .find(|n| n.has_tag_name((DC, "identifier")) && n.attribute("id") == Some(id))
        });
        let available = |id: &str| !doc.descendants().any(|n| n.attribute("id") == Some(id));
        let primary = old_unique == "duokan-book-id" || old_unique.is_empty();
        let restore = previous
            .filter(|_| primary)
            .filter(|n| n.attribute("id") != Some("duokan-book-id"));
        let id = restore
            .and_then(|n| n.attribute("id"))
            .filter(|id| !id.is_empty() && available(id))
            .map(str::to_owned)
            .unwrap_or_else(|| {
                let mut id = "book-id".to_owned();
                let mut suffix = 1;
                while !available(&id) {
                    id = format!("book-id-{suffix}");
                    suffix += 1;
                }
                id
            });
        rename_identifier(identifier, &id, edits);
        if primary {
            set_unique_id(package, &id, edits);
            if let (Some(text), Some(value)) = (
                identifier.first_child().filter(Node::is_text),
                restore.and_then(|n| n.text()),
            ) {
                edits.push((text.range(), escape(value)));
            }
        }
    } else if old_unique == "duokan-book-id" {
        let identifier = meta
            .children()
            .find(|n| n.has_tag_name((DC, "identifier")) && n.has_attribute("id"))
            .ok_or("OPF 缺少可用的主标识符")?;
        set_unique_id(package, identifier.attribute("id").unwrap(), edits);
    }
    Ok(())
}

fn apply_duokan(xml: &str, book: &Book) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let package = doc.root_element();
    let meta = package
        .children()
        .find(|node| node.has_tag_name("metadata"))
        .ok_or("OPF 缺少 metadata 节点")?;
    let old_unique = package.attribute("unique-identifier").unwrap_or_default();
    let mut edits = XmlEdits::new();
    if !book.duokan_enabled {
        remove_duokan(meta, &book.original_opf_xml, &mut edits)?;
        return apply_edits(xml, edits);
    }
    let identifier = meta
        .children()
        .find(|node| {
            node.has_tag_name((DC, "identifier")) && node.attribute("id") == Some(old_unique)
        })
        .or_else(|| {
            meta.children().find(|node| {
                node.has_tag_name((DC, "identifier"))
                    && node.attribute("id") == Some("duokan-book-id")
            })
        })
        .or_else(|| {
            meta.children()
                .find(|node| node.has_tag_name((DC, "identifier")))
        })
        .ok_or("OPF 缺少 dc:identifier，无法设置多看书籍标识")?;
    let id_value = book.duokan_book_id.trim();
    let id_value = if id_value.is_empty() {
        identifier.text().unwrap_or_default()
    } else {
        id_value
    };
    if id_value.is_empty() || id_value.chars().any(char::is_control) {
        return Err("请填写有效的多看书籍 ID".into());
    }

    if doc
        .descendants()
        .any(|n| n != identifier && n.attribute("id") == Some("duokan-book-id"))
    {
        return Err("duokan-book-id 已被其他节点占用".into());
    }
    set_unique_id(package, "duokan-book-id", &mut edits);
    rename_identifier(identifier, "duokan-book-id", &mut edits);
    if let Some(text) = identifier.first_child().filter(|child| child.is_text()) {
        if text.text().unwrap_or_default() != id_value {
            edits.push((text.range(), escape(id_value)));
        }
    } else {
        let close = xml[identifier.range()]
            .rfind("</")
            .ok_or("dc:identifier 内容无效")?
            + identifier.range().start;
        edits.push((close..close, escape(id_value)));
    }

    let body_font = meta.children().find(|node| is_duokan_font(*node));
    if let Some(node) = body_font {
        if let Some(attr) = node.attribute_node("content") {
            if attr.value() != "DK-SONGTI" {
                edits.push((attr.range_value(), "DK-SONGTI".into()));
            }
        } else if let Some(text) = node.first_child().filter(|child| child.is_text()) {
            if text.text().unwrap_or_default() != "DK-SONGTI" {
                edits.push((text.range(), "DK-SONGTI".into()));
            }
        }
    } else {
        let close = xml[meta.range()].rfind("</").ok_or("metadata 节点无效")? + meta.range().start;
        edits.push((
            close..close,
            "<meta name=\"duokan-body-font\" content=\"DK-SONGTI\"/>".into(),
        ));
    }
    apply_edits(xml, edits)
}

fn set_unique_id(package: Node<'_, '_>, id: &str, edits: &mut XmlEdits) {
    if let Some(attr) = package.attribute_node("unique-identifier") {
        edits.push((attr.range_value(), escape(id)));
    } else {
        let offset = package.range().start
            + package.document().input_text()[package.range()]
                .find('>')
                .unwrap();
        edits.push((
            offset..offset,
            format!(r#" unique-identifier="{}""#, escape(id)),
        ));
    }
}

fn apply_edits(xml: &str, mut edits: XmlEdits) -> Result<String, String> {
    if edits.is_empty() {
        return Ok(xml.to_owned());
    }
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut output = xml.to_owned();
    for (range, replacement) in edits {
        output.replace_range(range, &replacement);
    }
    Document::parse(&output).map_err(|error| error.to_string())?;
    Ok(output)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(crate) fn update(xml: &str, book: &Book) -> Result<String, String> {
    if !book.original_opf_xml.is_empty() {
        if xml != book.original_opf_xml {
            return Err("OPF 与读取时不一致，请重新加载书籍".into());
        }
        if book.metadata_xml.is_empty() || book.opf_xml != book.original_opf_xml {
            let doc = Document::parse(&book.opf_xml).map_err(|error| error.to_string())?;
            validate_package(&doc)?;
            return Ok(book.opf_xml.clone());
        }
    }
    preview(book, xml)
}

pub(crate) fn preview(book: &Book, xml: &str) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    validate_package(&doc)?;
    let meta = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("metadata"))
        .ok_or("OPF 缺少 metadata 节点")?;
    let raw = &xml[meta.range()];
    let nodes: Vec<_> = meta.children().filter(Node::is_element).collect();
    if raw != book.metadata_xml || book.metadata_entries.len() < nodes.len() {
        return Err("元数据与读取时不一致，请重新加载书籍".into());
    }
    let mut output = xml.to_owned();
    let mut additions = String::new();
    for new in &book.metadata_entries[nodes.len()..] {
        let key = new.key.trim();
        if new.removed || (key.is_empty() && new.value.is_empty()) {
            continue;
        }
        if key.is_empty()
            || key.len() > 128
            || key.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return Err("请检查新增元数据字段名".into());
        }
        let value = escape(&new.value);
        if let Some(name) = key.strip_prefix("dc:") {
            if !matches!(
                name,
                "title"
                    | "creator"
                    | "publisher"
                    | "subject"
                    | "date"
                    | "description"
                    | "rights"
                    | "language"
                    | "identifier"
                    | "contributor"
                    | "source"
                    | "type"
                    | "format"
                    | "relation"
                    | "coverage"
            ) {
                return Err("未知的 Dublin Core 字段".into());
            }
            let ns = if meta.lookup_namespace_uri(Some("dc")) == Some(DC) {
                String::new()
            } else {
                format!(" xmlns:dc=\"{DC}\"")
            };
            additions.push_str(&format!("<dc:{name}{ns}>{value}</dc:{name}>\n"));
        } else if doc
            .root_element()
            .attribute("version")
            .is_some_and(|v| v.starts_with('2'))
        {
            additions.push_str(&format!(
                "<meta name=\"{}\" content=\"{value}\"/>\n",
                escape(key)
            ));
        } else {
            additions.push_str(&format!(
                "<meta property=\"{}\">{value}</meta>\n",
                escape(key)
            ));
        }
    }
    if !additions.is_empty() {
        if let Some(i) = raw.rfind("</") {
            output.insert_str(meta.range().start + i, &additions);
        } else {
            let tag = raw[1..]
                .split([' ', '/', '\n', '\t', '\r'])
                .next()
                .unwrap_or("metadata");
            output.replace_range(
                meta.range().end - 2..meta.range().end,
                &format!(">{additions}</{tag}>"),
            );
        }
    }
    // Work backwards so all byte ranges remain relative to the original OPF.
    for (node, field) in nodes.iter().zip(&book.metadata_entries).rev() {
        let old = entry(*node);
        if old.locked || (!field.removed && field.value == old.value) {
            continue;
        }
        if field.removed {
            if !node.has_tag_name("meta")
                || node.has_attribute("id")
                || old.key == "dcterms:modified"
            {
                return Err("不能移除此元数据条目".into());
            }
            output.replace_range(node.range(), "");
            continue;
        }
        let range = if let Some(attr) = node.attribute_node("content") {
            attr.range_value()
        } else if let Some(text) = node.first_child() {
            text.range()
        } else {
            let i =
                node.range().start + xml[node.range()].rfind("</").ok_or("元数据节点无法编辑")?;
            i..i
        };
        output.replace_range(range, &escape(&field.value));
    }
    Document::parse(&output).map_err(|e| e.to_string())?;
    apply_duokan(&output, book)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabling_duokan_restores_standard_identifier() {
        let original = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book">original-id</dc:identifier></metadata><manifest/><spine/></package>"#;
        let mut enabled = parse_opf(original.to_owned()).unwrap();
        enabled.original_opf_xml = original.to_owned();
        enabled.duokan_enabled = true;
        enabled.duokan_book_id = "duokan-id".to_owned();
        let duokan_xml = preview(&enabled, original).unwrap();
        assert!(duokan_xml.contains(r#"unique-identifier="duokan-book-id""#));
        assert!(duokan_xml.contains(r#"id="duokan-book-id">duokan-id"#));
        assert!(duokan_xml.contains(r#"content="DK-SONGTI""#));

        let mut disabled = parse_opf(duokan_xml.clone()).unwrap();
        disabled.original_opf_xml = original.to_owned();
        disabled.duokan_enabled = false;
        let restored = preview(&disabled, &duokan_xml).unwrap();
        assert_eq!(restored, original);
    }
}
