use super::{Book, EpubWorkspace, TaskUpdate, TypesetOptions};
use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    fs,
};

struct Face {
    name: String,
    slots: Vec<String>,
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
                let src = fs::read(path).map_err(err)?;
                let ext = if src.starts_with(b"OTTO") {
                    "otf"
                } else {
                    "ttf"
                };
                let name = format!("font{i}.{ext}");
                ws.insert_member(name.clone(), src)?;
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
        for face in std::mem::take(&mut self.0) {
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
            let mut name = face.name;
            #[cfg(feature = "font")]
            let chars = &chars;
            let data = if o.woff2 {
                name = format!("{}.woff2", name.rsplit_once('.').unwrap().0);
                fontcull::subset_font_to_woff2(&src, chars, &[])
            } else {
                fontcull::subset_font_data(&src, chars, &[])
            }
            .map_err(|e| format!("字体槽 {slots} 子集化失败：{e}"))?;
            log(TaskUpdate::message(format!(
                "字体槽 {slots} 子集化 {} 个字符，{} → {} 字节",
                chars.len(),
                src.len(),
                data.len()
            )));
            ws.insert_member(name.clone(), data)?;
            self.0.push(Face {
                name,
                slots: face.slots,
            });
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
