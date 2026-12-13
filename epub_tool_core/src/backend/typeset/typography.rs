use super::{escape, Package};
use crate::typeset::*;
use regex::Regex;

pub struct Typography {
    rules: Vec<(Regex, bool)>,
    markers: Regex,
    icon: bool,
}
impl Typography {
    pub fn new(o: &TypesetOptions, faces: &str, pkg: &mut Package) -> Result<Self, String> {
        let mut css = String::from(include_str!("book.css"));
        css += &format!(
            ".note,.ref{{{}}}.header{{margin-bottom:{}em}}",
            o.note_css, o.header_margin
        );
        if o.header_height > 0 {
            css += &format!(".header{{max-height:{}px}}", o.header_height)
        }
        let slot = Regex::new("^[a-zA-Z0-9_-]+$").unwrap();
        css += faces;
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
