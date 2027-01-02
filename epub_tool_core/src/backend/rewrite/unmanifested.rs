//! Classify opaque ZIP members without treating them as publication resources.
//! Only static references are inspected; no script or stylesheet is executed.

use super::manifest::{ParsedBook, ResourceType};
use crate::backend::epub::{resolve_reference, EpubWorkspace};
use crate::encoding::{decode_epub_text, text_kind_for_path, TextKind};
use cssparser::{Parser, ParserInput, Token as CssToken};
use html5ever::tokenizer::{
    states::RawKind, BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer,
};
use std::{cell::RefCell, collections::BTreeSet};

pub(super) struct OpaqueMembers(BTreeSet<String>);

impl OpaqueMembers {
    pub(super) fn new(book: &ParsedBook, workspace: &EpubWorkspace) -> Self {
        let manifested: BTreeSet<_> = book
            .items
            .iter()
            .map(|item| item.source_path.as_str())
            .collect();
        Self(
            workspace
                .member_names()
                .into_iter()
                .filter(|path| {
                    let path = path.as_str();
                    // Keep the container's own control files under the existing rewrite policy.
                    !matches!(
                        path,
                        "mimetype"
                            | "META-INF/container.xml"
                            | "META-INF/manifest.xml"
                            | "META-INF/metadata.xml"
                            | "META-INF/rights.xml"
                            | "META-INF/signatures.xml"
                    ) && !path.eq_ignore_ascii_case("META-INF/encryption.xml")
                        && path != book.opf_path
                        && !manifested.contains(path)
                })
                .collect(),
        )
    }

    pub(super) fn check_references(
        &self,
        book: &ParsedBook,
        workspace: &EpubWorkspace,
    ) -> Result<(), String> {
        self.check_markup(&book.opf_path, &book.opf)?;
        for item in &book.items {
            let kind = match item.resource_type {
                ResourceType::Text => text_kind_for_path(&item.source_path),
                ResourceType::Css => TextKind::Css,
                _ if !self.0.is_empty()
                    && (Some(item.id.as_str()) == book.toc_id.as_deref()
                        || matches!(
                            item.media_type.as_str(),
                            "image/svg+xml" | "application/smil+xml" | "application/x-dtbncx+xml"
                        )) =>
                {
                    TextKind::Xml
                }
                _ => continue,
            };
            let data = workspace.read_member(&item.source_path)?;
            let source = decode_epub_text(&data, kind, &item.source_path)?;
            if self.0.is_empty() {
                continue;
            }
            if matches!(kind, TextKind::Css) {
                css_references(&source, &mut |value| {
                    self.check_reference(&item.source_path, value)
                })?;
            } else {
                self.check_markup(&item.source_path, &source)?;
            }
        }
        Ok(())
    }

    fn check_markup(&self, path: &str, source: &str) -> Result<(), String> {
        if self.0.is_empty() {
            return Ok(());
        }
        let tokenizer = Tokenizer::new(
            MarkupReferences {
                check: |value: &str| self.check_reference(path, value),
                state: RefCell::new(MarkupState::default()),
            },
            Default::default(),
        );
        let buffer = BufferQueue::default();
        buffer.push_back(source.into());
        let _ = tokenizer.feed(&buffer);
        tokenizer.end();
        let state = tokenizer.sink.state.into_inner();
        if state.has_base_override {
            return Err(format!(
                "{path} 指定了自定义引用基址，无法确认未登记文件是否被引用"
            ));
        }
        state.result
    }

    fn check_reference(&self, source: &str, value: &str) -> Result<(), String> {
        // Ignore malformed and external links here; this is not a general link validator.
        let value = value.trim();
        let (base, value) = match value.strip_prefix('/') {
            Some(path) if !path.starts_with('/') => ("", path),
            _ => (source, value),
        };
        if let Ok(Some(path)) = resolve_reference(base, value) {
            if self.0.contains(&path) {
                return Err(format!(
                    "存在被引用的未登记资源: {path}（引用来源: {source}）"
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_output_paths(
        &self,
        paths: impl IntoIterator<Item = String>,
    ) -> Result<(), String> {
        if self.0.is_empty() {
            return Ok(());
        }
        for output in paths {
            // A file cannot also be a directory in an extracted EPUB.
            let ancestor = output.match_indices('/').map(|(index, _)| &output[..index]);
            let descendant_prefix = format!("{output}/");
            let mut conflict = ancestor
                .chain([output.as_str()])
                .find(|path| self.0.contains(*path))
                .map(str::to_owned);
            if conflict.is_none() {
                conflict = self
                    .0
                    .range(descendant_prefix.clone()..)
                    .next()
                    .cloned()
                    .filter(|path| path.starts_with(&descendant_prefix));
            }
            if let Some(path) = conflict {
                return Err(format!(
                    "未登记文件与 EPUB 重建路径冲突: {path}（输出路径: {output}）"
                ));
            }
        }
        Ok(())
    }

    pub(super) fn into_paths(self) -> Vec<String> {
        self.0.into_iter().collect()
    }
}

struct MarkupReferences<F> {
    check: F,
    state: RefCell<MarkupState>,
}

struct MarkupState {
    style: Option<String>,
    result: Result<(), String>,
    has_base_override: bool,
}

impl Default for MarkupState {
    fn default() -> Self {
        Self {
            style: None,
            result: Ok(()),
            has_base_override: false,
        }
    }
}

impl<F: Fn(&str) -> Result<(), String>> TokenSink for MarkupReferences<F> {
    type Handle = ();

    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        let mut state = self.state.borrow_mut();
        let mut check = |value: &str| (self.check)(value);
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name = tag.name.as_ref().rsplit(':').next().unwrap_or_default();
                for attr in &tag.attrs {
                    let attr_name: &str = attr.name.local.as_ref();
                    let value: &str = &attr.value;
                    if (name == "base" && attr_name == "href") || attr_name == "xml:base" {
                        state.has_base_override |= !value.trim().is_empty();
                    }
                    if state.result.is_err() {
                        continue;
                    }
                    state.result = match attr_name {
                        "href" | "xlink:href" | "src" | "poster" | "background" | "action"
                        | "formaction" | "cite" | "longdesc" | "activestate" | "zy-cover-pic" => {
                            check(value)
                        }
                        "data" if name == "object" => check(value),
                        "placeholder" if !matches!(name, "input" | "textarea") => check(value),
                        "srcset" | "imagesrcset" => srcset_references(value, &mut check),
                        "style" | "fill" | "stroke" | "filter" | "clip-path" | "mask"
                        | "marker-start" | "marker-mid" | "marker-end" => {
                            css_references(value, &mut check)
                        }
                        _ => Ok(()),
                    };
                }
                if tag.self_closing {
                    return TokenSinkResult::Continue;
                }
                match name {
                    "style" => {
                        state.style = Some(String::new());
                        return TokenSinkResult::RawData(RawKind::Rawtext);
                    }
                    "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
                    "title" | "textarea" => return TokenSinkResult::RawData(RawKind::Rcdata),
                    _ => {}
                }
            }
            Token::CharacterTokens(text) => {
                if let Some(style) = &mut state.style {
                    style.push_str(&text);
                }
            }
            Token::TagToken(_) if state.style.is_some() => {
                check_style(&mut state, &mut check);
            }
            Token::EOFToken => check_style(&mut state, &mut check),
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn check_style(state: &mut MarkupState, check: &mut impl FnMut(&str) -> Result<(), String>) {
    if let Some(style) = state.style.take().filter(|_| state.result.is_ok()) {
        let trimmed = style.trim();
        let css = trimmed
            .strip_prefix("<![CDATA[")
            .and_then(|value| value.strip_suffix("]]>"))
            .unwrap_or(trimmed);
        state.result = css_references(css, check);
    }
}

fn srcset_references(
    mut value: &str,
    check: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    loop {
        value = value.trim_start_matches(|c: char| c == ',' || c.is_ascii_whitespace());
        if value.is_empty() {
            return Ok(());
        }
        let end = value
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(value.len());
        let (url, rest) = value.split_at(end);
        check(url.trim_end_matches(','))?;
        value = if url.ends_with(',') {
            rest
        } else {
            rest.split_once(',').map_or("", |(_, tail)| tail)
        };
    }
}

fn css_references(
    source: &str,
    check: &mut impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    css_tokens(&mut parser, check, false, 0)
}

fn css_tokens(
    parser: &mut Parser<'_, '_>,
    check: &mut impl FnMut(&str) -> Result<(), String>,
    strings_are_urls: bool,
    depth: u8,
) -> Result<(), String> {
    if depth >= 128 {
        return Err("CSS 嵌套过深，无法确认未登记文件是否被引用".into());
    }
    let mut import = false;
    while let Ok(token) = parser.next().cloned() {
        let mut nested_strings = None;
        match token {
            CssToken::AtKeyword(name) if name.eq_ignore_ascii_case("import") => {
                import = true;
                continue;
            }
            CssToken::UnquotedUrl(url) => check(&url)?,
            CssToken::QuotedString(url) if import || strings_are_urls => check(&url)?,
            CssToken::Function(name) => {
                nested_strings = Some(
                    ["url", "src", "image-set", "-webkit-image-set", "image"]
                        .iter()
                        .any(|kind| name.eq_ignore_ascii_case(kind)),
                )
            }
            CssToken::CurlyBracketBlock
            | CssToken::SquareBracketBlock
            | CssToken::ParenthesisBlock => nested_strings = Some(false),
            _ => {}
        }
        if let Some(strings) = nested_strings {
            if let Err(cssparser::ParseError {
                kind: cssparser::ParseErrorKind::Custom(error),
                ..
            }) = parser.parse_nested_block(|nested| {
                css_tokens(nested, check, strings, depth + 1)
                    .map_err(|error| nested.new_custom_error::<_, String>(error))
            }) {
                return Err(error);
            }
        }
        import = false;
    }
    Ok(())
}
