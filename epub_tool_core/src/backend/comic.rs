//! Fixed-layout EPUB 3. Archive member names never become output paths.
use super::{
    epub::EpubWorkspace, typeset::escape, EngineConfig, EpubTask, TaskOptions, TaskOutcome,
    TaskType, TaskUpdate,
};
use image::{metadata::Orientation, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Cursor, Read},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComicPage {
    pub path: String,
    /// Empty for loose images, otherwise the exact name in the source ZIP.
    pub member: String,
    pub chapter: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ComicBook {
    pub pages: Vec<ComicPage>,
    pub title: String,
    pub author: String,
    pub language: String,
    pub publisher: String,
    pub description: String,
    pub rtl: bool,
    pub spread: bool,
    pub split_wide: bool,
    /// Zero keeps original bytes when possible. Values 1..=100 request JPEG.
    pub jpeg_quality: u32,
    /// Zero keeps the source width. The limit applies after splitting.
    pub max_width: u32,
}

fn image_path(path: &Path) -> bool {
    matches!(
        ImageFormat::from_path(path),
        Ok(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    )
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Enumerate supported images without extracting archives. The caller sets the reading order.
pub fn comic_pages(source: &Path) -> Result<Vec<ComicPage>, String> {
    let mut pages = Vec::new();
    let path = source.to_string_lossy();
    if source.is_dir() {
        let mut pending = vec![source.to_owned()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).map_err(err)? {
                let entry = entry.map_err(err)?;
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let kind = entry.file_type().map_err(err)?;
                if kind.is_dir() {
                    pending.push(entry.path())
                } else if kind.is_file() && image_path(&entry.path()) {
                    pages.push(ComicPage {
                        path: entry.path().to_string_lossy().into_owned(),
                        ..Default::default()
                    });
                }
            }
        }
    } else if image_path(source) {
        pages.push(ComicPage {
            path: path.into_owned(),
            ..Default::default()
        });
    } else {
        if !matches!(
            source
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "zip" | "cbz"
        ) {
            return Err("请选择 JPG、PNG、WebP、ZIP 或 CBZ".into());
        }
        let archive = ZipArchive::new(File::open(source).map_err(err)?).map_err(err)?;
        for name in archive.file_names() {
            if image_path(Path::new(name))
                && !name
                    .split(['/', '\\'])
                    .any(|s| s.starts_with('.') || s == "__MACOSX")
            {
                pages.push(ComicPage {
                    path: path.to_string(),
                    member: name.into(),
                    chapter: String::new(),
                });
            }
        }
    }
    if pages.is_empty() {
        return Err("没有找到 JPG、PNG 或 WebP 图片".into());
    }
    Ok(pages)
}

#[derive(Default)]
struct Reader(Option<(PathBuf, ZipArchive<File>)>);
impl Reader {
    fn read(&mut self, page: &ComicPage) -> Result<Vec<u8>, String> {
        let path = Path::new(&page.path);
        let mut bytes = Vec::new();
        const LIMIT: u64 = 96 * 1024 * 1024;
        if page.member.is_empty() {
            File::open(path)
                .map_err(err)?
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(err)?;
        } else {
            if self.0.as_ref().is_none_or(|(p, _)| p != path) {
                self.0 = Some((
                    path.into(),
                    ZipArchive::new(File::open(path).map_err(err)?).map_err(err)?,
                ));
            }
            let (_, archive) = self.0.as_mut().unwrap();
            archive
                .by_name(&page.member)
                .map_err(err)?
                .take(LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(err)?;
        }
        if bytes.len() as u64 > LIMIT {
            return Err("单张图片超过 96 MiB".into());
        }
        Ok(bytes)
    }
}

fn decode(data: &[u8]) -> Result<(DynamicImage, ImageFormat, bool), String> {
    let format = image::guess_format(data).map_err(err)?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::WebP | ImageFormat::Jpeg
    ) {
        return Err("不支持的图片格式".into());
    }
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(err)?;
    if decoder.total_bytes() > 256 * 1024 * 1024 {
        return Err("图片解码后超过 256 MiB".into());
    }
    let orientation = decoder.orientation().map_err(err)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(err)?;
    image.apply_orientation(orientation);
    Ok((image, format, orientation != Orientation::NoTransforms))
}

pub fn comic_preview(page: &ComicPage) -> Result<Vec<u8>, String> {
    let (image, _, _) = decode(&Reader::default().read(page)?)?;
    let mut preview = Cursor::new(Vec::new());
    image
        .thumbnail(720.min(image.width()), 900.min(image.height()))
        .write_to(&mut preview, ImageFormat::Png)
        .map_err(err)?;
    Ok(preview.into_inner())
}

#[derive(Default)]
struct Publication {
    count: usize,
    manifest: String,
    spine: String,
    toc: String,
}

impl Publication {
    fn add(
        &mut self,
        ws: &mut EpubWorkspace,
        book: &ComicBook,
        chapter: &str,
        image: &DynamicImage,
        original: Option<(Vec<u8>, ImageFormat)>,
    ) -> Result<(), String> {
        let resized = (book.max_width > 0 && image.width() > book.max_width).then(|| {
            image.resize(
                book.max_width,
                u32::MAX,
                image::imageops::FilterType::Lanczos3,
            )
        });
        let image = resized.as_ref().unwrap_or(image);
        let (w, h) = (image.width(), image.height());
        let (bytes, format) = if book.jpeg_quality > 0 {
            (
                super::image::encode_image(image, ImageFormat::Jpeg, book.jpeg_quality as u8)?,
                ImageFormat::Jpeg,
            )
        } else if let Some(source) = original.filter(|_| resized.is_none()) {
            source
        } else {
            let mut data = Cursor::new(Vec::new());
            image.write_to(&mut data, ImageFormat::Png).map_err(err)?;
            (data.into_inner(), ImageFormat::Png)
        };
        self.count += 1;
        let n = self.count;
        let src = format!("images/{n}.{}", format.extensions_str()[0]);
        let href = format!("pages/{n}.xhtml");
        let cover = if n == 1 {
            r#" properties="cover-image""#
        } else {
            ""
        };
        let mime = format.to_mime_type();
        self.manifest += &format!(
            r#"<item id="i{n}" href="{src}" media-type="{mime}"{cover}/><item id="p{n}" href="{href}" media-type="application/xhtml+xml"/>"#
        );
        let position = if book.spread && (n == 1 || w > h) {
            r#" properties="rendition:page-spread-center""#
        } else {
            ""
        };
        self.spine += &format!(r#"<itemref idref="p{n}"{position}/>"#);
        if n == 1 || !chapter.trim().is_empty() {
            let label = if chapter.trim().is_empty() {
                &book.title
            } else {
                chapter
            };
            self.toc += &format!(r#"<li><a href="{href}">{}</a></li>"#, escape(label));
        }
        let html = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="{}"><head><title>第 {n} 页</title><meta name="viewport" content="width={w}, height={h}"/></head><body style="margin:0"><img style="display:block" src="../{src}" width="{w}" height="{h}" alt="第 {n} 页"/></body></html>"#,
            escape(&book.language)
        );
        ws.insert_member(src, bytes)?;
        ws.insert_member(href, html.into_bytes())
    }

    fn finish(self, ws: &mut EpubWorkspace, b: &ComicBook) -> Result<(), String> {
        let direction = if b.rtl { "rtl" } else { "ltr" };
        let spread = if b.spread { "both" } else { "none" };
        let now = chrono::Utc::now();
        let id = format!(
            "comic-{}-{}",
            now.format("%Y%m%d%H%M%S%f"),
            std::process::id()
        );
        let mut meta = String::new();
        for (key, value) in [
            ("title", &b.title),
            ("language", &b.language),
            ("creator", &b.author),
            ("publisher", &b.publisher),
            ("description", &b.description),
        ] {
            if !value.trim().is_empty() {
                meta += &format!("<dc:{key}>{}</dc:{key}>", escape(value.trim()))
            }
        }
        let opf = format!(
            r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">{id}</dc:identifier>{meta}
<meta property="dcterms:modified">{}</meta><meta property="rendition:layout">pre-paginated</meta><meta property="rendition:spread">{spread}</meta></metadata>
<manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>{}</manifest>
<spine page-progression-direction="{direction}">{}</spine></package>"#,
            now.format("%Y-%m-%dT%H:%M:%SZ"),
            self.manifest,
            self.spine
        );
        let nav = format!(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="{}"><head><title>目录</title></head><body><nav epub:type="toc"><h1>目录</h1><ol>{}</ol></nav></body></html>"#,
            escape(&b.language),
            self.toc
        );
        ws.insert_member("META-INF/container.xml".into(),br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec())?;
        ws.insert_member("nav.xhtml".into(), nav.into_bytes())?;
        ws.insert_member("book.opf".into(), opf.into_bytes())
    }
}

pub struct ComicTask;
impl EpubTask for ComicTask {
    fn task_type(&self) -> TaskType {
        TaskType::CreateComicEpub
    }
    fn supports_options(&self, o: &TaskOptions) -> bool {
        matches!(o, TaskOptions::CreateComicEpub(_))
    }
    fn process(
        &self,
        input: &Path,
        ws: &mut EpubWorkspace,
        options: &TaskOptions,
        _: &EngineConfig,
        update: &mut dyn FnMut(TaskUpdate),
    ) -> Result<TaskOutcome, String> {
        let TaskOptions::CreateComicEpub(books) = options else {
            return Err("缺少漫画设置".into());
        };
        let b = books
            .get(input.to_string_lossy().as_ref())
            .ok_or("缺少本书的漫画设置")?;
        if b.pages.is_empty()
            || b.title.trim().is_empty()
            || b.jpeg_quality > 100
            || !regex::Regex::new(r"^[a-zA-Z]{2,8}(-[a-zA-Z0-9]{1,8})*$")
                .unwrap()
                .is_match(&b.language)
        {
            return Err("请检查漫画页、书名、语言和图片质量".into());
        }
        let mut reader = Reader::default();
        let mut publication = Publication::default();
        for (idx, page) in b.pages.iter().enumerate() {
            let context =
                |e: String| format!("第 {} 张图片 {}{}：{e}", idx + 1, page.path, page.member);
            let bytes = reader.read(page).map_err(context)?;
            let (image, format, rotated) = decode(&bytes).map_err(context)?;
            let (w, h) = (image.width(), image.height());
            if b.split_wide && w > h {
                let mut halves = [(0, w / 2), (w / 2, w - w / 2)];
                if b.rtl {
                    halves.reverse()
                }
                for (i, (x, width)) in halves.into_iter().enumerate() {
                    publication.add(
                        ws,
                        b,
                        if i == 0 { &page.chapter } else { "" },
                        &image.crop_imm(x, 0, width, h),
                        None,
                    )?;
                }
            } else {
                publication.add(
                    ws,
                    b,
                    &page.chapter,
                    &image,
                    (!rotated).then_some((bytes, format)),
                )?;
            }
            update(TaskUpdate::progress(
                format!(
                    "已处理 {} / {} 张，生成 {} 页",
                    idx + 1,
                    b.pages.len(),
                    publication.count
                ),
                95.0 * (idx + 1) as f64 / b.pages.len() as f64,
            ));
        }
        publication.finish(ws, b)?;
        Ok(TaskOutcome::Success)
    }
}
