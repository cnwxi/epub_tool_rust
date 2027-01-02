//! Preserve bibliographic data across reflow, without copying old resource references.
use super::{escape, Book};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, HashMap};

const DC: &str = "http://purl.org/dc/elements/1.1/";
const OPF: &str = "http://www.idpf.org/2007/opf";

fn value<'a>(node: Node<'a, '_>) -> &'a str {
    node.text().unwrap_or_default().trim()
}

fn isbn_value(text: &str, explicit: bool) -> Option<&str> {
    for prefix in ["urn:isbn:", "isbn:"] {
        if text
            .get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
        {
            return Some(text[prefix.len()..].trim()).filter(|s| !s.is_empty());
        }
    }
    if explicit {
        return Some(text).filter(|s| !s.is_empty());
    }
    let digits: String = text.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    let numeric = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let isbn10 = digits.len() == 10
        && digits.is_ascii()
        && numeric(&digits[..9])
        && (numeric(&digits[9..]) || digits.ends_with(['x', 'X']));
    let isbn13 = digits.len() == 13
        && (digits.starts_with("978") || digits.starts_with("979"))
        && numeric(&digits);
    (isbn10 || isbn13).then_some(text)
}

fn identifier_scheme<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute((OPF, "scheme"))
        .or_else(|| node.attribute("scheme"))
}

fn isbn<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    let scheme = identifier_scheme(node)
        .map(|code| (code, None))
        .or_else(|| {
            let id = node.attribute("id")?;
            node.parent()?
                .children()
                .find(|n| {
                    n.has_tag_name("meta")
                        && n.attribute("property") == Some("identifier-type")
                        && n.attribute("refines").and_then(|s| s.strip_prefix('#')) == Some(id)
                })
                .map(|kind| (value(kind), kind.attribute("scheme")))
        });
    if let Some((code, list)) = scheme {
        // Local code lists can assign a different meaning to 02 or 15.
        let numeric_isbn =
            matches!(list, None | Some("onix:codelist5")) && matches!(code, "02" | "15");
        return (code.eq_ignore_ascii_case("isbn") || numeric_isbn)
            .then(|| isbn_value(value(node), true))
            .flatten();
    }
    isbn_value(value(node), false)
}

// EPUB 2 can distinguish several events. Only publication belongs in EPUB 3 dc:date.
fn publication_date<'a, 'input>(meta: Node<'a, 'input>) -> Option<Node<'a, 'input>> {
    let mut unqualified = None;
    for date in meta
        .children()
        .filter(|n| n.has_tag_name("date") && !value(*n).is_empty())
    {
        let event = date
            .attribute((OPF, "event"))
            .or_else(|| date.attribute("event"))
            .unwrap_or_default()
            .trim();
        if event.eq_ignore_ascii_case("publication") {
            return Some(date);
        }
        if event.is_empty() && unqualified.is_none() {
            unqualified = Some(date);
        }
    }
    unqualified
}

fn fields(meta: Node<'_, '_>) -> Book {
    let values = |name: &str| {
        meta.children()
            .filter(|n| n.has_tag_name(name))
            .map(value)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    Book {
        title: values("title").join(", "),
        author: values("creator").join("; "),
        description: values("description").join(", "),
        publisher: values("publisher").join(", "),
        date: publication_date(meta).map(value).unwrap_or_default().into(),
        tags: values("subject").join(", "),
        languages: values("language"),
        isbn: meta
            .children()
            .filter(|n| n.has_tag_name("identifier"))
            .find_map(isbn)
            .unwrap_or_default()
            .into(),
        ..Default::default()
    }
}

pub(super) fn read(opf: &Document<'_>) -> Book {
    let root = opf.root_element();
    let Some(meta) = root.children().find(|n| n.has_tag_name("metadata")) else {
        return Book::default();
    };
    let mut book = fields(meta);
    // Store only book-level fields in the draft, even for a very large manifest.
    let primary = root.attribute("unique-identifier");
    let Metadata { xml, prefix, .. } = render(meta, primary, &book, &book);
    book.metadata_xml = format!(r#"<metadata xmlns:dc="{DC}"{prefix}>{xml}</metadata>"#);
    book
}

pub(super) struct Metadata {
    pub uid: String,
    pub xml: String,
    pub prefix: String,
}

pub(super) fn write(book: &Book, now: chrono::DateTime<chrono::Utc>) -> Result<Metadata, String> {
    let snapshot = if book.metadata_xml.is_empty() {
        "<metadata/>"
    } else {
        &book.metadata_xml
    };
    let doc = Document::parse(snapshot).map_err(|e| format!("无法读取简排书目：{e}"))?;
    let meta = doc.root_element();
    let Metadata {
        mut uid,
        mut xml,
        prefix,
    } = render(meta, Some("uid"), &fields(meta), book);
    let new_isbn = isbn_value(book.isbn.trim(), true);
    if uid.is_empty() {
        uid = new_isbn
            .map(|v| format!("urn:isbn:{}", escape(v)))
            .unwrap_or_else(|| {
                format!(
                    "urn:epub-tool:{}",
                    now.timestamp_nanos_opt().unwrap_or_default()
                )
            });
        xml += &format!(r#"<dc:identifier id="uid">{uid}</dc:identifier>"#);
    }
    xml += &format!(
        r#"<meta property="dcterms:modified">{}</meta>"#,
        now.format("%Y-%m-%dT%H:%M:%SZ")
    );
    Ok(Metadata { uid, xml, prefix })
}

// Reassign IDs in a separate namespace from the generated manifest. Retain
// refinements only when their original targets survive the edit.
fn render(meta: Node<'_, '_>, primary: Option<&str>, old: &Book, book: &Book) -> Metadata {
    let mut xml = String::new();
    let mut ids = HashMap::new();
    let mut uid = String::new();
    let nodes = || meta.children().filter(Node::is_element);
    let identifiers = || nodes().filter(|n| n.has_tag_name("identifier") && !value(*n).is_empty());
    let changed_isbn = old.isbn != book.isbn;
    let keep_id = |n: &Node<'_, '_>| !changed_isbn || isbn(*n).is_none();
    let unique = identifiers()
        .filter(keep_id)
        .find(|n| primary.is_some() && n.attribute("id") == primary)
        .or_else(|| identifiers().find(keep_id));
    let date = publication_date(meta);
    // Resolve the collection tree before writing so forward references work.
    // Only descendants of a book-level collection can survive.
    let mut collections = HashMap::new();
    let mut children = HashMap::<_, Vec<_>>::new();
    let mut pending = Vec::new();
    for (i, node) in nodes().enumerate().filter(|(_, n)| {
        n.has_tag_name("meta")
            && n.attribute("property") == Some("belongs-to-collection")
            && !value(*n).is_empty()
    }) {
        match node.attribute("refines") {
            None => pending.push((i, node)),
            Some(target) => {
                if let Some(parent) = target.strip_prefix('#') {
                    children.entry(parent).or_default().push((i, node));
                }
            }
        }
    }
    while let Some((i, node)) = pending.pop() {
        if let Some(id) = node.attribute("id") {
            collections.insert(id, format!("bib{i}"));
            if let Some(nested) = children.remove(id) {
                pending.extend(nested);
            }
        }
    }
    let edits = [
        ("title", &old.title, &book.title),
        ("creator", &old.author, &book.author),
        ("description", &old.description, &book.description),
        ("publisher", &old.publisher, &book.publisher),
        ("date", &old.date, &book.date),
        ("subject", &old.tags, &book.tags),
    ];
    for (i, n) in nodes().enumerate() {
        let name = n.tag_name().name();
        let text = value(n);
        if name == "meta" {
            if let (Some(key @ ("calibre:series" | "calibre:series_index")), Some(content)) =
                (n.attribute("name"), n.attribute("content"))
            {
                xml += &format!(r#"<meta name="{key}" content="{}"/>"#, escape(content));
            }
            if n.attribute("property") != Some("belongs-to-collection") {
                continue;
            }
        } else if !matches!(
            name,
            "identifier" | "contributor" | "rights" | "source" | "relation" | "coverage" | "type"
        ) && !edits
            .iter()
            .any(|(key, before, after)| name == *key && before == after)
        {
            continue;
        }
        if name == "date" && Some(n) != date {
            continue;
        }
        if text.is_empty() || (name == "identifier" && !keep_id(&n)) {
            continue;
        }
        let mut attrs = String::new();
        if name == "meta" {
            if let Some(target) = n.attribute("refines") {
                let Some(parent) = target.strip_prefix('#').and_then(|id| collections.get(id))
                else {
                    continue;
                };
                attrs += &format!(r##" refines="#{parent}""##);
            }
        }
        let id = if Some(n) == unique {
            uid = escape(text);
            "uid".to_owned()
        } else {
            format!("bib{i}")
        };
        let role = n.attribute((OPF, "role"));
        let sort = n.attribute((OPF, "file-as"));
        let scheme = identifier_scheme(n).filter(|_| name == "identifier");
        if let Some(source) = n.attribute("id") {
            ids.insert(source, id.clone());
        }
        if Some(n) == unique
            || n.has_attribute("id")
            || role.is_some()
            || sort.is_some()
            || scheme.is_some()
        {
            attrs += &format!(r#" id="{id}""#);
        }
        if let Some(lang) = n.attribute(("http://www.w3.org/XML/1998/namespace", "lang")) {
            attrs += &format!(r#" xml:lang="{}""#, escape(lang));
        }
        if name == "meta" {
            xml += &format!(
                r#"<meta property="belongs-to-collection"{attrs}>{}</meta>"#,
                escape(text)
            );
        } else {
            xml += &format!("<dc:{name}{attrs}>{}</dc:{name}>", escape(text));
        }
        for (property, v, scheme) in [
            ("role", role, r#" scheme="marc:relators""#),
            ("file-as", sort, ""),
            ("identifier-type", scheme, ""),
        ] {
            if let Some(v) = v {
                xml += &format!(
                    r##"<meta refines="#{id}" property="{property}"{scheme}>{}</meta>"##,
                    escape(v)
                );
            }
        }
    }
    // The draft root carries the same prefix mappings as the source package.
    let mut tokens = meta
        .document()
        .root_element()
        .attribute("prefix")
        .unwrap_or_default()
        .split_ascii_whitespace();
    let mut declared = HashMap::new();
    while let (Some(key), Some(uri)) = (tokens.next(), tokens.next()) {
        if let Some(key) = key.strip_suffix(':') {
            declared.insert(key, uri);
        }
    }
    let mut used = BTreeMap::new();
    let mut resolve_scheme = |scheme: &str| {
        let Some((key, _)) = scheme.split_once(':') else {
            return true;
        };
        if let Some((key, uri)) = declared.get_key_value(key) {
            used.insert(*key, *uri);
            return true;
        }
        matches!(
            key,
            "a11y" | "dcterms" | "marc" | "media" | "onix" | "rendition" | "schema" | "xsd"
        )
    };
    for n in nodes().filter(|n| n.has_tag_name("meta")) {
        let Some(target) = n
            .attribute("refines")
            .and_then(|s| s.strip_prefix('#'))
            .and_then(|k| ids.get(k))
        else {
            continue;
        };
        let Some(
            prop @ ("role" | "file-as" | "collection-type" | "group-position" | "identifier-type"
            | "title-type" | "display-seq" | "alternate-script" | "authority" | "term"),
        ) = n.attribute("property")
        else {
            continue;
        };
        xml += &format!(r##"<meta refines="#{target}" property="{prop}""##);
        for (key, v) in [
            (
                "scheme",
                n.attribute("scheme").filter(|s| resolve_scheme(s)),
            ),
            (
                "xml:lang",
                n.attribute(("http://www.w3.org/XML/1998/namespace", "lang")),
            ),
        ] {
            if let Some(v) = v {
                xml += &format!(r#" {key}="{}""#, escape(v));
            }
        }
        xml += &format!(">{}</meta>", escape(value(n)));
    }
    if changed_isbn && !uid.is_empty() {
        if let Some(v) = isbn_value(book.isbn.trim(), true) {
            xml += &format!("<dc:identifier>urn:isbn:{}</dc:identifier>", escape(v));
        }
    }
    for (name, before, after) in edits {
        if before != after {
            append_field(&mut xml, name, after);
        }
    }
    let prefix = if used.is_empty() {
        String::new()
    } else {
        let mappings = used
            .into_iter()
            .map(|(key, uri)| format!("{key}: {uri}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!(r#" prefix="{}""#, escape(&mappings))
    };
    Metadata { uid, xml, prefix }
}

fn append_field(xml: &mut String, name: &str, text: &str) {
    let split = |c| match name {
        "creator" => matches!(c, ';' | '；' | '\n'),
        "subject" => matches!(c, ',' | '，'),
        _ => false,
    };
    for part in text.split(split).map(str::trim).filter(|s| !s.is_empty()) {
        *xml += &format!("<dc:{name}>{}</dc:{name}>", escape(part));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_falls_back_to_first_unqualified_date_and_ignores_other_events() {
        for (dates, expected) in [
            (r#"<date event="creation">1990</date>"#, ""),
            ("<date>2001</date><date>2002</date>", "2001"),
        ] {
            let source = format!("<package><metadata>{dates}</metadata></package>");
            let book = read(&Document::parse(&source).unwrap());
            assert_eq!(book.date, expected);
            let output = write(&book, chrono::Utc::now()).unwrap();
            assert_eq!(
                output.xml.matches("<dc:date").count(),
                usize::from(!expected.is_empty())
            );
        }
    }

    #[test]
    fn isbn_forms_and_other_numeric_identifiers() {
        for (attrs, text, expected) in [
            ("", "URN:ISBN:9787302000002", "9787302000002"),
            ("", "9787302000002", "9787302000002"),
            ("", "0-8044-2957-X", "0-8044-2957-X"),
            (r#"opf:scheme="ISBN""#, "12345", "12345"),
            (r#"opf:scheme="local""#, "1234567890", ""),
            ("", "20270102", ""),
        ] {
            let xml = format!(
                r#"<package xmlns:opf="{OPF}" unique-identifier="source"><metadata><identifier id="source" {attrs}>{text}</identifier></metadata></package>"#
            );
            let book = read(&Document::parse(&xml).unwrap());
            assert_eq!(book.isbn, expected);
            let Metadata {
                uid, xml: exported, ..
            } = write(&book, chrono::Utc::now()).unwrap();
            assert_eq!(uid, text);
            let output = format!(
                r#"<package unique-identifier="uid"><metadata xmlns:dc="{DC}">{exported}</metadata></package>"#
            );
            assert_eq!(read(&Document::parse(&output).unwrap()).isbn, expected);
        }
    }

    #[test]
    fn custom_identifier_codes_survive_isbn_edits() {
        for (local, onix) in [("15", "02"), ("02", "15")] {
            let source = format!(
                r##"<package prefix="custom: https://example.org/" unique-identifier="main"><metadata>
                <identifier id="main">local-123</identifier>
                <meta refines="#main" property="identifier-type" scheme="custom:codes">{local}</meta>
                <identifier id="isbn">old</identifier>
                <meta refines="#isbn" property="identifier-type" scheme="onix:codelist5">{onix}</meta>
            </metadata></package>"##
            );
            let mut book = read(&Document::parse(&source).unwrap());
            assert_eq!(book.isbn, "old");
            for replacement in ["new", ""] {
                book.isbn = replacement.into();
                let out = write(&book, chrono::Utc::now()).unwrap();
                assert_eq!(out.uid, "local-123");
                assert!(out.xml.contains(
                    r##"refines="#uid" property="identifier-type" scheme="custom:codes""##
                ));
                assert!(!out.xml.contains("old"));
                assert_eq!(out.xml.contains("urn:isbn:new"), !replacement.is_empty());
            }
        }
    }

    #[test]
    fn nested_collections_keep_forward_references_and_positions() {
        let source = r##"<package><metadata>
            <meta property="group-position" refines="#child">3</meta>
            <meta property="belongs-to-collection" id="child" refines="#parent">子系列</meta>
            <meta property="belongs-to-collection" id="parent">系列</meta>
            <meta property="belongs-to-collection" refines="#missing">孤立</meta>
            <meta property="belongs-to-collection" id="loop" refines="#loop">循环</meta>
        </metadata></package>"##;
        let book = read(&Document::parse(source).unwrap());
        let out = write(&book, chrono::Utc::now()).unwrap();
        let xml = format!(r#"<metadata xmlns:dc="{DC}">{}</metadata>"#, out.xml);
        let doc = Document::parse(&xml).unwrap();
        let find = |text| {
            doc.descendants()
                .find(|n| n.is_element() && n.text() == Some(text))
                .unwrap()
        };
        for (child, parent) in [("3", "子系列"), ("子系列", "系列")] {
            assert_eq!(
                find(child).attribute("refines").unwrap().strip_prefix('#'),
                find(parent).attribute("id")
            );
        }
        assert!(!xml.contains("孤立") && !xml.contains("循环"));
    }

    #[test]
    fn editing_or_clearing_the_only_identifier_updates_the_uid() {
        let mut book = read(&Document::parse(r#"<package unique-identifier="old"><metadata><identifier id="old">9787302000002</identifier></metadata></package>"#).unwrap());
        book.isbn = "9787302000003".into();
        let Metadata { uid, xml, .. } = write(&book, chrono::Utc::now()).unwrap();
        assert_eq!(uid, "urn:isbn:9787302000003");
        assert!(!xml.contains("9787302000002"));
        book.isbn.clear();
        let Metadata { uid, xml, .. } = write(&book, chrono::Utc::now()).unwrap();
        assert!(uid.starts_with("urn:epub-tool:"));
        assert!(!xml.contains("9787302000002"));
    }
}
