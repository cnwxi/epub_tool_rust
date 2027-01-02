//! Font encryption using the shared character assignment plan.
use super::plan::{text_member, FontEncryptionPlan};
use super::{
    font_cmap::{rewrite_unicode_cmap, unicode_cmap},
    font_obfuscation::{build_obfuscation_mapping, html_entity_mapping, split_obfuscation_text},
};
use crate::encoding::{encode_epub_text, text_kind_for_path};
use crate::task::{TaskOptions, TaskType};
use crate::{
    epub::EpubWorkspace,
    task::{EpubTask, TaskOutcome, TaskUpdate},
};
use rand::Rng;
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObfuscatedFont {
    /// Rewritten font data with its Unicode cmap rebound to obfuscation glyphs.
    pub data: Vec<u8>,
    /// Source XHTML character to hexadecimal HTML entity replacements.
    pub html_replacements: BTreeMap<char, String>,
    /// Source characters actually present in the font and rebound in its cmap.
    pub obfuscated_text: String,
    /// Punctuation and symbols retained at their original codepoints.
    pub passthrough_text: String,
}

/// Native `encrypt_font` implementation backed by the shared Stylo font plan.
pub struct EncryptFontTask;

impl EpubTask for EncryptFontTask {
    fn task_type(&self) -> TaskType {
        TaskType::EncryptFont
    }

    fn supports_options(&self, options: &TaskOptions) -> bool {
        options.font().is_some()
    }

    fn process(
        &self,
        input: &Path,
        workspace: &mut EpubWorkspace,
        options: &TaskOptions,
        _config: &crate::EngineConfig,
        update: &mut dyn FnMut(TaskUpdate),
    ) -> Result<TaskOutcome, String> {
        let plan = FontEncryptionPlan::build(workspace, input, options)?;
        let text_by_font = plan.collect_target_text(workspace)?;

        let mut replacements = BTreeMap::<String, BTreeMap<char, char>>::new();
        let mut rng = rand::thread_rng();
        for font_path in plan.target_fonts() {
            let font_data = workspace.read_member(font_path)?;
            let text = text_by_font.get(font_path).map_or("", String::as_str);
            let obfuscated = obfuscate_font_data(&font_data, text, &mut rng)?;
            if obfuscated.html_replacements.is_empty() {
                continue;
            }
            let mapping = obfuscated
                .html_replacements
                .into_iter()
                .map(|(source, entity)| Ok((source, entity_target_char(&entity)?)))
                .collect::<Result<BTreeMap<_, _>, String>>()?;
            workspace.insert_member(font_path.clone(), obfuscated.data)?;
            replacements.insert(font_path.clone(), mapping);
        }

        for member in plan.xhtml_members() {
            let source = text_member(workspace, member, "XHTML")?;
            let rewritten = plan.rewrite_xhtml(member, &source, &replacements, None)?;
            workspace.insert_member(
                member.clone(),
                encode_epub_text(&rewritten, text_kind_for_path(member)),
            )?;
        }
        update(TaskUpdate::message(format!(
            "Rust 字体加密完成：处理 {} 个字体、{} 个 XHTML 文件。",
            replacements.len(),
            plan.xhtml_members().len()
        )));
        Ok(TaskOutcome::Success)
    }
}

fn entity_target_char(entity: &str) -> Result<char, String> {
    let codepoint = entity
        .strip_prefix("&#x")
        .and_then(|value| u32::from_str_radix(value.trim_end_matches(';'), 16).ok())
        .ok_or_else(|| format!("无效 HTML 混淆实体: {entity}"))?;
    char::from_u32(codepoint).ok_or_else(|| format!("无效 HTML 混淆码位: {entity}"))
}

/// Moves glyph bindings from source text codepoints to generated obfuscation
/// codepoints while leaving all non-cmap font tables untouched.
pub fn rewrite_cmap_for_obfuscation(
    font_data: &[u8],
    replacements: &BTreeMap<u32, u16>,
    source_text: &str,
) -> Result<Vec<u8>, String> {
    let removed_codepoints: Vec<u32> = source_text.chars().map(u32::from).collect();
    rewrite_unicode_cmap(font_data, replacements, &removed_codepoints)
}

/// Rebinds a single font's cmap and returns the matching XHTML replacement
/// plan. Characters absent from the font cmap are ignored.
pub fn obfuscate_font_data<R: Rng + ?Sized>(
    font_data: &[u8],
    text: &str,
    rng: &mut R,
) -> Result<ObfuscatedFont, String> {
    let cmap = unicode_cmap(font_data)?;
    let cleaned = split_obfuscation_text(text);
    let obfuscated_text = filter_text_in_cmap(&cleaned.obfuscate, &cmap);
    let passthrough_text = filter_text_in_cmap(&cleaned.passthrough, &cmap);
    if obfuscated_text.is_empty() {
        return Ok(ObfuscatedFont {
            data: font_data.to_vec(),
            html_replacements: BTreeMap::new(),
            obfuscated_text,
            passthrough_text,
        });
    }
    let codepoints = build_obfuscation_mapping(&obfuscated_text, &passthrough_text, rng)?;
    let replacements = codepoints
        .iter()
        .map(|(source, target)| {
            let glyph = cmap
                .get(source)
                .copied()
                .ok_or_else(|| format!("字体 cmap 缺少 U+{source:04X}"))?;
            Ok((*target, glyph))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let data = rewrite_cmap_for_obfuscation(font_data, &replacements, &obfuscated_text)?;
    Ok(ObfuscatedFont {
        data,
        html_replacements: html_entity_mapping(&codepoints),
        obfuscated_text,
        passthrough_text,
    })
}

fn filter_text_in_cmap(text: &str, cmap: &BTreeMap<u32, u16>) -> String {
    text.chars()
        .filter(|character| cmap.contains_key(&u32::from(*character)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{obfuscate_font_data, rewrite_cmap_for_obfuscation};
    use rand::{rngs::StdRng, SeedableRng};
    use std::collections::BTreeMap;
    #[test]
    fn rejects_non_font_input() {
        assert!(rewrite_cmap_for_obfuscation(b"not-a-font", &BTreeMap::new(), "你").is_err());
    }

    #[test]
    fn rejects_non_font_input_before_building_an_encryption_plan() {
        let mut rng = StdRng::seed_from_u64(1);
        assert!(obfuscate_font_data(b"not-a-font", "你好", &mut rng).is_err());
    }
}
