use super::encrypt_font::FontEncryptionPlan;
use crate::backend::epub::EpubWorkspace;
use std::path::Path;

/// Lists packaged font families from the same document-scoped Stylo results
/// used by font encryption and decryption.
pub fn list_font_targets(input: &Path) -> Result<Vec<String>, String> {
    let workspace = EpubWorkspace::load(input, None, |_| {})?;
    list_workspace_font_targets(&workspace)
}

fn list_workspace_font_targets(workspace: &EpubWorkspace) -> Result<Vec<String>, String> {
    FontEncryptionPlan::build_for_target_scan(workspace)?
        .used_target_families(workspace)
        .map(|families| families.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::{list_workspace_font_targets, FontEncryptionPlan};
    use crate::backend::epub::EpubWorkspace;
    use std::collections::BTreeMap;

    fn workspace(members: impl IntoIterator<Item = (&'static str, &'static str)>) -> EpubWorkspace {
        EpubWorkspace::from_members(
            members
                .into_iter()
                .map(|(path, data)| (path.to_string(), data.as_bytes().to_vec()))
                .collect::<BTreeMap<_, _>>(),
            "OPS/package.opf".to_string(),
        )
    }

    #[test]
    fn uses_document_scoped_stylo_faces_for_font_targets() {
        let workspace = workspace([
            (
                "OPS/chapter.xhtml",
                r#"<html><head><link rel="stylesheet" href="styles/main.css"/></head><body><p class="first">first</p><p class="nested">nested</p></body></html>"#,
            ),
            (
                "OPS/styles/main.css",
                r#"@import url("nested.css"); @font-face { font-family: MissingFirst; src: url("missing.ttf"), url("../Fonts/target.woff2"); } @font-face { font-family: DeclaredUnused; src: url("../Fonts/unused.ttf"); } .first { font-family: MissingFirst; }"#,
            ),
            (
                "OPS/styles/nested.css",
                r#"@media screen { @font-face { font-family: ActiveNested; src: url("../Fonts/nested.otf"); } .nested { font-family: ActiveNested; } }"#,
            ),
            (
                "OPS/styles/unlinked.css",
                r#"@font-face { font-family: Unlinked; src: url("../Fonts/unlinked.ttf"); }"#,
            ),
            ("OPS/Fonts/target.woff2", "font"),
            ("OPS/Fonts/nested.otf", "font"),
            ("OPS/Fonts/unused.ttf", "font"),
            ("OPS/Fonts/unlinked.ttf", "font"),
        ]);

        assert_eq!(
            list_workspace_font_targets(&workspace).unwrap(),
            ["ActiveNested", "MissingFirst"]
        );
    }

    #[test]
    fn css_scope_limits_font_assignment_and_prefers_the_nearest_scope() {
        let workspace = workspace([
            (
                "OPS/chapter.xhtml",
                r#"<html><head><link rel="stylesheet" href="book.css"/></head><body>
                    <p>外</p>
                    <section class="chapter">
                        <p>内</p>
                        <aside class="note"><p>注</p></aside>
                        <div class="quote"><p>引</p></div>
                    </section>
                </body></html>"#,
            ),
            (
                "OPS/book.css",
                r#"@font-face { font-family: BodyText; src: url(body.ttf); }
                   @font-face { font-family: QuoteText; src: url(quote.ttf); }
                   @scope (.quote) { p { font-family: QuoteText; } }
                   @scope (.chapter) to (.note) { p { font-family: BodyText; } }"#,
            ),
            ("OPS/body.ttf", "font"),
            ("OPS/quote.ttf", "font"),
        ]);
        let plan = FontEncryptionPlan::build_for_target_scan(&workspace).unwrap();
        assert_eq!(
            plan.collect_target_text(&workspace).unwrap(),
            BTreeMap::from([
                ("OPS/body.ttf".to_string(), "内".to_string()),
                ("OPS/quote.ttf".to_string(), "引".to_string()),
            ])
        );
    }

    #[test]
    fn ignores_font_families_used_only_by_hidden_content() {
        let workspace = workspace([
            (
                "OPS/chapter.xhtml",
                r#"<html><head><style>@font-face { font-family: Hidden; src: url("Fonts/hidden.ttf"); } @font-face { font-family: Visible; src: url("Fonts/visible.ttf"); } nav[hidden] { font-family: Hidden; } p { font-family: Visible; }</style></head><body><nav hidden=""><h1>hidden</h1></nav><p>visible</p></body></html>"#,
            ),
            ("OPS/Fonts/hidden.ttf", "font"),
            ("OPS/Fonts/visible.ttf", "font"),
        ]);

        assert_eq!(
            list_workspace_font_targets(&workspace).unwrap(),
            ["Visible"]
        );
    }

    #[test]
    fn includes_inline_font_faces_and_ignores_missing_sources() {
        let workspace = workspace([
            (
                "chapter.xhtml",
                r#"<html><head><title>Metadata title</title><style>@font-face { font-family: Inline; src: url("Fonts/inline.ttf"); } @font-face { font-family: Missing; src: url("Fonts/missing.ttf"); }</style></head><body style="font-family: Inline">text</body></html>"#,
            ),
            ("Fonts/inline.ttf", "font"),
        ]);

        assert_eq!(list_workspace_font_targets(&workspace).unwrap(), ["Inline"]);
    }
}
