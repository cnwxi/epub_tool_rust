use crate::{
    backend::epub::{workspace::resolve_reference, EpubWorkspace},
    encoding::{decode_epub_text, TextKind},
    typeset::*,
};
use dom_query::Document;
use regex::Regex;
use std::{collections::HashMap, fs, path::Path};

fn split(text: &str, pattern: &str) -> Result<Vec<Chapter>, String> {
    const DEFAULT_PATTERN: &str = r"^(?:第[零〇一二三四五六七八九十百千万两0-9０-９]+[章回卷节部篇集]|序章|楔子|尾声|后记|番外|[0-9]{1,4}[、. ：:])";
    let re = Regex::new(if pattern.is_empty() {
        DEFAULT_PATTERN
    } else {
        pattern
    })
    .map_err(|e| format!("章节正则错误：{e}"))?;
    let mut chapters = vec![];
    let mut current = Chapter::default();
    for line in text
        .replace('\r', "\n")
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if re.is_match(line) {
            if !current.title.is_empty() {
                chapters.push(std::mem::take(&mut current));
            }
            current.title = line.into();
        } else {
            if current.title.is_empty() {
                current.title = "正文".into();
            }
            if !current.text.is_empty() {
                current.text.push('\n');
            }
            current.text.push_str(line);
        }
    }
    if !current.title.is_empty() {
        chapters.push(current);
    }
    Ok(chapters)
}

fn document(ws: &EpubWorkspace, path: &str) -> Result<Document, String> {
    let html = decode_epub_text(&ws.read_member(path)?, TextKind::Html, path)?;
    let doc = Document::from(html);
    doc.select("script,style").remove();
    Ok(doc)
}

fn epub(path: &Path) -> Result<Book, String> {
    let ws = EpubWorkspace::load(path, None, |_| {})?;
    let xml = decode_epub_text(&ws.read_member(&ws.opf_path)?, TextKind::Xml, &ws.opf_path)?;
    let opf = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let meta = |name: &str| {
        opf.descendants()
            .filter(|n| n.tag_name().name() == name)
            .filter_map(|n| n.text())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut book = Book {
        title: meta("title"),
        author: meta("creator"),
        description: meta("description"),
        date: meta("date"),
        publisher: meta("publisher"),
        tags: meta("subject"),
        isbn: opf
            .descendants()
            .filter(|n| n.has_tag_name("identifier"))
            .filter_map(|n| n.text())
            .find_map(|v| v.strip_prefix("urn:isbn:"))
            .unwrap_or_default()
            .into(),
        ..Default::default()
    };
    let mut items = HashMap::new();
    let mut nav = None;
    let mut ncx = None;
    for item in opf.descendants().filter(|n| n.has_tag_name("item")) {
        let Some(href) =
            resolve_reference(&ws.opf_path, item.attribute("href").unwrap_or_default())?
        else {
            continue;
        };
        if item
            .attribute("properties")
            .unwrap_or_default()
            .split_whitespace()
            .any(|x| x == "nav")
        {
            nav = Some(href.clone());
        }
        if item.attribute("media-type") == Some("application/x-dtbncx+xml") {
            ncx = Some(href.clone());
        }
        items.insert(item.attribute("id").unwrap_or_default(), href);
    }
    let mut labels = HashMap::new();
    let mut link = |base: &str, href: &str, title: String| -> Result<(), String> {
        if let Some(file) = resolve_reference(base, href)? {
            let anchor = href.split_once('#').map_or("", |(_, id)| id);
            labels.insert(
                (
                    file,
                    percent_encoding::percent_decode_str(anchor)
                        .decode_utf8_lossy()
                        .into_owned(),
                ),
                title.trim().to_owned(),
            );
        }
        Ok(())
    };
    if let Some(file) = ncx {
        let xml = decode_epub_text(&ws.read_member(&file)?, TextKind::Xml, &file)?;
        if let Ok(tree) = roxmltree::Document::parse(&xml) {
            for point in tree.descendants().filter(|n| n.has_tag_name("navPoint")) {
                if let Some(src) = point
                    .children()
                    .find(|n| n.has_tag_name("content"))
                    .and_then(|n| n.attribute("src"))
                {
                    let title = point
                        .descendants()
                        .find(|n| n.has_tag_name("text"))
                        .and_then(|n| n.text())
                        .unwrap_or_default();
                    link(&file, src, title.into())?;
                }
            }
        }
    }
    if let Some(file) = &nav {
        let doc = document(&ws, file)?;
        let toc = doc
            .select("nav")
            .nodes()
            .iter()
            .find(|n| {
                n.attr_or("epub:type", "")
                    .split_whitespace()
                    .any(|s| s == "toc")
            })
            .copied();
        for a in doc.select("nav a[href]").nodes() {
            if toc.is_some_and(|root| !a.ancestors_it(None).any(|n| n.id == root.id)) {
                continue;
            }
            link(file, &a.attr_or("href", ""), a.text().to_string())?;
        }
    }
    for item in opf.descendants().filter(|n| n.has_tag_name("itemref")) {
        let file = items
            .get(item.attribute("idref").unwrap_or_default())
            .ok_or("书脊引用缺失")?;
        if Some(file) == nav.as_ref() {
            continue;
        }
        let doc = document(&ws, file)?;
        let mut title = labels
            .get(&(file.clone(), String::new()))
            .cloned()
            .unwrap_or_else(|| doc.select_single("h1,h2,h3").text().trim().to_string());
        let mut text = String::new();
        let finish = |book: &mut Book, title: &str, text: &str| {
            let text = text.trim();
            if text.is_empty() {
                return;
            }
            let title = if title.is_empty() {
                format!("第{}章", book.chapters.len() + 1)
            } else {
                title.into()
            };
            let body = text
                .strip_prefix(&title)
                .filter(|rest| rest.starts_with('\n') || rest.is_empty())
                .unwrap_or(text);
            book.chapters.push(Chapter {
                title,
                text: body.trim().into(),
                volume: String::new(),
            });
        };
        for root in doc.select("body").nodes() {
            for n in root.descendants_it() {
                if let Some(id) = n.attr("id") {
                    if let Some(label) = labels.get(&(file.clone(), id.to_string())) {
                        finish(&mut book, &title, &text);
                        text.clear();
                        title.clone_from(label);
                    }
                }
                if n.is_text() {
                    text.push_str(&n.text());
                } else if matches!(
                    n.node_name().as_deref(),
                    Some("p" | "div" | "br" | "li" | "h1" | "h2" | "h3" | "section" | "blockquote")
                ) {
                    text.push('\n');
                }
            }
        }
        finish(&mut book, &title, &text);
    }
    Ok(book)
}

pub fn read_book(req: ReadBookRequest) -> Result<Book, String> {
    let path = Path::new(&req.path);
    let mut book = if let Some(book) = req.book {
        book
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
    {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let text = decode_epub_text(&bytes, TextKind::Html, &req.path).or_else(|_| {
            encoding_rs::GB18030
                .decode_without_bom_handling_and_without_replacement(&bytes)
                .map(|s| s.into_owned())
                .ok_or("无法识别 TXT 编码")
        })?;
        Book {
            chapters: split(&text, &req.pattern)?,
            ..Default::default()
        }
    } else {
        epub(path)?
    };
    if book.title.is_empty() {
        book.title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    match req.action.as_str() {
        "replace" | "scan" => {
            if req.find.is_empty() {
                return Err("请输入查找内容".into());
            }
            let re = Regex::new(&if req.regex {
                req.find
            } else {
                regex::escape(&req.find)
            })
            .map_err(|e| e.to_string())?;
            if req.action == "scan" {
                for c in &mut book.chapters {
                    c.text = c
                        .text
                        .lines()
                        .filter(|line| re.is_match(line))
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                book.chapters.retain(|c| !c.text.is_empty());
                return Ok(book);
            }
            for c in &mut book.chapters {
                for s in [&mut c.title, &mut c.text] {
                    *s = if req.regex {
                        re.replace_all(s, &req.replacement).into_owned()
                    } else {
                        re.replace_all(s, regex::NoExpand(&req.replacement))
                            .into_owned()
                    };
                }
            }
        }
        "merge" => {
            let mut merged: Vec<Chapter> = vec![];
            for c in book.chapters {
                if let Some(prev) = merged
                    .last_mut()
                    .filter(|p| p.volume == c.volume && p.title == c.title)
                {
                    prev.text.push('\n');
                    prev.text.push_str(&c.text);
                } else {
                    merged.push(c)
                }
            }
            book.chapters = merged;
        }
        "normalize" => {
            let re = Regex::new(r"^([0-9]{1,4})[、,，.：: ]+").unwrap();
            for c in &mut book.chapters {
                c.title = re
                    .replace(&c.title, |m: &regex::Captures| {
                        format!("第{}章 ", chinese_number(&m[1]))
                    })
                    .trim()
                    .into();
            }
        }
        "split" => {
            let text = book
                .chapters
                .iter()
                .map(|c| format!("{}\n{}", c.title, c.text))
                .collect::<Vec<_>>()
                .join("\n");
            book.chapters = split(&text, &req.pattern)?;
        }
        _ => {}
    }
    if book.chapters.is_empty() {
        return Err("未找到可精排的正文".into());
    }
    Ok(book)
}

fn chinese_number(value: &str) -> String {
    let mut result = String::new();
    let mut zero = false;
    for (i, d) in value.bytes().enumerate() {
        let place = value.len() - 1 - i;
        if d == b'0' {
            zero = !result.is_empty();
            continue;
        }
        if zero {
            result.push('零');
            zero = false
        }
        if !(place == 1 && d == b'1' && result.is_empty()) {
            result.push(
                "零一二三四五六七八九"
                    .chars()
                    .nth((d - b'0') as usize)
                    .unwrap(),
            );
        }
        result.push_str(["", "十", "百", "千"][place]);
    }
    if result.is_empty() {
        "零".into()
    } else {
        result
    }
}
