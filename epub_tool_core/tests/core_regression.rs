use epub_tool_core::{
    run, supports, ChineseConversionDirection, EditMetadataOptions, EngineConfig, EngineError,
    ImageTaskOptions, TaskEvent, TaskOptions, TaskReporter, TaskResult, TaskSpec, TaskType,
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
fn output_publication_controls_file_events_and_batch_results() {
    struct Publisher<'a> {
        events: &'a mut Vec<TaskEvent>,
    }

    impl TaskReporter for Publisher<'_> {
        fn report(&mut self, event: TaskEvent) -> Result<(), EngineError> {
            self.events.push(event);
            Ok(())
        }

        fn publish_output(&mut self, path: &Path) -> Result<String, EngineError> {
            assert!(archive_members(path).contains(&"mimetype".to_string()));
            match path.file_name().unwrap().to_str().unwrap() {
                "first_reformat_epub.epub" => Err("目录写入失败".into()),
                "second_reformat_epub.epub" => Ok("second_reformat_epub (1).epub".into()),
                _ => panic!("unexpected publication of {}", path.display()),
            }
        }
    }

    let directory = TestDirectory::new("publish-output");
    let inputs = ["first.epub", "second.epub", "skip_reformat_epub.epub"]
        .map(|name| directory.path().join(name));
    for input in &inputs {
        write_test_epub(input);
    }
    let spec = TaskSpec {
        task_id: "publish".into(),
        task_type: TaskType::ReformatEpub,
        input_files: inputs.to_vec(),
        output_dir: Some(directory.path().join("staging")),
        options: TaskOptions::Empty,
    };
    let mut events = Vec::new();
    let result = run(
        spec,
        EngineConfig::new(directory.path().join("publish.log")),
        Publisher {
            events: &mut events,
        },
    )
    .unwrap();
    assert_event_contract(&events, "publish");
    assert_eq!(events.last().unwrap().result.as_ref(), Some(&result));
    let finished: Vec<_> = events
        .iter()
        .filter(|event| event.event == "task.file.finished")
        .collect();
    assert_eq!(finished.len(), 3);
    assert_eq!(finished[0].status, "error");
    assert_eq!(finished[0].message, "目录写入失败");
    assert_eq!(finished[1].status, "success");
    assert_eq!(
        finished[1].output_path.as_deref(),
        Some("second_reformat_epub (1).epub")
    );
    assert_eq!(finished[2].status, "skip");
    assert_eq!(result.status, "partial");
    assert_eq!(result.summary.success, 1);
    assert_eq!(result.summary.failed, 1);
    assert_eq!(result.summary.skipped, 1);
    assert_eq!(result.errors[0].input_file, inputs[0].to_string_lossy());
    assert_eq!(result.outputs, ["second_reformat_epub (1).epub"]);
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
        TaskType::EditMetadata,
        input.clone(),
        TaskOptions::EditMetadata(EditMetadataOptions {
            cover_path_by_file: BTreeMap::from([(
                input.to_string_lossy().into_owned(),
                cover_path.to_string_lossy().into_owned(),
            )]),
            metadata_by_file: BTreeMap::new(),
        }),
    );
    assert_eq!(replaced.summary.success, 1);
    assert_event_contract(&replace_events, "replace-cover");
    let replaced_path = directory.path().join("book_edit_metadata.epub");
    assert_eq!(
        archive_bytes(&replaced_path, "OPS/Images/cover.png"),
        cover_data
    );
    let replaced_opf = archive_text(&replaced_path, "OPS/package.opf");
    assert!(replaced_opf.contains("cover-image"));
    assert!(replaced_opf.contains("Images/cover.png"));

    let (repeat, _) = run_task(
        directory.path(),
        "repeat-metadata",
        TaskType::EditMetadata,
        replaced_path.clone(),
        TaskOptions::EditMetadata(EditMetadataOptions {
            cover_path_by_file: BTreeMap::from([(
                replaced_path.to_string_lossy().into_owned(),
                cover_path.to_string_lossy().into_owned(),
            )]),
            ..Default::default()
        }),
    );
    assert_eq!(repeat.summary.skipped, 1);
    assert!(repeat.outputs.is_empty());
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
            r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><head><meta name="dtb:uid" content="old"/></head><navMap><navPoint id="chapter"><navLabel><text>汉语</text></navLabel><content src="Text/chapter.xhtml"/></navPoint></navMap></ncx>"#,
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
#[ignore = "requires EPUB_TOOL_TEST_NOVEL pointing to a UTF-8 Chinese novel"]
fn typeset_long_roundtrip() {
    use epub_tool_core::{read_book, typeset::*};
    let dir = TestDirectory::new("long-roundtrip");
    let src = dir.path().join("长篇.txt");
    fs::copy(std::env::var("EPUB_TOOL_TEST_NOVEL").unwrap(), &src).unwrap();
    let read = |path: &std::path::Path| {
        read_book(ReadBookRequest {
            path: path.to_string_lossy().into_owned(),
            ..Default::default()
        })
        .unwrap()
    };
    let original = read(&src);
    assert!(original.chapters.len() > 20);
    if let Ok(expected) = std::env::var("EPUB_TOOL_EXPECT_CHAPTERS") {
        assert_eq!(original.chapters.len(), expected.parse::<usize>().unwrap());
    }
    let mut options = TypesetOptions {
        drop_size: 3.,
        ..Default::default()
    };
    if let Ok(path) = std::env::var("EPUB_TOOL_TEST_NOVEL_FONT") {
        options.fonts.push(Typeface {
            slot: "body".into(),
            path,
        });
        options.woff2 = std::env::var_os("EPUB_TOOL_TEST_KEEP_FONT_FORMAT").is_none();
    }
    let (result, events) = run_task(
        dir.path(),
        "long",
        TaskType::Typeset,
        src,
        TaskOptions::Typeset(Box::new(options)),
    );
    assert!(result.ok, "{:?}", result.errors);
    let out = dir.path().join("长篇_typeset.epub");
    if std::env::var_os("EPUB_TOOL_TEST_NOVEL_FONT").is_some() {
        for event in events.iter().filter(|e| e.message.contains("字体槽")) {
            eprintln!("{}", event.message);
        }
        assert!(archive_members(&out)
            .iter()
            .any(|name| name.starts_with("font0.")));
    }
    assert!(!archive_members(&out)
        .iter()
        .any(|name| name.starts_with("toc") && name.ends_with(".xhtml")));
    assert_eq!(
        archive_text(&out, "nav.xhtml").matches("<a ").count(),
        original.chapters.len()
    );
    assert!(archive_members(&out).contains(&"toc.ncx".into()));
    if let Ok(dest) = std::env::var("EPUB_TOOL_TEST_EXPORT") {
        fs::copy(&out, dest).unwrap();
    }
    let imported = read(&out);
    println!(
        "chapters: {} -> {}",
        original.chapters.len(),
        imported.chapters.len()
    );
    assert_eq!(original.front_matter, imported.front_matter);
    assert_eq!(original.back_matter, imported.back_matter);
    assert_eq!(original.chapters.len(), imported.chapters.len());
    for (a, b) in original.chapters.iter().zip(&imported.chapters) {
        assert_eq!(a.title, b.title);
        assert!(
            a.text.split_whitespace().eq(b.text.split_whitespace()),
            "正文不符 {}",
            a.title
        );
    }
}

#[test]
fn typeset_selects_per_image_by_compressed_zip_size() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("mixed");
    let input = dir.path().join("mixed.txt");
    fs::write(&input, "第一章 开始\n正文").unwrap();
    let cover = dir.path().join("cover.png");
    fs::write(&cover, fixture_png(300, 240)).unwrap();
    let photo = dir.path().join("photo.png");
    let mut seed = 7u32;
    let noise = RgbImage::from_fn(256, 256, |_, _| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        Rgb([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8])
    });
    noise.save(&photo).unwrap();
    let options = TypesetOptions {
        target_kb: 1,
        edits: vec![BookEdit {
            remove_cover: false,
            path: input.display().to_string(),
            book: None,
            images: vec![
                Artwork {
                    role: "cover".into(),
                    path: cover.display().to_string(),
                    ..Default::default()
                },
                Artwork {
                    role: "inline".into(),
                    path: photo.display().to_string(),
                    ..Default::default()
                },
            ],
        }],
        ..Default::default()
    };
    let (result, events) = run_task(
        dir.path(),
        "mixed",
        TaskType::Typeset,
        input,
        TaskOptions::Typeset(Box::new(options)),
    );
    assert!(result.ok, "{:?}", result.errors);
    let path = Path::new(&result.outputs[0]);
    let size = fs::metadata(path).unwrap().len();
    let sizes = events
        .iter()
        .filter_map(|e| {
            e.message
                .split_once("次试排，")?
                .1
                .split_once(" 字节")?
                .0
                .parse::<u64>()
                .ok()
        })
        .collect::<Vec<_>>();
    println!("混合图片 {sizes:?} → {size}");
    assert_eq!(sizes.len(), 6);
    assert!(sizes.iter().all(|s| size < *s));
    assert_eq!(archive_bytes(path, "img0.png"), fs::read(&cover).unwrap());
    assert!(archive_text(path, "c1.xhtml").contains("img1.jpg"));
    assert!(archive_text(path, "book.opf").contains("img1.jpg"));
}

#[test]
fn typeset_stops_at_unchanged_compression_settings() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("fixed-tier");
    let input = dir.path().join("test.txt");
    fs::write(&input, "第一章 起\n正文").unwrap();
    let img = dir.path().join("cover.png");
    fs::write(&img, fixture_png(96, 96)).unwrap();
    let options = TypesetOptions {
        quality: 55,
        colors: 64,
        target_kb: 1,
        edits: vec![BookEdit {
            remove_cover: false,
            path: input.display().to_string(),
            book: None,
            images: vec![Artwork {
                role: "cover".into(),
                path: img.display().to_string(),
                ..Default::default()
            }],
        }],
        ..Default::default()
    };
    let (result, events) = run_task(
        dir.path(),
        "fixed",
        TaskType::Typeset,
        input,
        TaskOptions::Typeset(Box::new(options)),
    );
    assert!(result.ok, "{:?}", result.errors);
    let trials = events
        .iter()
        .filter(|e| e.message.contains("次试排"))
        .collect::<Vec<_>>();
    assert_eq!(trials.len(), 2);
    assert!(trials[1].message.contains("JPEG 质量 45，PNG 色数 32"));
}

#[test]
fn typeset_exports_smallest_trial_with_intact_resources() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("trial");
    let input = dir.path().join("trial.txt");
    fs::write(&input, "第一章 起\n完整正文\n第二章 终\n末段").unwrap();
    let cover = dir.path().join("cover.png");
    fs::write(&cover, fixture_png(300, 240)).unwrap();
    let options = TypesetOptions {
        target_kb: 1,
        edits: vec![BookEdit {
            remove_cover: false,
            path: input.display().to_string(),
            book: None,
            images: vec![Artwork {
                role: "cover".into(),
                path: cover.display().to_string(),
                ..Default::default()
            }],
        }],
        ..Default::default()
    };
    let (result, events) = run_task(
        dir.path(),
        "trial",
        TaskType::Typeset,
        input,
        TaskOptions::Typeset(Box::new(options)),
    );
    assert!(result.ok, "{:?}", result.errors);
    let sizes = events
        .iter()
        .filter_map(|e| {
            e.message
                .split_once("次试排，")?
                .1
                .split_once(" 字节")?
                .0
                .parse::<u64>()
                .ok()
        })
        .collect::<Vec<_>>();
    assert_eq!(sizes.len(), 6);
    let path = Path::new(&result.outputs[0]);
    assert_eq!(
        fs::metadata(path).unwrap().len(),
        *sizes.iter().min().unwrap(),
        "{sizes:?}"
    );
    let cover_name = archive_members(path)
        .into_iter()
        .find(|name| name.starts_with("img0."))
        .unwrap();
    assert!(archive_text(path, "cover.xhtml").contains(&cover_name));
    assert!(archive_text(path, "book.opf").contains(&cover_name));
    assert!(archive_text(path, "c1.xhtml").contains("完整正文"));
    assert!(archive_text(path, "c2.xhtml").contains("末段"));
    println!("试排字节数 {sizes:?}");
}

#[test]
fn typeset_streams_multibyte_encodings_across_buffers() {
    use epub_tool_core::{read_book, typeset::ReadBookRequest};
    let dir = TestDirectory::new("encoded");
    let path = dir.path().join("多编码.txt");
    let text = format!(
        "第一回\n{}汉字\r第二回\r\n完",
        "a".repeat(65535 - "第一回\n".len())
    );
    let mut variants = vec![
        text.as_bytes().to_vec(),
        encoding_rs::GB18030.encode(&text).0.into_owned(),
    ];
    for little in [true, false] {
        variants.push(
            "\u{feff}"
                .encode_utf16()
                .chain(text.encode_utf16())
                .flat_map(|c| {
                    if little {
                        c.to_le_bytes()
                    } else {
                        c.to_be_bytes()
                    }
                })
                .collect(),
        );
        variants.push(
            std::iter::once('\u{feff}')
                .chain(text.chars())
                .flat_map(|c| {
                    if little {
                        (c as u32).to_le_bytes()
                    } else {
                        (c as u32).to_be_bytes()
                    }
                })
                .collect(),
        );
    }
    for bytes in variants {
        fs::write(&path, bytes).unwrap();
        let book = read_book(ReadBookRequest {
            path: path.to_string_lossy().into_owned(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(book.chapters.len(), 2);
        assert!(book.chapters[0].text.ends_with("汉字"));
        assert_eq!(book.chapters[1].text, "完");
    }
}

#[test]
fn typeset_ad_rules_only_remove_matching_body_lines() {
    use epub_tool_core::{read_book, typeset::*};
    let run = |action: &str, find: &str| {
        read_book(ReadBookRequest {
            book: Some(Book {
                chapters: vec![Chapter {
                    title: "本站首发".into(),
                    text: "第一行\n本站首发 请支持\nWWW.EXAMPLE.COM\n最后一行".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            action: action.into(),
            find: find.into(),
            regex: true,
            ..Default::default()
        })
    };
    let pattern = r"(?:本站首发)|(?:(?i)www\.)";
    let scan = run("scan", pattern).unwrap();
    assert_eq!(scan.chapters[0].text, "本站首发 请支持\nWWW.EXAMPLE.COM");
    let book = run("clean_ads", pattern).unwrap();
    assert_eq!(book.chapters[0].text, "第一行\n最后一行");
    assert_eq!(book.chapters[0].title, "本站首发");
    assert!(run("clean_ads", ".*").is_err());
}

fn parse_exported_xml<'a>(name: &str, xml: &'a str) -> roxmltree::Document<'a> {
    let content = if name.ends_with(".xhtml") {
        xml.strip_prefix("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n")
            .unwrap_or_else(|| panic!("missing XHTML prolog in {name}"))
    } else {
        xml
    };
    let doc = roxmltree::Document::parse(content).unwrap_or_else(|e| panic!("{name}: {e}"));
    if name.ends_with(".xhtml") {
        let ns = "http://www.w3.org/1999/xhtml";
        assert!(doc.root_element().has_tag_name((ns, "html")), "{name}");
        for tag in ["head", "body"] {
            assert_eq!(
                doc.root_element()
                    .children()
                    .filter(|n| n.has_tag_name((ns, tag)))
                    .count(),
                1,
                "{name}: {tag}"
            );
        }
    }
    doc
}

fn assert_typeset_cover_metadata(output: &Path, expected: bool) {
    assert_cover_metadata(output, expected.then_some("cover.xhtml"));
}

fn assert_cover_metadata(output: &Path, page: Option<&str>) {
    let expected = page.is_some();
    let opf = archive_text(output, "book.opf");
    assert_eq!(opf.matches("cover-image").count(), usize::from(expected));
    let doc = roxmltree::Document::parse(&opf).unwrap();
    let cover_refs: Vec<_> = doc
        .descendants()
        .filter(|node| {
            node.has_tag_name("meta")
                && node.attribute("name") == Some("cover")
                && node.parent().is_some_and(|p| p.has_tag_name("metadata"))
        })
        .map(|node| node.attribute("content").unwrap())
        .collect();
    let cover_ids: Vec<_> = doc
        .descendants()
        .filter(|node| {
            node.has_tag_name("item") && node.attribute("properties") == Some("cover-image")
        })
        .map(|node| node.attribute("id").unwrap())
        .collect();
    assert_eq!(cover_refs, cover_ids, "{}", output.display());
    let guide = doc
        .descendants()
        .find(|n| n.has_tag_name("reference") && n.attribute("type") == Some("cover"));
    assert_eq!(guide.and_then(|n| n.attribute("href")), page);
    let nav = archive_text(output, "nav.xhtml");
    let nav_doc = parse_exported_xml("nav.xhtml", &nav);
    let kind = ("http://www.idpf.org/2007/ops", "type");
    let landmarks = nav_doc
        .descendants()
        .find(|n| n.attribute(kind) == Some("landmarks"));
    assert_eq!(landmarks.is_some(), expected);
    if let Some(path) = page {
        let link = landmarks
            .unwrap()
            .descendants()
            .find(|n| n.attribute(kind) == Some("cover"))
            .unwrap();
        assert_eq!(link.attribute("href"), Some(path));
        let html = archive_text(output, path);
        assert!(parse_exported_xml(path, &html)
            .descendants()
            .any(|n| n.attribute(kind) == Some("cover")));
        let first = doc
            .descendants()
            .find(|n| n.has_tag_name("itemref"))
            .unwrap()
            .attribute("idref")
            .unwrap();
        assert!(doc
            .descendants()
            .any(|n| n.attribute("id") == Some(first) && n.attribute("href") == Some(path)));
    }
}

#[test]
fn typeset_batch_keeps_artwork_with_its_source() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("scoped-artwork");
    let root = dir.path();
    let inputs = ["first", "second", "plain"].map(|name| root.join(format!("{name}.txt")));
    for input in &inputs {
        fs::write(input, "第一章 开篇\n相同的正文").unwrap();
    }
    let edit = |i: usize, width| {
        let path = root.join(format!("{i}.png"));
        fs::write(&path, fixture_png(width, 60)).unwrap();
        let image = |role: &str| Artwork {
            role: role.into(),
            path: path.display().to_string(),
            ..Default::default()
        };
        BookEdit {
            remove_cover: false,
            path: inputs[i].display().to_string(),
            book: None,
            images: if i == 0 {
                vec![image("cover"), image("inline")]
            } else {
                vec![image("cover")]
            },
        }
    };
    let options = TypesetOptions {
        edits: vec![edit(1, 40), edit(0, 80)],
        css: "p{line-height:1.8}".into(),
        target_kb: 1,
        ..Default::default()
    };
    let result = run(
        TaskSpec {
            task_id: "scoped".into(),
            task_type: TaskType::Typeset,
            input_files: inputs.into(),
            output_dir: Some(root.into()),
            options: TaskOptions::Typeset(Box::new(options)),
        },
        EngineConfig::new(root.join("scoped.log")),
        &mut |_| Ok::<_, EngineError>(()),
    )
    .unwrap();
    assert!(result.ok, "{:?}", result.errors);
    for (name, width, count) in [("first", 80, 2), ("second", 40, 1), ("plain", 0, 0)] {
        let file = root.join(format!("{name}_typeset.epub"));
        assert!(archive_text(&file, "book.css").contains("p{line-height:1.8}"));
        let members = archive_members(&file);
        assert_eq!(
            members.iter().filter(|n| n.starts_with("img")).count(),
            count
        );
        assert_eq!(members.contains(&"cover.xhtml".into()), count > 0);
        assert_typeset_cover_metadata(&file, count > 0);
        if count > 0 {
            let cover = image::load_from_memory(&archive_bytes(&file, "img0.png")).unwrap();
            assert_eq!(cover.width(), width);
        }
    }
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
    book.chapters[0].volume = "上部 › 卷一".into();
    book.author = "作者 & 朋友".into();
    let image = dir.path().join("test.png");
    fs::write(&image, fixture_png(80, 80)).unwrap();
    let options = TypesetOptions {
        edits: vec![BookEdit {
            remove_cover: false,
            path,
            book: Some(book),
            images: ["cover", "header", "full", "inline", "toc"]
                .map(|role| Artwork {
                    path: image.to_string_lossy().into_owned(),
                    role: role.into(),
                    chapters: "1-1".into(),
                    ..Default::default()
                })
                .into(),
        }],
        rules: vec![StyleRule {
            pattern: "“[^”]+”".into(),
            bold: true,
            ..Default::default()
        }],
        edge: "云边".into(),
        fade: 20,
        note_icon: "书".into(),
        drop_size: 3.5,
        drop_color: "#223344".into(),
        note_size: 0.9,
        note_slot: "notes".into(),
        toc_page_size: 1,
        header_width: 60,
        header_height: 30,
        crop_header: true,
        cover_width: 70,
        full_width: 50,
        full_height: 40,
        crop_full: true,
        inline_width: 35,
        toc_background_width: 65,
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
    for (i, expected) in [(70, 70), (60, 30), (50, 40), (35, 35), (65, 65)]
        .into_iter()
        .enumerate()
    {
        let img = image::load_from_memory(&archive_bytes(&output, &format!("img{i}.png"))).unwrap();
        assert_eq!((img.width(), img.height()), expected);
    }
    if let Ok(dest) = std::env::var("EPUB_TOOL_TEST_SAMPLE") {
        fs::copy(&output, dest).unwrap();
    }
    let html = archive_text(&output, "c1.xhtml");
    assert!(html.contains("<span class=\"initial\">“</span>"));
    let css = archive_text(&output, "book.css");
    assert!(css.contains("f-notes") && css.contains("3.5em") && css.contains("#223344"));
    assert!(html.contains("class=\"r0\"") && html.contains("&lt;山&gt;") && !html.contains("广告"));
    assert!(html.contains("#note1") && html.contains("#ref1") && html.contains("img1.png"));
    assert!(!archive_text(&output, "c2.xhtml").contains("img1.png"));
    assert!(archive_text(&output, "nav.xhtml")
        .contains(r#"<a href="c1.xhtml">上部</a><ol><li><a href="c1.xhtml">卷一</a><ol>"#));
    assert!(archive_members(&output).contains(&"plate1-0.xhtml".into()));
    for name in archive_members(&output)
        .into_iter()
        .filter(|n| n.ends_with(".xhtml") || n.ends_with(".opf"))
    {
        parse_exported_xml(&name, &archive_text(&output, &name));
    }
    let imported = read_book(ReadBookRequest {
        path: output.to_string_lossy().into_owned(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(imported.author, "作者 & 朋友");
    assert_eq!(imported.languages, ["zh"]);
    assert_eq!(imported.chapters.len(), 3);
    assert!(imported.chapters[0].text.starts_with("{{图页:"));
    assert_eq!(imported.chapters[1].volume, "上部 › 卷一");
    assert!(imported.chapters[2].text.contains("再见"));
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
fn typeset_roundtrips_authors_series_identifiers_and_draft_edits() {
    use epub_tool_core::{read_book, typeset::*};
    let dir = TestDirectory::new("bibliography");
    let source = dir.path().join("source.epub");
    let opf = r##"<package unique-identifier="main" prefix="unused: https://unused.example/ custom: https://example.org/a&amp;b" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <metadata><dc:title>书名</dc:title>
    <dc:identifier opf:scheme="ISBN">978-7-302-00000-1</dc:identifier>
    <dc:identifier id="main">https://example.org/book?a=1&amp;b=2</dc:identifier>
    <dc:date opf:event="creation">1990</dc:date><dc:date>1991</dc:date>
    <dc:date opf:event="publication">1992</dc:date>
    <meta refines="#main" property="identifier-type" scheme="custom:codes">local</meta>
    <dc:creator id="c1.xhtml" opf:file-as="Doe, Jane">Doe, Jane</dc:creator>
    <dc:creator>乙</dc:creator>
    <dc:contributor id="tr" opf:role="trl">译者</dc:contributor>
    <dc:rights>版权 &amp; 声明</dc:rights><dc:source>底本</dc:source>
    <meta name="calibre:series" content="丛书"/><meta name="calibre:series_index" content="2"/>
    <meta property="belongs-to-collection" id="set">丛书</meta>
    <meta refines="#set" property="collection-type">series</meta>
    <meta refines="#set" property="group-position">2</meta>
    <meta name="cover" content="missing"/><link href="missing.xml"/>
    <meta property="dcterms:modified">2000-01-01T00:00:00Z</meta>
    </metadata><manifest><item id="ch" href="Text/chapter.xhtml"/></manifest>
    <spine><itemref idref="ch"/></spine></package>"##;
    write_test_epub_with(&source, &[], Some(("OPS/package.opf", opf)));
    let read = |path: &Path| {
        read_book(ReadBookRequest {
            path: path.display().to_string(),
            ..Default::default()
        })
        .unwrap()
    };
    let mut book = read(&source);
    assert_eq!(book.date, "1992");
    assert_eq!(book.author, "Doe, Jane; 乙");
    assert_eq!(book.isbn, "978-7-302-00000-1");
    for edited in [false, true] {
        let mut options = TypesetOptions::default();
        if edited {
            book.title = "改名".into();
            book.date = "2020".into();
            book.author = "Doe, Jane；丙".into();
            book.isbn = "9787302000002".into();
            options.edits.push(BookEdit {
                path: source.display().to_string(),
                book: Some(book.clone()),
                ..Default::default()
            });
        }
        let (result, _) = run_task(
            dir.path(),
            "bibliography",
            TaskType::Typeset,
            source.clone(),
            TaskOptions::Typeset(Box::new(options)),
        );
        assert!(result.ok, "{:?}", result.errors);
        let file = Path::new(&result.outputs[0]);
        let xml = archive_text(file, "book.opf");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let values = |name: &str| {
            doc.descendants()
                .filter(|n| n.has_tag_name(name))
                .filter_map(|n| n.text())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            values("creator"),
            ["Doe, Jane", if edited { "丙" } else { "乙" }]
        );
        assert_eq!(values("date"), [book.date.as_str()]);
        assert_eq!(
            doc.root_element().attribute("prefix"),
            Some("custom: https://example.org/a&b")
        );
        assert!(xml.contains(r#"scheme="custom:codes""#));
        assert!(xml.contains(r#"scheme="marc:relators""#));
        assert_eq!(values("rights"), ["版权 & 声明"]);
        assert_eq!(values("source"), ["底本"]);
        assert_eq!(values("identifier").len(), 2);
        assert!(xml.contains(r#"id="uid">https://example.org/book?a=1&amp;b=2</dc:identifier>"#));
        assert!(archive_text(file, "toc.ncx")
            .contains(r#"name="dtb:uid" content="https://example.org/book?a=1&amp;b=2""#));
        assert!(xml.contains(r#"name="calibre:series_index" content="2""#));
        assert!(xml.contains(r#"name="calibre:series" content="丛书""#));
        assert_eq!(xml.matches("dcterms:modified").count(), 1);
        assert!(!xml.contains("missing"));
        for (prop, text, target) in [
            ("role", "trl", "译者"),
            ("group-position", "2", "丛书"),
            ("collection-type", "series", "丛书"),
        ] {
            let node = doc
                .descendants()
                .find(|n| n.attribute("property") == Some(prop))
                .unwrap();
            assert_eq!(node.text(), Some(text));
            let id = node
                .attribute("refines")
                .unwrap()
                .strip_prefix('#')
                .unwrap();
            assert!(doc
                .descendants()
                .any(|n| n.attribute("id") == Some(id) && n.text() == Some(target)));
        }
        let again = read(file);
        assert_eq!(again.isbn, book.isbn);
        assert_eq!(again.title, book.title);
        assert_eq!(again.author, book.author.replace('；', "; "));
    }
}

#[test]
fn typeset_preserves_languages_and_uses_the_first_for_pages_and_ncx() {
    use epub_tool_core::{read_book, typeset::ReadBookRequest};
    let dir = TestDirectory::new("typeset-languages");
    let source = dir.path().join("multilingual.epub");
    let opf = r#"<package><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
        <dc:title>Sample</dc:title><dc:language> en-GB </dc:language><dc:language>fr</dc:language>
        </metadata><manifest><item id="chapter" href="Text/chapter.xhtml"/></manifest>
        <spine><itemref idref="chapter"/></spine></package>"#;
    write_test_epub_with(&source, &[], Some(("OPS/package.opf", opf)));
    let (result, _) = run_task(
        dir.path(),
        "languages",
        TaskType::Typeset,
        source,
        TaskOptions::Typeset(Box::default()),
    );
    assert!(result.ok, "{:?}", result.errors);
    let output = Path::new(&result.outputs[0]);
    for name in ["c1.xhtml", "nav.xhtml", "toc.ncx"] {
        let xml = archive_text(output, name);
        let doc = parse_exported_xml(name, &xml);
        assert_eq!(
            doc.root_element()
                .attribute(("http://www.w3.org/XML/1998/namespace", "lang")),
            Some("en-GB"),
            "{name}"
        );
    }
    let imported = read_book(ReadBookRequest {
        path: result.outputs[0].clone(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(imported.languages, ["en-GB", "fr"]);
}

#[test]
fn typeset_reads_chapters_in_the_navigation_document() {
    use epub_tool_core::{read_book, typeset::ReadBookRequest};
    let dir = TestDirectory::new("nav-body");
    let path = dir.path().join("single.epub");
    let opf = r#"<package><manifest><item id="nav" href="nav.xhtml" properties="nav"/>
        </manifest><spine><itemref idref="nav"/></spine></package>"#;
    let nav = r##"<body><nav epub:type="toc"><h1>目录</h1><ol>
        <li><a href="#one">第一章</a></li><li><a href="nav.xhtml#two">第二章</a></li>
        </ol></nav><p id="one">甲</p><nav epub:type="page-list">页码</nav>
        <p id="two">乙</p></body>"##;
    write_test_epub_with(
        &path,
        &[("OPS/nav.xhtml", nav.as_bytes())],
        Some(("OPS/package.opf", opf)),
    );
    let book = read_book(ReadBookRequest {
        path: path.display().to_string(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(book.chapters.len(), 2);
    assert_eq!(book.chapters[0].title, "第一章");
    assert_eq!(book.chapters[0].text, "甲");
    assert_eq!(book.chapters[1].title, "第二章");
    assert_eq!(book.chapters[1].text, "乙");
}

#[test]
fn typeset_protects_batch_inputs_and_skips_before_reserving_outputs() {
    let dir = TestDirectory::new("typeset-protected-inputs");
    let root = dir.path();
    let input = root.join("book.txt");
    let protected = root.join("book_typeset.epub");
    let other = root.join("other/book_typeset.epub");
    fs::create_dir(root.join("other")).unwrap();
    fs::write(&input, "新书").unwrap();
    write_test_epub(&protected);
    let original = fs::read(&protected).unwrap();
    fs::hard_link(&protected, &other).unwrap();
    let batch = |input_files| {
        run(
            TaskSpec {
                task_id: "protected-inputs".into(),
                task_type: TaskType::Typeset,
                input_files,
                output_dir: Some(root.to_owned()),
                options: TaskOptions::Typeset(Box::default()),
            },
            EngineConfig::new(root.join("protected.log")),
            |_| Ok::<_, EngineError>(()),
        )
        .unwrap()
    };
    for files in [
        vec![input.clone(), protected.clone()],
        vec![protected.clone(), input.clone()],
        vec![input, other.clone()],
    ] {
        let result = batch(files);
        assert!(result.outputs.is_empty());
        assert_eq!(result.summary.skipped, 1);
        assert_eq!(result.summary.failed, 1);
        assert!(result.errors[0].message.contains("输入文件冲突"));
        assert_eq!(fs::read(&protected).unwrap(), original);
    }
    let result = batch(vec![protected, other]);
    assert!(result.ok, "{:?}", result.errors);
    assert_eq!(result.summary.skipped, 2);
    assert!(result.outputs.is_empty());
}

#[test]
fn typeset_checks_batch_collisions_on_the_output_volume() {
    let dir = TestDirectory::new("case-collision");
    let root = dir.path();
    let first = root.join("Book.txt");
    let second = root.join("book.epub");
    fs::write(&first, "first book").unwrap();
    let insensitive = root.join("book.txt").exists();
    write_test_epub(&second);
    let result = run(
        TaskSpec {
            task_id: "case-collision".into(),
            task_type: TaskType::Typeset,
            input_files: vec![first, second],
            output_dir: Some(root.into()),
            options: TaskOptions::Typeset(Box::default()),
        },
        EngineConfig::new(root.join("case.log")),
        &mut |_| Ok::<_, EngineError>(()),
    )
    .unwrap();
    assert!(archive_text(&root.join("Book_typeset.epub"), "c1.xhtml").contains("first book"));
    if insensitive {
        assert_eq!(result.outputs.len(), 1);
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].message.contains("同名简排输出"));
    } else {
        assert!(result.ok, "{:?}", result.errors);
        assert_eq!(result.outputs.len(), 2);
    }
}

#[test]
fn typeset_recovers_only_spine_items_with_unusable_nav() {
    use epub_tool_core::{read_book, typeset::ReadBookRequest};
    let dir = TestDirectory::new("mixed-nav");
    let path = dir.path().join("mixed.epub");
    let opf = r#"<package><metadata><title>样书</title></metadata><manifest>
    <item id="nav" href="nav.xhtml" properties="nav"/>
    <item id="ncx" href="other.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="a" href="a.xhtml"/><item id="b" href="b.xhtml"/>
    </manifest><spine toc="ncx"><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
    let nav = r#"<nav epub:type="toc"><ol><li><a href="a.xhtml#ok">甲</a></li><li><a href="b.xhtml#missing">失效</a></li></ol></nav>"#;
    let ncx = r#"<ncx><navMap><navPoint><navLabel><text>旧标题</text></navLabel><content src="a.xhtml"/></navPoint>
    <navPoint><navLabel><text>部</text></navLabel><content src="b.xhtml#ok"/>
    <navPoint><navLabel><text>卷</text></navLabel><content src="b.xhtml#ok"/>
    <navPoint><navLabel><text>乙</text></navLabel><content src="b.xhtml#ok"/></navPoint>
    </navPoint></navPoint></navMap></ncx>"#;
    write_test_epub_with(
        &path,
        &[
            ("OPS/nav.xhtml", nav.as_bytes()),
            ("OPS/other.ncx", ncx.as_bytes()),
            ("OPS/a.xhtml", b"<p id='ok'>A</p>"),
            ("OPS/b.xhtml", b"<p>continued</p><p id='ok'>B</p>"),
        ],
        Some(("OPS/package.opf", opf)),
    );
    let book = read_book(ReadBookRequest {
        path: path.display().to_string(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(book.chapters.len(), 2);
    assert_eq!(book.chapters[0].title, "甲");
    assert_eq!(book.chapters[0].text, "A\ncontinued");
    assert_eq!(book.chapters[1].title, "乙");
    assert_eq!(book.chapters[1].volume, "部 › 卷");
    assert_eq!(book.chapters[1].text, "B");
}

#[test]
fn typeset_missing_source_requires_matching_draft() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("missing-source");
    let input = dir.path().join("lost.txt");
    let other = dir.path().join("other.txt");
    let options = TypesetOptions {
        edits: vec![
            BookEdit {
                remove_cover: false,
                path: other.display().to_string(),
                images: vec![],
                book: Some(Book {
                    title: "其他书籍".into(),
                    chapters: vec![Chapter {
                        title: "第一章".into(),
                        text: "保留".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
            },
            BookEdit {
                remove_cover: false,
                path: input.display().to_string(),
                book: None,
                images: vec![],
            },
        ],
        ..Default::default()
    };
    let (result, _) = run_task(
        dir.path(),
        "missing-source",
        TaskType::Typeset,
        input,
        TaskOptions::Typeset(Box::new(options)),
    );
    assert!(!result.ok);
    assert!(result.outputs.is_empty());
    assert!(!dir.path().join("lost_typeset.epub").exists());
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

// Measure through zip itself so the assertion is independent of the core's estimator.
fn font_zip_size(data: &[u8]) -> u64 {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(
            "font",
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .unwrap();
    writer.write_all(data).unwrap();
    let mut zip = ZipArchive::new(writer.finish().unwrap()).unwrap();
    let size = zip.by_index(0).unwrap().compressed_size();
    size
}

fn check_exported_font(
    path: &Path,
    index: usize,
    baseline: &mut Vec<u8>,
    enabled: bool,
) -> Vec<u8> {
    let prefix = format!("font{index}.");
    let names = archive_members(path);
    let mut matches = names.iter().filter(|name| name.starts_with(&prefix));
    let name = matches.next().unwrap();
    assert!(matches.next().is_none());
    let data = archive_bytes(path, name);
    if !enabled {
        baseline.clone_from(&data);
    }
    let original = font_zip_size(baseline);
    let mut expected = original;
    let mut ext = if baseline.starts_with(b"OTTO") {
        "otf"
    } else {
        "ttf"
    };
    if enabled {
        let candidate = woff::version2::compress(baseline, "", 11, true).unwrap();
        let size = font_zip_size(&candidate);
        eprintln!("{prefix}{ext} {original} bytes, WOFF2 {size} bytes in ZIP");
        if size < original {
            expected = size;
            ext = "woff2";
        }
    }
    assert_eq!(name, &format!("{prefix}{ext}"));
    assert_eq!(data.starts_with(b"wOF2"), ext == "woff2");
    if ext != "woff2" {
        assert_eq!(&data, baseline);
    }
    let mut archive = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    assert_eq!(archive.by_name(name).unwrap().compressed_size(), expected);
    assert!(archive_text(path, "book.css").contains(&format!("url({name})")));
    assert!(archive_text(path, "book.opf")
        .contains(&format!(r#"href="{name}" media-type="font/{ext}""#)));
    data
}

#[test]
#[ignore = "set EPUB_TOOL_TEST_FONT to an embeddable Latin TTF or OTF"]
fn typeset_subset_font() {
    use epub_tool_core::typeset::*;
    let dir = TestDirectory::new("subset");
    let input = dir.path().join("test.txt");
    let sample = "Simple text 紅樓夢中文排版";
    fs::write(&input, sample).unwrap();
    let font = std::env::var("EPUB_TOOL_TEST_FONT").unwrap();
    let src = fs::read(&font).unwrap();
    let original = ttf_parser::Face::parse(&src, 0).unwrap();
    let mut baseline = Vec::new();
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
        let data = check_exported_font(Path::new(&result.outputs[0]), 0, &mut baseline, woff2);
        assert!(data.len() < src.len());
        let decoded = if data.starts_with(b"wOF2") {
            woff::version2::decompress(&data).unwrap()
        } else {
            data
        };
        assert_eq!(&decoded[..4], &src[..4]);
        let face = ttf_parser::Face::parse(&decoded, 0).unwrap();
        for c in sample.chars().filter(|c| !c.is_whitespace()) {
            if let Some(id) = original.glyph_index(c) {
                let output = face.glyph_index(c).expect("missing subset glyph");
                let bounds = original.glyph_bounding_box(id).unwrap();
                assert_eq!(face.glyph_bounding_box(output), Some(bounds), "{c}");
            }
        }
        if let Ok(dest) = std::env::var("EPUB_TOOL_TEST_FONT_EXPORT") {
            fs::copy(&result.outputs[0], dest).unwrap();
        }
    }
}

#[cfg(feature = "font")]
#[test]
#[ignore = "set EPUB_TOOL_TEST_FONT to a Latin TTF or OTF"]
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
    let mut baselines = [Vec::new(), Vec::new()];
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
            edits: vec![BookEdit {
                remove_cover: false,
                path: input.display().to_string(),
                book: None,
                images: vec![Artwork {
                    role: "cover".into(),
                    path: img.display().to_string(),
                    ..Default::default()
                }],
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
        assert_eq!(css.matches("url(font0.").count(), 2, "{css}");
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
            let data = check_exported_font(path, n, &mut baselines[n], woff2);
            let decoded = if data.starts_with(b"wOF2") {
                woff::version2::decompress(&data).unwrap()
            } else {
                data
            };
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
            6
        );
        assert!(events.iter().any(|e| e.message.contains('龘')));
    }
}

#[test]
fn typeset_preserves_linked_parents_and_anchor_aliases() {
    use epub_tool_core::{read_book, typeset::*};
    let dir = TestDirectory::new("linked-parents");
    let path = dir.path().join("nested.epub");
    let opf = r#"<package><metadata><title>样书</title></metadata><manifest>
    <item id="nav" href="nav.xhtml" properties="nav"/>
    <item id="body" href="a.xhtml"/></manifest><spine><itemref idref="body"/></spine></package>"#;
    let nav = r#"<nav epub:type="toc"><ol><li><a href="a.xhtml">部</a><ol>
        <li><a href="a.xhtml#vol">卷</a><ol><li><a href="a.xhtml#ch">章</a></li></ol></li>
        </ol></li><li><a href="a.xhtml#end">尾声</a></li></ol></nav>"#;
    write_test_epub_with(
        &path,
        &[
            ("OPS/nav.xhtml", nav.as_bytes()),
            (
                "OPS/a.xhtml",
                b"<p>A</p><a id='other' name='vol'></a><p>B</p><p id='ch'>C</p><p id='end'>D</p>",
            ),
        ],
        Some(("OPS/package.opf", opf)),
    );
    let read = |file: &Path| {
        read_book(ReadBookRequest {
            path: file.display().to_string(),
            ..Default::default()
        })
        .unwrap()
        .chapters
    };
    let original = read(&path);
    assert_eq!(original.len(), 4);
    assert_eq!(original[1].text, "B");
    assert_eq!(original[2].volume, "部 › 卷");
    assert!(original[0].toc_parent && original[1].toc_parent && !original[2].toc_parent);
    let (result, _) = run_task(
        dir.path(),
        "nested",
        TaskType::Typeset,
        path,
        TaskOptions::Typeset(Box::new(TypesetOptions {
            toc_page_size: 2,
            ..Default::default()
        })),
    );
    assert!(result.ok, "{:?}", result.errors);
    let out = Path::new(&result.outputs[0]);
    let html = archive_text(out, "nav.xhtml");
    assert!(
        html.contains("部</a><ol><li><a href=\"c2.xhtml\">卷</a><ol>"),
        "{html}"
    );
    let ncx = archive_text(out, "toc.ncx");
    assert_eq!(ncx.matches("<navPoint ").count(), 4);
    assert!(ncx.contains("src=\"c1.xhtml\"/><navPoint id=\"c2\""));
    for page in ["toc1.xhtml", "toc2.xhtml"] {
        let text = archive_text(out, page);
        parse_exported_xml(page, &text);
        assert_eq!(
            text.matches("<a href=").count(),
            if page == "toc1.xhtml" { 2 } else { 4 }
        );
        assert!(text.contains(r#"<a href="c1.xhtml">部</a><ol><li><a href="c2.xhtml">卷</a>"#));
    }
    assert_eq!(read(out), original);
    // Reuse the exported NCX alone, as an EPUB 2 reader would.
    let legacy = dir.path().join("legacy.epub");
    let legacy_opf = r#"<package version="2.0"><metadata><title>样书</title></metadata>
    <manifest><item id="ncx" href="nested.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="a" href="c1.xhtml"/><item id="b" href="c2.xhtml"/>
    <item id="c" href="c3.xhtml"/><item id="d" href="c4.xhtml"/></manifest>
    <spine toc="ncx"><itemref idref="a"/><itemref idref="b"/>
    <itemref idref="c"/><itemref idref="d"/></spine></package>"#;
    let files = ["c1.xhtml", "c2.xhtml", "c3.xhtml", "c4.xhtml"]
        .map(|name| (format!("OPS/{name}"), archive_bytes(out, name)));
    let mut entries = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect::<Vec<_>>();
    entries.push(("OPS/nested.ncx", ncx.as_bytes()));
    write_test_epub_with(&legacy, &entries, Some(("OPS/package.opf", legacy_opf)));
    assert_eq!(read(&legacy), original);
    if let Ok(dest) = std::env::var("EPUB_TOOL_TEST_NESTED") {
        fs::copy(out, dest).unwrap();
    }
}

#[test]
fn typeset_keeps_printed_contents_out_of_auto_chapters() {
    use epub_tool_core::{read_book, typeset::ReadBookRequest};
    let dir = TestDirectory::new("printed-toc");
    let path = dir.path().join("novel.txt");
    let read = |pattern: &str| {
        read_book(ReadBookRequest {
            path: path.display().to_string(),
            pattern: pattern.into(),
            ..Default::default()
        })
        .unwrap()
    };
    let list = (1..=120)
        .map(|i| format!("第{i}回 标题{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let body = (1..=120)
        .map(|i| format!("第{i}回 标题{i}\n内容{i}\n第四回 中已有说明，不再重复。"))
        .collect::<Vec<_>>()
        .join("\n");
    let prefix = format!("书名\n目　錄\n{list}\n正文");
    fs::write(&path, format!("{prefix}\n{body}")).unwrap();
    let book = read("");
    assert_eq!(book.front_matter, prefix);
    assert_eq!(book.chapters.len(), 120);
    for (i, c) in (1..=120).zip(&book.chapters) {
        assert_eq!(c.title, format!("第{i}回 标题{i}"));
        assert_eq!(c.text, format!("内容{i}\n第四回 中已有说明，不再重复。"));
    }
    let manual = read("^第[0-9]+回");
    assert!(manual.front_matter.is_empty());
    assert_eq!(manual.chapters.len(), 241);
    for input in [
        "目录\n第一章\n第二章\n第三章\n正文内容",
        "目录\n第一章\n甲\n第二章\n乙\n第三章\n丙\n第一章\n丁",
    ] {
        fs::write(&path, input).unwrap();
        assert!(read("").front_matter.is_empty());
    }
}

#[test]
fn metadata_preserves_order_attributes_and_repeated_roles() {
    use epub_tool_core::{
        read_book,
        typeset::{MetadataEntry, ReadBookRequest},
    };
    let dir = TestDirectory::new("metadata-roles");
    let path = dir.path().join("roles.epub");
    let opf = r##"<package version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:abc</dc:identifier>
    <dc:creator id="cre">赤霓</dc:creator>
    <meta scheme="marc:relators" refines="#cre" property="role">aut</meta>
    <dc:contributor id="tr">乙</dc:contributor>
    <meta scheme="marc:relators" refines="#tr" property="role">trl</meta>
    <dc:rights>Copyrights © 2017 赤霓</dc:rights>
    <meta name="calibre:series" content="系列"/>
    <link rel="record" href="info.xml"/>
    </metadata><manifest/><spine/></package>"##;
    write_test_epub_with(&path, &[], Some(("OPS/package.opf", opf)));
    let load = |path: &Path| {
        read_book(ReadBookRequest {
            path: path.to_string_lossy().into(),
            action: "metadata".into(),
            ..Default::default()
        })
        .unwrap()
    };
    let mut book = load(&path);
    let rows = &mut book.metadata_entries;
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[2].key, "role");
    assert_eq!(rows[2].value, "aut");
    assert!(rows[2].attributes.contains("refines=\"#cre\""));
    assert_eq!(rows[4].value, "trl");
    assert_eq!(rows[5].key, "dc:rights");
    assert_eq!(rows[5].value, "Copyrights © 2017 赤霓");
    assert_eq!(rows[6].value, "系列");
    assert!(rows[7].locked);
    rows[4].value = "edt".into();
    rows[5].value = "© A & B <$1>".into();
    rows[6].value = "系列 \"A\"".into();
    rows.push(MetadataEntry {
        key: "dc:rights".into(),
        value: "许可说明".into(),
        ..Default::default()
    });
    let (result, _) = run_task(
        dir.path(),
        "edit",
        TaskType::EditMetadata,
        path.clone(),
        TaskOptions::EditMetadata(EditMetadataOptions {
            metadata_by_file: BTreeMap::from([(path.to_string_lossy().into_owned(), book)]),
            ..Default::default()
        }),
    );
    assert!(result.ok, "{:?}", result.errors);
    let output = load(Path::new(&result.outputs[0]));
    assert!(output
        .metadata_xml
        .contains(r##"<meta scheme="marc:relators" refines="#cre" property="role">aut</meta>"##));
    assert!(output
        .metadata_xml
        .contains(r##"<meta scheme="marc:relators" refines="#tr" property="role">edt</meta>"##));
    assert_eq!(output.metadata_entries[0].value, "urn:uuid:abc");
    assert_eq!(output.metadata_entries[5].value, "© A & B <$1>");
    assert_eq!(output.metadata_entries[6].value, "系列 \"A\"");
    assert_eq!(output.metadata_entries[8].value, "许可说明");
}

#[test]
fn metadata_duokan_adaptation_reuses_identifier_and_is_idempotent() {
    use epub_tool_core::typeset::ReadBookRequest;
    use epub_tool_core::{read_book, TaskOptions};
    let opf = r##"<package version="2.0" unique-identifier="old" xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="old">easypub-d955e62e</dc:identifier><dc:identifier id="isbn">9781234567890</dc:identifier></metadata><manifest/><spine/></package>"##;
    let dir = TestDirectory::new("metadata-duokan-adaptation");
    let path = dir.path().join("duokan.epub");
    let ncx = r#"<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/"><head><meta name="dtb:uid" content="old"/></head></ncx>"#;
    let opf_with_ncx = opf.replace(
        "<manifest/>",
        r#"<manifest><item id="toc" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest>"#,
    );
    let _ = ncx;
    write_test_epub_with(&path, &[], Some(("OPS/package.opf", &opf_with_ncx)));
    let mut book = read_book(ReadBookRequest {
        path: path.to_string_lossy().into(),
        action: "metadata".into(),
        ..Default::default()
    })
    .unwrap();
    assert!(!book.duokan_enabled);
    book.duokan_enabled = true;
    let (result, _) = run_task(
        dir.path(),
        "edit",
        TaskType::EditMetadata,
        path.clone(),
        TaskOptions::EditMetadata(EditMetadataOptions {
            metadata_by_file: BTreeMap::from([(path.to_string_lossy().into_owned(), book)]),
            ..Default::default()
        }),
    );
    assert!(result.ok, "{:?}", result.errors);
    let output = std::fs::read(&result.outputs[0]).unwrap();
    let zip = zip::ZipArchive::new(std::io::Cursor::new(output)).unwrap();
    let mut archive = zip;
    let mut content = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("OPS/package.opf").unwrap(),
        &mut content,
    )
    .unwrap();
    assert!(content.contains(r#"unique-identifier="duokan-book-id""#));
    assert!(
        content.contains(r#"<dc:identifier id="duokan-book-id">easypub-d955e62e</dc:identifier>"#)
    );
    assert!(content.contains(r#"<dc:identifier id="isbn">9781234567890</dc:identifier>"#));
    assert!(content.contains(r#"<meta name="duokan-body-font" content="DK-SONGTI"/>"#));
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(
        std::fs::read(&result.outputs[0]).unwrap(),
    ))
    .unwrap();
    let mut ncx_output = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("OPS/toc.ncx").unwrap(),
        &mut ncx_output,
    )
    .unwrap();
    assert!(ncx_output.contains(r#"name="dtb:uid" content="easypub-d955e62e""#));
}

#[test]
fn metadata_disables_imported_duokan_in_preview_and_export() {
    use epub_tool_core::{read_book, typeset::ReadBookRequest, TaskOptions};
    let dir = TestDirectory::new("metadata-disable-duokan");
    let path = dir.path().join("import.epub");
    let opf = r##"<package version="3.0" unique-identifier="duokan-book-id" xmlns="http://www.idpf.org/2007/opf">
    <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
      <dc:identifier id="duokan-book-id">original-uid</dc:identifier>
      <dc:identifier id="book-id">9781234567890</dc:identifier>
      <meta refines="#duokan-book-id" property="identifier-type">01</meta>
      <meta name="duokan-body-font" content="CUSTOM"/>
      <meta property="duokan-body-font" refines="#duokan-book-id">DK-SONGTI</meta>
    </metadata>
    <manifest><item id="toc" href="toc.ncx" media-type="application/x-dtbncx+xml"/></manifest>
    <spine/></package>"##;
    write_test_epub_with(&path, &[], Some(("OPS/package.opf", opf)));
    let load = |path: &Path| {
        read_book(ReadBookRequest {
            action: "metadata".into(),
            path: path.to_string_lossy().into_owned(),
            ..Default::default()
        })
        .unwrap()
    };
    let mut book = load(&path);
    assert!(book.duokan_enabled);
    book.duokan_enabled = false;
    let mut preview = read_book(ReadBookRequest {
        action: "preview_opf".into(),
        book: Some(book),
        ..Default::default()
    })
    .unwrap();
    assert!(!preview.duokan_enabled);
    assert!(!preview.opf_xml.contains("duokan"));
    assert!(preview.opf_xml.contains(r#"unique-identifier="book-id-1""#));
    assert!(preview.opf_xml.contains(r##"refines="#book-id-1""##));
    assert!(preview.opf_xml.contains(r#"id="book-id">9781234567890"#));
    assert_eq!(preview.duokan_book_id, "original-uid");
    preview.original_opf_xml = opf.into();
    let (result, _) = run_task(
        dir.path(),
        "edit",
        TaskType::EditMetadata,
        path.clone(),
        TaskOptions::EditMetadata(EditMetadataOptions {
            metadata_by_file: BTreeMap::from([(path.to_string_lossy().into_owned(), preview)]),
            ..Default::default()
        }),
    );
    assert!(result.ok, "{:?}", result.errors);
    let output = Path::new(&result.outputs[0]);
    assert!(!load(output).duokan_enabled);
    assert!(archive_text(output, "OPS/toc.ncx").contains(r#"content="original-uid""#));
}

#[test]
fn metadata_full_opf_preview_keeps_entry_alignment_after_removal() {
    use epub_tool_core::typeset::ReadBookRequest;
    use epub_tool_core::{read_book, TaskOptions};
    let opf = r#"<package version="2.0" unique-identifier="uid" xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">abc</dc:identifier><meta name="calibre:series" content="series"/><dc:title>原书</dc:title></metadata><manifest/><spine/></package>"#;
    let dir = TestDirectory::new("metadata-opf-entry-alignment");
    let path = dir.path().join("alignment.epub");
    write_test_epub_with(&path, &[], Some(("OPS/package.opf", opf)));
    let mut book = read_book(ReadBookRequest {
        path: path.to_string_lossy().into(),
        action: "metadata".into(),
        ..Default::default()
    })
    .unwrap();
    book.metadata_entries[1].removed = true;
    book.metadata_entries[2].value = "修改后的书名".into();
    let (result, _) = run_task(
        dir.path(),
        "edit",
        TaskType::EditMetadata,
        path.clone(),
        TaskOptions::EditMetadata(EditMetadataOptions {
            metadata_by_file: BTreeMap::from([(path.to_string_lossy().into_owned(), book)]),
            ..Default::default()
        }),
    );
    assert!(result.ok, "{:?}", result.errors);
    let output = std::fs::read(&result.outputs[0]).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(output)).unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("OPS/package.opf").unwrap(),
        &mut content,
    )
    .unwrap();
    assert!(!content.contains("calibre:series"));
    assert!(content.contains("<dc:title>修改后的书名</dc:title>"));
}

#[test]
fn metadata_full_opf_edit_preserves_package_and_metadata_changes() {
    use epub_tool_core::typeset::ReadBookRequest;
    use epub_tool_core::{read_book, TaskOptions};
    let opf = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="old"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>原书</dc:title><dc:identifier id="old">abc</dc:identifier></metadata><manifest/><spine/></package>"#;
    let dir = TestDirectory::new("metadata-full-opf");
    let path = dir.path().join("full.opf.epub");
    write_test_epub_with(&path, &[], Some(("OPS/package.opf", opf)));
    let mut book = read_book(ReadBookRequest {
        path: path.to_string_lossy().into(),
        action: "metadata".into(),
        ..Default::default()
    })
    .unwrap();
    book.opf_xml = book
        .opf_xml
        .replace(
            r#"unique-identifier="old""#,
            r#"unique-identifier="duokan-book-id""#,
        )
        .replace("<dc:title>原书</dc:title>", "<dc:title>手动修改</dc:title>");
    book.original_opf_xml = opf.into();
    let (result, _) = run_task(
        dir.path(),
        "edit",
        TaskType::EditMetadata,
        path.clone(),
        TaskOptions::EditMetadata(EditMetadataOptions {
            metadata_by_file: BTreeMap::from([(path.to_string_lossy().into_owned(), book)]),
            ..Default::default()
        }),
    );
    assert!(result.ok, "{:?}", result.errors);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(
        std::fs::read(&result.outputs[0]).unwrap(),
    ))
    .unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("OPS/package.opf").unwrap(),
        &mut content,
    )
    .unwrap();
    assert!(content.contains(r#"unique-identifier="duokan-book-id""#));
    assert!(content.contains("<dc:title>手动修改</dc:title>"));
}

#[test]
fn cover_preview_checks_member_size_before_reading_cover_bytes() {
    use epub_tool_core::{read_epub_cover, CoverPreview};

    let dir = TestDirectory::new("cover-preview-limit");
    let path = dir.path().join("large-cover.epub");
    let opf = r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata/><manifest><item id="cover" href="Images/cover.png" media-type="image/png" properties="cover-image"/></manifest><spine/></package>"#;
    let bytes = vec![7_u8; 128];
    write_test_epub_with(
        &path,
        &[("OPS/Images/cover.png", bytes.as_slice())],
        Some(("OPS/package.opf", opf)),
    );

    assert!(matches!(
        read_epub_cover(&path, 127).unwrap(),
        CoverPreview::TooLarge
    ));
    assert!(matches!(
        read_epub_cover(&path, 128).unwrap(),
        CoverPreview::Image(image) if image == bytes
    ));
}

#[test]
fn typeset_skips_only_the_guided_cover_after_front_matter() {
    use epub_tool_core::{read_book, typeset::*};
    let dir = TestDirectory::new("guided-cover");
    let path = dir.path().join("guided.epub");
    let opf = r#"<package><metadata><title>样书</title></metadata><manifest>
        <item id="start" href="start.xhtml"/>
        <item id="cover" href="titlepage.xhtml"/>
        <item id="plate" href="plate.xhtml"/>
        <item id="art" href="Images/sample.png" media-type="image/png"/>
        </manifest><spine><itemref idref="start"/><itemref idref="cover"/>
        <itemref idref="plate"/></spine>
        <guide><reference type="cover" href="titlepage.xhtml#front"/></guide></package>"#;
    let page = br#"<body id="front"><img src="Images/sample.png"/></body>"#;
    write_test_epub_with(
        &path,
        &[
            ("OPS/start.xhtml", b"<p>Copyright</p>"),
            ("OPS/titlepage.xhtml", page),
            ("OPS/plate.xhtml", page),
        ],
        Some(("OPS/package.opf", opf)),
    );
    let book = read_book(ReadBookRequest {
        path: path.display().to_string(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(book.chapters.len(), 2);
    assert_eq!(book.chapters[0].text, "Copyright");
    assert!(book.chapters[1].text.starts_with("{{图页:"));
}

#[test]
fn typeset_preserves_image_volume_parent_on_round_trip() {
    use epub_tool_core::{read_book, typeset::*};
    let dir = TestDirectory::new("image-parent");
    let path = dir.path().join("volume.epub");
    let opf = r#"<package><metadata><title>样书</title></metadata><manifest>
        <item id="nav" href="nav.xhtml" properties="nav"/>
        <item id="vol" href="volume.xhtml"/><item id="ch" href="Text/chapter.xhtml"/>
        </manifest><spine><itemref idref="vol"/><itemref idref="ch"/></spine></package>"#;
    let nav = r#"<nav epub:type="toc"><ol><li><a href="volume.xhtml">卷一</a><ol>
        <li><a href="Text/chapter.xhtml">第一章</a></li></ol></li></ol></nav>"#;
    write_test_epub_with(
        &path,
        &[
            ("OPS/nav.xhtml", nav.as_bytes()),
            ("OPS/volume.xhtml", br#"<img src="Images/sample.png"/>"#),
        ],
        Some(("OPS/package.opf", opf)),
    );
    let (result, _) = run_task(
        dir.path(),
        "volume",
        TaskType::Typeset,
        path,
        TaskOptions::Typeset(Box::default()),
    );
    assert!(result.ok, "{:?}", result.errors);
    let out = Path::new(&result.outputs[0]);
    for file in ["nav.xhtml", "toc.ncx"] {
        assert_eq!(archive_text(out, file).matches("卷一").count(), 1, "{file}");
    }
    let book = read_book(ReadBookRequest {
        path: out.display().to_string(),
        ..Default::default()
    })
    .unwrap();
    assert!(book.chapters[0].toc_parent);
    assert_eq!(book.chapters[1].volume, "卷一");
}

#[test]
fn typeset_epub_media_batch_preview_and_cover_choices() {
    use epub_tool_core::{preview_chapter, read_book, read_epub_cover, typeset::*, CoverPreview};
    let dir = TestDirectory::new("source-media");
    let root = dir.path();
    let inputs = ["inherit", "replace", "remove", "restore", "fallback"]
        .map(|stem| root.join(format!("{stem}.epub")));
    let replacement = root.join("new.png");
    fs::write(&replacement, fixture_png(47, 60)).unwrap();
    let mut edits = vec![];
    for (i, input) in inputs.iter().enumerate() {
        let (meta, prop) = match i {
            0 | 1 => ("", r#"properties="cover-image""#),
            4 => ("", ""),
            _ => (r#"<meta name="cover" content="art"/>"#, ""),
        };
        let opf = format!(
            r#"<package><metadata><title>原书</title>{meta}</metadata><manifest>
          <item id="art" href="Images/front.png" media-type="image/png" {prop}/>
          <item id="coverpage" href="Text/cover.xhtml" media-type="application/xhtml+xml"/>
          <item id="start" href="Text/start.xhtml" media-type="application/xhtml+xml"/>
          <item id="map" href="Images/sample.png" media-type="image/png"/>
          <item id="copy" href="Images/a%20b.png" media-type="image/png"/>
          <item id="plate" href="Text/plate.xhtml" media-type="application/xhtml+xml"/>
          <item id="last" href="Text/last.xhtml" media-type="application/xhtml+xml"/>
          </manifest><spine><itemref idref="coverpage"/><itemref idref="start"/><itemref idref="plate"/><itemref idref="last"/></spine></package>"#
        );
        let original = fixture_png(60 + i as u32, 80);
        write_test_epub_with(input,&[
          ("OPS/Images/front.png",&original),
          ("OPS/Images/a b.png",&fixture_png(32,32)),
          ("OPS/Text/cover.xhtml",br#"<body><svg><image xlink:href="../Images/front.png"/></svg></body>"#),
          ("OPS/Text/start.xhtml",r#"<h1>第一章</h1><p>甲<img src="../Images/sample.png"/>乙</p><p><img src="../Images/./sample.png"/></p><p>丙</p>"#.as_bytes()),
          ("OPS/Text/plate.xhtml",br#"<div><img src="../Images/a%20b.png"/></div>"#),
          ("OPS/Text/last.xhtml",r#"<h1>第二章</h1><p>尾声</p>"#.as_bytes()),
        ],Some(("OPS/package.opf",&opf)));
        assert!(
            matches!(read_epub_cover(input,100000).unwrap(),CoverPreview::Image(data) if data==original)
        );
        let path = input.display().to_string();
        let book = read_book(ReadBookRequest {
            path: path.clone(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(book.chapters.len(), 3);
        assert_eq!(book.chapters[0].text, "甲乙\n丙");
        assert!(book.chapters[1].text.starts_with("{{图页:"));
        assert_eq!(book.chapters[2].text, "尾声");
        let library = epub_tool_core::list_epub_images(input, None).unwrap();
        assert_eq!(library.len(), 2, "duplicate copies should share a tile");
        if i == 0 || i == 4 {
            continue;
        }
        let mut images = vec![];
        if i == 1 {
            images.push(Artwork {
                path: replacement.display().to_string(),
                role: "cover".into(),
                ..Default::default()
            });
        }
        if i == 2 {
            let (key, name) = library
                .iter()
                .find(|(_, name)| !name.ends_with("front.png"))
                .unwrap();
            for role in ["header", "inline", "full", "toc"] {
                images.push(Artwork {
                    source_key: key.clone(),
                    path: name.clone(),
                    role: role.into(),
                    width: 100,
                    paragraph: 1,
                    ..Default::default()
                });
            }
            let preview = preview_chapter(
                ChapterPreviewRequest {
                    source_path: path.clone(),
                    chapter: book.chapters[0].clone(),
                    artwork: images.clone(),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
            assert!(preview.html.find("<img").unwrap() < preview.html.find("<h1>").unwrap());
            assert!(preview.html.matches("<img").count() >= 2);
        }
        let page = preview_chapter(
            ChapterPreviewRequest {
                source_path: path.clone(),
                chapter: book.chapters[1].clone(),
                index: 1,
                artwork: images.clone(),
                ..Default::default()
            },
            None,
        )
        .unwrap();
        assert_eq!(page.html.matches("<img").count(), 1);
        assert!(!page.html.contains("<h1>"));
        assert_eq!(page.assets[0].data, fixture_png(32, 32));
        edits.push(BookEdit {
            path,
            remove_cover: i == 2,
            images,
            book: Some(book),
        });
    }
    let result = run(
        TaskSpec {
            task_id: "media".into(),
            task_type: TaskType::Typeset,
            input_files: inputs.to_vec(),
            output_dir: Some(root.into()),
            options: TaskOptions::Typeset(Box::new(TypesetOptions {
                edits,
                toc_page_size: 10,
                target_kb: 1,
                ..Default::default()
            })),
        },
        EngineConfig::new(root.join("media.log")),
        &mut |_| Ok::<_, EngineError>(()),
    )
    .unwrap();
    assert!(result.ok, "{:?}", result.errors);
    for (i, input) in inputs.iter().enumerate() {
        let output = root.join(format!(
            "{}_typeset.epub",
            input.file_stem().unwrap().to_string_lossy()
        ));
        assert_typeset_cover_metadata(&output, i != 2);
        assert_eq!(
            archive_members(&output).contains(&"cover.xhtml".into()),
            i != 2
        );
        if i != 2 {
            let CoverPreview::Image(data) = read_epub_cover(&output, 100000).unwrap() else {
                panic!()
            };
            assert_eq!(
                image::load_from_memory(&data).unwrap().width(),
                if i == 1 { 47 } else { 60 + i as u32 }
            );
        }
        let body = archive_text(&output, "c1.xhtml");
        assert_eq!(body.contains("<img"), i == 2);
        let plate = archive_text(&output, "c2.xhtml");
        assert_eq!(plate.matches("<img").count(), 1);
        assert!(!plate.contains("<h1>"));
        let file = plate
            .split_once("src=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        assert_eq!(archive_bytes(&output, file), fixture_png(32, 32));
        assert!(archive_text(&output, "c3.xhtml").contains("尾声"));
        assert_eq!(
            archive_members(&output)
                .iter()
                .any(|n| n.starts_with("plate")),
            i == 2
        );
        assert_eq!(
            archive_members(&output)
                .iter()
                .filter(|n| n.starts_with("img"))
                .count(),
            if i == 2 { 5 } else { 2 }
        );
    }
}

#[test]
#[ignore = "manual EPUB media round trip; set EPUB_TOOL_REAL_EPUB"]
fn typeset_real_epub_media_roundtrip() {
    use epub_tool_core::{read_book, read_epub_cover, typeset::*, CoverPreview};
    let dir = TestDirectory::new("typeset-real");
    let src = PathBuf::from(std::env::var_os("EPUB_TOOL_REAL_EPUB").unwrap())
        .canonicalize()
        .unwrap();
    let input = dir.path().join("original.epub");
    fs::copy(src, &input).unwrap();
    let book = read_book(ReadBookRequest {
        path: input.display().to_string(),
        ..Default::default()
    })
    .unwrap();
    let count = epub_tool_core::list_epub_images(&input, None)
        .unwrap()
        .len();
    let cover = matches!(read_epub_cover(&input, 0).unwrap(), CoverPreview::TooLarge);
    let (result, _) = run_task(
        dir.path(),
        "media",
        TaskType::Typeset,
        input,
        TaskOptions::Typeset(Default::default()),
    );
    assert!(result.ok, "{:?}", result.errors);
    let output = dir.path().join("original_typeset.epub");
    let members = archive_members(&output);
    let mut refs = 0;
    for name in members.iter().filter(|n| n.ends_with(".xhtml")) {
        let xml = archive_text(&output, name);
        let doc = parse_exported_xml(name, &xml);
        for image in doc.descendants().filter(|n| n.has_tag_name("img")) {
            refs += 1;
            assert!(members
                .iter()
                .any(|m| Some(m.as_str()) == image.attribute("src")));
        }
        assert!(!xml.contains("{{插图:") && !xml.contains("{{图页:"));
    }
    eprintln!(
        "{} chapters, {count} library images, cover={cover}, {refs} output references, {} assets",
        book.chapters.len(),
        members.iter().filter(|n| n.starts_with("img")).count()
    );
    assert_eq!(
        refs,
        book.chapters
            .iter()
            .map(|c| c.text.matches("{{图页:").count())
            .sum::<usize>()
            + usize::from(cover)
    );
    assert_eq!(members.contains(&"cover.xhtml".into()), cover);
}

#[test]
fn typeset_library_includes_unused_assets_and_checks_selection() {
    use epub_tool_core::{preview_chapter, read_book, typeset::*};
    let dir = TestDirectory::new("move-image");
    let src = dir.path().join("images.epub");
    let path = src.display().to_string();
    let opf = r#"<package><metadata/><manifest>
        <item id="first" href="Text/chapter.xhtml"/>
        <item id="image" href="Images/sample.png" media-type="image/png"/>
        <item id="second" href="other.xhtml"/>
        </manifest><spine><itemref idref="first"/><itemref idref="image"/>
        <itemref idref="image"/><itemref idref="second"/></spine></package>"#;
    write_test_epub_with(
        &src,
        &[
            ("OPS/other.xhtml", r#"<h1>第二章</h1><p>乙</p>"#.as_bytes()),
            ("unused.PNG", &fixture_png(300, 150)),
        ],
        Some(("OPS/package.opf", opf)),
    );
    let book = read_book(ReadBookRequest {
        path: path.clone(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(book.chapters.len(), 4);
    assert_eq!(book.chapters[1].text, book.chapters[2].text);
    let mut edited = book.clone();
    for action in ["merge", "split", "clean_ads", "replace"] {
        edited = read_book(ReadBookRequest {
            book: Some(edited),
            action: action.into(),
            find: "图".into(),
            regex: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            edited
                .chapters
                .iter()
                .filter(|c| c.text == book.chapters[1].text)
                .count(),
            2
        );
    }
    let (key, name) = epub_tool_core::list_epub_images(&src, None)
        .unwrap()
        .into_iter()
        .find(|(_, n)| n == "unused.PNG")
        .unwrap();
    let thumb = epub_tool_core::preview_epub_image(&src, &key, false).unwrap();
    assert_eq!(image::load_from_memory(&thumb).unwrap().width(), 192);
    let preview = |key: &str| {
        preview_chapter(
            ChapterPreviewRequest {
                source_path: path.clone(),
                chapter: book.chapters[0].clone(),
                artwork: vec![Artwork {
                    path: name.clone(),
                    source_key: key.into(),
                    role: "header".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            None,
        )
    };
    assert!(preview(&key).unwrap().html.contains("<img"));
    assert!(preview("9999-00000000").unwrap_err().contains("已变更"));
    fs::remove_file(src).unwrap();
    assert!(preview(&key).unwrap_err().contains("恢复源 EPUB"));
}

#[test]
fn comic_cbz_rtl_split_and_chapters() {
    use epub_tool_core::{comic_pages, comic_preview, ComicBook};
    let dir = TestDirectory::new("comic");
    let input = dir.path().join("漫画.cbz");
    let mut archive = ZipWriter::new(fs::File::create(&input).unwrap());
    let mut bytes = Cursor::new(Vec::new());
    RgbImage::from_fn(5, 3, |x, _| Rgb([x as u8, 0, 0]))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    for name in ["章/1.png", "__MACOSX/junk.png", "章/.DS_Store", "note.txt"] {
        archive
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        archive.write_all(bytes.get_ref()).unwrap();
    }
    archive.finish().unwrap();
    let mut pages = comic_pages(&input).unwrap();
    assert_eq!(pages.len(), 1);
    assert!(comic_preview(&pages[0]).unwrap().starts_with(b"\x89PNG"));
    let cover = dir.path().join("cover.png");
    fs::write(&cover, fixture_png(12, 18)).unwrap();
    pages[0].chapter = "第 1 话 & <续>".into();
    pages.insert(0, comic_pages(&cover).unwrap().remove(0));
    let book = ComicBook {
        pages,
        title: "A & B".into(),
        author: "<作者>".into(),
        language: "ja".into(),
        rtl: true,
        spread: true,
        split_wide: true,
        ..Default::default()
    };
    let options =
        TaskOptions::CreateComicEpub(BTreeMap::from([(input.display().to_string(), book)]));
    let (result, events) = run_task(
        dir.path(),
        "comic",
        TaskType::CreateComicEpub,
        input,
        options,
    );
    assert_event_contract(&events, "comic");
    assert!(result.ok, "{:?}", result.errors);
    let output = dir.path().join("漫画_create_comic_epub.epub");
    assert_cover_metadata(&output, Some("pages/1.xhtml"));
    for name in ["pages/2.xhtml", "pages/3.xhtml"] {
        parse_exported_xml(name, &archive_text(&output, name));
    }
    let opf = archive_text(&output, "book.opf");
    roxmltree::Document::parse(&opf).unwrap();
    for text in [
        "A &amp; B",
        "pre-paginated",
        "cover-image",
        "page-progression-direction=\"rtl\"",
        "rendition:page-spread-center",
    ] {
        assert!(opf.contains(text), "{opf}")
    }
    assert_eq!(opf.matches("<itemref ").count(), 3);
    assert!(archive_text(&output, "nav.xhtml").contains("pages/2.xhtml\">第 1 话 &amp; &lt;续&gt;"));
    assert_eq!(
        archive_bytes(&output, "images/1.png"),
        fs::read(cover).unwrap()
    );
    for (n, w, x) in [(2, 3, 2), (3, 2, 0)] {
        let image = image::load_from_memory(&archive_bytes(&output, &format!("images/{n}.png")))
            .unwrap()
            .to_rgb8();
        assert_eq!(image.width(), w);
        assert_eq!(image.get_pixel(0, 0)[0], x);
    }
}

#[test]
fn comic_folder_resizes_and_rejects_invalid_pages() {
    use epub_tool_core::{comic_pages, ComicBook};
    let dir = TestDirectory::new("comic-folder");
    let input = dir.path().join("Book.01");
    fs::create_dir_all(input.join("chapter")).unwrap();
    let page = input.join("chapter/1.webp");
    RgbImage::new(10, 20).save(&page).unwrap();
    let pages = comic_pages(&input).unwrap();
    assert_eq!(pages.len(), 1);
    for bad in [false, true] {
        if bad {
            fs::write(&page, b"bad").unwrap()
        }
        let book = ComicBook {
            pages: pages.clone(),
            title: "Book".into(),
            language: "zh-CN".into(),
            max_width: 5,
            jpeg_quality: 85,
            ..Default::default()
        };
        let options =
            TaskOptions::CreateComicEpub(BTreeMap::from([(input.display().to_string(), book)]));
        let (result, _) = run_task(
            dir.path(),
            "folder",
            TaskType::CreateComicEpub,
            input.clone(),
            options,
        );
        assert_eq!(result.ok, !bad, "{:?}", result.errors);
        let output = dir.path().join("Book.01_create_comic_epub.epub");
        assert!(archive_text(&output, "pages/1.xhtml").contains("width=5, height=10"));
        assert!(archive_bytes(&output, "images/1.jpg").starts_with(&[255, 216]));
    }
}
