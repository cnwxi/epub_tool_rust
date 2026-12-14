pub mod decrypt_font;
pub mod encrypt_font;
pub mod font_cmap;
mod font_obfuscation;
mod font_style;
pub mod font_targets;

pub(crate) use decrypt_font::DecryptFontTask;
pub(crate) use encrypt_font::EncryptFontTask;

use std::collections::{HashMap, HashSet};
pub(crate) type TypesetUsage = (HashMap<String, HashSet<char>>, HashSet<char>);

/// Font member paths mapped to assigned characters, and characters not
/// covered by any applicable embedded face in a requested font stack.
pub(crate) fn typeset_usage(
    ws: &crate::backend::epub::EpubWorkspace,
) -> Result<TypesetUsage, String> {
    encrypt_font::FontEncryptionPlan::typeset_usage(ws)
}
