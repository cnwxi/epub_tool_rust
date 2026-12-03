#![cfg(feature = "font")]

//! Reusable end-to-end matrix for a real EPUB.
//!
//! Runs EPUB encrypt/decrypt and font encrypt/OCR-decrypt on one input file,
//! validates file-level content round trips and prints per-task time, sizes and
//! OCR review counts. The test is ignored by default because it needs a real
//! book and the bundled OCR model.
//!
//! ```bash
//! EPUB_TOOL_REAL_EPUB="test/20230418《ePub指南——从入门到放弃》编著：赤霓（第2版）.epub" \
//! cargo test --release --locked --manifest-path epub_tool_core/Cargo.toml \
//!   --test real_epub_task_matrix -- --ignored --nocapture
//! ```
//!
//! Optional environment:
//! - `EPUB_TOOL_OCR_MODEL_DIR`: defaults to the bundled int8 model.
//! - `EPUB_TOOL_REAL_SKIP_FONT=1`: only run EPUB encrypt/decrypt.
//! - `EPUB_TOOL_REAL_KEEP_TEMP=1`: keep generated files and print the directory.

use epub_tool_core::{
    list_font_targets, run, EngineConfig, EngineError, FontTaskOptions, TaskOptions, TaskResult,
    TaskSpec, TaskType,
};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use zip::ZipArchive;

const COPY_BUFFER: usize = 64 * 1024;

#[test]
#[ignore = "manual real-EPUB matrix; set EPUB_TOOL_REAL_EPUB"]
fn validate_real_epub_task_matrix() {
    let input = PathBuf::from(
        std::env::var("EPUB_TOOL_REAL_EPUB").expect("EPUB_TOOL_REAL_EPUB must point to an EPUB"),
    );
    let model_dir = std::env::var("EPUB_TOOL_OCR_MODEL_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../src-tauri/bundle-resources/ocr-models/PP-OCRv6_small_rec_int8_onnx")
        });
    assert!(input.is_file(), "missing EPUB: {}", input.display());
    assert!(
        model_dir.join("inference.onnx").is_file(),
        "missing OCR model: {}",
        model_dir.display()
    );

    let directory = temporary_directory("real-matrix");
    println!("input: {}", input.display());
    println!("output: {}", directory.display());
    println!("model: {}", model_dir.display());

    let before = scan_book(&input);
    println!(
        "source: members={}, xhtml={}, assets={}, visible_chars={}, cipher={}, failures={}",
        before.members,
        before.text.len(),
        before.assets.values().sum::<usize>(),
        before.visible_characters(),
        before.cipher,
        before.failures
    );
    assert!(!before.text.is_empty(), "EPUB has no XHTML members");

    let encrypted = execute(
        &directory,
        "encrypt-epub",
        TaskType::EncryptEpub,
        input.clone(),
        TaskOptions::Empty,
        &model_dir,
    );
    let encrypted_path = output_path(&encrypted);
    let decrypted = execute(
        &directory,
        "decrypt-epub",
        TaskType::DecryptEpub,
        encrypted_path.clone(),
        TaskOptions::Empty,
        &model_dir,
    );
    let decrypted_path = output_path(&decrypted);
    let after = scan_book(&decrypted_path);

    println!(
        "epub sizes: encrypted={} bytes, decrypted={} bytes",
        fs::metadata(&encrypted_path).unwrap().len(),
        fs::metadata(&decrypted_path).unwrap().len()
    );
    println!(
        "decrypted: members={}, xhtml={}, assets={}, visible_chars={}, cipher={}, failures={}",
        after.members,
        after.text.len(),
        after.assets.values().sum::<usize>(),
        after.visible_characters(),
        after.cipher,
        after.failures
    );
    assert_eq!(before.members, after.members, "member count changed");
    assert_eq!(
        before.assets, after.assets,
        "non-text asset bytes changed across EPUB encrypt/decrypt"
    );
    assert_eq!(
        before.text.len(),
        after.text.len(),
        "XHTML member count changed"
    );
    for (member, source_text) in &before.text {
        let decrypted_text = after
            .text
            .get(member)
            .unwrap_or_else(|| panic!("missing decrypted XHTML member: {member}"));
        assert_eq!(
            source_text, decrypted_text,
            "visible text changed in {member}"
        );
    }
    assert_eq!(after.failures, 0, "file decrypt must not emit OCR markers");

    if std::env::var_os("EPUB_TOOL_REAL_SKIP_FONT").is_none() {
        let families = list_font_targets(&input).expect("font targets");
        assert!(!families.is_empty(), "EPUB has no target fonts");
        println!("font families: {}", families.len());

        let options = TaskOptions::Font(FontTaskOptions {
            target_font_families: families,
            min_ocr_confidence: Some(0.8),
            ..Default::default()
        });
        let encrypted_font = execute(
            &directory,
            "encrypt-font",
            TaskType::EncryptFont,
            input.clone(),
            options.clone(),
            &model_dir,
        );
        let encrypted_font_path = output_path(&encrypted_font);

        let start = Instant::now();
        let decrypted_font = execute(
            &directory,
            "decrypt-font",
            TaskType::DecryptFont,
            encrypted_font_path.clone(),
            options,
            &model_dir,
        );
        let elapsed = start.elapsed();
        let decrypted_font_path = output_path(&decrypted_font);
        let font_after = scan_book(&decrypted_font_path);
        println!(
            "font sizes: encrypted={} bytes, decrypted={} bytes",
            fs::metadata(&encrypted_font_path).unwrap().len(),
            fs::metadata(&decrypted_font_path).unwrap().len()
        );
        println!(
            "font result: decrypt={elapsed:?}, xhtml={}, visible_chars={}, cipher={}, failures={}",
            font_after.text.len(),
            font_after.visible_characters(),
            font_after.cipher,
            font_after.failures
        );
        assert!(
            !font_after.text.is_empty(),
            "font decrypt produced no XHTML text"
        );
    }

    println!("RESULT: OK");
    if std::env::var_os("EPUB_TOOL_REAL_KEEP_TEMP").is_some() {
        println!("kept temporary directory: {}", directory.display());
    } else {
        fs::remove_dir_all(&directory).unwrap();
    }
}

fn execute(
    directory: &Path,
    task_id: &str,
    task_type: TaskType,
    input: PathBuf,
    options: TaskOptions,
    model_dir: &Path,
) -> TaskResult {
    let start = Instant::now();
    let request = TaskSpec {
        task_id: task_id.to_string(),
        task_type,
        input_files: vec![input],
        output_dir: Some(directory.to_path_buf()),
        options,
    };
    let config =
        EngineConfig::new(directory.join(format!("{task_id}.log"))).with_ocr_model_dir(model_dir);
    let result = run(request, config, |_| Ok::<(), EngineError>(())).expect("task run");
    assert_eq!(result.status, "success", "{task_id}: {result:?}");
    println!(
        "{task_id}: status={} elapsed={:?} outputs={:?}",
        result.status,
        start.elapsed(),
        result.outputs
    );
    result
}

fn output_path(result: &TaskResult) -> PathBuf {
    PathBuf::from(
        result
            .outputs
            .first()
            .unwrap_or_else(|| panic!("task produced no output: {result:?}")),
    )
}

#[derive(Debug, Default)]
struct BookScan {
    members: usize,
    assets: BTreeMap<(u64, u64), usize>,
    text: BTreeMap<String, String>,
    cipher: usize,
    failures: usize,
}

impl BookScan {
    fn visible_characters(&self) -> usize {
        self.text.values().map(|text| text.chars().count()).sum()
    }
}

fn scan_book(path: &Path) -> BookScan {
    let mut archive = ZipArchive::new(File::open(path).expect("open output EPUB")).expect("zip");
    let mut scan = BookScan::default();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("zip member");
        if entry.is_dir() {
            continue;
        }
        scan.members += 1;
        let name = entry.name().to_string();
        let lower = name.to_ascii_lowercase();
        if is_visible_text(&lower) {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).expect("read XHTML");
            let raw = String::from_utf8_lossy(&bytes);
            scan.cipher += count_cipher_characters(&raw);
            scan.failures += raw.matches("class=\"ocr-failure\"").count();
            scan.text.insert(name, visible_text(&bytes));
        } else if !is_structured_text(&lower) {
            let (length, hash) = hash_reader(&mut entry);
            *scan.assets.entry((length, hash)).or_default() += 1;
        }
    }
    scan
}

fn is_visible_text(lower: &str) -> bool {
    lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
}

fn is_structured_text(lower: &str) -> bool {
    is_visible_text(lower)
        || [
            ".css", ".opf", ".ncx", ".xml", ".svg", ".txt", ".js", ".json",
        ]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

fn count_cipher_characters(text: &str) -> usize {
    text.chars()
        .filter(|character| {
            let codepoint = *character as u32;
            (0xE000..=0xF8FF).contains(&codepoint) || (0xAC00..=0xD7AF).contains(&codepoint)
        })
        .count()
}

fn hash_reader(reader: &mut impl Read) -> (u64, u64) {
    let mut length = 0_u64;
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut buffer = [0_u8; COPY_BUFFER];
    loop {
        let read = reader.read(&mut buffer).expect("read asset");
        if read == 0 {
            break;
        }
        length += read as u64;
        for byte in &buffer[..read] {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    (length, hash)
}

fn visible_text(bytes: &[u8]) -> String {
    let source = strip_embedded_blocks(&String::from_utf8_lossy(bytes));
    let mut output = String::new();
    let mut in_tag = false;
    let mut characters = source.chars().peekable();
    while let Some(character) = characters.next() {
        if in_tag {
            if character == '>' {
                in_tag = false;
                output.push(' ');
            }
            continue;
        }
        match character {
            '<' => in_tag = true,
            '&' => {
                let mut entity = String::new();
                while let Some(&next) = characters.peek() {
                    if next == ';' {
                        characters.next();
                        break;
                    }
                    if next.is_whitespace() || entity.len() > 10 {
                        break;
                    }
                    entity.push(next);
                    characters.next();
                }
                match decode_entity(&entity) {
                    Some(decoded) => output.push(decoded),
                    None => {
                        output.push('&');
                        output.push_str(&entity);
                    }
                }
            }
            _ => output.push(character),
        }
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_embedded_blocks(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut rest = source;
    loop {
        let lower = rest.to_ascii_lowercase();
        let start = ["<style", "<script"]
            .iter()
            .filter_map(|tag| lower.find(tag))
            .min();
        let Some(start) = start else {
            output.push_str(rest);
            break;
        };
        output.push_str(&rest[..start]);
        let after_open = rest[start..]
            .find('>')
            .map(|offset| &rest[start + offset + 1..])
            .unwrap_or("");
        let after_lower = after_open.to_ascii_lowercase();
        let close = ["</style", "</script"]
            .iter()
            .filter_map(|tag| after_lower.find(tag))
            .min();
        let Some(close) = close else {
            break;
        };
        rest = after_open[close..]
            .find('>')
            .map(|offset| &after_open[close + offset + 1..])
            .unwrap_or("");
        output.push(' ');
    }
    output
}

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32)
        }
        _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
        _ => None,
    }
}

fn temporary_directory(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("epub-tool-{label}-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&path).expect("create temp dir");
    path
}
