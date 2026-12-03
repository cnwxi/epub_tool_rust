#![cfg(feature = "font")]

//! End-to-end OCR font-decryption benchmark and accuracy probe.
//!
//! This test is ignored by default because it needs the bundled ONNX model and
//! a real CJK TrueType/OpenType font from the host. It builds a synthetic EPUB,
//! encrypts its font mapping, then decrypts it through the production OCR path
//! so both wall-clock cost and recognition accuracy can be compared before and
//! after optimization work.
//!
//! ```text
//! EPUB_TOOL_OCR_MODEL_DIR=src-tauri/bundle-resources/ocr-models/PP-OCRv6_small_rec_onnx \
//! EPUB_TOOL_BENCH_FONT="/System/Library/Fonts/Supplemental/Arial Unicode.ttf" \
//! EPUB_TOOL_BENCH_CHAPTERS=4 EPUB_TOOL_BENCH_CHARS=500 \
//! cargo test --locked --manifest-path epub_tool_core/Cargo.toml \
//!   --test ocr_pipeline_benchmark -- --ignored --nocapture
//! ```

use epub_tool_core::{
    list_font_targets, run, EngineConfig, EngineError, FontTaskOptions, TaskEvent, TaskOptions,
    TaskResult, TaskSpec, TaskType,
};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

#[test]
#[ignore = "manual benchmark; requires the bundled OCR model and a CJK font"]
fn benchmark_decrypt_font_ocr() {
    let model_dir = PathBuf::from(
        std::env::var("EPUB_TOOL_OCR_MODEL_DIR").unwrap_or_else(|_| {
            "src-tauri/bundle-resources/ocr-models/PP-OCRv6_small_rec_onnx".to_string()
        }),
    );
    let font_path =
        PathBuf::from(std::env::var("EPUB_TOOL_BENCH_FONT").unwrap_or_else(|_| {
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf".to_string()
        }));
    let chapters = env_usize("EPUB_TOOL_BENCH_CHAPTERS", 4);
    let chars_per_chapter = env_usize("EPUB_TOOL_BENCH_CHARS", 500);
    assert!(font_path.is_file(), "missing font: {}", font_path.display());
    assert!(model_dir.join("inference.onnx").is_file());

    let directory = temporary_directory("ocr-bench");
    let input = directory.join("book.epub");
    let chapter_text = build_chapter_text(chapters, chars_per_chapter);
    write_font_epub(&input, &font_path, &chapter_text);

    let options = TaskOptions::Font(FontTaskOptions {
        target_font_families: vec!["Book".to_string()],
        min_ocr_confidence: Some(0.8),
        ..Default::default()
    });

    let start = Instant::now();
    let (encrypted, _) = run_task(
        &directory,
        "encrypt",
        TaskType::EncryptFont,
        input.clone(),
        options.clone(),
        &model_dir,
    );
    let encrypt_elapsed = start.elapsed();
    assert_eq!(encrypted.status, "success", "{encrypted:?}");
    let encrypted_path = PathBuf::from(&encrypted.outputs[0]);

    let start = Instant::now();
    let (decrypted, events) = run_task(
        &directory,
        "decrypt",
        TaskType::DecryptFont,
        encrypted_path,
        options,
        &model_dir,
    );
    let decrypt_elapsed = start.elapsed();
    assert_eq!(decrypted.status, "success", "{decrypted:?}");

    let recognized = events
        .iter()
        .find_map(|event| {
            event
                .message
                .strip_prefix("Rust 字体 OCR 解密：待识别 ")
                .and_then(|rest| rest.split(' ').next())
                .and_then(|count| count.parse::<usize>().ok())
        })
        .unwrap_or_default();
    let per_character = if recognized == 0 {
        std::time::Duration::ZERO
    } else {
        decrypt_elapsed / recognized as u32
    };

    let decrypted_path = PathBuf::from(&decrypted.outputs[0]);
    let mut mismatched_chapters = 0;
    let mut failure_markers = 0;
    let mut correct = 0_usize;
    let mut wrong = 0_usize;
    let mut missing = 0_usize;
    for (chapter, expected) in chapter_text.iter().enumerate() {
        let member = format!("OEBPS/Text/chapter{chapter}.xhtml");
        let actual = archive_text(&decrypted_path, &member);
        failure_markers += actual.matches("class=\"ocr-failure\"").count();
        if strip_tags(&actual) != strip_tags(expected) {
            mismatched_chapters += 1;
        }
        let visible = paragraph_text(&actual);
        for (expected_char, actual_char) in expected.chars().zip(visible.chars()) {
            if actual_char == '\u{FFFD}' {
                missing += 1;
            } else if expected_char == actual_char {
                correct += 1;
            } else {
                wrong += 1;
            }
        }
    }

    println!("font: {}", font_path.display());
    println!("model: {}", model_dir.display());
    println!("chapters: {chapters}, chars/chapter: {chars_per_chapter}");
    println!("encrypt: {encrypt_elapsed:?}");
    println!("decrypt: {decrypt_elapsed:?} ({recognized} unique chars, {per_character:?}/char)");
    println!("failure markers: {failure_markers}, mismatched chapters: {mismatched_chapters}");
    println!("ground truth: correct {correct}, wrong {wrong}, failed {missing}");
    let _ = fs::remove_dir_all(&directory);
}

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn build_chapter_text(chapters: usize, chars_per_chapter: usize) -> Vec<String> {
    if let Ok(text) = std::env::var("EPUB_TOOL_BENCH_TEXT") {
        let chars: Vec<char> = text.chars().collect();
        assert!(chars.len() >= chars_per_chapter, "benchmark text too short");
        return (0..chapters)
            .map(|chapter| {
                let start = chapter * chars_per_chapter;
                chars[start..start + chars_per_chapter].iter().collect()
            })
            .collect();
    }
    (0..chapters)
        .map(|chapter| {
            (0..chars_per_chapter)
                .map(|offset| {
                    let codepoint = 0x4E00 + chapter * chars_per_chapter + offset;
                    char::from_u32(codepoint as u32).unwrap_or('中')
                })
                .collect::<String>()
        })
        .collect()
}

fn run_task(
    directory: &Path,
    task_id: &str,
    task_type: TaskType,
    input: PathBuf,
    options: TaskOptions,
    model_dir: &Path,
) -> (TaskResult, Vec<TaskEvent>) {
    let request = TaskSpec {
        task_id: task_id.to_string(),
        task_type,
        input_files: vec![input],
        output_dir: Some(directory.to_path_buf()),
        options,
    };
    let mut events = Vec::new();
    let config =
        EngineConfig::new(directory.join(format!("{task_id}.log"))).with_ocr_model_dir(model_dir);
    let result = run(request, config, &mut |event| {
        events.push(event);
        Ok::<_, EngineError>(())
    })
    .expect("task run");
    (result, events)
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

fn write_font_epub(path: &Path, font_path: &Path, chapter_text: &[String]) {
    let font = fs::read(font_path).expect("read font");
    let file = fs::File::create(path).expect("create epub");
    let mut archive = ZipWriter::new(file);
    archive
        .start_file::<_, ()>(
            "mimetype",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
    archive.write_all(b"application/epub+zip").unwrap();
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    archive
        .start_file::<_, ()>("META-INF/container.xml", options)
        .unwrap();
    archive
        .write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#,
        )
        .unwrap();

    let mut manifest = String::new();
    let mut spine = String::new();
    for chapter in 0..chapter_text.len() {
        manifest.push_str(&format!(
            "<item id=\"chapter{chapter}\" href=\"Text/chapter{chapter}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        ));
        spine.push_str(&format!("<itemref idref=\"chapter{chapter}\"/>"));
    }
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:ocr-benchmark</dc:identifier>
    <dc:title>OCR benchmark</dc:title><dc:language>zh</dc:language>
  </metadata>
  <manifest>
    <item id="css" href="Styles/book.css" media-type="text/css"/>
    <item id="font" href="Fonts/book.ttf" media-type="font/ttf"/>
    {manifest}
  </manifest>
  <spine>{spine}</spine>
</package>"#
    );
    archive
        .start_file::<_, ()>("OEBPS/content.opf", options)
        .unwrap();
    archive.write_all(opf.as_bytes()).unwrap();

    archive
        .start_file::<_, ()>("OEBPS/Styles/book.css", options)
        .unwrap();
    archive
        .write_all(
            br#"@font-face { font-family: Book; src: url(../Fonts/book.ttf); }
body { font-family: Book, serif; }"#,
        )
        .unwrap();
    archive
        .start_file::<_, ()>("OEBPS/Fonts/book.ttf", options)
        .unwrap();
    archive.write_all(&font).unwrap();

    for (chapter, text) in chapter_text.iter().enumerate() {
        let xhtml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>chapter</title>
<link rel="stylesheet" type="text/css" href="../Styles/book.css"/>
</head><body><p>{text}</p></body></html>"#
        );
        archive
            .start_file::<_, ()>(format!("OEBPS/Text/chapter{chapter}.xhtml"), options)
            .unwrap();
        archive.write_all(xhtml.as_bytes()).unwrap();
    }
    archive.finish().unwrap();
}

fn archive_text(path: &Path, member: &str) -> String {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut text = String::new();
    use std::io::Read;
    archive
        .by_name(member)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn paragraph_text(value: &str) -> String {
    let start = value.find("<p>").map(|index| index + 3).unwrap_or(0);
    let end = value[start..]
        .find("</p>")
        .map(|index| start + index)
        .unwrap_or(value.len());
    let mut paragraph = value[start..end].to_string();
    while let Some(position) = paragraph.find("<span class=\"ocr-failure\"") {
        let Some(close) = paragraph[position..].find("</span>") else {
            break;
        };
        paragraph.replace_range(position..position + close + "</span>".len(), "\u{FFFD}");
    }
    strip_tags(&paragraph)
}

fn strip_tags(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut inside = false;
    for character in value.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => output.push(character),
            _ => {}
        }
    }
    output.trim().to_string()
}

/// Real-book validation: encrypt a host EPUB's fonts, decrypt them through the
/// OCR path, and compare the decrypted visible text with the encrypted file.
/// Requires `EPUB_TOOL_OCR_REAL_EPUB` and the bundled model.
#[test]
#[ignore = "manual real-book OCR validation; requires an EPUB with embedded fonts"]
fn validate_real_epub_font_ocr() {
    let input =
        PathBuf::from(std::env::var("EPUB_TOOL_OCR_REAL_EPUB").expect("EPUB_TOOL_OCR_REAL_EPUB"));
    let model_dir = PathBuf::from(
        std::env::var("EPUB_TOOL_OCR_MODEL_DIR").unwrap_or_else(|_| {
            "src-tauri/bundle-resources/ocr-models/PP-OCRv6_small_rec_onnx".to_string()
        }),
    );
    assert!(input.is_file(), "missing EPUB: {}", input.display());
    let families = list_font_targets(&input).expect("font targets");
    assert!(!families.is_empty(), "EPUB has no target fonts");

    let source_text = visible_text_by_member(&input);
    let source_cipher: usize = source_text
        .values()
        .map(|text| count_cipher_characters(text))
        .sum();
    let directory = temporary_directory("ocr-real");
    let options = TaskOptions::Font(FontTaskOptions {
        target_font_families: families,
        min_ocr_confidence: Some(0.8),
        ..Default::default()
    });
    let (encrypted, _) = run_task(
        &directory,
        "encrypt",
        TaskType::EncryptFont,
        input.clone(),
        options.clone(),
        &model_dir,
    );
    assert_eq!(encrypted.status, "success", "{encrypted:?}");
    let encrypted_path = PathBuf::from(&encrypted.outputs[0]);
    let encrypted_text = visible_text_by_member(&encrypted_path);
    let cipher_characters: usize = encrypted_text
        .values()
        .map(|text| count_cipher_characters(text))
        .sum();

    let start = Instant::now();
    let (decrypted, _) = run_task(
        &directory,
        "decrypt",
        TaskType::DecryptFont,
        encrypted_path,
        options,
        &model_dir,
    );
    let elapsed = start.elapsed();
    assert_eq!(decrypted.status, "success", "{decrypted:?}");
    let decrypted_path = PathBuf::from(&decrypted.outputs[0]);
    let decrypted_text = visible_text_by_member(&decrypted_path);
    let remaining_cipher: usize = decrypted_text
        .values()
        .map(|text| count_cipher_characters(text))
        .sum();
    for (member, text) in &decrypted_text {
        let count = count_cipher_characters(text);
        if count > 0 {
            println!("remaining cipher in {member}: {count}");
        }
    }
    let failures: usize = decrypted_text
        .values()
        .map(|text| text.matches("class=\"ocr-failure\"").count())
        .sum();
    let visible_characters: usize = decrypted_text
        .values()
        .map(|text| strip_tags(&paragraph_text(text)).chars().count())
        .sum();

    println!("EPUB: {}", input.display());
    println!("source cipher characters: {source_cipher}");
    println!("cipher characters: {cipher_characters}, decrypted in {elapsed:?}");
    println!(
        "remaining cipher characters (including review metadata): {remaining_cipher}, failure markers: {failures}, visible characters: {visible_characters}"
    );
    if std::env::var_os("EPUB_TOOL_OCR_KEEP_TEMP").is_some() {
        println!("kept temporary directory: {}", directory.display());
    } else {
        let _ = fs::remove_dir_all(&directory);
    }
}

fn count_cipher_characters(text: &str) -> usize {
    text.chars()
        .filter(|character| {
            let codepoint = *character as u32;
            (0xE000..=0xF8FF).contains(&codepoint) || (0xAC00..=0xD7AF).contains(&codepoint)
        })
        .count()
}

fn visible_text_by_member(path: &Path) -> BTreeMap<String, String> {
    let members = archive_members_map(path);
    members
        .into_iter()
        .filter(|(member, _)| {
            let lower = member.to_ascii_lowercase();
            lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")
        })
        .collect()
}

fn archive_members_map(path: &Path) -> BTreeMap<String, String> {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut members = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        if !entry.is_file() {
            continue;
        }
        let mut text = String::new();
        use std::io::Read;
        if entry.read_to_string(&mut text).is_ok() {
            members.insert(entry.name().to_string(), text);
        }
    }
    members
}
