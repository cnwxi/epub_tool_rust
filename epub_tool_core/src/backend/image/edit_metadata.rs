use super::image_processing::rewrite_references;
use crate::backend::{
    epub::workspace::{media_type_for, resolve_reference, EpubWorkspace},
    EpubTask, TaskOutcome, TaskUpdate,
};
use crate::encoding::{decode_epub_text, encode_epub_text, TextKind};
use crate::task::{TaskOptions, TaskType};
use image::{ImageFormat, ImageReader};
use regex::Regex;
use std::{fs, io::Cursor, path::Path, sync::LazyLock};

pub struct EditMetadataTask;

pub(crate) fn read_epub_cover(input: &Path, max_bytes: u64) -> Result<crate::CoverPreview, String> {
    let workspace = EpubWorkspace::open_for_typesetting(input)?;
    let opf_path = workspace.opf_path.clone();
    let bytes = workspace.read_member(&opf_path)?;
    let opf = decode_epub_text(&bytes, TextKind::Xml, &opf_path)?;
    let Some(item) = find_cover_item(&opf, &opf_path)? else {
        return Ok(crate::CoverPreview::Missing);
    };
    let Some(href) = item.href else {
        return Ok(crate::CoverPreview::Missing);
    };
    let Some(member) = resolve_reference(&opf_path, &href)? else {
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

impl EpubTask for EditMetadataTask {
    fn task_type(&self) -> TaskType {
        TaskType::EditMetadata
    }

    fn output_suffix(&self, _options: &TaskOptions) -> Result<String, String> {
        Ok("_edit_metadata.epub".into())
    }

    fn supports_options(&self, options: &TaskOptions) -> bool {
        let Some(options) = options.edit_metadata() else {
            return false;
        };
        options
            .cover_path_by_file
            .iter()
            .all(|(input, cover)| !input.is_empty() && Path::new(cover).is_file())
    }

    fn process(
        &self,
        input: &Path,
        workspace: &mut EpubWorkspace,
        options: &TaskOptions,
        _config: &crate::EngineConfig,
        update: &mut dyn FnMut(TaskUpdate),
    ) -> Result<TaskOutcome, String> {
        let cover_path = cover_path_for(input, options);
        let metadata = metadata_for(input, options);
        if cover_path.is_none() && metadata.is_none() {
            return Ok(TaskOutcome::Skip);
        }
        let raw_cover = cover_path
            .as_ref()
            .map(|cover_path| {
                fs::read(cover_path)
                    .map_err(|error| format!("读取封面文件失败 {}: {error}", cover_path.display()))
            })
            .transpose()?;
        let extension = raw_cover.as_deref().map(cover_extension).transpose()?;
        let opf_path = workspace.opf_path.clone();
        let original_opf = workspace.read_member(&opf_path)?;
        let original_xml = decode_epub_text(&original_opf, TextKind::Xml, &opf_path)?;
        let final_xml = metadata.as_ref().is_some_and(|book| {
            !book.original_opf_xml.is_empty()
                && (book.metadata_xml.is_empty() || book.opf_xml != book.original_opf_xml)
        });
        let opf = match metadata.as_ref() {
            Some(book) => crate::backend::metadata::update(&original_xml, book)?,
            None => original_xml.clone(),
        };
        let sync_uid = metadata.as_ref().is_some_and(|book| {
            if book.duokan_enabled {
                has_duokan_primary(&opf) && opf.contains("duokan-body-font")
            } else {
                has_duokan_primary(&original_xml) && !has_duokan_primary(&opf)
            }
        });
        if sync_uid {
            let effective_id = duokan_identifier(&opf)?;
            for member in duokan_ncx_paths(&opf, &opf_path)? {
                let bytes = workspace.read_member(&member)?;
                let text = decode_epub_text(&bytes, TextKind::Xml, &member)?;
                let updated = update_ncx_uid(&text, &effective_id)?;
                workspace.insert_member(member, encode_epub_text(&updated, TextKind::Xml))?;
            }
        }
        let (updated_opf, old_path, new_path) = if let Some(extension) = extension {
            let (planned, old, target) = plan_cover(workspace, &opf, extension)?;
            if final_xml
                && cover_definition(&original_xml, &opf_path) != cover_definition(&opf, &opf_path)
            {
                return Err("完整 OPF 中的封面设置已修改，请按 OPF 中的封面设置处理".into());
            }
            (planned, old, Some(target))
        } else {
            (opf, None, None)
        };
        workspace.insert_member(
            opf_path.clone(),
            encode_epub_text(&updated_opf, TextKind::Xml),
        )?;
        if let (Some(old_path), Some(new_path)) = (old_path, new_path.as_ref()) {
            if old_path != *new_path {
                rewrite_references(workspace, &[(old_path, new_path.clone())])?;
            }
        }
        if let (Some(new_path), Some(raw_cover)) = (new_path, raw_cover) {
            workspace.insert_member(new_path.clone(), raw_cover)?;
            update(TaskUpdate::message(format!("封面已更换为 {new_path}")));
        } else {
            update(TaskUpdate::message("书籍元数据已更新"));
        }
        Ok(TaskOutcome::Success)
    }
}

fn cover_definition(
    opf: &str,
    opf_path: &str,
) -> (
    Option<String>,
    Option<(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    )>,
) {
    let cover_id = find_cover_id(opf);
    let item = find_cover_item(opf, opf_path).ok().flatten().map(|item| {
        (
            item.id,
            item.href,
            attribute(&item.tag, "media-type"),
            attribute(&item.tag, "properties"),
        )
    });
    (cover_id, item)
}

fn plan_cover(
    workspace: &EpubWorkspace,
    opf: &str,
    extension: &str,
) -> Result<(String, Option<String>, String), String> {
    let opf_path = workspace.opf_path.as_str();
    let existing_cover = find_cover_item(opf, opf_path)?;
    let old_path = existing_cover
        .as_ref()
        .and_then(|item| item.href.as_deref())
        .map(|href| resolve_reference(opf_path, href))
        .transpose()?
        .flatten();
    let preferred_dir = old_path
        .as_deref()
        .and_then(parent_path)
        .unwrap_or_else(|| {
            let opf_dir = parent_path(opf_path).unwrap_or_default();
            if opf_dir.is_empty() {
                "Images".to_string()
            } else {
                format!("{opf_dir}/Images")
            }
        });
    let preferred_path = format!("{preferred_dir}/cover{extension}");
    let new_path = unique_path(&preferred_path, workspace, old_path.as_deref());
    let (rewritten, cover_id) = if let Some(item) = existing_cover {
        let cover_id = item.id.clone().unwrap_or_else(|| next_cover_id(opf));
        (
            replace_item(opf, opf_path, &item, &cover_id, &new_path),
            cover_id,
        )
    } else {
        let cover_id = next_cover_id(opf);
        (
            insert_cover_item(opf, opf_path, &cover_id, &new_path)?,
            cover_id,
        )
    };

    let xml = ensure_cover_metadata(&rewritten, &cover_id)?;
    Ok((xml, old_path, new_path))
}

fn has_duokan_primary(opf: &str) -> bool {
    roxmltree::Document::parse(opf).is_ok_and(|doc| {
        doc.root_element().attribute("unique-identifier") == Some("duokan-book-id")
    })
}

fn duokan_identifier(opf: &str) -> Result<String, String> {
    let doc = roxmltree::Document::parse(opf).map_err(|error| error.to_string())?;
    let package = doc.root_element();
    let id = package
        .attribute("unique-identifier")
        .unwrap_or("duokan-book-id");
    doc.descendants()
        .find(|node| {
            node.has_tag_name(("http://purl.org/dc/elements/1.1/", "identifier"))
                && node.attribute("id") == Some(id)
        })
        .and_then(|node| node.text())
        .map(str::to_owned)
        .ok_or("无法读取书籍主标识符".into())
}

fn duokan_ncx_paths(opf: &str, opf_path: &str) -> Result<Vec<String>, String> {
    let doc = roxmltree::Document::parse(opf).map_err(|error| error.to_string())?;
    let mut paths = Vec::new();
    if let Some(manifest) = doc
        .root_element()
        .children()
        .find(|node| node.has_tag_name("manifest"))
    {
        for item in manifest.children().filter(|node| {
            node.has_tag_name("item")
                && node.attribute("media-type") == Some("application/x-dtbncx+xml")
        }) {
            if let Some(href) = item.attribute("href") {
                if let Some(path) = resolve_reference(opf_path, href)? {
                    paths.push(path);
                }
            }
        }
    }
    Ok(paths)
}

fn update_ncx_uid(ncx: &str, identifier: &str) -> Result<String, String> {
    let doc = roxmltree::Document::parse(ncx).map_err(|error| error.to_string())?;
    let uid = doc
        .descendants()
        .find(|node| node.has_tag_name("meta") && node.attribute("name") == Some("dtb:uid"));
    let Some(uid) = uid else {
        return Ok(ncx.to_owned());
    };
    let value = uid
        .attribute_node("content")
        .ok_or("NCX dtb:uid 缺少 content 属性")?;
    if value.value() == identifier {
        return Ok(ncx.to_owned());
    }
    let mut output = ncx.to_owned();
    output.replace_range(
        value.range_value(),
        &identifier
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;"),
    );
    roxmltree::Document::parse(&output).map_err(|error| error.to_string())?;
    Ok(output)
}

fn metadata_for(input: &Path, options: &TaskOptions) -> Option<crate::typeset::Book> {
    let mapping = &options.edit_metadata()?.metadata_by_file;
    let input_text = input.to_string_lossy();
    mapping.get(input_text.as_ref()).cloned().or_else(|| {
        let canonical = fs::canonicalize(input).ok()?;
        mapping.iter().find_map(|(path, book)| {
            (fs::canonicalize(path).ok().as_ref() == Some(&canonical)).then(|| book.clone())
        })
    })
}

struct CoverItem {
    start: usize,
    end: usize,
    tag: String,
    id: Option<String>,
    href: Option<String>,
}

fn cover_path_for(input: &Path, options: &TaskOptions) -> Option<std::path::PathBuf> {
    let mapping = &options.edit_metadata()?.cover_path_by_file;
    let input_text = input.to_string_lossy();
    mapping
        .get(input_text.as_ref())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            let canonical_input = fs::canonicalize(input).ok()?;
            mapping.iter().find_map(|(source, cover)| {
                (fs::canonicalize(source).ok().as_ref() == Some(&canonical_input))
                    .then(|| std::path::PathBuf::from(cover))
            })
        })
}

fn cover_extension(data: &[u8]) -> Result<&'static str, String> {
    let reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|error| format!("识别封面格式失败: {error}"))?;
    let format = reader
        .format()
        .ok_or_else(|| "封面不是有效图片".to_string())?;
    reader
        .decode()
        .map_err(|error| format!("封面不是有效图片: {error}"))?;
    match format {
        ImageFormat::Jpeg => Ok(".jpg"),
        ImageFormat::Png => Ok(".png"),
        ImageFormat::WebP => Ok(".webp"),
        _ => Err("封面仅支持 JPG、PNG 或 WebP".to_string()),
    }
}

fn find_cover_item(opf: &str, opf_path: &str) -> Result<Option<CoverItem>, String> {
    static COVER_ITEM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?is)<item\b[^>]*>"#).expect("valid item regex"));
    let cover_id = find_cover_id(opf);
    for item in COVER_ITEM.find_iter(opf) {
        let tag = item.as_str();
        let properties = attribute(tag, "properties").unwrap_or_default();
        let id = attribute(tag, "id");
        if properties
            .split_whitespace()
            .any(|value| value == "cover-image")
            || cover_id
                .as_deref()
                .is_some_and(|cover_id| id.as_deref() == Some(cover_id))
        {
            let href = attribute(tag, "href");
            if let Some(href) = &href {
                resolve_reference(opf_path, href)?;
            }
            return Ok(Some(CoverItem {
                start: item.start(),
                end: item.end(),
                tag: tag.to_string(),
                id,
                href,
            }));
        }
    }
    Ok(None)
}

fn find_cover_id(opf: &str) -> Option<String> {
    static COVER_META: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?is)<meta\b[^>]*>"#).expect("valid meta regex"));
    let cover_id = COVER_META.find_iter(opf).find_map(|item| {
        (attribute(item.as_str(), "name").as_deref() == Some("cover"))
            .then(|| attribute(item.as_str(), "content"))
            .flatten()
    });
    cover_id
}

fn replace_item(
    opf: &str,
    opf_path: &str,
    item: &CoverItem,
    cover_id: &str,
    new_path: &str,
) -> String {
    let properties = attribute(&item.tag, "properties").unwrap_or_default();
    let mut properties: Vec<&str> = properties.split_whitespace().collect();
    if !properties.contains(&"cover-image") {
        properties.push("cover-image");
    }
    properties.sort_unstable();
    properties.dedup();
    let tag = set_attribute(&item.tag, "id", cover_id);
    let tag = set_attribute(&tag, "href", &relative_from_opf(opf_path, new_path));
    let tag = set_attribute(&tag, "media-type", media_type_for(new_path));
    let tag = set_attribute(&tag, "properties", &properties.join(" "));
    format!("{}{}{}", &opf[..item.start], tag, &opf[item.end..])
}

fn insert_cover_item(
    opf: &str,
    opf_path: &str,
    cover_id: &str,
    new_path: &str,
) -> Result<String, String> {
    static MANIFEST_OPEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?is)<manifest\b[^>]*>"#).expect("valid manifest regex"));
    let manifest = MANIFEST_OPEN
        .find(opf)
        .ok_or_else(|| "OPF 缺少 manifest".to_string())?;
    let item = format!(
        "\n    <item id=\"{cover_id}\" href=\"{}\" media-type=\"{}\" properties=\"cover-image\"/>",
        relative_from_opf(opf_path, new_path),
        media_type_for(new_path),
    );
    if manifest.as_str().ends_with("/>") {
        return Ok(format!(
            "{}>{item}</manifest>{}",
            &opf[..manifest.end() - 2],
            &opf[manifest.end()..]
        ));
    }
    Ok(format!(
        "{}{}{}",
        &opf[..manifest.end()],
        item,
        &opf[manifest.end()..]
    ))
}

fn ensure_cover_metadata(opf: &str, cover_id: &str) -> Result<String, String> {
    static COVER_META: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?is)<meta\b[^>]*>"#).expect("valid meta regex"));
    if let Some(meta) = COVER_META
        .find_iter(opf)
        .find(|item| attribute(item.as_str(), "name").as_deref() == Some("cover"))
    {
        let updated = set_attribute(meta.as_str(), "content", cover_id);
        return Ok(format!(
            "{}{}{}",
            &opf[..meta.start()],
            updated,
            &opf[meta.end()..]
        ));
    }
    if let Some(meta) = Regex::new(r"<metadata\b[^>]*/>").unwrap().find(opf) {
        return Ok(format!(
            "{}><meta name=\"cover\" content=\"{cover_id}\"/></metadata>{}",
            &opf[..meta.end() - 2],
            &opf[meta.end()..]
        ));
    }
    if let Some(index) = opf.find("</metadata>") {
        return Ok(format!(
            "{}    <meta name=\"cover\" content=\"{cover_id}\"/>\n{}",
            &opf[..index],
            &opf[index..]
        ));
    }
    static PACKAGE_OPEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?is)<package\b[^>]*>"#).expect("valid package regex"));
    let package = PACKAGE_OPEN
        .find(opf)
        .ok_or_else(|| "OPF 缺少 package 节点".to_string())?;
    Ok(format!(
        "{}\n  <metadata>\n    <meta name=\"cover\" content=\"{cover_id}\"/>\n  </metadata>{}",
        &opf[..package.end()],
        &opf[package.end()..]
    ))
}

fn next_cover_id(opf: &str) -> String {
    static COVER_ITEM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?is)<item\b[^>]*>"#).expect("valid item regex"));
    let ids: Vec<String> = COVER_ITEM
        .find_iter(opf)
        .filter_map(|item| attribute(item.as_str(), "id"))
        .collect();
    let mut candidate = "cover-image".to_string();
    let mut index = 2;
    while ids.contains(&candidate) {
        candidate = format!("cover-image-{index}");
        index += 1;
    }
    candidate
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let pattern = crate::backend::util::cached_regex(&format!(
        r#"(?is)\b{}\s*=\s*[\"']([^\"']*)[\"']"#,
        regex::escape(name)
    ))
    .expect("valid attribute regex");
    pattern
        .captures(tag)
        .map(|captures| captures[1].to_string())
}

fn set_attribute(tag: &str, name: &str, value: &str) -> String {
    let pattern = crate::backend::util::cached_regex(&format!(
        r#"(?is)(\b{}\s*=\s*[\"'])([^\"']*)([\"'])"#,
        regex::escape(name)
    ))
    .expect("valid attribute regex");
    if pattern.is_match(tag) {
        return pattern
            .replace(tag, format!("${{1}}{value}${{3}}"))
            .into_owned();
    }
    let close = tag
        .rfind("/>")
        .or_else(|| tag.rfind('>'))
        .expect("item tag closes");
    format!("{} {}=\"{}\"{}", &tag[..close], name, value, &tag[close..])
}

fn parent_path(path: &str) -> Option<String> {
    path.rsplit_once('/').map(|(parent, _)| parent.to_string())
}

fn relative_from_opf(opf_path: &str, target: &str) -> String {
    let opf_dir = parent_path(opf_path).unwrap_or_default();
    relative_path(&opf_dir, target)
}

fn relative_path(from_directory: &str, target: &str) -> String {
    let from: Vec<&str> = from_directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let target: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
    let common = from
        .iter()
        .zip(&target)
        .take_while(|(left, right)| left == right)
        .count();
    let mut relative = vec![".."; from.len().saturating_sub(common)];
    relative.extend_from_slice(&target[common..]);
    relative.join("/")
}

fn unique_path(preferred: &str, workspace: &EpubWorkspace, current: Option<&str>) -> String {
    if current == Some(preferred) || !workspace.contains_member(preferred) {
        return preferred.to_string();
    }
    let (base, extension) = preferred.rsplit_once('.').unwrap_or((preferred, ""));
    let mut index = 2;
    loop {
        let candidate = format!("{base}-{index}.{extension}");
        if !workspace.contains_member(&candidate) {
            return candidate;
        }
        index += 1;
    }
}
