use super::{Book, EpubWorkspace, TaskUpdate, TypesetOptions};
use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Seek},
};

// fontcull's TrueType subsetter drops CFF outlines. Build a Unicode OpenType
// subset for PostScript outlines before considering WOFF2 compression.
fn subset_font(src: &[u8], chars: &HashSet<char>) -> Result<Vec<u8>, String> {
    if !src.starts_with(b"OTTO") {
        return fontcull::subset_font_data(src, chars, &[]).map_err(|e| e.to_string());
    }
    use allsorts::{
        binary::read::ReadScope,
        subset::{subset, CmapTarget, SubsetProfile},
        tables::OpenTypeFont,
    };
    let face = ttf_parser::Face::parse(src, 0).map_err(|e| e.to_string())?;
    let mut ids = vec![0];
    ids.extend(
        chars
            .iter()
            .filter_map(|&c| face.glyph_index(c).map(|id| id.0)),
    );
    ids.sort_unstable();
    ids.dedup();
    let font = ReadScope::new(src)
        .read::<OpenTypeFont<'_>>()
        .map_err(|e| e.to_string())?;
    let provider = font.table_provider(0).map_err(|e| e.to_string())?;
    subset(
        &provider,
        &ids,
        &SubsetProfile::Minimal,
        CmapTarget::Unicode,
    )
    .map_err(|e| e.to_string())
}

struct Face {
    name: String,
    slots: Vec<String>,
}

impl Face {
    fn choose_subset(
        &mut self,
        subset: Vec<u8>,
        candidate: Result<Vec<u8>, fontcull::SubsetError>,
        log: &mut dyn FnMut(TaskUpdate),
    ) -> Result<Vec<u8>, String> {
        let slots = self.slots.join(", ");
        let (stem, ext) = self.name.rsplit_once('.').unwrap();
        let format = ext.to_ascii_uppercase();
        let woff2 = match candidate {
            Ok(data) => data,
            Err(e) => {
                log(TaskUpdate::message(format!(
                    "字体槽 {slots} 转换 WOFF2 失败，保留 {format} 子集：{e}"
                )));
                return Ok(subset);
            }
        };
        // The EPUB writer deflates both formats, so raw lengths can be misleading.
        let original_size = EpubWorkspace::deflated_size(&subset)?;
        let woff2_size = EpubWorkspace::deflated_size(&woff2)?;
        let (data, decision) = if woff2_size < original_size {
            self.name = format!("{stem}.woff2");
            (woff2, "采用 WOFF2".to_owned())
        } else {
            (subset, format!("保留 {format} 子集"))
        };
        log(TaskUpdate::message(format!(
            "字体槽 {slots} 在 EPUB 内占用 {format} {original_size} 字节，WOFF2 {woff2_size} 字节，{decision}"
        )));
        Ok(data)
    }
}

#[derive(Default)]
pub(super) struct Fonts(Vec<Face>);

impl Fonts {
    pub fn load(ws: &mut EpubWorkspace, o: &TypesetOptions) -> Result<Self, String> {
        let mut fonts = Self::default();
        if o.fonts.is_empty() {
            return Ok(fonts);
        }
        let valid = Regex::new("^[a-zA-Z0-9_-]+$").unwrap();
        let mut slots = HashSet::new();
        let mut paths = HashMap::new();
        for font in &o.fonts {
            if !valid.is_match(&font.slot) || !slots.insert(font.slot.to_ascii_lowercase()) {
                return Err(format!("字体槽名无效或重复：{}", font.slot));
            }
            let err = |e| format!("读取字体失败 {}：{e}", font.path);
            let path = fs::canonicalize(&font.path).map_err(err)?;
            let i = fonts.0.len();
            let index = *paths.entry(path.clone()).or_insert(i);
            if index == i {
                let mut src = fs::File::open(path).map_err(err)?;
                let size = src.metadata().map_err(err)?.len();
                let mut header = [0; 4];
                src.read_exact(&mut header).map_err(err)?;
                src.rewind().map_err(err)?;
                let ext = if &header == b"OTTO" { "otf" } else { "ttf" };
                let name = format!("font{i}.{ext}");
                ws.stage_asset(name.clone(), &mut src, size)?;
                fonts.0.push(Face {
                    name,
                    slots: Vec::new(),
                });
            }
            fonts.0[index].slots.push(font.slot.clone());
        }
        Ok(fonts)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|f| f.name.as_str())
    }

    pub fn css(&self) -> String {
        let mut css = String::new();
        for face in &self.0 {
            for slot in &face.slots {
                css += &format!("@font-face{{font-family:f-{slot};src:url({})}}", face.name);
            }
        }
        css
    }

    pub fn manifest(&self) -> String {
        self.names()
            .map(|file| {
                let ext = file.rsplit_once('.').unwrap().1;
                format!(r#"<item id="{file}" href="{file}" media-type="font/{ext}" />"#)
            })
            .collect()
    }

    pub fn subset(
        &mut self,
        ws: &mut EpubWorkspace,
        o: &TypesetOptions,
        _book: &Book,
        log: &mut dyn FnMut(TaskUpdate),
    ) -> Result<(), String> {
        let original_css = self.css();
        let original_manifest = self.manifest();
        #[cfg(feature = "font")]
        let (mut usage, missing) = crate::backend::font::typeset_usage(ws)?;
        #[cfg(feature = "font")]
        if !missing.is_empty() {
            let mut missing: Vec<_> = missing.into_iter().collect();
            missing.sort_unstable();
            let sample: String = missing.iter().take(16).collect();
            log(TaskUpdate::message(format!(
                "嵌入字体缺少 {} 个字符，需阅读器回退，例如 {sample}",
                missing.len()
            )));
        }
        #[cfg(not(feature = "font"))]
        let all: HashSet<char> = {
            log(TaskUpdate::message("未启用字体分析，按全书字符集生成子集"));
            let mut chars: HashSet<char> = "目录注0123456789[]↩ "
                .chars()
                .chain(_book.title.chars())
                .chain(_book.front_matter.chars())
                .chain(_book.back_matter.chars())
                .chain("书前后说明".chars())
                .collect();
            for c in &_book.chapters {
                chars.extend(
                    c.text
                        .chars()
                        .chain(c.title.chars())
                        .chain(c.volume.chars()),
                );
            }
            chars
        };
        for mut face in std::mem::take(&mut self.0) {
            let slots = face.slots.join(", ");
            #[cfg(feature = "font")]
            let chars = usage.remove(&face.name).unwrap_or_default();
            #[cfg(not(feature = "font"))]
            let chars = &all;
            if chars.is_empty() {
                ws.take_member_storage(&face.name);
                log(TaskUpdate::message(format!(
                    "字体槽 {slots} 没有匹配字符，跳过嵌入"
                )));
                continue;
            }
            let src = ws.read_member(&face.name)?;
            ws.take_member_storage(&face.name);
            let source_size = src.len();
            #[cfg(feature = "font")]
            let chars = &chars;
            let subset =
                subset_font(&src, chars).map_err(|e| format!("字体槽 {slots} 子集化失败：{e}"))?;
            drop(src);
            log(TaskUpdate::message(format!(
                "字体槽 {slots} 子集化 {} 个字符，{} → {} 字节",
                chars.len(),
                source_size,
                subset.len()
            )));
            let data = if o.woff2 {
                let candidate = fontcull::compress_to_woff2(&subset);
                face.choose_subset(subset, candidate, log)?
            } else {
                subset
            };
            ws.insert_member(face.name.clone(), data)?;
            self.0.push(face);
        }
        // Only replace the contiguous blocks emitted by this exporter, never user CSS.
        for (file, old, new) in [
            ("book.css", original_css, self.css()),
            ("book.opf", original_manifest, self.manifest()),
        ] {
            if old != new {
                let text = String::from_utf8(ws.read_member(file)?).map_err(|e| e.to_string())?;
                ws.insert_member(file.into(), text.replacen(&old, &new, 1).into_bytes())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn woff2_selection_uses_deflated_size_and_updates_both_references() {
        // The shorter payload is larger after Deflate.
        let compact: Vec<u8> = (0..=255).collect();
        let repetitive = vec![0; 4096];
        for (subset, candidate, ext) in [
            (&compact, &repetitive, "woff2"),
            (&repetitive, &compact, "otf"),
            (&compact, &compact, "otf"),
        ] {
            let mut fonts = Fonts(vec![Face {
                name: "font0.otf".into(),
                slots: vec!["body".into(), "title".into()],
            }]);
            let selected = fonts.0[0]
                .choose_subset(subset.clone(), Ok(candidate.clone()), &mut |_| {})
                .unwrap();
            assert_eq!(&selected, if ext == "woff2" { candidate } else { subset });
            assert_eq!(fonts.css().matches(&format!("url(font0.{ext})")).count(), 2);
            assert!(fonts
                .manifest()
                .contains(&format!(r#"href="font0.{ext}" media-type="font/{ext}""#)));
        }
    }

    #[test]
    fn woff2_conversion_failure_keeps_original_subset() {
        let mut face = Face {
            name: "font0.ttf".into(),
            slots: vec!["body".into()],
        };
        let mut message = String::new();
        let data = face
            .choose_subset(
                vec![1, 2, 3],
                Err(fontcull::SubsetError::Woff2("test failure".into())),
                &mut |update| message = update.message,
            )
            .unwrap();
        assert_eq!(data, [1, 2, 3]);
        assert_eq!(face.name, "font0.ttf");
        assert!(message.contains("保留 TTF 子集"));
    }
}
