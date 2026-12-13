use epub_tool_core::{
    run, supports, ChineseConversionDirection, EngineConfig, EngineError, ImageTaskOptions,
    ReplaceCoverOptions, TaskEvent, TaskOptions, TaskResult, TaskSpec, TaskType,
};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new(label: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let sequence = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "epub-tool-{label}-{}-{nonce}-{sequence}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test directory");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn task_engine_preserves_suffix_skip_events_and_epub_round_trip() {
    let directory = TestDirectory::new("core-regression");
    let input = directory.path().join("book.epub");
    write_test_epub(&input);

    let (encrypted, encrypt_events) = run_task(
        directory.path(),
        "encrypt",
        TaskType::EncryptEpub,
        input.clone(),
        TaskOptions::Empty,
    );
    assert_eq!(encrypted.status, "success");
    assert_eq!(encrypted.summary.success, 1);
    assert_event_contract(&encrypt_events, "encrypt");
    let encrypted_path = directory.path().join("book_encrypt_epub.epub");
    assert_eq!(encrypted.outputs, [encrypted_path.to_string_lossy()]);
    let encrypted_members = archive_members(&encrypted_path);
    assert!(encrypted_members.contains(&"OEBPS/content.opf".to_string()));
    assert!(!encrypted_members.contains(&"OEBPS/Text/chapter.xhtml".to_string()));

    let (decrypted, decrypt_events) = run_task(
        directory.path(),
        "decrypt",
        TaskType::DecryptEpub,
        encrypted_path,
        TaskOptions::Empty,
    );
    assert_eq!(decrypted.status, "success");
    assert_event_contract(&decrypt_events, "decrypt");
    let decrypted_path = directory.path().join("book_encrypt_epub_decrypt_epub.epub");
    let decrypted_members = archive_members(&decrypted_path);
    assert!(decrypted_members.contains(&"OEBPS/Text/chapter.xhtml".to_string()));
    assert!(archive_text(&decrypted_path, "OEBPS/Text/chapter.xhtml").contains("汉语发展"));

    let already_formatted = directory.path().join("sample_reformat_epub.epub");
    fs::copy(&input, &already_formatted).unwrap();
    let (skipped, skip_events) = run_task(
        directory.path(),
        "skip",
        TaskType::ReformatEpub,
        already_formatted,
        TaskOptions::Empty,
    );
    assert!(skipped.ok);
    assert_eq!(skipped.status, "partial");
    assert_eq!(skipped.summary.skipped, 1);
    assert!(skipped.outputs.is_empty());
    assert_eq!(skip_events.last().unwrap().result.as_ref(), Some(&skipped));
}

#[test]
fn rewrite_tasks_skip_when_encryption_state_already_matches() {
    let directory = TestDirectory::new("rewrite-state-skip");
    let plain = directory.path().join("book.epub");
    write_test_epub(&plain);

    let (decrypt, decrypt_events) = run_task(
        directory.path(),
        "decrypt-plain",
        TaskType::DecryptEpub,
        plain.clone(),
        TaskOptions::Empty,
    );
    assert!(decrypt.ok);
    assert_eq!(decrypt.status, "partial");
    assert_eq!(decrypt.summary.total, 1);
    assert_eq!(decrypt.summary.success, 0);
    assert_eq!(decrypt.summary.skipped, 1);
    assert!(decrypt.outputs.is_empty());
    assert_event_contract(&decrypt_events, "decrypt-plain");
    assert!(decrypt_events
        .iter()
        .any(|event| event.event == "task.log" && event.message.contains("未加密")));
    assert_eq!(
        decrypt_events.last().unwrap().result.as_ref(),
        Some(&decrypt)
    );

    let (encrypted, _) = run_task(
        directory.path(),
        "encrypt-plain",
        TaskType::EncryptEpub,
        plain,
        TaskOptions::Empty,
    );
    assert_eq!(encrypted.status, "success");
    let encrypted_path = directory.path().join("book_encrypt_epub.epub");
    let re_encrypt_input = directory.path().join("already-encrypted.epub");
    fs::copy(&encrypted_path, &re_encrypt_input).unwrap();

    let (re_encrypt, re_encrypt_events) = run_task(
        directory.path(),
        "encrypt-encrypted",
        TaskType::EncryptEpub,
        re_encrypt_input,
        TaskOptions::Empty,
    );
    assert!(re_encrypt.ok);
    assert_eq!(re_encrypt.status, "partial");
    assert_eq!(re_encrypt.summary.total, 1);
    assert_eq!(re_encrypt.summary.success, 0);
    assert_eq!(re_encrypt.summary.skipped, 1);
    assert!(re_encrypt.outputs.is_empty());
    assert_event_contract(&re_encrypt_events, "encrypt-encrypted");
    assert!(re_encrypt_events
        .iter()
        .any(|event| event.event == "task.log" && event.message.contains("已加密")));
    assert_eq!(
        re_encrypt_events.last().unwrap().result.as_ref(),
        Some(&re_encrypt)
    );
}

#[test]
fn epub_rewrites_keep_unreferenced_members_by_path_and_bytes() {
    let directory = TestDirectory::new("opaque-members");
    let input = directory.path().join("book.epub");
    let marker = "f1b54ac8-9f29-45c5-98a1-1b941a3c5170-3-downloaded";
    let extras: &[(&str, &[u8])] = &[
        (marker, b""),
        ("OPS/private/标记.bin", b"\0\xff\x01"),
        ("META-INF/custom-marker.txt", b"user marker\r\n"),
    ];
    write_test_epub_with(
        &input,
        extras,
        Some((
            "OPS/Styles/book.css",
            r#"/* url('../../f1b54ac8-9f29-45c5-98a1-1b941a3c5170-3-downloaded') */
            .body { content: '../private/标记.bin'; }"#,
        )),
    );

    let mut source = input.clone();
    for (task_id, task_type) in [
        ("reformat", TaskType::ReformatEpub),
        ("encrypt", TaskType::EncryptEpub),
        ("decrypt", TaskType::DecryptEpub),
    ] {
        let (result, events) = run_task(
            directory.path(),
            task_id,
            task_type,
            source,
            TaskOptions::Empty,
        );
        assert_eq!(result.summary.success, 1, "{result:?}");
        source = PathBuf::from(&result.outputs[0]);
        for (name, bytes) in extras {
            assert_eq!(archive_bytes(&source, name), *bytes);
        }
        let opf = archive_text(&source, "OEBPS/content.opf");
        assert!(!opf.contains(marker));
        assert!(!opf.contains("custom-marker.txt"));
        let kept = events
            .iter()
            .find(|event| event.message.contains("保留 3 个未登记文件"))
            .unwrap_or_else(|| panic!("missing kept-member log: {events:?}"));
        for (name, _) in extras {
            assert!(
                kept.message.contains(name),
                "kept-member log does not include {name}: {}",
                kept.message
            );
        }
    }
}

#[test]
fn epub_rewrite_rejects_referenced_members_and_output_collisions() {
    let directory = TestDirectory::new("opaque-member-errors");
    for (label, extra, replacement, error) in [
        (
            "html",
            "OPS/private/mark&1.bin",
            Some((
                "OPS/Text/chapter.xhtml",
                r#"<html><body><img src='../private/mark&amp;1.bin?x=1#y'/></body></html>"#,
            )),
            "存在被引用的未登记资源",
        ),
        (
            "srcset",
            "OPS/private/mark.png",
            Some((
                "OPS/Text/chapter.xhtml",
                r#"<html><body><img srcset='data:image/png;base64,iVBOR 1x, ../private/mark.png 2x'/></body></html>"#,
            )),
            "存在被引用的未登记资源",
        ),
        (
            "root-relative",
            "OPS/private/mark.png",
            Some((
                "OPS/Text/chapter.xhtml",
                r#"<html><body><img src='/OPS/private/mark.png'/></body></html>"#,
            )),
            "存在被引用的未登记资源",
        ),
        (
            "style-element",
            "OPS/private/mark.bin",
            Some((
                "OPS/Text/chapter.xhtml",
                r#"<html><head><style><![CDATA[.mark { background: url('../private/mark.bin') }]]></style></head></html>"#,
            )),
            "存在被引用的未登记资源",
        ),
        (
            "css",
            "OPS/private/mark.bin",
            Some((
                "OPS/Styles/book.css",
                r#"@media all { .mark { background: url('../private/\6d ark.bin') } }"#,
            )),
            "存在被引用的未登记资源",
        ),
        (
            "css-import",
            "OPS/private/mark.css",
            Some(("OPS/Styles/book.css", r#"@import '../private/mark.css';"#)),
            "存在被引用的未登记资源",
        ),
        (
            "ncx",
            "OPS/private/mark.bin",
            Some((
                "OPS/toc.ncx",
                r#"<ncx><navMap><navPoint><content src='private/mark.bin'/></navPoint></navMap></ncx>"#,
            )),
            "存在被引用的未登记资源",
        ),
        (
            "collision",
            "OEBPS/content.opf",
            None,
            "未登记文件与 EPUB 重建路径冲突",
        ),
        (
            "ancestor",
            "OEBPS/Text",
            None,
            "未登记文件与 EPUB 重建路径冲突",
        ),
        (
            "descendant",
            "OEBPS/Text/chapter.xhtml/marker",
            None,
            "未登记文件与 EPUB 重建路径冲突",
        ),
    ] {
        let input = directory.path().join(format!("{label}.epub"));
        write_test_epub_with(&input, &[(extra, b"marker")], replacement);
        let request = TaskSpec {
            task_id: label.into(),
            task_type: TaskType::ReformatEpub,
            input_files: vec![input.clone()],
            output_dir: Some(directory.path().to_path_buf()),
            options: TaskOptions::Empty,
        };
        assert!(!supports(&request), "{label}");
        let result = run(
            request,
            EngineConfig::new(directory.path().join("errors.log")),
            &mut |_| Ok(()),
        )
        .unwrap();
        assert_eq!(result.summary.failed, 1, "{result:?}");
        assert!(result.outputs.is_empty());
        assert!(result.errors[0].message.contains(error), "{result:?}");
        assert!(result.errors[0].message.contains(extra), "{result:?}");
        assert_eq!(archive_bytes(&input, extra), b"marker");
    }
}

#[test]
fn chinese_conversion_uses_stable_direction_suffix_and_rust_resources() {
    let directory = TestDirectory::new("chinese-regression");
    let input = directory.path().join("book.epub");
    write_test_epub(&input);
    let (result, events) = run_task(
        directory.path(),
        "chinese",
        TaskType::ChineseConvert,
        input,
        TaskOptions::ChineseConvert {
            direction: Some(ChineseConversionDirection::SimplifiedToTraditional),
        },
    );

    let output = directory.path().join("book_chinese_convert_tc.epub");
    assert_eq!(result.outputs, [output.to_string_lossy()]);
    assert!(archive_text(&output, "OPS/Text/chapter.xhtml").contains("漢語發展"));
    assert_event_contract(&events, "chinese");
}

#[test]
fn remaining_epub_tasks_run_through_the_unified_core() {
    let directory = TestDirectory::new("all-task-regression");
    let input = directory.path().join("book.epub");
    write_test_epub(&input);

    let (reformatted, reformat_events) = run_task(
        directory.path(),
        "reformat",
        TaskType::ReformatEpub,
        input.clone(),
        TaskOptions::Empty,
    );
    assert_eq!(reformatted.summary.success, 1);
    assert_event_contract(&reformat_events, "reformat");
    assert!(
        archive_members(&directory.path().join("book_reformat_epub.epub"))
            .contains(&"OEBPS/content.opf".to_string())
    );

    let image_options = TaskOptions::Image(ImageTaskOptions {
        quality: Some(75),
        jpeg_quality: Some(75),
        webp_quality: Some(75),
        png_to_jpg: Some(false),
        png_quantize: Some(false),
    });
    let (to_webp, to_webp_events) = run_task(
        directory.path(),
        "to-webp",
        TaskType::ImageToWebp,
        input.clone(),
        image_options.clone(),
    );
    assert_eq!(to_webp.summary.success, 1);
    assert_event_contract(&to_webp_events, "to-webp");
    let webp_path = directory.path().join("book_image_to_webp.epub");
    assert!(archive_members(&webp_path).contains(&"OPS/Images/sample.webp".to_string()));
    assert!(archive_text(&webp_path, "OPS/Text/chapter.xhtml").contains("sample.webp"));
    assert!(archive_text(&webp_path, "OPS/package.opf").contains("image/webp"));

    let (from_webp, from_webp_events) = run_task(
        directory.path(),
        "from-webp",
        TaskType::WebpToImg,
        webp_path,
        image_options.clone(),
    );
    assert_eq!(from_webp.summary.success, 1);
    assert_event_contract(&from_webp_events, "from-webp");
    let image_path = directory.path().join("book_image_to_webp_webp_to_img.epub");
    assert!(archive_members(&image_path).contains(&"OPS/Images/sample.jpg".to_string()));
    assert!(archive_text(&image_path, "OPS/Text/chapter.xhtml").contains("sample.jpg"));

    let (compressed, compress_events) = run_task(
        directory.path(),
        "compress",
        TaskType::ImageCompress,
        input.clone(),
        image_options,
    );
    assert_eq!(compressed.summary.success, 1);
    assert_event_contract(&compress_events, "compress");
    assert!(directory.path().join("book_image_compress.epub").is_file());

    let cover_path = directory.path().join("replacement.png");
    let cover_data = fixture_png(48, 64);
    fs::write(&cover_path, &cover_data).unwrap();
    let (replaced, replace_events) = run_task(
        directory.path(),
        "replace-cover",
        TaskType::ReplaceCover,
        input.clone(),
        TaskOptions::ReplaceCover(ReplaceCoverOptions {
            cover_path_by_file: BTreeMap::from([(
                input.to_string_lossy().into_owned(),
                cover_path.to_string_lossy().into_owned(),
            )]),
        }),
    );
    assert_eq!(replaced.summary.success, 1);
    assert_event_contract(&replace_events, "replace-cover");
    let replaced_path = directory.path().join("book_replace_cover.epub");
    assert_eq!(
        archive_bytes(&replaced_path, "OPS/Images/cover.png"),
        cover_data
    );
    let replaced_opf = archive_text(&replaced_path, "OPS/package.opf");
    assert!(replaced_opf.contains("cover-image"));
    assert!(replaced_opf.contains("Images/cover.png"));
}

#[test]
fn encrypts_epub_with_percent_encoded_cjk_font_and_unflagged_utf8_zip_name() {
    let directory = TestDirectory::new("cjk-zip-utf8");
    let input = directory.path().join("book.epub");
    write_unflagged_cjk_font_epub(&input);

    let (encrypted, encrypt_events) = run_task(
        directory.path(),
        "encrypt-cjk",
        TaskType::EncryptEpub,
        input,
        TaskOptions::Empty,
    );
    assert_eq!(encrypted.status, "success");
    assert_eq!(encrypted.summary.success, 1);
    assert_event_contract(&encrypt_events, "encrypt-cjk");

    let encrypted_path = directory.path().join("book_encrypt_epub.epub");
    let (decrypted, decrypt_events) = run_task(
        directory.path(),
        "decrypt-cjk",
        TaskType::DecryptEpub,
        encrypted_path,
        TaskOptions::Empty,
    );
    assert_eq!(decrypted.status, "success");
    assert_event_contract(&decrypt_events, "decrypt-cjk");
}

fn run_task(
    directory: &Path,
    task_id: &str,
    task_type: TaskType,
    input: PathBuf,
    options: TaskOptions,
) -> (TaskResult, Vec<TaskEvent>) {
    let request = TaskSpec {
        task_id: task_id.to_string(),
        task_type,
        input_files: vec![input],
        output_dir: Some(directory.to_path_buf()),
        options,
    };
    assert!(supports(&request));
    let mut events = Vec::new();
    let config = EngineConfig::new(directory.join(format!("{task_id}.log")))
        .with_opencc_dir(opencc_fixture_dir());
    let result = run(request, config, &mut |event| {
        events.push(event);
        Ok::<_, EngineError>(())
    })
    .unwrap();
    (result, events)
}

fn opencc_fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/opencc")
}

fn assert_event_contract(events: &[TaskEvent], task_id: &str) {
    assert_eq!(events.first().unwrap().event, "task.started");
    assert_eq!(events.last().unwrap().event, "task.finished");
    assert_eq!(events.last().unwrap().progress, 100.0);
    assert!(events.last().unwrap().result.is_some());
    assert!(events.iter().all(|event| event.task_id == task_id));
    assert!(events
        .iter()
        .all(|event| !event.status.is_empty() && !event.message.is_empty()));
}

fn archive_text(path: &Path, member: &str) -> String {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut text = String::new();
    archive
        .by_name(member)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn archive_bytes(path: &Path, member: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_name(member)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    bytes
}

fn archive_members(path: &Path) -> Vec<String> {
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    (0..archive.len())
        .map(|index| archive.by_index(index).unwrap().name().to_string())
        .collect()
}

fn write_unflagged_cjk_font_epub(path: &Path) {
    write_test_epub(path);
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut members = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = String::from_utf8(entry.name_raw().to_vec())
            .unwrap_or_else(|_| entry.name().to_string());
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        members.push((name, data));
    }
    drop(archive);

    let font_href = "Fonts/%E5%8D%8E%E6%96%87%E9%9A%B6%E4%B9%A6.ttf";
    let mut rebuilt = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in &members {
        let compression = if name == "mimetype" {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        rebuilt
            .start_file::<_, ()>(
                name,
                SimpleFileOptions::default().compression_method(compression),
            )
            .unwrap();
        if name.ends_with("package.opf") {
            let opf = String::from_utf8(data.clone()).unwrap().replace(
                r#"<item id="toc" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#,
                &format!(
                    r#"<item id="font" href="{font_href}" media-type="application/x-font-ttf"/><item id="toc" href="toc.ncx" media-type="application/x-dtbncx+xml"/>"#
                ),
            );
            rebuilt.write_all(opf.as_bytes()).unwrap();
        } else {
            rebuilt.write_all(data).unwrap();
        }
    }
    rebuilt
        .start_file::<_, ()>(
            "OPS/Fonts/华文隶书.ttf",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
    rebuilt.write_all(b"font-bytes").unwrap();
    let mut data = rebuilt.finish().unwrap().into_inner();
    clear_zip_language_encoding_flag(&mut data, "OPS/Fonts/华文隶书.ttf");
    fs::write(path, data).unwrap();
}

fn clear_zip_language_encoding_flag(data: &mut [u8], file_name: &str) {
    let file_name = file_name.as_bytes();
    patch_zip_flag(data, b"PK\x03\x04", 30, 6, file_name);
    patch_zip_flag(data, b"PK\x01\x02", 46, 8, file_name);
}

fn patch_zip_flag(
    data: &mut [u8],
    signature: &[u8],
    file_name_offset: usize,
    flags_offset: usize,
    file_name: &[u8],
) {
    let mut search = 0;
    while search + signature.len() <= data.len() {
        if data[search..].starts_with(signature) {
            let name_at = search + file_name_offset;
            if data.get(name_at..name_at + file_name.len()) == Some(file_name) {
                let flags_at = search + flags_offset;
                let flags = u16::from_le_bytes([data[flags_at], data[flags_at + 1]]);
                data[flags_at..flags_at + 2].copy_from_slice(&(flags & !(1 << 11)).to_le_bytes());
            }
        }
        search += 1;
    }
}

fn write_test_epub(path: &Path) {
    write_test_epub_with(path, &[], None);
}

fn write_test_epub_with(path: &Path, extras: &[(&str, &[u8])], replacement: Option<(&str, &str)>) {
    let file = fs::File::create(path).unwrap();
    let mut archive = ZipWriter::new(file);
    archive
        .start_file::<_, ()>(
            "mimetype",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
    archive.write_all(b"application/epub+zip").unwrap();
    for (name, content) in [
        (
            "META-INF/container.xml",
            r#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OPS/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        ),
        (
            "OPS/package.opf",
            r#"<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="book-id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book-id">fixture</dc:identifier><dc:title>Fixture</dc:title><dc:language>zh</dc:language></metadata><manifest><item id="chapter" href="Text/chapter.xhtml" media-type="application/xhtml+xml"/><item id="style" href="Styles/book.css" media-type="text/css"/><item id="image" href="Images/sample.png" media-type="image/png"/><item id="toc" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest><spine toc="toc"><itemref idref="chapter"/></spine></package>"#,
        ),
        (
            "OPS/Text/chapter.xhtml",
            r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>汉语</title><link rel="stylesheet" href="../Styles/book.css"/></head><body><p class="body">汉语发展</p><img src="../Images/sample.png" alt="fixture"/></body></html>"#,
        ),
        (
            "OPS/Styles/book.css",
            ".body { color: #222; font-family: serif; }",
        ),
        (
            "OPS/toc.ncx",
            r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><navMap><navPoint id="chapter"><navLabel><text>汉语</text></navLabel><content src="Text/chapter.xhtml"/></navPoint></navMap></ncx>"#,
        ),
    ] {
        archive
            .start_file::<_, ()>(
                name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )
            .unwrap();
        let content = replacement
            .filter(|(member, _)| *member == name)
            .map_or(content, |(_, value)| value);
        archive.write_all(content.as_bytes()).unwrap();
    }
    archive
        .start_file::<_, ()>(
            "OPS/Images/sample.png",
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .unwrap();
    archive.write_all(&fixture_png(32, 32)).unwrap();
    for (name, bytes) in extras {
        archive
            .start_file::<_, ()>(*name, SimpleFileOptions::default())
            .unwrap();
        archive.write_all(bytes).unwrap();
    }
    archive.finish().unwrap();
}

fn fixture_png(width: u32, height: u32) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            ((x * 17 + y * 3) % 255) as u8,
            ((x * 5 + y * 19) % 255) as u8,
            ((x * 11 + y * 7) % 255) as u8,
        ])
    });
    let mut output = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(image)
        .write_to(&mut output, ImageFormat::Png)
        .unwrap();
    output.into_inner()
}

#[test]
fn typeset_txt_edit_export_and_reimport() {
    use epub_tool_core::{read_book, typeset::*};
    let dir = TestDirectory::new("typeset");
    let src = dir.path().join("小说.txt");
    let path = src.to_string_lossy().into_owned();
    fs::write(
        &src,
        "1、开始\n“你好” & <山> {{注:来源}}\n广告\n2、结束\n再见",
    )
    .unwrap();
    let mut book = read_book(ReadBookRequest {
        path: path.clone(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(book.chapters.len(), 2);
    for action in ["replace", "normalize"] {
        book = read_book(ReadBookRequest {
            book: Some(book),
            action: action.into(),
            find: "广告".into(),
            ..Default::default()
        })
        .unwrap();
    }
    assert_eq!(book.chapters[0].title, "第一章 开始");
    book.chapters[0].volume = "卷一".into();
    book.author = "作者 & 朋友".into();
    let image = dir.path().join("test.png");
    fs::write(&image, fixture_png(80, 80)).unwrap();
    let options = TypesetOptions {
        edits: vec![BookEdit {
            path,
            book: Some(book),
        }],
        images: ["cover", "header", "full", "inline", "toc"]
            .map(|role| Artwork {
                path: image.to_string_lossy().into_owned(),
                role: role.into(),
                chapters: "1-1".into(),
                ..Default::default()
            })
            .into(),
        rules: vec![StyleRule {
            pattern: "“[^”]+”".into(),
            bold: true,
            ..Default::default()
        }],
        edge: "云边".into(),
        fade: 20,
        note_icon: "书".into(),
        colors: 64,
        target_kb: 500,
        ..Default::default()
    };
    let (result, events) = run_task(
        dir.path(),
        "typeset",
        TaskType::Typeset,
        src,
        TaskOptions::Typeset(Box::new(options)),
    );
    assert_event_contract(&events, "typeset");
    assert!(result.ok, "{:?}", result.errors);
    let output = dir.path().join("小说_typeset.epub");
    let html = archive_text(&output, "c1.xhtml");
    assert!(html.contains("class=\"r0\"") && html.contains("&lt;山&gt;") && !html.contains("广告"));
    assert!(html.contains("#note1") && html.contains("#ref1") && html.contains("img1.png"));
    assert!(!archive_text(&output, "c2.xhtml").contains("img1.png"));
    assert!(archive_text(&output, "nav.xhtml").contains("卷一"));
    assert!(archive_members(&output).contains(&"plate1-0.xhtml".into()));
    for name in archive_members(&output)
        .into_iter()
        .filter(|n| n.ends_with(".xhtml") || n.ends_with(".opf"))
    {
        roxmltree::Document::parse(&archive_text(&output, &name)).unwrap();
    }
    let imported = read_book(ReadBookRequest {
        path: output.to_string_lossy().into_owned(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(imported.author, "作者 & 朋友");
    assert_eq!(imported.chapters.len(), 2);
    assert!(imported.chapters[1].text.contains("再见"));
    let (skipped, _) = run_task(
        dir.path(),
        "skip",
        TaskType::Typeset,
        output,
        TaskOptions::Typeset(Default::default()),
    );
    assert_eq!(skipped.summary.skipped, 1);
}

#[test]
fn typeset_rejects_invalid_pattern_and_only_accepts_txt_for_typeset() {
    let dir = TestDirectory::new("invalid-typeset");
    let input = dir.path().join("input.txt");
    fs::write(&input, "正文").unwrap();
    let (result, _) = run_task(
        dir.path(),
        "invalid",
        TaskType::Typeset,
        input.clone(),
        TaskOptions::Typeset(Box::new(epub_tool_core::typeset::TypesetOptions {
            pattern: "[".into(),
            ..Default::default()
        })),
    );
    assert!(result.errors[0].message.contains("正则"));
    assert!(!supports(&TaskSpec {
        task_id: "other".into(),
        task_type: TaskType::ReformatEpub,
        input_files: vec![input],
        output_dir: None,
        options: TaskOptions::Empty
    }));
}

#[test]
#[ignore = "set EPUB_TOOL_TEST_FONT to an embeddable TTF"]
fn typeset_subset_font() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("subset");
    let input = dir.path().join("test.txt");
    fs::write(&input, "Simple text").unwrap();
    let font = std::env::var("EPUB_TOOL_TEST_FONT").unwrap();
    for woff2 in [false, true] {
        let opts = TypesetOptions {
            fonts: vec![Typeface {
                slot: "body".into(),
                path: font.clone(),
            }],
            woff2,
            ..Default::default()
        };
        let (result, _) = run_task(
            dir.path(),
            "font",
            TaskType::Typeset,
            input.clone(),
            TaskOptions::Typeset(Box::new(opts)),
        );
        assert!(result.ok, "{:?}", result.errors);
        let data = archive_bytes(
            Path::new(&result.outputs[0]),
            if woff2 { "font0.woff2" } else { "font0.ttf" },
        );
        assert!((data.len() as u64) < fs::metadata(&font).unwrap().len());
        assert_eq!(data.starts_with(b"wOF2"), woff2);
    }
}

#[cfg(feature = "font")]
#[test]
#[ignore = "set EPUB_TOOL_TEST_FONT to a Latin TTF"]
fn typeset_assigns_glyphs_and_reuses_subsets() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("assigned");
    let input = dir.path().join("sample.txt");
    fs::write(&input, "A & BZ龘").unwrap();
    let font = std::env::var("EPUB_TOOL_TEST_FONT").unwrap();
    let other = dir.path().join("other.ttf");
    fs::copy(&font, &other).unwrap();
    let unused = dir.path().join("unused.ttf");
    fs::copy(&font, &unused).unwrap();
    let img = dir.path().join("cover.png");
    fs::write(&img, fixture_png(48, 48)).unwrap();
    for woff2 in [false, true] {
        let opts = TypesetOptions {
            fonts: vec![
                Typeface {
                    slot: "body".into(),
                    path: font.clone(),
                },
                Typeface {
                    slot: "dlg".into(),
                    path: other.display().to_string(),
                },
                Typeface {
                    slot: "accent".into(),
                    path: font.clone(),
                },
                Typeface {
                    slot: "unused".into(),
                    path: unused.display().to_string(),
                },
            ],
            rules: vec![
                StyleRule {
                    pattern: "B".into(),
                    slot: "dlg".into(),
                    ..Default::default()
                },
                StyleRule {
                    pattern: "Z".into(),
                    slot: "accent".into(),
                    ..Default::default()
                },
            ],
            images: vec![Artwork {
                role: "cover".into(),
                path: img.display().to_string(),
                ..Default::default()
            }],
            woff2,
            target_kb: 1,
            ..Default::default()
        };
        let (result, events) = run_task(
            dir.path(),
            "usage",
            TaskType::Typeset,
            input.clone(),
            TaskOptions::Typeset(Box::new(opts)),
        );
        assert!(result.ok, "{:?}", result.errors);
        let path = Path::new(&result.outputs[0]);
        let css = archive_text(path, "book.css");
        let opf = archive_text(path, "book.opf");
        let ext = if woff2 { "woff2" } else { "ttf" };
        assert_eq!(
            css.matches(&format!("url(font0.{ext})")).count(),
            2,
            "{css}"
        );
        assert!(!css.contains("f-unused"));
        assert_eq!(opf.matches("media-type=\"font/").count(), 2);
        assert_eq!(
            archive_members(path)
                .iter()
                .filter(|n| n.starts_with("font"))
                .count(),
            2
        );
        for (n, yes, no) in [(0, "A&Z", "B"), (1, "B", "AZ&")] {
            let data = archive_bytes(path, &format!("font{n}.{ext}"));
            let decoded = fontcull::decompress_font(&data).unwrap();
            let face = ttf_parser::Face::parse(&decoded, 0).unwrap();
            for c in yes.chars() {
                assert!(face.glyph_index(c).is_some(), "font{n} missing {c}");
            }
            for c in no.chars() {
                assert!(face.glyph_index(c).is_none(), "font{n} extra {c}");
            }
        }
        assert_eq!(
            events
                .iter()
                .filter(|e| e.message.contains("子集化"))
                .count(),
            2
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e.message.contains("次试排"))
                .count(),
            5
        );
        assert!(events.iter().any(|e| e.message.contains('龘')));
    }
}
