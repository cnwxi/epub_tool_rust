use super::{media_type_for, resolve_reference, EpubWorkspace};
use crate::encoding::{decode_epub_text, TextKind};

pub(crate) struct CoverPage {
    pub href: &'static str,
}

impl CoverPage {
    pub fn guide(&self) -> String {
        format!(
            r#"<guide><reference type="cover" title="封面" href="{}"/></guide>"#,
            self.href
        )
    }

    pub fn landmarks(&self) -> String {
        format!(
            r#"<nav epub:type="landmarks" hidden="hidden"><h2>导航</h2><ol><li><a epub:type="cover" href="{}">封面</a></li></ol></nav>"#,
            self.href
        )
    }
}

pub(crate) fn image_href(node: &dom_query::NodeRef<'_>) -> Option<String> {
    node.attr("src")
        .or_else(|| node.attr("href"))
        .or_else(|| node.attr("xlink:href"))
        .map(|v| v.trim().to_owned())
}

pub(crate) fn guide_cover<'a, 'input>(
    opf: &'a roxmltree::Document<'input>,
) -> Option<roxmltree::Node<'a, 'input>> {
    opf.descendants()
        .find(|n| n.has_tag_name("reference") && n.attribute("type") == Some("cover"))
}

// Prefer explicit OPF metadata. Only infer a cover from a dedicated single-image
// cover page, never from an arbitrary first illustration.
pub(crate) fn cover_member(
    ws: &EpubWorkspace,
    opf: &roxmltree::Document<'_>,
) -> Result<Option<String>, String> {
    let cover_id = opf
        .descendants()
        .find(|n| n.has_tag_name("meta") && n.attribute("name") == Some("cover"))
        .and_then(|n| n.attribute("content"));
    let items = || opf.descendants().filter(|n| n.has_tag_name("item"));
    let declared = items()
        .find(|n| {
            n.attribute("properties")
                .unwrap_or_default()
                .split_whitespace()
                .any(|v| v == "cover-image")
        })
        .or_else(|| items().find(|n| cover_id.is_some() && n.attribute("id") == cover_id));
    let guide = guide_cover(opf);
    let named = items().find(|n| {
        n.attribute("href").is_some_and(|s| {
            matches!(
                s.rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str(),
                "cover.xhtml" | "cover.html" | "cover.htm"
            )
        })
    });
    for item in [declared, guide, named].into_iter().flatten() {
        let Some(path) =
            resolve_reference(&ws.opf_path, item.attribute("href").unwrap_or_default())?
        else {
            continue;
        };
        if !ws.contains_member(&path) {
            continue;
        }
        if media_type_for(&path) != "image/svg+xml"
            && (media_type_for(&path).starts_with("image/")
                || item
                    .attribute("media-type")
                    .is_some_and(|v| v.starts_with("image/") && v != "image/svg+xml"))
        {
            return Ok(Some(path));
        }
        let html =
            ws.with_member_bytes(&path, |data| decode_epub_text(data, TextKind::Html, &path))?;
        let doc = dom_query::Document::from(html);
        let images = doc.select("body img, body image");
        if let [node] = images.nodes() {
            if let Some(href) = image_href(node) {
                if let Some(member) =
                    resolve_reference(&path, &href)?.filter(|m| ws.contains_member(m))
                {
                    return Ok(Some(member));
                }
            }
        }
    }
    Ok(None)
}

/// Read the cover only if its uncompressed size fits the caller’s limit.
pub fn read_epub_cover(
    input: &std::path::Path,
    max_bytes: u64,
) -> Result<crate::CoverPreview, String> {
    let workspace = EpubWorkspace::open_lazy(input)?;
    let opf = workspace.read_opf_xml()?;
    let doc = roxmltree::Document::parse(&opf).map_err(|e| e.to_string())?;
    let Some(member) = cover_member(&workspace, &doc)? else {
        return Ok(crate::CoverPreview::Missing);
    };
    let Some(size) = workspace.member_size(&member) else {
        return Ok(crate::CoverPreview::Missing);
    };
    if size > max_bytes {
        return Ok(crate::CoverPreview::TooLarge);
    }
    workspace
        .read_member(&member)
        .map(crate::CoverPreview::Image)
}
