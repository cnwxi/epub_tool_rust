//! Keep OPF order and identity: multiple properties can refine different targets.
use crate::typeset::{Book, MetadataEntry};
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

pub(crate) fn read(doc: &Document<'_>) -> Book {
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
    let duokan_meta = meta.children().find(|node| {
        node.has_tag_name("meta")
            && (node.attribute("name") == Some("duokan-body-font")
                || node.attribute("property") == Some("duokan-body-font"))
    });
    Book {
        duokan_enabled: unique_id == "duokan-book-id"
            || meta.children().any(|node| {
                node.has_tag_name((DC, "identifier"))
                    && node.attribute("id") == Some("duokan-book-id")
            })
            || duokan_meta.is_some(),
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

pub(crate) fn parse_opf(xml: String) -> Result<Book, String> {
    let doc = Document::parse(&xml).map_err(|error| error.to_string())?;
    validate_package(&doc)?;
    let mut book = read(&doc);
    book.opf_xml = xml;
    Ok(book)
}

fn apply_duokan(xml: &str, book: &Book) -> Result<String, String> {
    if !book.duokan_enabled {
        return remove_duokan(xml, &book.original_opf_xml);
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let package = doc.root_element();
    let meta = package
        .children()
        .find(|node| node.has_tag_name("metadata"))
        .ok_or("OPF 缺少 metadata 节点")?;
    let old_unique = package.attribute("unique-identifier").unwrap_or_default();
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

    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let unique_attr = package.attribute_node("unique-identifier");
    if let Some(attr) = unique_attr {
        edits.push((attr.range_value(), "duokan-book-id".into()));
    } else {
        let tag_end = xml[package.range()]
            .find('>')
            .ok_or("OPF package 节点无效")?
            + package.range().start;
        edits.push((
            tag_end..tag_end,
            " unique-identifier=\"duokan-book-id\"".into(),
        ));
    }
    if let Some(attr) = identifier.attribute_node("id") {
        edits.push((attr.range_value(), "duokan-book-id".into()));
    } else {
        let tag_end = xml[identifier.range()]
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .ok_or("dc:identifier 节点无效")?
            + identifier.range().start;
        edits.push((tag_end..tag_end, " id=\"duokan-book-id\"".into()));
    }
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

    let body_font = meta.children().find(|node| {
        node.has_tag_name("meta")
            && (node.attribute("name") == Some("duokan-body-font")
                || node.attribute("property") == Some("duokan-body-font"))
    });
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
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut output = xml.to_owned();
    for (range, replacement) in edits {
        output.replace_range(range, &replacement);
    }
    Document::parse(&output).map_err(|error| error.to_string())?;
    Ok(output)
}

fn remove_duokan(xml: &str, original: &str) -> Result<String, String> {
    if original.is_empty() {
        return Ok(xml.to_owned());
    }
    let original_doc = Document::parse(original).map_err(|error| error.to_string())?;
    let original_package = original_doc.root_element();
    let Some(original_meta) = original_package
        .children()
        .find(|node| node.has_tag_name("metadata"))
    else {
        return Ok(xml.to_owned());
    };
    let original_unique = original_package
        .attribute("unique-identifier")
        .unwrap_or_default();
    let original_identifier = original_meta.children().find(|node| {
        node.has_tag_name((DC, "identifier")) && node.attribute("id") == Some(original_unique)
    });
    let Some(original_identifier) = original_identifier else {
        return Ok(xml.to_owned());
    };

    let doc = Document::parse(xml).map_err(|error| error.to_string())?;
    let package = doc.root_element();
    let meta = package
        .children()
        .find(|node| node.has_tag_name("metadata"))
        .ok_or("OPF 缺少 metadata 节点")?;
    let identifier = meta.children().find(|node| {
        node.has_tag_name((DC, "identifier")) && node.attribute("id") == Some("duokan-book-id")
    });
    let mut edits = Vec::new();
    if let Some(attr) = package.attribute_node("unique-identifier") {
        edits.push((attr.range_value(), original_unique.to_owned()));
    }
    if let Some(identifier) = identifier {
        if let Some(original_id) = original_identifier.attribute("id") {
            if let Some(attr) = identifier.attribute_node("id") {
                edits.push((attr.range_value(), original_id.to_owned()));
            }
        } else if let Some(attr) = identifier.attribute_node("id") {
            let mut range = attr.range();
            if xml[..range.start].ends_with(' ') {
                range.start -= 1;
            }
            edits.push((range, String::new()));
        }
        let current_text = identifier.first_child().filter(|node| node.is_text());
        let original_text = original_identifier.text().unwrap_or_default();
        if let Some(text) = current_text {
            if text.text().unwrap_or_default() != original_text {
                edits.push((text.range(), escape(original_text)));
            }
        }
    }
    let original_font = original_meta.children().find(|node| {
        node.has_tag_name("meta")
            && (node.attribute("name") == Some("duokan-body-font")
                || node.attribute("property") == Some("duokan-body-font"))
    });
    let current_font = meta.children().find(|node| {
        node.has_tag_name("meta")
            && (node.attribute("name") == Some("duokan-body-font")
                || node.attribute("property") == Some("duokan-body-font"))
    });
    if let Some(current) = current_font {
        if let Some(original) = original_font {
            for key in ["name", "property", "content"] {
                match (current.attribute_node(key), original.attribute(key)) {
                    (Some(current_attr), Some(value)) if current_attr.value() != value => {
                        edits.push((current_attr.range_value(), escape(value)))
                    }
                    (Some(current_attr), None) => {
                        let mut range = current_attr.range();
                        if xml[..range.start].ends_with(' ') {
                            range.start -= 1;
                        }
                        edits.push((range, String::new()));
                    }
                    (None, Some(value)) => {
                        let close =
                            xml[current.range()].rfind('>').unwrap() + current.range().start;
                        edits.push((close..close, format!(" {key}=\"{}\"", escape(value))));
                    }
                    _ => {}
                }
            }
        } else {
            edits.push((current.range(), String::new()));
        }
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
    fn disabling_duokan_restores_the_original_identifier_and_font() {
        let original = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book">original-id</dc:identifier><meta name="duokan-body-font" content="CUSTOM"/></metadata><manifest/><spine/></package>"#;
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
