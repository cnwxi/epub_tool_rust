use super::{
    art, escape, fonts::Fonts, stage_artwork, typography::Typography, ChapterLayout, EpubWorkspace,
    Package,
};
use crate::typeset::{ChapterPreview, ChapterPreviewRequest, PreviewAsset};
use std::{collections::BTreeSet, path::Path};

const MAX_ASSET_BYTES: u64 = 12 * 1024 * 1024;

pub fn preview_chapter(
    request: ChapterPreviewRequest,
    temp_dir: Option<&Path>,
) -> Result<ChapterPreview, String> {
    let ChapterPreviewRequest {
        index,
        chapter,
        language,
        options,
        artwork,
        source_path,
    } = request;
    let index = index as usize;
    let number = index.checked_add(1).ok_or("章节编号过大")?;
    let language = if language.trim().is_empty() {
        "zh".into()
    } else {
        language.trim().to_owned()
    };
    let xml_language = escape(&language);
    let mut ws = EpubWorkspace::empty(temp_dir);
    let fonts = Fonts::load(&mut ws, &options)?;
    let mut pkg = Package {
        ws: &mut ws,
        language: &xml_language,
        manifest: String::new(),
        spine: String::new(),
    };
    // Keep export filenames and header effect seeds even when earlier images are skipped.
    let mut selected = Vec::new();
    let mut positions = Vec::new();
    if !super::media::plate(&chapter.text) {
        let mut header_index = 0;
        for (i, image) in artwork.into_iter().enumerate() {
            let seed = header_index;
            if image.role == "header" {
                header_index += 1;
            }
            if matches!(image.role.as_str(), "header" | "inline" | "full")
                && art::applies(&image, number)?
            {
                positions.push((i, seed));
                selected.push(image);
            }
        }
    }
    let media = super::media::Media::prepare(
        Path::new(&source_path),
        std::slice::from_ref(&chapter),
        &selected,
        false,
        temp_dir,
        |_| {},
    )?;
    let styles = Typography::new(&options, &fonts.css(), &mut pkg)?;
    let mut images = Vec::new();
    for (slot, image) in media.artwork.iter().enumerate() {
        // Pure image pages supply their own artwork without manual selections.
        let (i, seed) = positions.get(slot).copied().unwrap_or((slot, 0));
        let (ext, data) = art::encode(image, &options, 0, seed)?;
        let name = format!("img{i}.{ext}");
        stage_artwork(pkg.ws, &name, data)?;
        images.push((image, name));
    }
    let layout = ChapterLayout {
        options: &options,
        images: &images,
        styles: &styles,
    };
    let pages = layout.write(&mut pkg, &chapter, index, None)?;

    let mut html = String::new();
    let mut names = BTreeSet::new();
    for page in pages {
        let source = String::from_utf8(ws.read_member(&page)?).map_err(|e| e.to_string())?;
        // Parse and slice the same fragment without enabling DTD processing.
        let source = source
            .strip_prefix(crate::epub::XHTML_PROLOG)
            .ok_or("预览页面缺少 XHTML 声明")?;
        let document = roxmltree::Document::parse(source).map_err(|e| e.to_string())?;
        let body = document
            .root_element()
            .children()
            .find(|node| node.has_tag_name(("http://www.w3.org/1999/xhtml", "body")))
            .ok_or("预览页面缺少正文")?;
        for node in body
            .descendants()
            .filter(|node| node.has_tag_name(("http://www.w3.org/1999/xhtml", "img")))
        {
            if let Some(name) = node.attribute("src") {
                names.insert(name.to_owned());
            }
        }
        for child in body.children() {
            html.push_str(&source[child.range()]);
        }
    }
    // Load images first, with the remaining transfer budget available for fonts.
    let mut assets = Vec::new();
    let mut omitted_assets = 0;
    let mut remaining = MAX_ASSET_BYTES;
    for name in names.iter().map(String::as_str).chain(fonts.names()) {
        let size = ws
            .member_size(name)
            .ok_or_else(|| format!("预览资源不存在：{name}"))?;
        if size > remaining {
            omitted_assets += 1;
            continue;
        }
        remaining -= size;
        assets.push(PreviewAsset {
            name: name.into(),
            data: ws.read_member(name)?,
        });
    }
    let css = String::from_utf8(ws.read_member("book.css")?).map_err(|e| e.to_string())?;
    Ok(ChapterPreview {
        language,
        html,
        css,
        assets,
        omitted_assets,
    })
}
