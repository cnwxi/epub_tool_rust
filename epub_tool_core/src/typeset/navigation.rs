use super::{escape, Book, Chapter, Package, TypesetOptions};

fn levels(chapter: &Chapter) -> Vec<&str> {
    chapter
        .volume
        .split(" › ")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn entries<'a>(
    chapters: &'a [Chapter],
    start: usize,
    ncx: bool,
    targets: &mut Vec<(&'a str, usize)>,
) -> String {
    let mut out = String::new();
    let mut open = 0;
    let close = if ncx { "</navPoint>" } else { "</ol></li>" };
    for (i, c) in chapters.iter().enumerate() {
        let n = start + i + 1;
        let path = levels(c);
        let shared = targets
            .iter()
            .zip(&path)
            .take_while(|((label, _), next)| label == *next)
            .count();
        // A new TOC page reopens the hierarchy but keeps the original destinations.
        targets.truncate(shared);
        targets.extend(path[shared..].iter().map(|&label| (label, n)));
        let retained = open.min(shared);
        out += &close.repeat(open - retained);
        let point = |id: &str, title: &str| {
            format!(
                r#"<navPoint id="{id}" playOrder="{n}"><navLabel><text>{}</text></navLabel><content src="c{n}.xhtml"/>"#,
                escape(title)
            )
        };
        for (depth, &(label, target)) in targets.iter().enumerate().skip(retained) {
            if ncx {
                let id = if depth == 0 {
                    format!("v{n}")
                } else {
                    format!("v{n}-{depth}")
                };
                out += &point(&id, label);
            } else {
                out += &format!(r#"<li><a href="c{target}.xhtml">{}</a><ol>"#, escape(label));
            }
        }
        // Only keep a linked parent open while its next chapter still belongs
        // to that path, including after edits and independent TOC pagination.
        let parent = c.toc_parent
            && chapters.get(i + 1).is_some_and(|next| {
                let next_path = levels(next);
                next_path.starts_with(&path) && next_path.get(path.len()) == Some(&c.title.trim())
            });
        if ncx {
            out += &point(&format!("c{n}"), &c.title);
            if !parent {
                out += close;
            }
        } else {
            out += &format!(r#"<li><a href="c{n}.xhtml">{}</a>"#, escape(&c.title));
            out += if parent { "<ol>" } else { "</li>" };
        }
        open = targets.len() + usize::from(parent);
        if c.toc_parent {
            targets.push((c.title.trim(), n));
        }
    }
    out += &close.repeat(open);
    if ncx {
        out
    } else {
        format!("<ol>{out}</ol>")
    }
}

pub(super) fn pages(
    pkg: &mut Package,
    book: &Book,
    bgs: &[String],
    o: &TypesetOptions,
    cover: Option<&crate::epub::cover::CoverPage>,
) -> Result<(), String> {
    let landmarks = cover.map(|page| page.landmarks()).unwrap_or_default();
    let nav = format!(
        r#"<nav epub:type="toc"><h1>目录</h1>{}</nav>{landmarks}"#,
        entries(&book.chapters, 0, false, &mut Vec::new())
    );
    pkg.page("nav.xhtml", "目录", &nav)?;
    let size = o.toc_page_size as usize;
    if size == 0 {
        return Ok(());
    }
    let mut targets = Vec::new();
    for (i, chapters) in book.chapters.chunks(size).enumerate() {
        let mut style = String::new();
        if !bgs.is_empty() {
            let bg = &bgs[(i / o.toc_background_interval.max(1) as usize) % bgs.len()];
            let width = if o.toc_size == 0 { 100 } else { o.toc_size };
            style = format!(
                r#" style="background:url({bg}) center center/{width}% auto no-repeat;min-height:90vh""#
            );
        }
        let opacity = o.opacity.min(100) as f32 / 100.;
        let html = format!(
            r#"<nav epub:type="toc"{style}><div style="background-color:rgba(255,255,255,{opacity});min-height:90vh"><h1>目录</h1>{}</div></nav>"#,
            entries(chapters, i * size, false, &mut targets)
        );
        pkg.page(&format!("toc{}.xhtml", i + 1), "目录", &html)?;
    }
    Ok(())
}

pub(super) fn ncx(book: &Book, escaped_id: &str, escaped_language: &str) -> String {
    let depth = 1 + book
        .chapters
        .iter()
        .map(|c| levels(c).len())
        .max()
        .unwrap_or(0);
    let mut xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1" xml:lang="{escaped_language}">
<head><meta name="dtb:uid" content="{escaped_id}"/><meta name="dtb:depth" content="{depth}"/>
<meta name="dtb:totalPageCount" content="0"/><meta name="dtb:maxPageNumber" content="0"/></head>
<docTitle><text>{}</text></docTitle><navMap>"#,
        escape(&book.title)
    );
    xml += &entries(&book.chapters, 0, true, &mut Vec::new());
    xml + "</navMap></ncx>"
}
