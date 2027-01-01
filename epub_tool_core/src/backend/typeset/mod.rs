mod art;
mod edges;
#[cfg(test)]
mod export_tests;
mod fonts;
mod import;
mod media;
mod navigation;
mod preview;
mod typography;

use super::{epub::EpubWorkspace, EpubTask, TaskOutcome, TaskUpdate};
use crate::{typeset::*, EngineConfig, TaskOptions, TaskType};
pub use import::read_book;
pub use media::{list_epub_images, preview_epub_image};
pub use preview::preview_chapter;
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
            return Err("缺少简排参数".into());
        };
        let edit = o.edit_for(input);
        let artwork = edit.map_or(&[][..], |e| e.images.as_slice());
        let loaded;
        let book = if let Some(b) = edit.and_then(|e| e.book.as_ref()) {
            if !input.is_file() {
                log(TaskUpdate::message("源文件已不在原位置，使用本机草稿导出"));
            }
            b
        } else {
            loaded = read_book(ReadBookRequest {
                path: input.to_string_lossy().into_owned(),
                pattern: o.pattern.clone(),
                ..Default::default()
            })?;
            &loaded
        };
        if book.title.trim().is_empty() || book.chapters.is_empty() {
            return Err("请填写书名并保留至少一章".into());
        }
        log(TaskUpdate::message(format!(
            "《{}》共 {} 章，重建图文版式",
            book.title,
            book.chapters.len()
        )));
        let media = media::Media::prepare(
            input,
            &book.chapters,
            artwork,
            !edit.is_some_and(|e| e.remove_cover),
            config.temp_dir(),
            |s| log(TaskUpdate::message(s)),
        )?;
        let artwork = &media.artwork;
        let mut fonts = fonts::Fonts::load(ws, o)?;
        let mut best: Option<(u64, u32, EpubWorkspace)> = None;
        let mut image_trials = vec![(u64::MAX, 0); artwork.len()];
        for step in 0..=5 {
            if step > 0 {
                let mut next = EpubWorkspace::empty(config.temp_dir());
                for name in fonts.names() {
                    let source = best.as_ref().map(|(_, _, saved)| saved).unwrap_or(&*ws);
                    next.copy_asset_from(source, name)?;
                }
                *ws = next;
            }
            build(
                ws,
                book,
                o,
                artwork,
                |_| Some(step),
                &fonts,
                best.as_ref().map(|(_, _, saved)| saved),
            )?;
            if step == 0 && !o.fonts.is_empty() {
                fonts.subset(ws, o, book, log)?;
            }
            if o.target_kb == 0 {
                break;
            }
            let (edge, quality, colors) = art::tier(o, step);
            let limit = if edge == 0 {
                "不限".to_owned()
            } else {
                format!("{edge} px")
            };
            let palette = if colors == 0 {
                "不量化".to_owned()
            } else {
                colors.to_string()
            };
            let size = ws.trial_size(|index, bytes| {
                if let Some(record) = image_trials.get_mut(index) {
                    if bytes < record.0 {
                        *record = (bytes, step);
                    }
                }
            })?;
            log(TaskUpdate::message(format!(
                "第 {} 次试排，{size} 字节，约 {} KiB，最长边{limit}，JPEG 质量 {quality}，PNG 色数 {palette}",
                step + 1,
                size.div_ceil(1024)
            )));
            if size <= u64::from(o.target_kb) * 1024 {
                break;
            }
            let is_best = best
                .as_ref()
                .is_none_or(|(smallest, _, _)| size < *smallest);
            if step == 5
                || (edge, quality, colors) == art::tier(o, step + 1)
                || image_trials.iter().all(|(bytes, _)| *bytes == u64::MAX)
            {
                let smallest = best.as_ref().map_or(size, |(n, _, _)| *n).min(size);
                let mut selected = step;
                if let Some((_, prior, saved)) = best.take().filter(|_| !is_best) {
                    *ws = saved;
                    selected = prior;
                }
                if image_trials
                    .iter()
                    .any(|&(bytes, tier)| bytes != u64::MAX && tier != selected)
                {
                    ws.spool_resident_members()?;
                    let mut mixed = EpubWorkspace::empty(config.temp_dir());
                    for name in fonts.names() {
                        mixed.copy_asset_from(ws, name)?;
                    }
                    build(
                        &mut mixed,
                        book,
                        o,
                        artwork,
                        |i| (image_trials[i].1 != selected).then_some(image_trials[i].1),
                        &fonts,
                        Some(ws),
                    )?;
                    let total = mixed.trial_size(|_, _| {})?;
                    if total < smallest {
                        *ws = mixed;
                        let status = if total <= u64::from(o.target_kb) * 1024 {
                            "已达到目标体积"
                        } else {
                            "未达到目标体积"
                        };
                        log(TaskUpdate::message(format!(
                            "{status}，按图片分别选档后共 {total} 字节，保留全部内容"
                        )));
                        break;
                    }
                }
                log(TaskUpdate::message(format!(
                    "未达到目标体积，采用第 {} 档最小结果，保留全部内容",
                    selected + 1
                )));
                break;
            }
            if is_best {
                ws.spool_resident_members()?;
                best = Some((
                    size,
                    step,
                    std::mem::replace(ws, EpubWorkspace::empty(config.temp_dir())),
                ));
            }
        }
        Ok(TaskOutcome::Success)
    }
}

pub(super) fn escape(text: &str) -> String {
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
    language: &'a str,
    manifest: String,
    spine: String,
}
impl Package<'_> {
    fn add(&mut self, file: &str, mime: &str, data: Vec<u8>, props: &str) -> Result<(), String> {
        self.manifest +=
            &format!(r#"<item id="{file}" href="{file}" media-type="{mime}" {props}/>"#);
        self.ws.insert_member(file.into(), data)
    }
    fn matter(&mut self, kind: &str, title: &str, text: &str) -> Result<(), String> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let mut html =
            format!(r#"<section class="book-matter" epub:type="{kind}"><h1>{title}</h1>"#);
        for line in text.split('\n') {
            html += &format!("<p>{}</p>", escape(line));
        }
        html += "</section>";
        self.page(&format!("{kind}.xhtml"), title, &html)
    }
    fn reuse_page(&mut self, source: &EpubWorkspace, file: &str) -> Result<(), String> {
        self.ws.copy_asset_from(source, file)?;
        self.spine += &format!(r#"<itemref idref="{file}"/>"#);
        self.manifest +=
            &format!(r#"<item id="{file}" href="{file}" media-type="application/xhtml+xml" />"#);
        Ok(())
    }
    fn page(&mut self, file: &str, title: &str, html: &str) -> Result<(), String> {
        if file != "nav.xhtml" {
            self.spine += &format!(r#"<itemref idref="{file}"/>"#);
        }
        let page = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="{}"><head><title>{}</title><link rel="stylesheet" href="book.css" type="text/css"/></head><body>{html}</body></html>"#,
            self.language,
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

fn build(
    ws: &mut EpubWorkspace,
    book: &Book,
    o: &TypesetOptions,
    artwork: &[Artwork],
    step: impl Fn(usize) -> Option<u32>,
    fonts: &fonts::Fonts,
    previous: Option<&EpubWorkspace>,
) -> Result<(), String> {
    let mut languages = book
        .languages
        .iter()
        .map(|lang| lang.trim())
        .filter(|lang| !lang.is_empty())
        .map(escape);
    let primary = languages.next().unwrap_or_else(|| "zh".into());
    let mut pkg = Package {
        ws,
        language: &primary,
        manifest: String::new(),
        spine: String::new(),
    };
    pkg.manifest += &fonts.manifest();
    let styles = typography::Typography::new(o, &fonts.css(), &mut pkg)?;
    let mut images = vec![];
    let mut bgs = vec![];
    let mut cover = false;
    let background_count = book
        .chapters
        .len()
        .checked_sub(1)
        .and_then(|last| last.checked_div(o.toc_page_size as usize))
        .map_or(0, |last_page| {
            last_page / o.toc_background_interval.max(1) as usize + 1
        });
    let mut header_count = 0;
    for (i, a) in artwork.iter().enumerate() {
        // Count even headers reused from an earlier compression trial.
        let header_index = header_count;
        if a.role == "header" {
            header_count += 1;
        }
        if a.role == "toc" && bgs.len() >= background_count {
            continue;
        }
        // During mixed trials the chosen workspace already owns every
        // unchanged image. Copy its spooled bytes without opening the source.
        let (ext, data) = if let Some(tier) = step(i) {
            let (ext, data) = art::encode(a, o, tier, header_index)?;
            (ext, Some(data))
        } else {
            let source = previous.ok_or("缺少试排工作区")?;
            let ext = ["jpg", "png", "gif", "webp", "bmp"]
                .into_iter()
                .find(|ext| source.contains_member(&format!("img{i}.{ext}")))
                .ok_or("缺少试排图片")?;
            pkg.ws.copy_asset_from(source, &format!("img{i}.{ext}"))?;
            (ext, None)
        };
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
        let mime = super::epub::workspace::media_type_for(&file);
        if let Some(data) = data {
            stage_artwork(pkg.ws, &file, data)?;
        }
        pkg.manifest +=
            &format!(r#"<item id="{file}" href="{file}" media-type="{mime}" {props}/>"#);
        if a.role == "toc" {
            bgs.push(file);
            continue;
        }
        if a.role != "cover" {
            images.push((a, file));
        }
    }
    pkg.matter("frontmatter", "书前说明", &book.front_matter)?;
    navigation::pages(&mut pkg, book, &bgs, o)?;
    let layout = ChapterLayout {
        options: o,
        images: &images,
        styles: &styles,
    };
    for (index, chapter) in book.chapters.iter().enumerate() {
        layout.write(&mut pkg, chapter, index, previous)?;
    }
    pkg.matter("backmatter", "书后说明", &book.back_matter)?;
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
        r#"<dc:identifier id="uid">{id}</dc:identifier><dc:language>{primary}</dc:language><meta property="dcterms:modified">{}</meta>"#,
        now.format("%Y-%m-%dT%H:%M:%SZ")
    );
    for language in languages {
        meta += &format!("<dc:language>{language}</dc:language>");
    }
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
    pkg.add(
        "toc.ncx",
        "application/x-dtbncx+xml",
        navigation::ncx(book, &id, &primary).into_bytes(),
        "",
    )?;
    let opf = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">{meta}</metadata><manifest>{}</manifest><spine toc="toc.ncx">{}</spine></package>"#,
        pkg.manifest, pkg.spine
    );
    pkg.ws.insert_member("book.opf".into(), opf.into_bytes())?;
    pkg.ws.insert_member("META-INF/container.xml".into(),br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec())
}

fn stage_artwork(ws: &mut EpubWorkspace, name: &str, data: art::ImageData) -> Result<(), String> {
    match data {
        art::ImageData::Original(mut file, size) => ws.stage_asset(name.into(), &mut file, size),
        art::ImageData::Encoded(bytes) => ws.insert_member(name.into(), bytes),
    }
}

fn before_paragraph(artwork: &Artwork, options: &TypesetOptions) -> Result<bool, String> {
    match artwork.placement.as_str() {
        "before" => Ok(true),
        "after" => Ok(false),
        "" if artwork.role == "full" => Ok(!options.full_page_after),
        "" => Ok(options.inline_before),
        _ => Err("插图位置无效".into()),
    }
}

struct ChapterLayout<'a> {
    options: &'a TypesetOptions,
    images: &'a [(&'a Artwork, String)],
    styles: &'a typography::Typography,
}

impl<'a> ChapterLayout<'a> {
    fn write(
        &self,
        pkg: &mut Package,
        c: &Chapter,
        index: usize,
        previous: Option<&EpubWorkspace>,
    ) -> Result<Vec<String>, String> {
        let Self {
            options: o,
            images,
            styles,
        } = *self;
        let n = index + 1;
        let mut html = String::new();
        if media::plate(&c.text) {
            html.push_str(r#"<div class="full">"#);
            for cap in media::MARKER.captures_iter(&c.text) {
                let (_, file) = images
                    .iter()
                    .find(|(a, _)| a.role == "source-page" && a.source_key == cap[1])
                    .ok_or("图页缺少原图")?;
                html += &format!(r#"<img src="{file}" alt="插图"/>"#);
            }
            html.push_str("</div>");
            let chapter = format!("c{n}.xhtml");
            pkg.page(&chapter, &c.title, &html)?;
            return Ok(vec![chapter]);
        }
        let mut headers = vec![];
        let mut fixed = None;
        let mut inline = vec![];
        let mut full = Vec::<((&str, u32, bool), usize, Vec<String>)>::new();
        for (a, file) in images {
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
                    let before = before_paragraph(a, o)?;
                    let align = match a.align.as_str() {
                        "left" => "left",
                        "right" => "right",
                        _ => "none",
                    };
                    let tag = format!(
                        r#"<img src="{file}" alt="插图" style="width:{width}%;float:{align}"/>"#
                    );
                    if a.role == "full" && a.anchor.is_empty() {
                        let key = (a.chapters.trim(), a.every.max(1), before);
                        if let Some((_, _, group)) = full.iter_mut().find(|(k, _, _)| *k == key) {
                            group.push(tag);
                        } else {
                            // Derive rotation from the book index in both preview and export, even across pure image pages.
                            full.push((key, art::prior_chapters(a, n)?, vec![tag]));
                        }
                    } else {
                        // A selected excerpt may occur more than once. Prefer its
                        // original paragraph if it still contains the anchor.
                        let paragraph = a.paragraph.max(1) as usize;
                        let target = if a.anchor.is_empty() {
                            paragraph
                        } else {
                            let mut first = None;
                            for (i, line) in c
                                .text
                                .lines()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .enumerate()
                            {
                                if line.contains(&a.anchor) {
                                    first.get_or_insert(i + 1);
                                    if i + 1 == paragraph {
                                        first = Some(paragraph);
                                        break;
                                    }
                                }
                                if i + 1 >= paragraph && first.is_some() {
                                    break;
                                }
                            }
                            let Some(hit) = first else { continue };
                            hit
                        };
                        inline.push((*a, tag, target, before))
                    }
                }
                _ => {}
            }
        }
        if let Some(source) = previous.filter(|_| {
            fixed.is_none() && headers.is_empty() && inline.is_empty() && full.is_empty()
        }) {
            pkg.reuse_page(source, &format!("c{n}.xhtml"))?;
            return Ok(Vec::new());
        }
        if let Some(tag) = fixed {
            html += &tag
        } else if !headers.is_empty() {
            let group = index.checked_div(o.header_rotation as usize).unwrap_or(0);
            html += &headers[group % headers.len()]
        }
        html += &format!(r#"<div class="chapter"><h1>{}</h1>"#, escape(&c.title));
        let mut notes = vec![];
        let mut opening = true;
        for (p, line) in c
            .text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .enumerate()
        {
            let mut after = String::new();
            for (a, tag, target, before) in &inline {
                if *target == p + 1 {
                    let class = if a.role == "full" { "full" } else { "inline" };
                    let dest = if *before { &mut html } else { &mut after };
                    dest.push_str(&format!(r#"<div class="{class}">{tag}</div>"#));
                }
            }
            html += &styles.paragraph(line, &mut notes, &mut opening);
            html += &after;
        }
        html += &notes.join("");
        html.push_str("</div>");
        let chapter = format!("c{n}.xhtml");
        let mut pages = Vec::new();
        full.sort_by_key(|((_, _, before), _, _)| !before);
        let mut written = false;
        for (i, (key, cursor, group)) in full.into_iter().enumerate() {
            if !key.2 && !written {
                pkg.page(&chapter, &c.title, &html)?;
                pages.push(chapter.clone());
                written = true;
            }
            let tag = &group[cursor % group.len()];
            let plate = format!("plate{n}-{i}.xhtml");
            pkg.page(&plate, "插图", &format!(r#"<div class="full">{tag}</div>"#))?;
            pages.push(plate);
        }
        if !written {
            pkg.page(&chapter, &c.title, &html)?;
            pages.push(chapter);
        }
        Ok(pages)
    }
}
