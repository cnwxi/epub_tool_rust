use super::{escape, Package};
use crate::typeset::*;
use regex::Regex;

pub struct Typography {
    rules: Vec<(Regex, bool)>,
    markers: Regex,
    icon: bool,
    enlarge_initial: bool,
}
impl Typography {
    pub fn new(o: &TypesetOptions, faces: &str, pkg: &mut Package) -> Result<Self, String> {
        let mut css = String::from(include_str!("book.css"));
        let horizontal = if o.header_left == 0. && o.header_right == 0. {
            "margin-inline:auto;".to_string()
        } else {
            format!(
                "margin-left:{}em;margin-right:{}em;max-width:calc(100% - {}em);",
                o.header_left,
                o.header_right,
                o.header_left + o.header_right
            )
        };
        css += &format!(
            ".header{{margin-top:{}em;margin-bottom:{}em;{horizontal}}}",
            o.header_top, o.header_margin
        );
        let slot = Regex::new("^[a-zA-Z0-9_-]+$").unwrap();
        css += faces;
        for (selector, family, size, color) in [
            (".note", &o.note_slot, o.note_size, &o.note_color),
            (".initial", &o.drop_slot, o.drop_size, &o.drop_color),
        ] {
            css += &format!("{selector}{{");
            if slot.is_match(family) {
                css += &format!("font-family:f-{family},serif;");
            }
            if size > 0. {
                css += &format!("font-size:{size}em;");
            }
            if !color.is_empty() {
                css += &format!("color:{color};");
            }
            css += "}";
        }
        css += &format!(".note,.ref{{{}}}", o.note_css);
        if o.drop_size > 0. {
            let indent = o.initial_indent.max(0.);
            if o.initial_raised {
                css += &format!("p.opening{{text-indent:{indent}em}}");
                css += ".initial{vertical-align:text-bottom;line-height:1}";
            } else {
                css += "p.opening{text-indent:0}.initial{float:left;line-height:1}";
                if indent > 0. {
                    // Measure the spacer in paragraph ems, independent of the initial's size.
                    css += &format!(
                        r#"p.opening:before{{content:"";float:left;width:{indent}em;height:1em}}"#
                    );
                }
                // Keep the float inside short opening paragraphs.
                css += r#"p.opening:after{content:"";display:block;clear:left}"#;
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
            enlarge_initial: o.drop_size > 0.,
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

    pub fn paragraph(&self, text: &str, notes: &mut Vec<String>, opening: &mut bool) -> String {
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
        let mut classes = self
            .rules
            .iter()
            .enumerate()
            .filter(|(_, (re, block))| *block && re.is_match(text))
            .map(|(i, _)| format!("r{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        if *opening
            && self.enlarge_initial
            && !text.chars().all(|c| {
                c.is_whitespace() || matches!(c, '-' | '—' | '=' | '*' | '─' | '━' | '＿' | '_')
            })
        {
            // Locate a text node so inline styling, XML entities and note links stay intact.
            let prefix = "<p xmlns:epub=\"http://www.idpf.org/2007/ops\">";
            let fragment = format!("{prefix}{html}</p>");
            if let Ok(doc) = roxmltree::Document::parse(&fragment) {
                if let Some(node) = doc.descendants().find(|n| {
                    n.is_text()
                        && n.text().is_some_and(|t| !t.trim().is_empty())
                        && !n.ancestors().any(|a| a.has_tag_name("a"))
                }) {
                    let raw = &fragment[node.range()];
                    let len = if raw.starts_with('&') {
                        raw.find(';').unwrap_or(0) + 1
                    } else {
                        raw.chars().next().map_or(0, char::len_utf8)
                    };
                    let start = node.range().start - prefix.len();
                    html.replace_range(
                        start..start + len,
                        &format!("<span class=\"initial\">{}</span>", &raw[..len]),
                    );
                    if !classes.is_empty() {
                        classes.push(' ');
                    }
                    classes.push_str("opening");
                    *opening = false;
                }
            }
        }
        format!("<p class=\"{classes}\">{html}</p>")
    }
}
