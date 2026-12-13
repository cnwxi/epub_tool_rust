use super::{escape, Package};
use crate::typeset::*;
use regex::Regex;
use std::{collections::HashSet, fs};

pub struct Typography {
    rules: Vec<(Regex, bool)>,
    markers: Regex,
    icon: bool,
}
impl Typography {
    pub fn new(o: &TypesetOptions, book: &Book, pkg: &mut Package) -> Result<Self, String> {
        let mut css = String::from(include_str!("book.css"));
        css += &format!(
            ".note,.ref{{{}}}.header{{margin-bottom:{}em}}",
            o.note_css, o.header_margin
        );
        if o.header_height > 0 {
            css += &format!(".header{{max-height:{}px}}", o.header_height)
        }
        let slot = Regex::new("^[a-zA-Z0-9_-]+$").unwrap();
        let mut slots = HashSet::new();
        if !o.fonts.is_empty() {
            let mut chars: HashSet<char> = "目录注0123456789[]↩ "
                .chars()
                .chain(book.title.chars())
                .collect();
            for c in &book.chapters {
                chars.extend(
                    c.text
                        .chars()
                        .chain(c.title.chars())
                        .chain(c.volume.chars()),
                );
            }
            for (i, font) in o.fonts.iter().enumerate() {
                if !slot.is_match(&font.slot) || !slots.insert(&font.slot) {
                    return Err(format!("字体槽名无效或重复：{}", font.slot));
                }
                let src =
                    fs::read(&font.path).map_err(|e| format!("读取字体失败 {}：{e}", font.path))?;
                let (ext, data) = if o.woff2 {
                    ("woff2", fontcull::subset_font_to_woff2(&src, &chars, &[]))
                } else {
                    (
                        if src.starts_with(b"OTTO") {
                            "otf"
                        } else {
                            "ttf"
                        },
                        fontcull::subset_font_data(&src, &chars, &[]),
                    )
                };
                let name = format!("font{i}.{ext}");
                pkg.add(
                    &name,
                    &format!("font/{ext}"),
                    data.map_err(|e| format!("字体子集化失败：{e}"))?,
                    "",
                )?;
                css += &format!("@font-face{{font-family:f-{};src:url({name})}}", font.slot);
            }
        }
        let mut rules = vec![];
        for (i, r) in o.rules.iter().enumerate() {
            if r.pattern.is_empty() {
                return Err("文字规则不能为空".into());
            }
            rules.push((
                Regex::new(&r.pattern).map_err(|e| format!("文字规则 {}：{e}", i + 1))?,
                r.block,
            ));
            css += &format!(".r{i}{{");
            if slot.is_match(&r.slot) {
                css += &format!("font-family:f-{},serif;", r.slot)
            }
            if !r.color.is_empty() {
                css += &format!("color:{};", r.color)
            }
            if r.size > 0. {
                css += &format!("font-size:{}em;", r.size)
            }
            if r.bold {
                css += "font-weight:bold;"
            }
            if r.italic {
                css += "font-style:italic;"
            }
            css += "}";
        }
        css += &o.css;
        pkg.add("book.css", "text/css", css.into_bytes(), "")?;
        let icon = !o.note_icon.is_empty();
        if icon {
            pkg.add(
                "note.png",
                "image/png",
                super::art::icon(&o.note_icon)?.to_vec(),
                "",
            )?;
        }
        Ok(Self {
            rules,
            icon,
            markers: Regex::new(r"\{\{(?:注[:：]([^}]+)|font:([\w-]+)\|([^}]+))\}\}").unwrap(),
        })
    }

    fn inline(&self, text: &str) -> String {
        let mut matches = vec![];
        for (i, (regex, block)) in self.rules.iter().enumerate() {
            if !block {
                for m in regex.find_iter(text).filter(|m| !m.is_empty()) {
                    matches.push((m.start(), i, m.end()));
                }
            }
        }
        matches.sort_unstable();
        let mut start = 0;
        let mut html = String::new();
        for (a, i, b) in matches {
            if a >= start {
                html += &escape(&text[start..a]);
                html += &format!("<span class=\"r{i}\">{}</span>", escape(&text[a..b]));
                start = b;
            }
        }
        html + &escape(&text[start..])
    }

    pub fn paragraph(&self, text: &str, notes: &mut Vec<String>) -> String {
        let mut html = String::new();
        let mut start = 0;
        for cap in self.markers.captures_iter(text) {
            let m = cap.get(0).unwrap();
            html += &self.inline(&text[start..m.start()]);
            if let Some(note) = cap.get(1) {
                let i = notes.len() + 1;
                let label = if self.icon {
                    format!("<img src=\"note.png\" alt=\"注{i}\"/>")
                } else {
                    format!("[注{i}]")
                };
                html+=&format!("<a class=\"ref\" epub:type=\"noteref\" id=\"ref{i}\" href=\"#note{i}\">{label}</a>");
                notes.push(format!("<aside epub:type=\"footnote\" class=\"note\" id=\"note{i}\"><a href=\"#ref{i}\">[注{i}] ↩</a> {}</aside>",escape(note.as_str())));
            } else {
                html += &format!(
                    "<span style=\"font-family:f-{}\">{}</span>",
                    &cap[2],
                    escape(&cap[3])
                )
            }
            start = m.end();
        }
        html += &self.inline(&text[start..]);
        let classes = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, (re, block))| *block && re.is_match(text))
            .map(|(i, _)| format!("r{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("<p class=\"{classes}\">{html}</p>")
    }
}
