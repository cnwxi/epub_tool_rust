//! Update document links and OPF entries after renaming individual assets.
use super::{
    extension_of, media_type_for, paths::rewrite_reference, resolve_reference, EpubWorkspace,
};
use crate::encoding::{decode_epub_text, encode_epub_text, text_kind_for_path, TextKind};
use regex::{Captures, Regex};
use std::sync::LazyLock;

pub(crate) fn rewrite_references(
    workspace: &mut EpubWorkspace,
    replacements: &[(String, String)],
) -> Result<(), String> {
    let document_names: Vec<String> = workspace
        .member_names()
        .into_iter()
        .filter(|name| {
            matches!(
                extension_of(name).as_str(),
                "xhtml" | "html" | "htm" | "css" | "svg" | "ncx"
            )
        })
        .collect();
    for name in document_names {
        let data = workspace.read_member(&name)?;
        let kind = text_kind_for_path(&name);
        let text = decode_epub_text(&data, kind, &name)?;
        workspace.insert_member(
            name.clone(),
            encode_epub_text(&rewrite_document(&text, &name, replacements), kind),
        )?;
    }
    let opf_text = workspace.read_opf_xml()?;
    let opf_with_manifest = rewrite_opf_manifest(&opf_text, &workspace.opf_path, replacements);
    let opf_path = workspace.opf_path.clone();
    workspace.insert_member(
        opf_path.clone(),
        encode_epub_text(
            &rewrite_document(&opf_with_manifest, &opf_path, replacements),
            TextKind::Xml,
        ),
    )?;
    Ok(())
}

fn rewrite_document(
    document: &str,
    document_path: &str,
    replacements: &[(String, String)],
) -> String {
    static REFERENCE_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(\b(?:src|href|xlink:href|poster)\s*=\s*[\"'])([^\"']+)([\"'])"#)
            .expect("valid reference attribute regex")
    });
    static SRCSET_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(\bsrcset\s*=\s*[\"'])([^\"']+)([\"'])"#).expect("valid srcset regex")
    });
    static CSS_URL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(url\(\s*[\"']?)([^\"')]+)([\"']?\s*\))"#).expect("valid CSS url regex")
    });
    let rewritten = REFERENCE_ATTRIBUTE.replace_all(document, |captures: &Captures<'_>| {
        format!(
            "{}{}{}",
            &captures[1],
            rewrite_one(&captures[2], document_path, replacements),
            &captures[3]
        )
    });
    let rewritten = SRCSET_ATTRIBUTE.replace_all(&rewritten, |captures: &Captures<'_>| {
        format!(
            "{}{}{}",
            &captures[1],
            rewrite_srcset(&captures[2], document_path, replacements),
            &captures[3]
        )
    });
    CSS_URL
        .replace_all(&rewritten, |captures: &Captures<'_>| {
            format!(
                "{}{}{}",
                &captures[1],
                rewrite_one(&captures[2], document_path, replacements),
                &captures[3]
            )
        })
        .into_owned()
}

fn rewrite_srcset(value: &str, document_path: &str, replacements: &[(String, String)]) -> String {
    let mut output = String::new();
    let mut position = 0;
    while position < value.len() {
        let remaining = &value[position..];
        let Some(character) = remaining.chars().next() else {
            break;
        };
        if character.is_whitespace() || character == ',' {
            output.push(character);
            position += character.len_utf8();
            continue;
        }
        let start = position;
        let data_uri = value[start..].to_ascii_lowercase().starts_with("data:");
        while position < value.len() {
            let character = value[position..]
                .chars()
                .next()
                .expect("position is in bounds");
            if character.is_whitespace() || (!data_uri && character == ',') {
                break;
            }
            position += character.len_utf8();
        }
        let raw = &value[start..position];
        let url = raw.strip_suffix(',').unwrap_or(raw);
        output.push_str(&rewrite_one(url, document_path, replacements));
        output.push_str(&raw[url.len()..]);
    }
    output
}

fn rewrite_one(reference: &str, document_path: &str, replacements: &[(String, String)]) -> String {
    let Ok(Some(source)) = resolve_reference(document_path, reference) else {
        return reference.to_string();
    };
    replacements
        .iter()
        .find(|(old, _)| old == &source)
        .map_or_else(
            || reference.to_string(),
            |(_, target)| rewrite_reference(reference, document_path, target),
        )
}

fn rewrite_opf_manifest(opf: &str, opf_path: &str, replacements: &[(String, String)]) -> String {
    static OPF_ITEM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)(<item\b)([^>]*)(/?>)"#).expect("valid OPF item regex")
    });
    static OPF_HREF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(\bhref\s*=\s*[\"'])([^\"']+)([\"'])"#).expect("valid href regex")
    });
    static OPF_MEDIA_TYPE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(\bmedia-type\s*=\s*[\"'])([^\"']+)([\"'])"#)
            .expect("valid media type regex")
    });
    OPF_ITEM
        .replace_all(opf, |captures: &Captures<'_>| {
            let attributes = &captures[2];
            let Some(href_match) = OPF_HREF.captures(attributes) else {
                return captures[0].to_string();
            };
            let raw_href = &href_match[2];
            let Ok(Some(source)) = resolve_reference(opf_path, raw_href) else {
                return captures[0].to_string();
            };
            let Some((_, target)) = replacements.iter().find(|(old, _)| old == &source) else {
                return captures[0].to_string();
            };
            let rewritten_href = rewrite_reference(raw_href, opf_path, target);
            let attributes = OPF_HREF
                .replace(attributes, format!("${{1}}{rewritten_href}${{3}}"))
                .into_owned();
            let attributes = OPF_MEDIA_TYPE
                .replace(
                    &attributes,
                    format!("${{1}}{}${{3}}", media_type_for(target)),
                )
                .into_owned();
            format!("{}{}{}", &captures[1], attributes, &captures[3])
        })
        .into_owned()
}
