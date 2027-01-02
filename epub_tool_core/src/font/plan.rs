//! Shared character-level font assignment and XHTML traversal.
use super::{
    font_cmap::unicode_cmap,
    font_style::{
        compute_epub_font_document_with_provider, normalize_font_family, ComputedFontMap,
        EpubStylesheetProvider, FontFace, FontFaceResolver, FontRequest,
    },
    tag_end,
};
use crate::encoding::{decode_epub_text, text_kind_for_path, TextKind};
use crate::epub::EpubWorkspace;
use crate::task::{FontTaskOptions, TaskOptions};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::Path,
    sync::{Arc, LazyLock},
};

#[derive(Debug, Clone)]
pub(super) struct FontEncryptionPlan {
    available_font_paths: BTreeSet<String>,
    target_fonts: BTreeSet<String>,
    font_families: BTreeMap<String, BTreeSet<String>>,
    xhtml_members: Vec<String>,
    computed_fonts: BTreeMap<String, ComputedFontMap>,
    font_resolvers: BTreeMap<String, FontFaceResolver>,
}

#[derive(Debug, Clone)]
struct ElementContext {
    name: String,
    font_request: Option<Arc<FontRequest>>,
    rewrites_text: bool,
}

impl FontEncryptionPlan {
    /// Encryption keeps skipping `display: none` subtrees so hidden navigation
    /// stays plaintext for readers that build the table of contents from it.
    pub(super) fn build(
        workspace: &EpubWorkspace,
        input: &Path,
        options: &TaskOptions,
    ) -> Result<Self, String> {
        Self::build_for_font_formats(
            workspace,
            selected_families(input, options)?,
            false,
            false,
            false,
        )
    }

    /// Decryption must rewrite hidden text as well. If only visible body text
    /// were OCR'd, the processed font would be removed while hidden navigation
    /// kept its ciphertext, corrupting the table of contents.
    pub(super) fn build_for_decryption(
        workspace: &EpubWorkspace,
        input: &Path,
        options: &TaskOptions,
    ) -> Result<Self, String> {
        Self::build_for_font_formats(
            workspace,
            selected_families(input, options)?,
            true,
            false,
            true,
        )
    }

    /// The font picker only advertises families used by rendered content, so
    /// this scan keeps skipping `display: none` subtrees.
    pub(super) fn build_for_target_scan(workspace: &EpubWorkspace) -> Result<Self, String> {
        Self::build_for_font_formats(workspace, None, true, true, false)
    }

    pub(super) fn typeset_usage(workspace: &EpubWorkspace) -> Result<super::TypesetUsage, String> {
        let plan = Self::build_for_target_scan(workspace)?;
        let mut coverage = HashMap::new();
        for path in plan.target_fonts() {
            let cmap = workspace
                .with_member_bytes(path, unicode_cmap)
                .map_err(|err| format!("{path}: {err}"))?;
            coverage.insert(path.as_str(), cmap.into_keys().collect::<HashSet<_>>());
        }
        let (mut used, mut missing) = super::TypesetUsage::default();
        for member in plan.xhtml_members() {
            let source = text_member(workspace, member, "XHTML")?;
            let resolver = plan.font_resolver(member)?;
            // One resolution per unique character and interned computed request.
            let mut seen = HashSet::new();
            walk_xhtml(
                &source,
                plan.computed_font_map(member)?,
                |text, request, _| {
                    for ch in typeset_characters(text) {
                        if ch.is_control() || !seen.insert((std::ptr::from_ref(request), ch)) {
                            continue;
                        }
                        let mut attempted = false;
                        let matched = resolver.resolve_with_coverage(
                            request,
                            ch,
                            |path| coverage.contains_key(path),
                            |path| {
                                attempted = true;
                                coverage[path].contains(&u32::from(ch))
                            },
                        );
                        if let Some(face) = matched {
                            used.entry(face.source.to_owned()).or_default().insert(ch);
                        } else if attempted {
                            missing.insert(ch);
                        }
                    }
                },
            )
            .map_err(|error| format!("{member}: {error}"))?;
        }
        Ok((used, missing))
    }

    fn build_for_font_formats(
        workspace: &EpubWorkspace,
        requested_families: Option<BTreeSet<String>>,
        tolerate_missing_fonts: bool,
        allow_empty_xhtml: bool,
        include_hidden_content: bool,
    ) -> Result<Self, String> {
        for member in workspace.member_names() {
            if !member.to_ascii_lowercase().ends_with(".css") {
                continue;
            }
            let data = workspace.read_member(&member)?;
            decode_epub_text(&data, TextKind::Css, &member)?;
        }
        let xhtml_members: Vec<_> = workspace
            .member_names()
            .into_iter()
            .filter(|member| {
                let lower = member.to_ascii_lowercase();
                lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
            })
            .collect();
        if xhtml_members.is_empty() && !allow_empty_xhtml {
            return Err("EPUB 没有 XHTML 文件，当前 Rust 实现暂不支持".to_string());
        }
        let mut computed_fonts = BTreeMap::new();
        let mut font_resolvers = BTreeMap::new();
        let mut active_faces = Vec::<FontFace>::new();
        let stylesheet_provider = EpubStylesheetProvider::from_workspace(workspace)?;
        for member in &xhtml_members {
            let source = text_member(workspace, member, "XHTML")?;
            let document = compute_epub_font_document_with_provider(
                &source,
                member,
                Arc::clone(&stylesheet_provider),
                include_hidden_content,
            )?;
            for face in &document.faces {
                if !active_faces.contains(face) {
                    active_faces.push(face.clone());
                }
            }
            computed_fonts.insert(member.clone(), document.styles);
            font_resolvers.insert(member.clone(), FontFaceResolver::new(document.faces));
        }
        let available_font_paths = active_faces
            .iter()
            .flat_map(|face| face.sources.iter())
            .filter(|source| workspace.contains_member(source))
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut target_fonts = BTreeSet::new();
        let mut font_families = BTreeMap::<String, BTreeSet<String>>::new();
        for face in &active_faces {
            let family = normalize_font_family(&face.family);
            let is_requested = requested_families
                .as_ref()
                .is_none_or(|requested| requested.contains(&family));
            if !is_requested {
                continue;
            }
            let Some(font_path) = face
                .sources
                .iter()
                .find(|source| available_font_paths.contains(*source))
            else {
                if tolerate_missing_fonts {
                    continue;
                }
                return Err(format!(
                    "@font-face 引用的字体不存在: {}",
                    face.sources.join(", ")
                ));
            };
            if !is_supported_font_path(font_path) {
                return Err(format!("Rust 字体任务暂不支持该格式: {font_path}"));
            }
            target_fonts.insert(font_path.clone());
            font_families
                .entry(font_path.clone())
                .or_default()
                .insert(family);
        }
        Ok(Self {
            available_font_paths,
            target_fonts,
            font_families,
            xhtml_members,
            computed_fonts,
            font_resolvers,
        })
    }

    fn visit_target_characters(
        &self,
        workspace: &EpubWorkspace,
        mut visit: impl FnMut(&str, &str, char),
    ) -> Result<(), String> {
        for member in &self.xhtml_members {
            let source = text_member(workspace, member, "XHTML")?;
            visit_resolved_characters(
                &source,
                self.computed_font_map(member)?,
                self.font_resolver(member)?,
                &self.available_font_paths,
                |_, font, family, character| {
                    if self.target_fonts.contains(font) {
                        visit(font, family, character);
                    }
                },
            )
            .map_err(|error| format!("{member}: {error}"))?;
        }
        Ok(())
    }

    pub(super) fn collect_target_text(
        &self,
        workspace: &EpubWorkspace,
    ) -> Result<BTreeMap<String, String>, String> {
        let mut text_by_font = BTreeMap::<String, String>::new();
        self.visit_target_characters(workspace, |font, _, character| {
            if let Some(text) = text_by_font.get_mut(font) {
                text.push(character);
            } else {
                text_by_font.insert(font.to_owned(), character.to_string());
            }
        })?;
        Ok(text_by_font)
    }

    pub(super) fn used_target_families(
        &self,
        workspace: &EpubWorkspace,
    ) -> Result<BTreeSet<String>, String> {
        let mut families = BTreeSet::new();
        self.visit_target_characters(workspace, |_, family, _| {
            if !families.contains(family) {
                families.insert(family.to_owned());
            }
        })?;
        Ok(families)
    }

    pub(super) fn target_fonts(&self) -> &BTreeSet<String> {
        &self.target_fonts
    }

    /// Families represented by the given font files. Used after OCR so
    /// cleanup only removes CSS for fonts that were actually decrypted.
    pub(super) fn families_for_fonts(&self, fonts: &BTreeSet<String>) -> BTreeSet<String> {
        let mut families = BTreeSet::new();
        for font in fonts {
            if let Some(mapped) = self.font_families.get(font) {
                families.extend(mapped.iter().cloned());
            }
        }
        families
    }

    pub(super) fn xhtml_members(&self) -> &[String] {
        &self.xhtml_members
    }

    pub(super) fn rewrite_xhtml(
        &self,
        member: &str,
        source: &str,
        replacements: &BTreeMap<String, BTreeMap<char, char>>,
        failure_markup: Option<&BTreeMap<String, BTreeMap<char, String>>>,
    ) -> Result<String, String> {
        transform_xhtml(
            source,
            self.computed_font_map(member)?,
            self.font_resolver(member)?,
            &self.available_font_paths,
            replacements,
            failure_markup,
        )
        .map_err(|error| format!("{member}: {error}"))
    }

    fn computed_font_map(&self, member: &str) -> Result<&ComputedFontMap, String> {
        self.computed_fonts
            .get(member)
            .ok_or_else(|| format!("缺少 XHTML 的 Stylo 计算样式: {member}"))
    }

    fn font_resolver(&self, member: &str) -> Result<&FontFaceResolver, String> {
        self.font_resolvers
            .get(member)
            .ok_or_else(|| format!("缺少 XHTML 的 Stylo 字体 face: {member}"))
    }
}

fn is_supported_font_path(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    [".ttf", ".otf", ".woff", ".woff2"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

fn selected_families(
    input: &Path,
    options: &TaskOptions,
) -> Result<Option<BTreeSet<String>>, String> {
    let FontTaskOptions {
        target_font_families_by_file,
        target_font_families,
        ..
    } = options
        .font()
        .ok_or_else(|| "字体任务需要 font options".to_string())?;
    let input_text = input.to_string_lossy();
    let families = target_font_families_by_file
        .get(input_text.as_ref())
        .or_else(|| {
            let canonical_input = std::fs::canonicalize(input).ok()?;
            target_font_families_by_file
                .iter()
                .find(|(source, _)| {
                    std::fs::canonicalize(source).ok().as_ref() == Some(&canonical_input)
                })
                .map(|(_, families)| families)
        })
        .unwrap_or(target_font_families);
    if families.is_empty() {
        return Ok(None);
    }
    families
        .iter()
        .map(|value| {
            let value = normalize_font_family(value);
            (!value.is_empty())
                .then_some(value)
                .ok_or_else(|| "目标字体 family 必须是非空字符串".to_string())
        })
        .collect::<Result<BTreeSet<_>, _>>()
        .map(Some)
}

pub(super) fn text_member(
    workspace: &EpubWorkspace,
    member: &str,
    label: &str,
) -> Result<String, String> {
    if !workspace.contains_member(member) {
        return Err(format!("EPUB 缺少 {label} 文件: {member}"));
    }
    workspace.with_member_bytes(member, |data| {
        decode_epub_text(data, text_kind_for_path(member), member)
    })
}

fn transform_xhtml(
    source: &str,
    computed_fonts: &ComputedFontMap,
    font_resolver: &FontFaceResolver,
    available_font_paths: &BTreeSet<String>,
    replacements: &BTreeMap<String, BTreeMap<char, char>>,
    failure_markup: Option<&BTreeMap<String, BTreeMap<char, String>>>,
) -> Result<String, String> {
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    visit_resolved_characters(
        source,
        computed_fonts,
        font_resolver,
        available_font_paths,
        |offset, font, _, character| {
            let markup = failure_markup
                .and_then(|failures| failures.get(font))
                .and_then(|failures| failures.get(&character));
            let mut buffer = [0; 4];
            let replacement = if let Some(markup) = markup {
                markup.as_str()
            } else if let Some(mapped) = replacements.get(font).and_then(|map| map.get(&character))
            {
                mapped.encode_utf8(&mut buffer)
            } else {
                return;
            };
            output.push_str(&source[cursor..offset]);
            output.push_str(replacement);
            cursor = offset + character.len_utf8();
        },
    )?;
    output.push_str(&source[cursor..]);
    Ok(output)
}

// Report byte offsets in the original XHTML so scans need no output buffer
// and rewrites can copy untouched markup and entities verbatim.
fn visit_resolved_characters(
    source: &str,
    computed_fonts: &ComputedFontMap,
    font_resolver: &FontFaceResolver,
    available_font_paths: &BTreeSet<String>,
    mut visit: impl FnMut(usize, &str, &str, char),
) -> Result<(), String> {
    static HTML_ENTITY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"&(?:#[0-9]+|#[xX][0-9A-Fa-f]+|[A-Za-z][A-Za-z0-9._-]*);")
            .expect("literal entity regex")
    });
    walk_xhtml(source, computed_fonts, |text, request, offset| {
        let mut fragment = |start: usize, end: usize| {
            for (index, character) in text[start..end].char_indices() {
                if let Some(face) = font_resolver.resolve_match(request, character, |source| {
                    available_font_paths.contains(source)
                }) {
                    visit(offset + start + index, face.source, face.family, character);
                }
            }
        };
        let mut cursor = 0;
        for entity in HTML_ENTITY.find_iter(text) {
            fragment(cursor, entity.start());
            cursor = entity.end();
        }
        fragment(cursor, text.len());
    })
}

// Typesetting writes escaped XML text. Decode only once, so a literal "&lt;"
// represented as "&amp;lt;" remains the four characters the reader sees.
fn typeset_characters(mut text: &str) -> impl Iterator<Item = char> + '_ {
    std::iter::from_fn(move || {
        if let Some(rest) = text.strip_prefix('&') {
            if let Some((entity, tail)) = rest.split_once(';') {
                let ch = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ => entity
                        .strip_prefix('#')
                        .and_then(|number| match number.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok(),
                            None => number.parse().ok(),
                        })
                        .and_then(char::from_u32),
                };
                if ch.is_some() {
                    text = tail;
                    return ch;
                }
            }
        }
        let mut chars = text.chars();
        let ch = chars.next()?;
        text = chars.as_str();
        Some(ch)
    })
}

fn walk_xhtml(
    source: &str,
    computed_fonts: &ComputedFontMap,
    mut visit: impl FnMut(&str, &FontRequest, usize),
) -> Result<(), String> {
    let mut stack = Vec::<ElementContext>::new();
    let mut cursor = 0;
    let mut marker = 0;
    while cursor < source.len() {
        let next_tag = source[cursor..].find('<').map(|offset| cursor + offset);
        let text_end = next_tag.unwrap_or(source.len());
        if let Some(context) = stack.last().filter(|context| context.rewrites_text) {
            let request = context
                .font_request
                .as_deref()
                .ok_or_else(|| format!("Stylo 未返回 <{}> 的计算字体样式", context.name))?;
            visit(&source[cursor..text_end], request, cursor);
        }
        if text_end == source.len() {
            break;
        }
        if source[text_end..].starts_with("<!--") {
            cursor = terminated_markup_end(source, text_end, "-->", "XHTML 注释")?;
            continue;
        }
        if source[text_end..].starts_with("<![CDATA[") {
            cursor = terminated_markup_end(source, text_end, "]]>", "XHTML CDATA")?;
            continue;
        }
        let end = tag_end(source, text_end)?;
        let tag = &source[text_end..=end];
        cursor = end + 1;
        if tag.starts_with("<?") || tag.starts_with("<!") {
            continue;
        }
        if tag.starts_with("</") {
            let name = tag_name(&tag[2..tag.len() - 1])?;
            let context = stack
                .pop()
                .ok_or_else(|| "XHTML 出现多余闭合标签".to_string())?;
            if context.name != name {
                return Err(format!("XHTML 标签未正确嵌套: </{name}>"));
            }
            continue;
        }
        let inner = &tag[1..tag.len() - 1];
        let name = tag_name(inner.trim_end_matches('/').trim_end())?;
        let empty = inner.trim_end().ends_with('/') || is_void_element(&name);
        let current_marker = marker;
        marker += 1;
        if !empty {
            let font_request = computed_fonts.get_shared(current_marker);
            let suppressed = computed_fonts.is_suppressed(current_marker);
            stack.push(ElementContext {
                rewrites_text: !suppressed && !is_non_rendered_text_element(&name),
                name,
                font_request,
            });
        }
    }
    if !stack.is_empty() {
        return Err("XHTML 标签未闭合".to_string());
    }
    Ok(())
}

fn terminated_markup_end(
    source: &str,
    start: usize,
    terminator: &str,
    label: &str,
) -> Result<usize, String> {
    source[start..]
        .find(terminator)
        .map(|offset| start + offset + terminator.len())
        .ok_or_else(|| format!("{label}未闭合"))
}

fn tag_name(value: &str) -> Result<String, String> {
    let name = value
        .trim_start()
        .split(|character: char| character.is_ascii_whitespace() || character == '/')
        .next()
        .unwrap_or("");
    (!name.is_empty()
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, ':' | '-' | '_')
        }))
    .then(|| name.to_ascii_lowercase())
    .ok_or_else(|| "XHTML 标签名无效".to_string())
}

fn is_void_element(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Text in document metadata and stylesheet/script source is not rendered by
/// the EPUB reading surface, so it must not participate in font glyph mapping.
fn is_non_rendered_text_element(name: &str) -> bool {
    matches!(name, "script" | "style" | "title")
}

#[cfg(test)]
mod tests {
    use super::{transform_xhtml, FontEncryptionPlan};
    use crate::epub::EpubWorkspace;
    use crate::font::font_style::{compute_font_map, parse_font_faces, FontFaceResolver};
    use crate::task::{FontTaskOptions, TaskOptions};
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    #[test]
    fn typeset_uses_visible_decoded_text_and_font_coverage() {
        use crate::font::font_cmap::{rewrite_unicode_cmap, unicode_cmap};
        use std::collections::HashSet;
        let font = blitz_dom::BULLET_FONT;
        let cmap = unicode_cmap(font).unwrap();
        let glyph = *cmap.values().next().unwrap();
        let make_font = |chars: &str| {
            let additions = chars.chars().map(|ch| (u32::from(ch), glyph)).collect();
            rewrite_unicode_cmap(font, &additions, &[]).unwrap()
        };
        let workspace = EpubWorkspace::from_members(BTreeMap::from([
            ("first.otf".into(),make_font("甲&")),
            ("second.otf".into(),make_font("甲乙")),
            ("book.css".into(),br#"
              @font-face { font-family: First; src: url(first.otf); }
              @font-face { font-family: Second; src: url(second.otf); }
              p {font-family:First,Second,serif}
              .hidden {display:none}
            "#.to_vec()),
            ("c1.xhtml".into(),r#"<html><head><link rel="stylesheet" href="book.css"/></head><body><p>甲&amp;&#x4e59;丙</p><p class="hidden">丁</p><div>戊</div></body></html>"#.as_bytes().to_vec())
        ]),"book.opf".into());
        let (used, missing) = crate::font::typeset_usage(&workspace).unwrap();
        assert_eq!(used["first.otf"], HashSet::from(['甲', '&']));
        assert_eq!(used["second.otf"], HashSet::from(['乙']));
        assert_eq!(missing, HashSet::from(['丙']));
    }

    #[test]
    fn maps_processed_font_files_to_their_requested_families() {
        let workspace = EpubWorkspace::from_members(
            BTreeMap::from([
                (
                    "OPS/Text/chapter.xhtml".to_string(),
                    br#"<html><head><link rel="stylesheet" href="../Styles/book.css"/></head><body><p class="first">one</p></body></html>"#.to_vec(),
                ),
                (
                    "OPS/Styles/book.css".to_string(),
                    br#"@font-face { font-family: First; src: url(../Fonts/first.ttf); } @font-face { font-family: Second; src: url(../Fonts/second.ttf); } .first { font-family: First; }"#.to_vec(),
                ),
                ("OPS/Fonts/first.ttf".to_string(), b"font".to_vec()),
                ("OPS/Fonts/second.ttf".to_string(), b"font".to_vec()),
            ]),
            "OPS/package.opf".to_string(),
        );
        let options = TaskOptions::Font(FontTaskOptions {
            target_font_families: vec!["First".to_string(), "Second".to_string()],
            ..Default::default()
        });
        let plan = FontEncryptionPlan::build_for_decryption(
            &workspace,
            Path::new("/tmp/book.epub"),
            &options,
        )
        .expect("decryption plan");

        assert_eq!(
            plan.families_for_fonts(&BTreeSet::from(["OPS/Fonts/first.ttf".to_string()])),
            BTreeSet::from(["first".to_string()])
        );
    }

    #[test]
    fn decryption_rewrites_hidden_navigation_text_with_the_same_font_plan() {
        let xhtml = r#"<html><head><link rel="stylesheet" href="../Styles/book.css"/></head><body><nav hidden=""><a href="ch1.xhtml">甲</a></nav><p>甲</p></body></html>"#;
        let workspace = EpubWorkspace::from_members(
            BTreeMap::from([
                (
                    "OPS/Text/chapter.xhtml".to_string(),
                    xhtml.as_bytes().to_vec(),
                ),
                (
                    "OPS/Styles/book.css".to_string(),
                    br#"@font-face { font-family: Target; src: url(../Fonts/target.ttf); } nav a, p { font-family: Target; }"#.to_vec(),
                ),
                ("OPS/Fonts/target.ttf".to_string(), b"font".to_vec()),
            ]),
            "OPS/package.opf".to_string(),
        );
        let options = TaskOptions::Font(FontTaskOptions {
            target_font_families: vec!["Target".to_string()],
            ..Default::default()
        });
        let encryption_plan =
            FontEncryptionPlan::build(&workspace, Path::new("/tmp/book.epub"), &options)
                .expect("encryption plan");
        assert_eq!(
            encryption_plan
                .collect_target_text(&workspace)
                .expect("encryption target text")
                .get("OPS/Fonts/target.ttf")
                .map(String::as_str),
            Some("甲"),
            "encryption intentionally skips non-rendered navigation text"
        );

        let decryption_plan = FontEncryptionPlan::build_for_decryption(
            &workspace,
            Path::new("/tmp/book.epub"),
            &options,
        )
        .expect("decryption plan");
        assert_eq!(
            decryption_plan
                .collect_target_text(&workspace)
                .expect("decryption target text")
                .get("OPS/Fonts/target.ttf")
                .map(String::as_str),
            Some("甲甲"),
            "OCR decryption must see hidden navigation text"
        );

        let replacements = BTreeMap::from([(
            "OPS/Fonts/target.ttf".to_string(),
            BTreeMap::from([('甲', '乙')]),
        )]);
        let rewritten = decryption_plan
            .rewrite_xhtml("OPS/Text/chapter.xhtml", xhtml, &replacements, None)
            .expect("rewritten XHTML");
        assert_eq!(rewritten.matches('乙').count(), 2);
        assert!(!rewritten.contains('甲'));
    }

    #[test]
    fn stylo_rewrite_preserves_comments_cdata_entities_and_script_text() {
        let xhtml = r#"<html><head></head><body><p>甲<!-- > 甲 --><![CDATA[甲]]><span>甲</span>&#x7532;𠀀甲&amp;丙甲</p><script>甲</script></body></html>"#;
        let css = r#"
            @font-face { font-family: Target; src: url(../Fonts/target.ttf); }
            p, span, script { font-family: Target; }
        "#;
        let computed = compute_font_map(xhtml, &[css]).expect("Stylo styles");
        let resolver = FontFaceResolver::new(
            parse_font_faces(css, "OPS/Styles/style.css", 0).expect("font faces"),
        );
        let path = "OPS/Fonts/target.ttf".to_string();
        let available = BTreeSet::from([path.clone()]);
        let replacements = BTreeMap::from([(
            path.clone(),
            BTreeMap::from([('甲', '乙'), ('𠀀', 'A'), ('丙', 'X')]),
        )]);

        let failures =
            BTreeMap::from([(path, BTreeMap::from([('丙', "<em>丙</em>".to_string())]))]);
        let rewritten = transform_xhtml(
            xhtml,
            &computed,
            &resolver,
            &available,
            &replacements,
            Some(&failures),
        )
        .expect("rewrite XHTML");
        assert_eq!(
            rewritten,
            r#"<html><head></head><body><p>乙<!-- > 甲 --><![CDATA[甲]]><span>乙</span>&#x7532;A乙&amp;<em>丙</em>乙</p><script>甲</script></body></html>"#
        );
    }

    #[test]
    fn stylo_rewrite_skips_title_without_a_computed_style() {
        let xhtml = r#"<html><head><title>Title</title></head><body><p>甲</p></body></html>"#;
        let css = r#"
            @font-face { font-family: Target; src: url(../Fonts/target.ttf); }
            p { font-family: Target; }
        "#;
        let mut computed = compute_font_map(xhtml, &[css]).expect("Stylo styles");
        computed.remove_marker(2);
        let resolver = FontFaceResolver::new(
            parse_font_faces(css, "OPS/Styles/style.css", 0).expect("font faces"),
        );
        let path = "OPS/Fonts/target.ttf".to_string();
        let available = BTreeSet::from([path.clone()]);
        let replacements = BTreeMap::from([(path, BTreeMap::from([('甲', '乙')]))]);

        let rewritten =
            transform_xhtml(xhtml, &computed, &resolver, &available, &replacements, None)
                .expect("title metadata does not need a computed font style");

        assert_eq!(
            rewritten,
            r#"<html><head><title>Title</title></head><body><p>乙</p></body></html>"#
        );
    }

    #[test]
    fn stylo_rewrite_skips_hidden_subtrees_without_failing() {
        let xhtml =
            r#"<html><head></head><body><nav hidden=""><h1>甲</h1></nav><p>甲</p></body></html>"#;
        let css = r#"
            @font-face { font-family: Target; src: url(../Fonts/target.ttf); }
            h1, p { font-family: Target; }
        "#;
        let computed = compute_font_map(xhtml, &[css]).expect("Stylo styles");
        assert!(computed.is_suppressed(3));
        assert!(computed.is_suppressed(4));
        let resolver = FontFaceResolver::new(
            parse_font_faces(css, "OPS/Styles/style.css", 0).expect("font faces"),
        );
        let path = "OPS/Fonts/target.ttf".to_string();
        let available = BTreeSet::from([path.clone()]);
        let replacements = BTreeMap::from([(path, BTreeMap::from([('甲', '乙')]))]);

        let rewritten =
            transform_xhtml(xhtml, &computed, &resolver, &available, &replacements, None)
                .expect("display:none subtrees have no rendered text to rewrite");

        assert_eq!(
            rewritten,
            r#"<html><head></head><body><nav hidden=""><h1>甲</h1></nav><p>乙</p></body></html>"#
        );
    }

    #[test]
    fn stylo_rewrite_rejects_missing_body_style_without_manual_fallback() {
        let xhtml = r#"<html><head><title>Title</title></head><body><p>甲</p></body></html>"#;
        let css = r#"
            @font-face { font-family: Target; src: url(../Fonts/target.ttf); }
            p { font-family: Target; }
        "#;
        let mut computed = compute_font_map(xhtml, &[css]).expect("Stylo styles");
        computed.remove_marker(4);
        let resolver = FontFaceResolver::new(
            parse_font_faces(css, "OPS/Styles/style.css", 0).expect("font faces"),
        );
        let path = "OPS/Fonts/target.ttf".to_string();
        let available = BTreeSet::from([path.clone()]);
        let replacements = BTreeMap::from([(path, BTreeMap::from([('甲', '乙')]))]);

        let error = transform_xhtml(xhtml, &computed, &resolver, &available, &replacements, None)
            .expect_err("missing body styles must not use a manual inheritance fallback");

        assert!(error.contains("Stylo 未返回 <p> 的计算字体样式"));
    }
}
