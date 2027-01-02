//! Shared font analysis and task entry points.
mod decrypt_font;
mod encrypt_font;
mod font_cmap;
mod font_obfuscation;
mod font_style;
mod font_targets;
mod plan;

pub use decrypt_font::OcrModelVerification;
pub(crate) use decrypt_font::{verify_ocr_model_dir, DecryptFontTask};
pub(crate) use encrypt_font::EncryptFontTask;
pub(crate) use font_targets::list_font_targets;

use std::collections::{HashMap, HashSet};
pub(crate) type TypesetUsage = (HashMap<String, HashSet<char>>, HashSet<char>);

/// Font member paths mapped to assigned characters, and characters not
/// covered by any applicable embedded face in a requested font stack.
pub(crate) fn typeset_usage(ws: &crate::epub::EpubWorkspace) -> Result<TypesetUsage, String> {
    plan::FontEncryptionPlan::typeset_usage(ws)
}

fn tag_end(source: &str, start: usize) -> Result<usize, String> {
    let bytes = source.as_bytes();
    let mut index = start + 1;
    let mut quote = None;
    while index < bytes.len() {
        match (quote, bytes[index]) {
            (Some(current), byte) if byte == current => quote = None,
            (None, b'\'' | b'"') => quote = Some(bytes[index]),
            (None, b'>') => return Ok(index),
            _ => {}
        }
        index += 1;
    }
    Err("XHTML 标签未闭合".to_string())
}

#[cfg(test)]
fn true_type_fixture() -> Vec<u8> {
    let hex = include_str!("../../tests/data/ttf-parser-demo.ttf.hex")
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect::<Vec<_>>();
    assert_eq!(hex.len() % 2, 0, "TrueType fixture hex must be even");
    hex.as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).expect("ASCII hex fixture");
            u8::from_str_radix(pair, 16).expect("valid TrueType fixture hex")
        })
        .collect()
}
