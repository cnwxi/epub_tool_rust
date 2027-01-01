use super::{Artwork, Chapter, EpubWorkspace};
use crate::backend::epub::cover::cover_member;
use crate::encoding::{decode_epub_text, TextKind};
use regex::Regex;
use std::{collections::BTreeMap, fs::File, io::Read, path::Path, sync::LazyLock};

fn check_cover(path: &Path) -> image::ImageResult<()> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    if reader.format() == Some(image::ImageFormat::Gif) {
        // Preserve GIF data without decoding the first frame into a static image.
        reader.into_inner().read_exact(&mut [0; 10])?;
    } else {
        reader.into_dimensions()?;
    }
    Ok(())
}

fn same_bytes(left: &Path, right: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (File::open(left)?, File::open(right)?);
    let mut first = [0u8; 16384];
    let mut second = [0u8; 16384];
    loop {
        let n = a.read(&mut first)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut second[..n])?;
        if first[..n] != second[..n] {
            return Ok(false);
        }
    }
}

pub(super) static MARKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{(插图|图页):([0-9]+-[0-9a-f]{8})\}\}").unwrap());

pub(super) fn plate(text: &str) -> bool {
    !text.trim().is_empty()
        && text.trim().lines().all(|line| {
            MARKER
                .captures(line.trim())
                .is_some_and(|c| &c[1] == "图页" && c[0].len() == line.trim().len())
        })
}

// Keep temporary originals alive across compression trials. Only referenced
// archive members are streamed out, once per book, under generated names.
pub(super) struct Media {
    staging: EpubWorkspace,
    pub artwork: Vec<Artwork>,
}

impl Media {
    pub fn prepare(
        input: &Path,
        chapters: &[Chapter],
        manual: &[Artwork],
        inherit: bool,
        temp: Option<&Path>,
        mut warn: impl FnMut(String),
    ) -> Result<Self, String> {
        let mut result = Self {
            staging: EpubWorkspace::empty(temp),
            artwork: manual.to_vec(),
        };
        if !input
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("epub"))
        {
            return Ok(result);
        }
        let mut wanted = BTreeMap::new();
        for chapter in chapters {
            for cap in MARKER.captures_iter(&chapter.text) {
                let role = if &cap[1] == "图页" {
                    "source-page"
                } else {
                    "source"
                };
                wanted.entry(cap[2].to_string()).or_insert(role);
            }
        }
        let cover = inherit && !manual.iter().any(|a| a.role == "cover");
        if wanted.is_empty() && (!cover || !input.is_file()) {
            if cover {
                warn("源书缺失，无法继承原封面".into())
            }
            return Ok(result);
        }
        let ws = EpubWorkspace::open_for_typesetting(input)
            .map_err(|e| format!("无法读取原书图片，请恢复源 EPUB：{e}"))?;
        let mut members = BTreeMap::new();
        if cover {
            let xml =
                decode_epub_text(&ws.read_member(&ws.opf_path)?, TextKind::Xml, &ws.opf_path)?;
            let opf = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
            match cover_member(&ws, &opf) {
                Ok(Some(name)) => {
                    members.insert(ws.image_key(&name)?, (name, "cover"));
                }
                Ok(None) => {}
                Err(e) => warn(format!("无法识别原封面：{e}")),
            }
        }
        let shared_cover = members.keys().any(|key| wanted.contains_key(key));
        for (key, role) in wanted {
            let member = ws.source_image_member(&key)?;
            members.entry(key).or_insert((member, role));
        }
        // ZIP CRC and size only identify candidates. Compare their bytes before
        // sharing a file. Process the cover first so it keeps its cover sizing.
        let mut candidates: BTreeMap<(String, u64), Vec<usize>> = BTreeMap::new();
        let mut members = members.into_iter().collect::<Vec<_>>();
        members.sort_by_key(|(_, (_, role))| *role != "cover");
        'member: for (key, (name, role)) in members {
            let path = match result.staging.stage_source_image(&ws, &name) {
                Ok(path) => path,
                Err(e) if role == "cover" && !shared_cover => {
                    warn(format!("无法读取原封面 {name}，已跳过：{e}"));
                    continue;
                }
                Err(e) => return Err(format!("无法读取原书图片 {name}：{e}")),
            };
            let crc = key.split_once('-').ok_or("原图编号无效")?.1.to_owned();
            let group = candidates
                .entry((crc, ws.member_size(&name).ok_or("原图不存在")?))
                .or_default();
            for &index in group.iter() {
                let existing = &mut result.artwork[index];
                if same_bytes(&path, Path::new(&existing.path)).map_err(|e| e.to_string())? {
                    existing.anchor.push(' ');
                    existing.anchor.push_str(&key);
                    std::fs::remove_file(path).map_err(|e| e.to_string())?;
                    continue 'member;
                }
            }
            let image = Artwork {
                path: path.to_string_lossy().into_owned(),
                role: role.into(),
                anchor: key,
                ..Default::default()
            };
            if role == "cover" && !shared_cover {
                if let Err(e) = check_cover(&path) {
                    warn(format!("无法读取原封面 {name}，已跳过：{e}"));
                    continue;
                }
            }
            group.push(result.artwork.len());
            result.artwork.push(image);
        }
        Ok(result)
    }
}
