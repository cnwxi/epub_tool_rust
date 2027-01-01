use super::{Artwork, Chapter, EpubWorkspace};
use regex::Regex;
use std::sync::LazyLock;

use crate::backend::epub::{
    cover::cover_member,
    workspace::{media_type_for, resolve_reference},
};
use crate::encoding::{decode_epub_text, TextKind};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
};

pub(super) static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{图页:([0-9]+-[0-9a-f]{8})\}\}").unwrap());

pub(super) fn plate(text: &str) -> bool {
    !text.trim().is_empty()
        && text.trim().lines().all(|line| {
            MARKER
                .find(line.trim())
                .is_some_and(|m| m.as_str() == line.trim())
        })
}

fn check_cover(path: &Path) -> image::ImageResult<()> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    if reader.format() == Some(image::ImageFormat::Gif) {
        // Preserve GIF data without decoding the first frame into a static image.
        reader.into_inner().read_exact(&mut [0; 10])?;
    } else {
        reader.into_dimensions()?;
    }
    Ok(())
}

fn same_bytes(left: &Path, right: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (File::open(left)?, File::open(right)?);
    let mut first = [0u8; 16384];
    let mut second = [0u8; 16384];
    loop {
        let n = a.read(&mut first)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut second[..n])?;
        if first[..n] != second[..n] {
            return Ok(false);
        }
    }
}

pub(super) fn raster(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/bmp" | "image/gif"
    )
}

// List files independently of their usage in XHTML, the spine or CSS.
pub fn list_epub_images(
    input: &Path,
    temp: Option<&Path>,
) -> Result<Vec<(String, String)>, String> {
    let ws = EpubWorkspace::open_for_typesetting(input)?;
    let xml = decode_epub_text(&ws.read_member(&ws.opf_path)?, TextKind::Xml, &ws.opf_path)?;
    let opf = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let declared: HashSet<_> = opf
        .descendants()
        .filter(|n| n.has_tag_name("item") && n.attribute("media-type").is_some_and(raster))
        .filter_map(|n| {
            resolve_reference(&ws.opf_path, n.attribute("href")?)
                .ok()
                .flatten()
        })
        .collect();
    let mut result = Vec::new();
    let mut candidates: BTreeMap<(String, u64), Vec<String>> = BTreeMap::new();
    'files: for name in ws.member_names() {
        if !raster(media_type_for(&name)) && !declared.contains(&name) {
            continue;
        }
        let key = ws.image_key(&name)?;
        let crc = key.split_once('-').ok_or("原图编号无效")?.1.to_owned();
        let group = candidates
            .entry((crc, ws.member_size(&name).ok_or("原图不存在")?))
            .or_default();
        // Compare only CRC/size collisions, streaming to temporary files.
        for other in group.iter() {
            let staging = EpubWorkspace::empty(temp);
            let left = staging.stage_source_image(&ws, other)?;
            let right = staging.stage_source_image(&ws, &name)?;
            if same_bytes(&left, &right).map_err(|e| e.to_string())? {
                continue 'files;
            }
        }
        group.push(name.clone());
        result.push((key, name));
    }
    Ok(result)
}

pub fn preview_epub_image(input: &Path, key: &str, large: bool) -> Result<Vec<u8>, String> {
    let ws = EpubWorkspace::open_for_typesetting(input)?;
    let name = ws.source_image_member(key)?;
    if ws.member_size(&name).unwrap_or_default() > 20 * 1024 * 1024 {
        return Err("图片超过 20 MB，无法预览".into());
    }
    let bytes = ws.read_member(&name)?;
    let format = image::guess_format(&bytes).map_err(|e| e.to_string())?;
    if format == image::ImageFormat::Gif {
        return Ok(bytes);
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| e.to_string())?;
    let edge = if large { 1200 } else { 192 };
    let mut output = std::io::Cursor::new(Vec::new());
    let img = if img.width().max(img.height()) > edge {
        img.thumbnail(edge, edge)
    } else {
        img
    };
    img.write_to(&mut output, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

// Keep selected originals alive across compression trials.
pub(super) struct Media {
    _staging: EpubWorkspace,
    pub artwork: Vec<Artwork>,
}
impl Media {
    pub fn prepare(
        input: &Path,
        chapters: &[Chapter],
        manual: &[Artwork],
        inherit: bool,
        temp: Option<&Path>,
        mut warn: impl FnMut(String),
    ) -> Result<Self, String> {
        let staging = EpubWorkspace::empty(temp);
        let mut artwork = manual.to_vec();
        let mut pages = HashSet::new();
        for chapter in chapters.iter().filter(|c| plate(&c.text)) {
            for cap in MARKER.captures_iter(&chapter.text) {
                if pages.insert(cap[1].to_owned()) {
                    artwork.push(Artwork {
                        role: "source-page".into(),
                        source_key: cap[1].into(),
                        ..Default::default()
                    });
                }
            }
        }
        let selected = artwork.iter().any(|a| !a.source_key.is_empty());
        let cover = inherit
            && input
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("epub"))
            && !manual.iter().any(|a| a.role == "cover");
        if selected || (cover && input.is_file()) {
            let ws = EpubWorkspace::open_for_typesetting(input)
                .map_err(|e| format!("无法读取原书图片，请恢复源 EPUB：{e}"))?;
            let mut paths = BTreeMap::new();
            for image in artwork.iter_mut().filter(|a| !a.source_key.is_empty()) {
                let name = ws.source_image_member(&image.source_key)?;
                if image.role != "source-page" && name != image.path {
                    return Err(format!("原书图片已变更：{}，请重新选择", image.path));
                }
                let path = match paths.entry(name.clone()) {
                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(staging.stage_source_image(&ws, &name)?)
                    }
                };
                image.path = path.to_string_lossy().into_owned();
            }
            if cover {
                let xml =
                    decode_epub_text(&ws.read_member(&ws.opf_path)?, TextKind::Xml, &ws.opf_path)?;
                let opf = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
                let load = || -> Result<Option<Artwork>, String> {
                    let Some(name) = cover_member(&ws, &opf)? else {
                        return Ok(None);
                    };
                    let path = match paths.get(&name) {
                        Some(path) => path.clone(),
                        None => staging.stage_source_image(&ws, &name)?,
                    };
                    check_cover(&path).map_err(|e| e.to_string())?;
                    Ok(Some(Artwork {
                        role: "cover".into(),
                        path: path.to_string_lossy().into_owned(),
                        ..Default::default()
                    }))
                };
                match load() {
                    Ok(Some(image)) => artwork.push(image),
                    Ok(None) => {}
                    Err(e) => warn(format!("无法读取原封面，已跳过：{e}")),
                }
            }
        } else if cover {
            warn("源书缺失，无法继承原封面".into());
        }
        Ok(Self {
            _staging: staging,
            artwork,
        })
    }
}
