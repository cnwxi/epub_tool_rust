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
pub(crate) fn typeset_usage(
    ws: &crate::backend::epub::EpubWorkspace,
) -> Result<TypesetUsage, String> {
    plan::FontEncryptionPlan::typeset_usage(ws)
}
