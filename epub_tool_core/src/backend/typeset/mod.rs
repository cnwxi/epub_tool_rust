mod art;
mod fonts;
mod import;
mod typography;

use super::{epub::EpubWorkspace, EpubTask, TaskOutcome, TaskUpdate};
use crate::{typeset::*, EngineConfig, TaskOptions, TaskType};
pub use import::read_book;
use std::path::Path;

pub struct TypesetTask;
impl EpubTask for TypesetTask {
    fn task_type(&self) -> TaskType {
        TaskType::Typeset
    }
    fn supports_options(&self, o: &TaskOptions) -> bool {
        matches!(o, TaskOptions::Typeset(_))
    }
    fn process(
        &self,
        input: &Path,
        ws: &mut EpubWorkspace,
        options: &TaskOptions,
        config: &EngineConfig,
        log: &mut dyn FnMut(TaskUpdate),
    ) -> Result<TaskOutcome, String> {
        let TaskOptions::Typeset(o) = options else {
            return Err("缺少精排参数".into());
        };
        let path = input.to_string_lossy().into_owned();
        let loaded;
        let book = if let Some(b) = o
            .edits
            .iter()
            .find(|e| e.path == path)
            .and_then(|e| e.book.as_ref())
        {
            b
        } else {
            loaded = read_book(ReadBookRequest {
                path,
                pattern: o.pattern.clone(),
                ..Default::default()
            })?;
            &loaded
        };
        if book.title.trim().is_empty() || book.chapters.is_empty() {
            return Err("请填写书名并保留至少一章".into());
        }
        log(TaskUpdate::message(format!(
            "《{}》共 {} 章，重建纯文本版式",
            book.title,
            book.chapters.len()
        )));
        let mut fonts = fonts::Fonts::load(ws, o)?;
        for step in 0..=4 {
            if step > 0 {
                let mut next = EpubWorkspace::empty(config.temp_dir());
                for name in fonts.names() {
                    next.insert_member(name.to_owned(), ws.read_member(name)?)?;
                }
                *ws = next;
            }
            build(ws, book, o, step, &fonts)?;
            if step == 0 && !o.fonts.is_empty() {
                fonts.subset(ws, o, book, log)?;
            }
            if o.target_kb == 0 {
                break;
            }
            let size = ws.trial_size()?;
            log(TaskUpdate::message(format!(
                "第 {} 次试排，约 {} KiB",
                step + 1,
                size.div_ceil(1024)
            )));
            if size <= u64::from(o.target_kb) * 1024 {
                break;
            }
            if step == 4 || o.images.is_empty() {
                log(TaskUpdate::message("未达到目标体积，保留全部内容"));
                break;
            }
        }
        Ok(TaskOutcome::Success)
    }
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| {
            matches!(c, '\n' | '\t' | '\r') || (*c >= ' ' && *c < '\u{fffe}') || *c > '\u{ffff}'
        })
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
struct Package<'a> {
    ws: &'a mut EpubWorkspace,
    manifest: String,
    spine: String,
}
impl Package<'_> {
    fn add(&mut self, file: &str, mime: &str, data: Vec<u8>, props: &str) -> Result<(), String> {
        self.manifest +=
            &format!(r#"<item id="{file}" href="{file}" media-type="{mime}" {props}/>"#);
        self.ws.insert_member(file.into(), data)
    }
    fn page(&mut self, file: &str, title: &str, html: &str) -> Result<(), String> {
        self.spine += &format!(r#"<itemref idref="{file}"/>"#);
        let page = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="zh"><head><title>{}</title><link rel="stylesheet" href="book.css" type="text/css"/></head><body>{html}</body></html>"#,
            escape(title)
        );
        self.add(
            file,
            "application/xhtml+xml",
            page.into_bytes(),
            if file == "nav.xhtml" {
                r#"properties="nav""#
            } else {
                ""
            },
        )
    }
}

fn navigation(book: &Book, bgs: &[String], o: &TypesetOptions) -> String {
    let mut html = String::from(r#"<nav epub:type="toc"><h1>目录</h1><ol>"#);
    let mut volume = "";
    for (i, c) in book.chapters.iter().enumerate() {
        if c.volume != volume {
            if !volume.is_empty() {
                html += "</ol></li>"
            }
            volume = &c.volume;
            if !volume.is_empty() {
                html += &format!("<li><span>{}</span><ol>", escape(volume))
            }
        }
        let mut style = String::new();
        if !bgs.is_empty() && i % 20 == 0 {
            let bg = &bgs[(i / 20) % bgs.len()];
            style = format!("background:url({bg}) center bottom/{}% auto no-repeat;padding-top:{}%;break-before:page",o.toc_size,o.toc_size);
        }
        html += &format!(
            r#"<li style="{style}"><a style="background:rgba(255,255,255,{})" href="c{}.xhtml">{}</a></li>"#,
            o.opacity.min(100) as f32 / 100.,
            i + 1,
            escape(&c.title)
        );
    }
    if !volume.is_empty() {
        html += "</ol></li>"
    }
    html + "</ol></nav>"
}

fn build(
    ws: &mut EpubWorkspace,
    book: &Book,
    o: &TypesetOptions,
    step: u32,
    fonts: &fonts::Fonts,
) -> Result<(), String> {
    let mut pkg = Package {
        ws,
        manifest: String::new(),
        spine: String::new(),
    };
    pkg.manifest += &fonts.manifest();
    let styles = typography::Typography::new(o, &fonts.css(), &mut pkg)?;
    let mut images = vec![];
    let mut bgs = vec![];
    let mut cover = false;
    for (i, a) in o.images.iter().enumerate() {
        let (ext, data) = art::encode(a, o, step)?;
        let file = format!("img{i}.{ext}");
        let props = if a.role == "cover" {
            if cover {
                return Err("每本书只能有一个封面".into());
            }
            cover = true;
            pkg.page(
                "cover.xhtml",
                "封面",
                &format!(r#"<div class="full"><img src="{file}" alt="封面"/></div>"#),
            )?;
            r#"properties="cover-image""#
        } else {
            ""
        };
        pkg.add(
            &file,
            if ext == "jpg" {
                "image/jpeg"
            } else {
                "image/png"
            },
            data,
            props,
        )?;
        if a.role == "toc" {
            bgs.push(file.clone())
        }
        images.push((a, file));
    }
    pkg.page("nav.xhtml", "目录", &navigation(book, &bgs, o))?;
    for (index, c) in book.chapters.iter().enumerate() {
        let n = index + 1;
        let mut html = String::new();
        let mut headers = vec![];
        let mut fixed = None;
        let mut inline = vec![];
        let mut full = vec![];
        for (a, file) in &images {
            if !art::applies(a, n)? {
                continue;
            }
            let width = if a.width == 0 { 100 } else { a.width.min(100) };
            match a.role.as_str() {
                "header" => {
                    let tag = format!(
                        r#"<img class="header" src="{file}" alt="" style="width:{width}%"/>"#
                    );
                    if a.chapters.is_empty() {
                        headers.push(tag)
                    } else {
                        fixed = Some(tag)
                    }
                }
                "inline" | "full" => {
                    let align = match a.align.as_str() {
                        "left" => "left",
                        "right" => "right",
                        _ => "none",
                    };
                    let tag = format!(
                        r#"<img src="{file}" alt="插图" style="width:{width}%;float:{align}"/>"#
                    );
                    if a.role == "full" && a.anchor.is_empty() {
                        full.push(tag)
                    } else {
                        inline.push((*a, tag, false))
                    }
                }
                _ => {}
            }
        }
        if let Some(tag) = fixed {
            html += &tag
        } else if !headers.is_empty() {
            html += &headers[index % headers.len()]
        }
        html += &format!("<h1>{}</h1>", escape(&c.title));
        let mut notes = vec![];
        for (p, line) in c
            .text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .enumerate()
        {
            html += &styles.paragraph(line, &mut notes);
            for (a, tag, used) in &mut inline {
                if !*used
                    && if a.anchor.is_empty() {
                        a.paragraph.max(1) as usize == p + 1
                    } else {
                        line.contains(&a.anchor)
                    }
                {
                    *used = true;
                    let class = if a.role == "full" { "full" } else { "inline" };
                    html += &format!(r#"<div class="{class}">{tag}</div>"#);
                }
            }
        }
        html += &notes.join("");
        pkg.page(&format!("c{n}.xhtml"), &c.title, &html)?;
        for (i, tag) in full.iter().enumerate() {
            pkg.page(
                &format!("plate{n}-{i}.xhtml"),
                "插图",
                &format!(r#"<div class="full">{tag}</div>"#),
            )?
        }
    }
    let now = chrono::Utc::now();
    let id = if book.isbn.is_empty() {
        format!(
            "urn:epub-tool:{}",
            now.timestamp_nanos_opt().unwrap_or_default()
        )
    } else {
        format!("urn:isbn:{}", escape(&book.isbn))
    };
    let mut meta = format!(
        r#"<dc:identifier id="uid">{id}</dc:identifier><dc:language>zh</dc:language><meta property="dcterms:modified">{}</meta>"#,
        now.format("%Y-%m-%dT%H:%M:%SZ")
    );
    for (name, value) in [
        ("title", &book.title),
        ("creator", &book.author),
        ("publisher", &book.publisher),
        ("description", &book.description),
        ("date", &book.date),
    ] {
        if !value.is_empty() {
            meta += &format!("<dc:{name}>{}</dc:{name}>", escape(value))
        }
    }
    for tag in book
        .tags
        .split([',', '，'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        meta += &format!("<dc:subject>{}</dc:subject>", escape(tag))
    }
    let opf = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">{meta}</metadata><manifest>{}</manifest><spine>{}</spine></package>"#,
        pkg.manifest, pkg.spine
    );
    pkg.ws.insert_member("book.opf".into(), opf.into_bytes())?;
    pkg.ws.insert_member("META-INF/container.xml".into(),br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec())
}
