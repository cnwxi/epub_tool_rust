//! Paths and URLs inside an EPUB archive.
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, CONTROLS};

const URL_PATH_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'`')
    .add(b'#')
    .add(b'?');

pub fn normalize_member_path(value: &str) -> Result<String, String> {
    let path = value.replace('\\', "/");
    if path.is_empty() || path.starts_with('/') {
        return Err(format!("EPUB 包含不安全路径: {value}"));
    }
    let mut normalized = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if normalized.pop().is_none() {
                return Err(format!("EPUB 包含不安全路径: {value}"));
            }
            continue;
        }
        normalized.push(part);
    }
    if normalized.is_empty() {
        return Err(format!("EPUB 包含不安全路径: {value}"));
    }
    Ok(normalized.join("/"))
}

pub fn resolve_reference(document_path: &str, reference: &str) -> Result<Option<String>, String> {
    let (path, _) = split_reference_suffix(reference);
    if path.is_empty() || is_external_reference(path) {
        return Ok(None);
    }
    let decoded = percent_decode_str(path)
        .decode_utf8()
        .map_err(|_| format!("EPUB 引用不是有效 UTF-8: {reference}"))?;
    let base = document_path
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let combined = if base.is_empty() {
        decoded.into_owned()
    } else {
        format!("{base}/{decoded}")
    };
    normalize_member_path(&combined).map(Some)
}

pub fn rewrite_reference(reference: &str, document_path: &str, target_path: &str) -> String {
    let (_, suffix) = split_reference_suffix(reference);
    let base = document_path
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let relative = relative_member_path(base, target_path);
    format!(
        "{}{}",
        utf8_percent_encode(&relative, URL_PATH_ENCODE_SET),
        suffix
    )
}

fn split_reference_suffix(reference: &str) -> (&str, &str) {
    let suffix_index = reference
        .char_indices()
        .find_map(|(index, character)| matches!(character, '?' | '#').then_some(index));
    suffix_index.map_or((reference, ""), |index| reference.split_at(index))
}

fn is_external_reference(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with("//")
        || path.contains("://")
        || path.starts_with("data:")
}

pub(crate) fn relative_member_path(from_directory: &str, target_path: &str) -> String {
    let from: Vec<&str> = from_directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let target: Vec<&str> = target_path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let common = from
        .iter()
        .zip(&target)
        .take_while(|(left, right)| left == right)
        .count();
    let mut result = vec![".."; from.len().saturating_sub(common)];
    result.extend_from_slice(&target[common..]);
    if result.is_empty() {
        ".".to_string()
    } else {
        result.join("/")
    }
}

pub(crate) fn extension_of(path: &str) -> String {
    path.rsplit_once('.')
        .map_or_else(String::new, |(_, extension)| extension.to_ascii_lowercase())
}

pub(crate) fn media_type_for(path: &str) -> &'static str {
    match extension_of(path).as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}
