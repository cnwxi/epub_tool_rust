//! Package primitives shared by reflowable and fixed-layout books.
use super::EpubWorkspace;

pub(crate) const XHTML_PROLOG: &str =
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n";

pub(crate) fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| {
            matches!(c, '\n' | '\t' | '\r') || (*c >= ' ' && *c < '\u{fffe}') || *c > '\u{ffff}'
        })
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl EpubWorkspace {
    pub(crate) fn write_package(&mut self, opf: String) -> Result<(), String> {
        self.insert_member(self.opf_path.clone(), opf.into_bytes())?;
        let container = format!(
            r#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="{}" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
            escape(&self.opf_path)
        );
        self.insert_member("META-INF/container.xml".into(), container.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_points_to_the_written_package() {
        let mut ws = EpubWorkspace::empty(None);
        ws.opf_path = "OPS/A&B.opf".into();
        ws.write_package("<package/>".into()).unwrap();
        let bytes = ws.read_member("META-INF/container.xml").unwrap();
        let doc = roxmltree::Document::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
        let path = doc
            .descendants()
            .find_map(|node| node.attribute("full-path"))
            .unwrap();
        assert_eq!(path, ws.opf_path);
        assert_eq!(ws.read_member(path).unwrap(), b"<package/>");
    }
}
