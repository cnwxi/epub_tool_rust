use super::media::{plate, MARKER};
use crate::{
    backend::epub::{
        cover::{cover_member, guide_cover, image_href},
        workspace::{media_type_for, resolve_reference},
        EpubWorkspace,
    },
    encoding::{decode_epub_text, TextKind},
    typeset::*,
};
use dom_query::Document;
use regex::Regex;
use std::{collections::HashMap, fs, path::Path};

const NUMBERED: &str = r"第\s*[零〇一二三四五六七八九十百千万两兩0-9０-９]+\s*[章回卷节節部篇集]";
fn chapter_regex(pattern: &str, strong: bool) -> Result<Regex, String> {
    let re = if pattern.is_empty() {
        let numeric = if strong {
            ""
        } else {
            r"|[0-9０-９]{1,4}[、.． ：:]"
        };
        Regex::new(&format!(
            r"^(?:{NUMBERED}|序章|楔子|尾声|尾聲|后记|後記|番外{numeric})"
        ))
    } else {
        Regex::new(pattern)
    }
    .map_err(|e| format!("章节正则错误：{e}"))?;
    Ok(re)
}

// Traditional paired headings may appear below a rule or share a line with prose.
fn paired_heading(line: &str) -> Option<(&str, &str)> {
    let mut words = line.split_whitespace();
    let left = words.next()?;
    let right = words.next()?;
    let width = left.chars().count();
    if !(5..=12).contains(&width)
        || right.chars().count() != width
        || !left
            .chars()
            .chain(right.chars())
            .all(|c| matches!(c, '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{323af}'))
    {
        return None;
    }
    let Some(first) = words.next() else {
        return Some((line, ""));
    };
    let end = line.len()
        - line
            .strip_prefix(left)?
            .trim_start()
            .strip_prefix(right)?
            .len();
    let tail = line[end..].trim_start();
    if first == "話"
        || first == "话"
        || first == "卻"
        || first == "却"
        || [
            "話說", "话说", "卻說", "却说", "且說", "且说", "原來", "原来",
        ]
        .iter()
        .any(|p| tail.starts_with(p))
    {
        return Some((&line[..end], tail));
    }
    None
}

#[derive(Default)]
struct Splitter {
    chapters: Vec<Chapter>,
    current: Chapter,
    pending_opener: bool,
}

impl Splitter {
    fn push(&mut self, line: &str, re: &Regex, auto: bool) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let Self {
            chapters,
            current,
            pending_opener,
        } = self;
        if std::mem::take(pending_opener) && line.starts_with(['說', '说']) {
            current.text.push_str(line);
            return;
        }
        if auto
            && current.title.ends_with('回')
            && current.text.len() <= 512
            && current
                .text
                .chars()
                .all(|c| c.is_whitespace() || matches!(c, '-' | '—' | '=' | '*'))
            && re
                .find(&current.title)
                .is_some_and(|m| m.end() == current.title.len())
            && !re.is_match(line)
        {
            if let Some((title, tail)) = paired_heading(line) {
                current.title.push('　');
                current.title.push_str(title);
                if !tail.is_empty() {
                    if !current.text.is_empty() {
                        current.text.push('\n');
                    }
                    current.text.push_str(tail);
                    *pending_opener = matches!(tail, "話" | "话" | "卻" | "却");
                }
                return;
            }
        }
        let heading = !MARKER.is_match(line)
            && re.find(line).is_some_and(|m| {
                if !auto {
                    return true;
                }
                let suffix = &line[m.end()..];
                let prose = suffix
                    .trim_start()
                    .starts_with(['中', '了', '的', '里', '裏', '时', '時'])
                    && suffix.contains(['。', '．', '，', '？', '！', '；']);
                let repeated = line == current.title.as_str()
                    && current
                        .text
                        .chars()
                        .all(|c| c.is_whitespace() || matches!(c, '-' | '—' | '=' | '*'));
                !prose && !repeated
            });
        if heading {
            if !current.title.is_empty() {
                chapters.push(std::mem::take(current));
            }
            if auto {
                if let Some(m) = re.find(line).filter(|m| m.as_str().ends_with('回')) {
                    if let Some((_, tail)) = paired_heading(line[m.end()..].trim_start()) {
                        current.title = line[..line.len() - tail.len()].trim_end().into();
                        current.text.push_str(tail);
                        *pending_opener = matches!(tail, "話" | "话" | "卻" | "却");
                        return;
                    }
                }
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
    fn finish(mut self) -> Vec<Chapter> {
        if !self.current.title.is_empty() {
            self.chapters.push(self.current);
        }
        self.chapters
    }
}

fn split_lines<'a>(
    lines: impl Iterator<Item = &'a str> + Clone,
    pattern: &str,
) -> Result<Vec<Chapter>, String> {
    let numbered = Regex::new(&format!("^{NUMBERED}")).unwrap();
    let strong = pattern.is_empty()
        && lines
            .clone()
            .filter(|l| numbered.is_match(l.trim()))
            .take(2)
            .count()
            == 2;
    let re = chapter_regex(pattern, strong)?;
    let mut splitter = Splitter::default();
    for line in lines {
        splitter.push(line, &re, pattern.is_empty());
    }
    Ok(splitter.finish())
}
#[cfg(test)]
fn split(text: &str, pattern: &str) -> Result<Vec<Chapter>, String> {
    split_lines(text.split(['\r', '\n']), pattern)
}

// Two bounded passes. The first validates the encoding and counts explicit headings.
// The second retains only the editable chapters, never a second full input buffer.
fn visit_lines(
    file: &mut fs::File,
    legacy: bool,
    mut visit: impl FnMut(usize, &str),
) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, Error, ErrorKind, Seek};
    file.rewind()?;
    let mut input = BufReader::with_capacity(65536, file);
    let head = input.fill_buf()?;
    let utf32 = match head {
        [255, 254, 0, 0, ..] => Some(true),
        [0, 0, 254, 255, ..] => Some(false),
        _ => None,
    };
    let enc = encoding_rs::Encoding::for_bom(head)
        .map(|(e, _)| e)
        .unwrap_or(if legacy {
            encoding_rs::GB18030
        } else {
            encoding_rs::UTF_8
        });
    let mut decoder = enc.new_decoder_with_bom_removal();
    let mut line = String::new();
    let mut position = 0;
    let mut cr = false;
    let mut consume = |chunk: &str| {
        for c in chunk.chars() {
            if c == '\r' || c == '\n' {
                if !(cr && c == '\n') {
                    visit(position, &line);
                    position += 1;
                    line.clear();
                }
            } else {
                line.push(c);
            }
            cr = c == '\r';
        }
    };
    let invalid = || Error::new(ErrorKind::InvalidData, "无法识别 TXT 编码");
    if let Some(little) = utf32 {
        use std::io::Read;
        input.consume(4);
        while !input.fill_buf()?.is_empty() {
            let mut word = [0; 4];
            input.read_exact(&mut word)?;
            let code = if little {
                u32::from_le_bytes(word)
            } else {
                u32::from_be_bytes(word)
            };
            consume(
                char::from_u32(code)
                    .ok_or_else(invalid)?
                    .encode_utf8(&mut [0; 4]),
            );
        }
    } else {
        let mut chunk = String::with_capacity(65536);
        loop {
            let data = input.fill_buf()?;
            let last = data.is_empty();
            chunk.clear();
            let (status, read) =
                decoder.decode_to_string_without_replacement(data, &mut chunk, last);
            if matches!(status, encoding_rs::DecoderResult::Malformed(..)) {
                return Err(invalid());
            }
            consume(&chunk);
            input.consume(read);
            if last && matches!(status, encoding_rs::DecoderResult::InputEmpty) {
                break;
            }
        }
    }
    if !line.is_empty() {
        visit(position, &line);
    }
    Ok(())
}

// A printed contents list can repeat every heading in the book. Keep the
// prefix as editable front matter only after seeing the numbering restart.
#[derive(Default)]
struct ContentsScan {
    active: bool,
    first: String,
    entries: usize,
    body_start: Option<usize>,
}

impl ContentsScan {
    fn observe(&mut self, i: usize, line: &str, numbered: &Regex) {
        if self.body_start.is_some() || line.is_empty() {
            return;
        }
        if matches!(
            line,
            "目录" | "目錄" | "目 录" | "目 錄" | "目　录" | "目　錄" | "回目"
        ) {
            self.active = true;
            return;
        }
        if !self.active {
            return;
        }
        let Some(prefix) = numbered.find(line).map(|m| m.as_str()) else {
            if !matches!(line, "正文" | "正文开始" | "正文開始")
                && !line.chars().all(|c| matches!(c, '-' | '—' | '=' | '*'))
            {
                self.active = false;
            }
            return;
        };
        if self.entries == 0 {
            self.first = prefix.chars().filter(|c| !c.is_whitespace()).collect();
        } else if prefix
            .chars()
            .filter(|c| !c.is_whitespace())
            .eq(self.first.chars())
        {
            if self.entries >= 3 {
                self.body_start = Some(i);
            }
            self.active = false;
            return;
        }
        self.entries += 1;
    }
}

fn text_book(path: &Path, pattern: &str) -> Result<Book, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let numbered = Regex::new(&format!("^{NUMBERED}")).unwrap();
    let mut inspect = |legacy| {
        let (mut count, mut start, mut end) = (0, None, None);
        let mut contents = ContentsScan::default();
        visit_lines(&mut file, legacy, |i, line| {
            let l = line.trim();
            if pattern.is_empty() {
                if l.starts_with("*** START OF THE PROJECT GUTENBERG EBOOK ") {
                    start = Some(i);
                    count = 0;
                    contents = ContentsScan::default();
                    return;
                }
                if start.is_some() && l.starts_with("*** END OF THE PROJECT GUTENBERG EBOOK ") {
                    end = Some(i);
                }
                if count < 2 && numbered.is_match(l) {
                    count += 1;
                }
                if end.is_none() && (contents.active || count == 0) {
                    contents.observe(i, l, &numbered);
                }
            }
        })?;
        Ok::<_, std::io::Error>((
            legacy,
            count,
            contents.body_start.map(|i| i - 1).or(start),
            end,
        ))
    };
    let (legacy, count, start, end) = inspect(false)
        .or_else(|e| {
            if e.kind() == std::io::ErrorKind::InvalidData {
                inspect(true)
            } else {
                Err(e)
            }
        })
        .map_err(|e| e.to_string())?;
    let re = chapter_regex(pattern, count >= 2)?;
    let mut splitter = Splitter::default();
    let mut book = Book::default();
    visit_lines(&mut file, legacy, |i, line| {
        let matter = if start.is_some_and(|j| i <= j) {
            Some(&mut book.front_matter)
        } else if end.is_some_and(|j| i >= j) {
            Some(&mut book.back_matter)
        } else {
            None
        };
        if let Some(dest) = matter {
            if !dest.is_empty() {
                dest.push('\n');
            }
            dest.push_str(line);
        } else {
            splitter.push(line, &re, pattern.is_empty());
        }
    })
    .map_err(|e| e.to_string())?;
    book.chapters = splitter.finish();
    Ok(book)
}

fn document(ws: &EpubWorkspace, path: &str) -> Result<Document, String> {
    let html = ws.with_member_bytes(path, |data| decode_epub_text(data, TextKind::Html, path))?;
    let doc = Document::from(html);
    doc.select("script,style").remove();
    Ok(doc)
}

struct Label {
    parent: bool,
    title: String,
    volume: String,
}

type Anchors = HashMap<String, Label>;
type Toc = HashMap<String, Anchors>;

fn anchor_label<'a>(node: &dom_query::NodeRef<'_>, labels: &'a Anchors) -> Option<&'a Label> {
    node.attr("id")
        .into_iter()
        .chain(node.attr("xml:id"))
        .chain(
            (node.node_name().as_deref() == Some("a"))
                .then(|| node.attr("name"))
                .flatten(),
        )
        .filter(|id| !id.is_empty())
        .find_map(|id| labels.get(id.as_ref()))
}

fn usable<'a>(doc: &Document, anchors: Option<&'a Anchors>) -> Option<&'a Anchors> {
    anchors.filter(|labels| {
        labels.contains_key("")
            || doc.select("body").nodes().iter().any(|root| {
                std::iter::once(*root)
                    .chain(root.descendants_it())
                    .any(|node| anchor_label(&node, labels).is_some())
            })
    })
}

fn heading_text(text: &str) -> String {
    text.trim()
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn add_label(
    toc: &mut Toc,
    base: &str,
    href: &str,
    title: &str,
    volume: String,
    parent: bool,
) -> Result<(), String> {
    let title = heading_text(title);
    if title.is_empty() {
        return Ok(());
    }
    let href = href.trim();
    let target = if href.starts_with('#') {
        Some(base.to_owned())
    } else {
        resolve_reference(base, href)?
    };
    if let Some(path) = target {
        let anchor = href.split_once('#').map_or("", |(_, id)| id);
        let id = percent_encoding::percent_decode_str(anchor)
            .decode_utf8_lossy()
            .into_owned();
        let labels = toc.entry(path).or_default();
        // A volume and its first chapter can share a target. Prefer the leaf.
        if labels.get(&id).is_none_or(|prev| {
            let depth = |path: &str| path.split(" › ").filter(|level| !level.is_empty()).count();
            depth(&volume) > depth(&prev.volume)
        }) {
            labels.insert(
                id,
                Label {
                    parent,
                    title,
                    volume,
                },
            );
        }
    }
    Ok(())
}

// Both NAV and NCX yield ancestors from the nearest parent outwards.
fn volume_path(labels: impl Iterator<Item = String>) -> String {
    let mut parts: Vec<_> = labels.filter(|v| !v.is_empty()).collect();
    parts.reverse();
    parts.join(" › ")
}

fn nav_labels(toc: &mut Toc, file: &str, doc: &Document) -> Result<(), String> {
    let navs = doc.select("nav");
    let root = navs
        .nodes()
        .iter()
        .find(|n| {
            n.attr_or("epub:type", "")
                .split_whitespace()
                .any(|s| s == "toc")
                || n.attr_or("role", "")
                    .split_whitespace()
                    .any(|s| s == "doc-toc")
        })
        .or_else(|| {
            navs.nodes()
                .iter()
                .find(|n| n.attr("epub:type").is_none() && n.attr("role").is_none())
        });
    let Some(root) = root else {
        return Ok(());
    };
    for a in root
        .descendants_it()
        .filter(|n| n.node_name().as_deref() == Some("a"))
    {
        let Some(href) = a.attr("href") else {
            continue;
        };
        let volume = volume_path(
            a.ancestors_it(None)
                .take_while(|n| n.id != root.id)
                .filter(|n| n.node_name().as_deref() == Some("li"))
                .skip(1)
                .filter_map(|n| {
                    n.children_it(false)
                        .find(|child| matches!(child.node_name().as_deref(), Some("a" | "span")))
                })
                .map(|n| n.text().trim().to_owned()),
        );
        let parent = a.parent().is_some_and(|li| {
            li.node_name().as_deref() == Some("li")
                && li
                    .children_it(false)
                    .any(|child| child.node_name().as_deref() == Some("ol"))
        });
        add_label(toc, file, &href, &a.text(), volume, parent)?;
    }
    Ok(())
}

fn ncx_labels(toc: &mut Toc, file: &str, xml: &str) -> Result<(), String> {
    // EPUB 2 NCX often declares the DAISY doctype. Keep custom entities
    // disabled and never resolve external resources.
    let options = roxmltree::ParsingOptions {
        allow_dtd: !xml.contains("<!ENTITY"),
        ..Default::default()
    };
    let Ok(tree) = roxmltree::Document::parse_with_options(xml, options) else {
        return Ok(());
    };
    let label = |point: roxmltree::Node<'_, '_>| {
        point
            .children()
            .find(|n| n.has_tag_name("navLabel"))
            .and_then(|n| n.children().find(|n| n.has_tag_name("text")))
            .map(|n| {
                n.descendants()
                    .filter(|n| n.is_text())
                    .filter_map(|n| n.text())
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
            .unwrap_or_default()
    };
    for point in tree.descendants().filter(|n| n.has_tag_name("navPoint")) {
        let Some(src) = point
            .children()
            .find(|n| n.has_tag_name("content"))
            .and_then(|n| n.attribute("src"))
        else {
            continue;
        };
        let volume = volume_path(
            point
                .ancestors()
                .skip(1)
                .filter(|n| n.has_tag_name("navPoint"))
                .map(label),
        );
        let parent = point.children().any(|n| n.has_tag_name("navPoint"));
        add_label(toc, file, src, &label(point), volume, parent)?;
    }
    Ok(())
}

// The TOC may use spaces where the printed heading uses line breaks.
// Only consume complete lines, never a matching prefix of a prose line.
fn strip_opening_title<'a>(mut text: &'a str, title: &str) -> Option<&'a str> {
    for ch in title.chars().filter(|ch| !ch.is_whitespace()) {
        text = text.trim_start().strip_prefix(ch)?;
    }
    let rest = text.trim_start_matches(|ch: char| ch != '\n' && ch.is_whitespace());
    (rest.is_empty() || rest.starts_with('\n')).then_some(rest)
}

#[derive(Default)]
struct ChapterReader {
    chapters: Vec<Chapter>,
    current: Chapter,
    in_toc: bool,
}

impl ChapterReader {
    fn finish(&mut self) {
        let mut chapter = std::mem::take(&mut self.current);
        let text = chapter.text.trim();
        if text.is_empty() {
            return;
        }
        if chapter.title.is_empty() {
            chapter.title = format!("第{}章", self.chapters.len() + 1);
        } else if let Some(rest) = strip_opening_title(text, &chapter.title) {
            chapter.text = rest.trim().into();
        } else if text.len() != chapter.text.len() {
            chapter.text = text.into();
        }
        self.chapters.push(chapter);
    }

    fn start(&mut self, label: &Label) {
        self.finish();
        self.current.toc_parent = label.parent;
        self.current.title.clone_from(&label.title);
        self.current.volume.clone_from(&label.volume);
        self.in_toc = true;
    }

    fn read(&mut self, doc: &Document, anchors: Option<&Anchors>) {
        if let Some(label) = anchors.and_then(|a| a.get("")) {
            self.start(label);
        } else if self.in_toc && anchors.is_none() {
            // A partial TOC can omit standalone chapters. Only a leading,
            // different heading counts here, never a heading later in a continuation.
            let heading = doc
                .select_single(
                    "body > h1:first-child, body > h2:first-child, body > h3:first-child",
                )
                .text();
            let title = heading_text(&heading);
            if !title.is_empty() && self.current.title != title {
                let volume = self.current.volume.clone();
                self.finish();
                self.current.title = title;
                self.current.volume = volume;
            }
        } else if !self.in_toc {
            // Without a TOC, join a heading-only page to its following prose.
            // A new heading or navigation target still starts a separate chapter.
            let continues_title = anchors.is_none()
                && !self.current.title.is_empty()
                && strip_opening_title(self.current.text.trim(), &self.current.title) == Some("")
                && doc
                    .select("body h1, body h2, body h3, body h4, body h5, body h6")
                    .length()
                    == 0;
            if !continues_title {
                self.finish();
            }
        }
        let mut newline = true;
        let mut pending_space = false;
        let mut pre_depth = 0;
        for root in doc.select("body").nodes() {
            // Visit both edges of blocks so text following a closing tag starts
            // a new paragraph even when it has no enclosing paragraph of its own.
            let mut stack = vec![(*root, false)];
            while let Some((n, closing)) = stack.pop() {
                if n.is_text() {
                    let text = n.text();
                    if pre_depth > 0 {
                        if newline && !self.current.text.is_empty() {
                            self.current.text.push('\n');
                        }
                        self.current.text.push_str(&text);
                        newline = false;
                        pending_space = false;
                        continue;
                    }
                    for ch in text.chars() {
                        if ch.is_ascii_whitespace() {
                            pending_space = true;
                            continue;
                        }
                        if newline {
                            if !self.current.text.is_empty() {
                                self.current.text.push('\n');
                            }
                        } else if pending_space {
                            self.current.text.push(' ');
                        }
                        self.current.text.push(ch);
                        pending_space = false;
                        newline = false;
                    }
                    continue;
                }
                let name = n.node_name();
                let heading = matches!(
                    name.as_deref(),
                    Some("h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                );
                if closing {
                    if name.as_deref() == Some("pre") {
                        pre_depth -= 1;
                    }
                    if heading && !self.in_toc && self.current.title.is_empty() {
                        self.current.title = heading_text(&n.text());
                    }
                    newline = true;
                    continue;
                }
                if let Some(label) = anchors.and_then(|labels| anchor_label(&n, labels)) {
                    if !self.in_toc
                        && self.current.title.is_empty()
                        && !self.current.text.is_empty()
                    {
                        self.current.title = "前言".into();
                    }
                    self.start(label);
                    newline = true;
                }
                if name.as_deref() == Some("pre") {
                    pre_depth += 1;
                }
                if heading
                    || matches!(
                        name.as_deref(),
                        Some(
                            "p" | "div"
                                | "br"
                                | "li"
                                | "pre"
                                | "aside"
                                | "section"
                                | "blockquote"
                                | "tr"
                                | "article"
                        )
                    )
                {
                    newline = true;
                    stack.push((n, true));
                }
                stack.extend(n.children_it(true).map(|child| (child, false)));
            }
        }
    }
}

fn epub(path: &Path, metadata_only: bool) -> Result<Book, String> {
    let ws = EpubWorkspace::open_for_typesetting(path)?;
    let xml = ws.read_opf_xml()?;
    if metadata_only {
        let mut book = crate::backend::metadata::parse_opf(xml)?;
        book.original_opf_xml = book.opf_xml.clone();
        return Ok(book);
    }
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
        languages: opf
            .descendants()
            .filter(|n| {
                n.has_tag_name("language") && n.parent().is_some_and(|p| p.has_tag_name("metadata"))
            })
            .filter_map(|n| n.text())
            .map(str::trim)
            .filter(|language| !language.is_empty())
            .map(str::to_owned)
            .collect(),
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
    let mut rasters = std::collections::HashSet::new();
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
        if super::media::raster(item.attribute("media-type").unwrap_or_default())
            || super::media::raster(media_type_for(&href))
        {
            rasters.insert(href.clone());
        }
        items.insert(item.attribute("id").unwrap_or_default(), href);
    }
    let mut toc = Toc::new();
    if let Some(file) = nav.as_ref().filter(|f| ws.contains_member(f)) {
        nav_labels(&mut toc, file, &document(&ws, file)?)?;
        toc.retain(|path, _| ws.contains_member(path));
    }
    let mut fallback = None;
    let spine_toc = opf
        .descendants()
        .find(|n| n.has_tag_name("spine"))
        .and_then(|n| n.attribute("toc"))
        .and_then(|id| items.get(id))
        .filter(|file| ws.contains_member(file))
        .or(ncx.as_ref())
        .filter(|file| ws.contains_member(file));
    let cover = cover_member(&ws, &opf).unwrap_or_default();
    let cover_page = guide_cover(&opf)
        .and_then(|node| node.attribute("href"))
        .and_then(|href| resolve_reference(&ws.opf_path, href).ok().flatten());
    let mut reader = ChapterReader::default();
    for item in opf.descendants().filter(|n| n.has_tag_name("itemref")) {
        let file = items
            .get(item.attribute("idref").unwrap_or_default())
            .ok_or("书脊引用缺失")?;
        let direct = rasters.contains(file);
        let doc = if direct {
            Document::from("<body><img/></body>")
        } else {
            document(&ws, file)?
        };
        doc.select("svg:has(image) title, svg:has(image) desc")
            .remove();
        // A navigation document can itself contain chapters and local targets.
        // Remove navigation before checking which anchors still exist.
        let navigation = doc.select("nav");
        let had_nav = navigation.length() > 0;
        navigation.remove();
        doc.select("body script, body style").remove();
        let images = doc.select("body img, body image");
        let has_images = images.length() > 0;
        let standalone = (had_nav || has_images) && doc.select("body").text().trim().is_empty();
        let mut plates = Vec::new();
        if standalone {
            for node in images.nodes() {
                let member = if direct {
                    file.clone()
                } else {
                    let Some(href) = image_href(node) else {
                        continue;
                    };
                    let Some(member) = resolve_reference(file, &href)? else {
                        continue;
                    };
                    member
                };
                if !rasters.contains(&member) && !super::media::raster(media_type_for(&member)) {
                    continue;
                }
                if cover.as_ref() == Some(&member)
                    && (cover_page.as_ref() == Some(file)
                        || file
                            .rsplit('/')
                            .next()
                            .unwrap_or_default()
                            .to_ascii_lowercase()
                            .starts_with("cover.")
                        || doc.select("[epub\\:type~=cover]").length() > 0
                        || images.length() == 1
                            && reader.chapters.is_empty()
                            && reader.current.text.is_empty())
                {
                    continue;
                }
                let (key, ..) = ws.source_image(&member)?;
                plates.push(format!("{{{{图页:{key}}}}}"));
            }
            if plates.is_empty() {
                continue;
            }
        }
        let matter = doc.select_single("body > section.book-matter:only-child");
        if let Some(kind) = matter.attr("epub:type").filter(|_| !standalone) {
            let dest = match kind.as_ref() {
                "frontmatter" => Some(&mut book.front_matter),
                "backmatter" => Some(&mut book.back_matter),
                _ => None,
            };
            if let Some(dest) = dest {
                *dest = matter
                    .select("p")
                    .nodes()
                    .iter()
                    .map(|n| n.text().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                continue;
            }
        }
        // Prefer a valid NAV per spine item. Never merge two sets of anchors
        // for the same document, as they can split a chapter twice.
        let mut labels = usable(&doc, toc.get(file));
        if labels.is_none() {
            if let Some(ncx_file) = spine_toc {
                if fallback.is_none() {
                    let mut secondary = Toc::new();
                    let xml = ws.with_member_bytes(ncx_file, |data| {
                        decode_epub_text(data, TextKind::Xml, ncx_file)
                    })?;
                    ncx_labels(&mut secondary, ncx_file, &xml)?;
                    fallback = Some(secondary);
                }
                labels = usable(&doc, fallback.as_ref().and_then(|map| map.get(file)));
            }
        }
        if standalone {
            let volume = reader.current.volume.clone();
            reader.finish();
            let label = labels.and_then(|a| {
                a.get("").or_else(|| {
                    doc.select("body")
                        .nodes()
                        .iter()
                        .flat_map(|n| n.descendants_it())
                        .find_map(|node| anchor_label(&node, a))
                })
            });
            reader.chapters.push(Chapter {
                title: label.map_or_else(|| "插图".into(), |l| l.title.clone()),
                text: plates.join("\n"),
                volume: label.map_or_else(|| volume.clone(), |l| l.volume.clone()),
                toc_parent: label.is_some_and(|l| l.parent),
            });
            reader.current.volume = volume;
        } else {
            reader.read(&doc, labels);
        }
    }
    reader.finish();
    book.chapters = reader.chapters;
    Ok(book)
}

pub fn read_book(req: ReadBookRequest) -> Result<Book, String> {
    let path = Path::new(&req.path);
    if matches!(req.action.as_str(), "parse_opf" | "preview_opf") {
        let book = req.book.ok_or("缺少 OPF 编辑内容")?;
        if req.action == "parse_opf" {
            let mut parsed = crate::backend::metadata::parse_opf(book.opf_xml)?;
            parsed.original_opf_xml = book.original_opf_xml;
            return Ok(parsed);
        }
        let opf_xml = crate::backend::metadata::preview(&book, &book.opf_xml)?;
        return crate::backend::metadata::parse_opf(opf_xml);
    }
    if req.action == "metadata" {
        return epub(path, true);
    }
    let mut book = if let Some(book) = req.book {
        book
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
    {
        text_book(path, &req.pattern)?
    } else {
        epub(path, false)?
    };
    if book.title.is_empty() {
        book.title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
    }
    match req.action.as_str() {
        "replace" | "scan" | "clean_ads" => {
            if req.find.is_empty() {
                return Err("请输入查找内容".into());
            }
            let re = Regex::new(&if req.regex {
                req.find
            } else {
                regex::escape(&req.find)
            })
            .map_err(|e| e.to_string())?;
            if req.action == "scan" || req.action == "clean_ads" {
                let scan = req.action == "scan";
                if !scan && re.is_match("") {
                    return Err("广告规则不能匹配空字符串".into());
                }
                for c in &mut book.chapters {
                    c.text = c
                        .text
                        .lines()
                        .filter(|line| (re.is_match(line) && !MARKER.is_match(line)) == scan)
                        .collect::<Vec<_>>()
                        .join("\n");
                }
                if scan {
                    book.chapters.retain(|c| !c.text.is_empty());
                }
                return Ok(book);
            }
            // A pure image page contains no editable prose. Keep its keys intact
            // even for patterns matching digits or empty strings.
            for c in &mut book.chapters {
                let body = (!plate(&c.text)).then_some(&mut c.text);
                for text in std::iter::once(&mut c.title).chain(body) {
                    let updated = if req.regex {
                        re.replace_all(text, &req.replacement)
                    } else {
                        re.replace_all(text, regex::NoExpand(&req.replacement))
                    };
                    if let std::borrow::Cow::Owned(value) = updated {
                        *text = value;
                    }
                }
            }
        }
        "merge" => {
            let mut merged: Vec<Chapter> = vec![];
            for c in book.chapters {
                if let Some(prev) = merged.last_mut().filter(|p| {
                    p.volume == c.volume && p.title == c.title && !plate(&c.text) && !plate(&p.text)
                }) {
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
            let mut chapters = Vec::new();
            for group in book
                .chapters
                .chunk_by(|a, b| !plate(&a.text) && !plate(&b.text))
            {
                if plate(&group[0].text) {
                    chapters.push(Chapter {
                        title: group[0].title.clone(),
                        text: group[0].text.clone(),
                        ..Default::default()
                    });
                    continue;
                }
                let lines = group.iter().flat_map(|c| {
                    std::iter::once(c.title.as_str()).chain(c.text.split(['\r', '\n']))
                });
                chapters.extend(split_lines(lines, &req.pattern)?);
            }
            book.chapters = chapters;
        }
        _ => {}
    }
    if book.chapters.is_empty() {
        return Err("未找到可简排的正文".into());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toc_title_matches_complete_opening_lines_across_layouts() {
        let mut toc = Toc::new();
        let title = "第1章 初见";
        add_label(
            &mut toc,
            "nav.xhtml",
            "a.xhtml",
            title,
            String::new(),
            false,
        )
        .unwrap();
        for html in [
            "<h2><span>第<b>1</b>章</span><br/>初见</h2>",
            "<h2>第1章<br/>初<br/>见</h2>",
            "<div>第1章　</div><div>初　见</div>",
            "<h1>第1章初见</h1>",
            "<h1>第1章 初见</h1>",
        ] {
            let mut reader = ChapterReader::default();
            let doc = Document::from(format!("{html}<p>正文</p><p>第1章 初见</p>"));
            reader.read(&doc, toc.get("a.xhtml"));
            reader.finish();
            assert_eq!(reader.chapters.len(), 1);
            assert_eq!(reader.chapters[0].title, title);
            assert_eq!(reader.chapters[0].text, "正文\n第1章 初见");
        }
    }

    #[test]
    fn opening_title_requires_a_full_match_and_line_boundary() {
        for text in [
            "第1章\n初见时。",
            "第1章\n再见",
            "第1章",
            "第11章 初见",
            "引言\n第1章 初见",
        ] {
            assert_eq!(strip_opening_title(text, "第1章 初见"), None);
        }
        assert_eq!(strip_opening_title("第1章\t初见", "第1章初见"), Some(""));
    }

    #[test]
    fn source_wrapping_preserves_paragraphs_and_preformatted_lines() {
        let mut reader = ChapterReader::default();
        reader.read(&Document::from(
            "<h1>Chapter\n  one</h1><p> One\n two <em>three</em>\n  four<br/>Five</p>Six<aside>Note</aside><pre>A\nB</pre>"
        ), None);
        reader.finish();
        assert_eq!(reader.chapters[0].title, "Chapter one");
        assert_eq!(
            reader.chapters[0].text,
            "One two three four\nFive\nSix\nNote\nA\nB"
        );
    }

    #[test]
    fn first_anchor_does_not_supply_the_intro_heading() {
        let mut toc = Toc::new();
        add_label(
            &mut toc,
            "nav.xhtml",
            "a.xhtml#first",
            "First",
            String::new(),
            false,
        )
        .unwrap();
        for (prefix, title) in [("", "前言"), ("<h2>Preface</h2>", "Preface")] {
            let mut reader = ChapterReader::default();
            let html = format!("{prefix}<p>Introduction</p><h1 id='first'>First</h1><p>Body</p>");
            reader.read(&Document::from(html), toc.get("a.xhtml"));
            reader.finish();
            assert_eq!(reader.chapters.len(), 2);
            assert_eq!(reader.chapters[0].title, title);
            assert_eq!(reader.chapters[0].text, "Introduction");
            assert_eq!(reader.chapters[1].title, "First");
            assert_eq!(reader.chapters[1].text, "Body");
        }
    }

    #[test]
    fn collapses_inline_whitespace_without_padding_block_boundaries() {
        let mut reader = ChapterReader::default();
        reader.read(&Document::from("<h1>Title</h1>\n  <p><span>Hello</span>\n  <em>world</em><b>!</b></p>\n  <p>Next</p>"), None);
        reader.finish();
        assert_eq!(reader.chapters[0].text, "Hello world!\nNext");
    }

    #[test]
    fn nav_keeps_continuations_until_the_next_target() {
        let mut toc = Toc::new();
        let nav = Document::from(
            r#"
          <nav epub:type="page-list"><a href="../b.html">页码</a></nav>
          <nav epub:type="toc"><ol><li><span>第一卷</span><ol>
            <li><a href="../a%20one.html#%E7%94%B2">第一<span>章</span></a></li>
            <li><a href="../c.html#two">第二章</a></li>
          </ol></li></ol></nav>
          <nav epub:type="landmarks"><a href="../a%20one.html">正文</a></nav>"#,
        );
        nav_labels(&mut toc, "Book/Contents/nav.xhtml", &nav).unwrap();
        assert_eq!(toc.len(), 2);
        let mut reader = ChapterReader::default();
        for (file, html) in [
            (
                "Book/a one.html",
                "<body id='甲'><h2>第一章</h2><p>上</p></body>",
            ),
            ("Book/b.html", "<p>中</p>"),
            (
                "Book/c.html",
                "<p>下</p><a name='two'></a><h4>第二章</h4><p>完</p>",
            ),
        ] {
            reader.read(&Document::from(html), toc.get(file));
        }
        reader.finish();
        assert_eq!(reader.chapters.len(), 2);
        assert_eq!(reader.chapters[0].text, "上\n中\n下");
        assert_eq!(reader.chapters[1].text, "完");
        assert_eq!(reader.chapters[1].title, "第二章");
        assert!(reader.chapters.iter().all(|c| c.volume == "第一卷"));
    }

    #[test]
    fn nested_toc_prefers_deepest_target_and_keeps_repeated_names() {
        let mut toc = Toc::new();
        let nav = Document::from(
            r#"<nav epub:type="toc"><ol>
        <li><a href="a.xhtml">部</a><ol><li><a href="a.xhtml">卷</a><ol>
        <li><a href="a.xhtml">第一章</a></li></ol></li></ol></li>
        <li><span>附录</span><ol><li><a href="a.xhtml">索引</a></li></ol></li>
        <li><span>另一部</span><ol><li><span>卷</span><ol><li><a href="b.xhtml">第二章</a></li></ol></li></ol></li>
        </ol></nav>"#,
        );
        nav_labels(&mut toc, "nav.xhtml", &nav).unwrap();
        assert_eq!(toc["a.xhtml"][""].title, "第一章");
        assert_eq!(toc["a.xhtml"][""].volume, "部 › 卷");
        assert_eq!(toc["b.xhtml"][""].volume, "另一部 › 卷");
    }

    #[test]
    fn ncx_doctype_keeps_title_and_continuations_in_their_volume() {
        let mut toc = Toc::new();
        ncx_labels(&mut toc, "toc.ncx", r#"<!DOCTYPE ncx PUBLIC "-//NISO//DTD ncx 2005-1//EN" "ncx.dtd"[]>
          <ncx><navMap><navPoint><navLabel><text>上册</text></navLabel><content src="volume.xhtml"/>
            <navPoint><navLabel><text>第一章 初见</text></navLabel><content src="title.xhtml"/></navPoint>
            <navPoint><navLabel><text>第二章</text></navLabel><content src="next.xhtml"/></navPoint>
          </navPoint></navMap></ncx>"#).unwrap();
        let mut reader = ChapterReader::default();
        reader.read(
            &Document::from("<h2>第一章<br/>初见</h2>"),
            toc.get("title.xhtml"),
        );
        reader.read(&Document::from("<p>甲</p>"), None);
        reader.read(&Document::from("<p>乙</p>"), None);
        reader.read(&Document::from("<p>丙</p>"), toc.get("next.xhtml"));
        reader.finish();
        assert_eq!(reader.chapters.len(), 2);
        assert_eq!(reader.chapters[0].volume, "上册");
        assert_eq!(reader.chapters[0].title, "第一章 初见");
        assert_eq!(reader.chapters[0].text, "甲\n乙");
        assert_eq!(reader.chapters[1].text, "丙");
    }

    #[test]
    fn without_toc_only_join_a_heading_only_page_to_untitled_prose() {
        let mut reader = ChapterReader::default();
        for html in [
            "<h1>上卷</h1>",
            "<h2>第一章</h2>",
            "<p>甲</p>",
            "<p>乙</p>",
            "<h2>第二章</h2><p>丙</p>",
        ] {
            reader.read(&Document::from(html), None);
        }
        reader.finish();
        assert_eq!(reader.chapters.len(), 4);
        assert_eq!(reader.chapters[0].title, "上卷");
        assert_eq!(reader.chapters[1].title, "第一章");
        assert_eq!(reader.chapters[1].text, "甲");
        assert_eq!(reader.chapters[2].text, "乙");
        assert_eq!(reader.chapters[3].title, "第二章");
    }

    #[test]
    fn ncx_parent_and_child_share_target() {
        let mut toc = Toc::new();
        ncx_labels(&mut toc, "toc.ncx", r#"<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/">
          <navMap><navPoint><navLabel><text>卷一</text></navLabel><content src="a.xhtml"/>
            <navPoint><navLabel><text>甲 &amp; 乙</text></navLabel><content src="a.xhtml"/></navPoint>
          </navPoint></navMap></ncx>"#).unwrap();
        let label = &toc["a.xhtml"][""];
        assert_eq!(label.volume, "卷一");
        assert_eq!(label.title, "甲 & 乙");
    }

    #[test]
    fn sparse_toc_keeps_untargeted_leading_headings() {
        let mut reader = ChapterReader::default();
        let mut toc = Toc::new();
        add_label(
            &mut toc,
            "nav.xhtml",
            "a.xhtml",
            "第一章",
            "卷一".into(),
            false,
        )
        .unwrap();
        reader.read(&Document::from("<p>甲</p>"), toc.get("a.xhtml"));
        reader.read(&Document::from("<h1>第二章</h1><p>乙</p>"), None);
        reader.read(&Document::from("<p>丙</p><h2>小节</h2><p>丁</p>"), None);
        reader.finish();
        assert_eq!(reader.chapters.len(), 2);
        assert_eq!(reader.chapters[1].title, "第二章");
        assert_eq!(reader.chapters[1].volume, "卷一");
        assert_eq!(reader.chapters[1].text, "乙\n丙\n小节\n丁");
    }

    #[test]
    fn paired_titles_preserve_prose_and_respect_explicit_patterns() {
        let wrapped = "第三十一回　撕扇子作千金一笑　因麒麟伏白首雙星　話\n說襲人見了自己吐";
        assert_eq!(split(wrapped, "").unwrap()[0].text, "話說襲人見了自己吐");
        let repeated = "第一回 一二三四五 一二三四五 話\n正文";
        assert_eq!(split(repeated, "").unwrap()[0].text, "話\n正文");
        assert_eq!(
            split("第一回\n話\n說起來", "").unwrap()[0].text,
            "話\n說起來"
        );
        let source="第三回\n-----\n賈雨村夤緣复舊職　林黛玉拋父進京都\n開頭\n第一零四回　醉金剛小鰍生大浪　痴公子余痛触前情 話說賈雨村剛欲過渡，\n下文";
        let book = split(source, "").unwrap();
        assert_eq!(book[0].title, "第三回　賈雨村夤緣复舊職　林黛玉拋父進京都");
        assert_eq!(book[0].text, "-----\n開頭");
        assert!(book[1].title.ends_with("前情"));
        assert_eq!(book[1].text, "話說賈雨村剛欲過渡，\n下文");
        assert_eq!(split(source, "^第").unwrap()[0].title, "第三回");
        assert_eq!(
            split("第一回\n他转身说， 从这里离开。", "").unwrap()[0].title,
            "第一回"
        );
    }

    #[test]
    fn auto_distinguishes_prose_and_keeps_numeric_fallback() {
        let source = "第一回 起\n第四回中既已表明，且慢。\n第二回 续\n---\n第二回 续\n1.A. license";
        let chapters = split(source, "").unwrap();
        assert_eq!(chapters.len(), 2);
        assert!(chapters[0].text.contains("第四回中"));
        assert!(chapters[1].text.contains("1.A."));
        assert_eq!(split(source, "^第").unwrap().len(), 4);
        assert_eq!(split("1、甲\n内容\n2、乙", "").unwrap().len(), 2);
    }

    #[test]
    fn no_toc_uses_each_spine_heading() {
        let mut reader = ChapterReader::default();
        reader.read(&Document::from("<h1>前言</h1><p>甲</p>"), None);
        reader.read(&Document::from("<h2>正文</h2><p>乙</p>"), None);
        reader.finish();
        assert_eq!(reader.chapters.len(), 2);
        assert_eq!(reader.chapters[0].title, "前言");
        assert_eq!(reader.chapters[1].text, "乙");
    }
}
