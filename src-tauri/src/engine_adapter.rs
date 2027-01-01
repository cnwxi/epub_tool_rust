//! Explicit conversions between the versioned Protobuf wire contract and the
//! platform-independent Rust task contract.

use crate::engine_protocol::v2::{
    engine_response, task_options, FileIssue, FontTargetResult, RunTaskRequest,
    TaskEvent as WireTaskEvent, TaskOptions as WireTaskOptions, TaskResult as WireTaskResult,
    TaskSummary as WireTaskSummary, TaskType as WireTaskType,
};
use epub_tool_core::{
    ChineseConversionDirection, EditMetadataOptions, FileIssue as CoreFileIssue, FontTaskOptions,
    ImageTaskOptions, OcrCharPolicy, TaskEvent, TaskOptions, TaskResult, TaskSpec, TaskType,
};
use std::{collections::BTreeMap, path::PathBuf};

use crate::engine_protocol::v2 as wire;
use epub_tool_core::typeset as core;
impl From<wire::Chapter> for core::Chapter {
    fn from(value: wire::Chapter) -> Self {
        Self {
            title: value.title,
            text: value.text,
            volume: value.volume,
            toc_parent: value.toc_parent,
        }
    }
}
impl From<core::Chapter> for wire::Chapter {
    fn from(value: core::Chapter) -> Self {
        Self {
            title: value.title,
            text: value.text,
            volume: value.volume,
            toc_parent: value.toc_parent,
        }
    }
}
impl From<wire::Book> for core::Book {
    fn from(value: wire::Book) -> Self {
        Self {
            title: value.title,
            author: value.author,
            description: value.description,
            publisher: value.publisher,
            isbn: value.isbn,
            date: value.date,
            tags: value.tags,
            front_matter: value.front_matter,
            back_matter: value.back_matter,
            languages: value.languages,
            metadata_xml: value.metadata_xml,
            duokan_enabled: value.duokan_enabled,
            duokan_book_id: value.duokan_book_id,
            opf_xml: value.opf_xml,
            original_opf_xml: value.original_opf_xml,
            metadata_entries: value
                .metadata_entries
                .into_iter()
                .map(|entry| core::MetadataEntry {
                    key: entry.key,
                    value: entry.value,
                    attributes: entry.attributes,
                    locked: entry.locked,
                    removed: entry.removed,
                })
                .collect(),
            chapters: value.chapters.into_iter().map(Into::into).collect(),
        }
    }
}
impl From<core::Book> for wire::Book {
    fn from(value: core::Book) -> Self {
        Self {
            title: value.title,
            author: value.author,
            description: value.description,
            publisher: value.publisher,
            isbn: value.isbn,
            date: value.date,
            tags: value.tags,
            front_matter: value.front_matter,
            back_matter: value.back_matter,
            languages: value.languages,
            metadata_xml: value.metadata_xml,
            duokan_enabled: value.duokan_enabled,
            duokan_book_id: value.duokan_book_id,
            opf_xml: value.opf_xml,
            original_opf_xml: value.original_opf_xml,
            metadata_entries: value
                .metadata_entries
                .into_iter()
                .map(|entry| wire::MetadataEntry {
                    key: entry.key,
                    value: entry.value,
                    attributes: entry.attributes,
                    locked: entry.locked,
                    removed: entry.removed,
                })
                .collect(),
            chapters: value.chapters.into_iter().map(Into::into).collect(),
        }
    }
}
impl From<wire::BookEdit> for core::BookEdit {
    fn from(value: wire::BookEdit) -> Self {
        Self {
            path: value.path,
            book: value.book.map(Into::into),
            remove_cover: value.remove_cover,
            images: value.images.into_iter().map(Into::into).collect(),
        }
    }
}

impl TryFrom<wire::ChapterPreviewRequest> for core::ChapterPreviewRequest {
    type Error = String;

    fn try_from(value: wire::ChapterPreviewRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            source_path: value.source_path,
            index: value.index,
            chapter: value.chapter.ok_or("缺少预览章节")?.into(),
            language: value.language,
            options: value.options.ok_or("缺少简排预览参数")?.into(),
            artwork: value.artwork.into_iter().map(Into::into).collect(),
        })
    }
}

impl From<core::ChapterPreview> for wire::ChapterPreview {
    fn from(value: core::ChapterPreview) -> Self {
        Self {
            language: value.language,
            html: value.html,
            css: value.css,
            assets: value
                .assets
                .into_iter()
                .map(|asset| wire::ChapterPreviewAsset {
                    name: asset.name,
                    data: asset.data,
                })
                .collect(),
            omitted_assets: value.omitted_assets,
        }
    }
}
impl From<wire::StyleRule> for core::StyleRule {
    fn from(value: wire::StyleRule) -> Self {
        Self {
            pattern: value.pattern,
            slot: value.slot,
            color: value.color,
            size: value.size,
            bold: value.bold,
            italic: value.italic,
            block: value.block,
        }
    }
}
impl From<wire::Typeface> for core::Typeface {
    fn from(value: wire::Typeface) -> Self {
        Self {
            slot: value.slot,
            path: value.path,
        }
    }
}
impl From<wire::Artwork> for core::Artwork {
    fn from(value: wire::Artwork) -> Self {
        Self {
            path: value.path,
            role: value.role,
            chapters: value.chapters,
            anchor: value.anchor,
            paragraph: value.paragraph,
            width: value.width,
            align: value.align,
            every: value.every,
            placement: value.placement,
            source_key: value.source_key,
        }
    }
}
impl From<wire::TypesetOptions> for core::TypesetOptions {
    fn from(value: wire::TypesetOptions) -> Self {
        Self {
            pattern: value.pattern,
            edits: value.edits.into_iter().map(Into::into).collect(),
            rules: value.rules.into_iter().map(Into::into).collect(),
            fonts: value.fonts.into_iter().map(Into::into).collect(),
            css: value.css,
            note_icon: value.note_icon,
            note_css: value.note_css,
            edge: value.edge,
            fade: value.fade,
            trim: value.trim,
            header_height: value.header_height,
            header_margin: value.header_margin,
            cover_width: value.cover_width,
            toc_size: value.toc_size,
            opacity: value.opacity,
            quality: value.quality,
            longest: value.longest,
            colors: value.colors,
            woff2: value.woff2,
            target_kb: value.target_kb,
            toc_page_size: value.toc_page_size,
            toc_background_interval: value.toc_background_interval,
            full_page_after: value.full_page_after,
            inline_before: value.inline_before,
            header_rotation: value.header_rotation,
            header_top: value.header_top,
            header_left: value.header_left,
            header_right: value.header_right,
            drop_size: value.drop_size,
            drop_slot: value.drop_slot,
            drop_color: value.drop_color,
            initial_raised: value.initial_raised,
            initial_indent: value.initial_indent,
            note_size: value.note_size,
            note_slot: value.note_slot,
            note_color: value.note_color,
            header_width: value.header_width,
            toc_background_width: value.toc_background_width,
            full_width: value.full_width,
            full_height: value.full_height,
            inline_width: value.inline_width,
            crop_full: value.crop_full,
            crop_header: value.crop_header,
        }
    }
}
impl From<wire::ReadBookRequest> for core::ReadBookRequest {
    fn from(value: wire::ReadBookRequest) -> Self {
        Self {
            path: value.path,
            pattern: value.pattern,
            book: value.book.map(Into::into),
            find: value.find,
            replacement: value.replacement,
            regex: value.regex,
            action: value.action,
        }
    }
}

pub fn task_spec(request: &RunTaskRequest) -> Result<TaskSpec, String> {
    let task_type = task_type(request.task_type)?;
    Ok(TaskSpec {
        task_id: request.task_id.clone(),
        task_type,
        input_files: request.input_files.iter().map(PathBuf::from).collect(),
        output_dir: request.output_dir.as_ref().map(PathBuf::from),
        options: task_options(task_type, request.options.as_ref())?,
    })
}

fn task_result(result: TaskResult) -> Result<WireTaskResult, String> {
    Ok(WireTaskResult {
        ok: result.ok,
        status: result.status,
        outputs: result.outputs,
        errors: result.errors.into_iter().map(file_issue).collect(),
        skipped: result.skipped.into_iter().map(file_issue).collect(),
        summary: Some(WireTaskSummary {
            total: to_u32(result.summary.total, "summary.total")?,
            success: to_u32(result.summary.success, "summary.success")?,
            failed: to_u32(result.summary.failed, "summary.failed")?,
            skipped: to_u32(result.summary.skipped, "summary.skipped")?,
        }),
        log_path: result.log_path,
    })
}

pub fn task_event(event: TaskEvent) -> Result<WireTaskEvent, String> {
    Ok(WireTaskEvent {
        event: event.event,
        task_id: event.task_id,
        status: event.status,
        progress: event.progress,
        message: event.message,
        current_file: event.current_file,
        current_index: event
            .current_index
            .map(|value| to_u32(value, "current_index"))
            .transpose()?,
        total_files: event
            .total_files
            .map(|value| to_u32(value, "total_files"))
            .transpose()?,
        output_path: event.output_path,
        level: event.level.unwrap_or_default(),
        result: event.result.map(task_result).transpose()?,
    })
}

pub fn font_target_result(
    input_file: String,
    result: Result<Vec<String>, String>,
) -> FontTargetResult {
    match result {
        Ok(font_families) => FontTargetResult {
            ok: true,
            input_file,
            font_families,
            error: None,
        },
        Err(error) => FontTargetResult {
            ok: false,
            input_file,
            font_families: Vec::new(),
            error: Some(error),
        },
    }
}

pub fn task_result_response(result: TaskResult) -> Result<engine_response::Payload, String> {
    Ok(engine_response::Payload::TaskResult(task_result(result)?))
}

fn task_options(
    task_type: TaskType,
    options: Option<&WireTaskOptions>,
) -> Result<TaskOptions, String> {
    let kind = options
        .and_then(|options| options.kind.as_ref())
        .ok_or_else(|| "任务请求的 options 未指定类型".to_string())?;
    match (task_type, kind) {
        (
            TaskType::ReformatEpub | TaskType::DecryptEpub | TaskType::EncryptEpub,
            task_options::Kind::Empty(_),
        ) => Ok(TaskOptions::Empty),
        (TaskType::EncryptFont | TaskType::DecryptFont, task_options::Kind::Font(options)) => {
            Ok(TaskOptions::Font(FontTaskOptions {
                target_font_families_by_file: options
                    .target_font_families_by_file
                    .iter()
                    .map(|(path, families)| (path.clone(), families.values.clone()))
                    .collect::<BTreeMap<_, _>>(),
                target_font_families: options.target_font_families.clone(),
                ocr_char_policy: options
                    .ocr_char_policy
                    .as_deref()
                    .map(parse_ocr_char_policy)
                    .transpose()?,
                min_ocr_confidence: options.min_ocr_confidence,
            }))
        }
        (TaskType::ImageCompress, task_options::Kind::ImageCompress(options)) => {
            Ok(TaskOptions::Image(ImageTaskOptions {
                quality: None,
                jpeg_quality: optional_quality(options.jpeg_quality, "jpegQuality")?,
                webp_quality: optional_quality(options.webp_quality, "webpQuality")?,
                png_to_jpg: options.png_to_jpg,
                png_quantize: options.png_quantize,
            }))
        }
        (
            TaskType::ImageToWebp | TaskType::WebpToImg,
            task_options::Kind::ImageConversion(options),
        ) => Ok(TaskOptions::Image(ImageTaskOptions {
            quality: optional_quality(options.quality, "quality")?,
            jpeg_quality: None,
            webp_quality: None,
            png_to_jpg: None,
            png_quantize: options.png_quantize,
        })),
        (TaskType::ChineseConvert, task_options::Kind::ChineseConvert(options)) => {
            Ok(TaskOptions::ChineseConvert {
                direction: options
                    .direction
                    .as_deref()
                    .map(parse_chinese_direction)
                    .transpose()?,
            })
        }
        (TaskType::Typeset, task_options::Kind::Typeset(options)) => {
            Ok(TaskOptions::Typeset(Box::new(options.clone().into())))
        }
        (TaskType::CreateComicEpub, task_options::Kind::CreateComicEpub(options)) => {
            Ok(TaskOptions::CreateComicEpub(
                options
                    .books
                    .iter()
                    .map(|(key, b)| {
                        (
                            key.clone(),
                            epub_tool_core::ComicBook {
                                pages: b
                                    .pages
                                    .iter()
                                    .map(|p| epub_tool_core::ComicPage {
                                        path: p.path.clone(),
                                        member: p.member.clone(),
                                        chapter: p.chapter.clone(),
                                    })
                                    .collect(),
                                title: b.title.clone(),
                                author: b.author.clone(),
                                language: b.language.clone(),
                                publisher: b.publisher.clone(),
                                description: b.description.clone(),
                                rtl: b.rtl,
                                spread: b.spread,
                                split_wide: b.split_wide,
                                jpeg_quality: b.jpeg_quality,
                                max_width: b.max_width,
                            },
                        )
                    })
                    .collect(),
            ))
        }
        (TaskType::EditMetadata, task_options::Kind::EditMetadata(options)) => {
            Ok(TaskOptions::EditMetadata(edit_metadata_options(
                options.cover_path_by_file.clone().into_iter().collect(),
                options.metadata_by_file.clone().into_iter().collect(),
            )))
        }
        _ => Err(format!("任务 {} 与 options 类型不匹配", task_type.as_str())),
    }
}

fn optional_quality(value: Option<u32>, field: &str) -> Result<Option<u8>, String> {
    value
        .map(|value| {
            if !(1..=100).contains(&value) {
                return Err(format!("{field} 必须是 1 到 100 的整数"));
            }
            u8::try_from(value).map_err(|_| format!("{field} 超出 uint8 范围"))
        })
        .transpose()
}

fn parse_ocr_char_policy(value: &str) -> Result<OcrCharPolicy, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "strict" => Ok(OcrCharPolicy::Strict),
        "compatible" | "external" => Ok(OcrCharPolicy::Compatible),
        _ => Err(format!("不支持的 OCR 字符筛选策略: {value}")),
    }
}

fn parse_chinese_direction(value: &str) -> Result<ChineseConversionDirection, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "s2t" => Ok(ChineseConversionDirection::SimplifiedToTraditional),
        "t2s" => Ok(ChineseConversionDirection::TraditionalToSimplified),
        _ => Err("direction 必须是 s2t 或 t2s".to_string()),
    }
}

fn task_type(value: i32) -> Result<TaskType, String> {
    match WireTaskType::try_from(value).ok() {
        Some(WireTaskType::ReformatEpub) => Ok(TaskType::ReformatEpub),
        Some(WireTaskType::DecryptEpub) => Ok(TaskType::DecryptEpub),
        Some(WireTaskType::EncryptEpub) => Ok(TaskType::EncryptEpub),
        Some(WireTaskType::EncryptFont) => Ok(TaskType::EncryptFont),
        Some(WireTaskType::DecryptFont) => Ok(TaskType::DecryptFont),
        Some(WireTaskType::WebpToImg) => Ok(TaskType::WebpToImg),
        Some(WireTaskType::ImageCompress) => Ok(TaskType::ImageCompress),
        Some(WireTaskType::ImageToWebp) => Ok(TaskType::ImageToWebp),
        Some(WireTaskType::ChineseConvert) => Ok(TaskType::ChineseConvert),
        Some(WireTaskType::Typeset) => Ok(TaskType::Typeset),
        Some(WireTaskType::CreateComicEpub) => Ok(TaskType::CreateComicEpub),
        Some(WireTaskType::EditMetadata) => Ok(TaskType::EditMetadata),
        _ => Err("任务请求使用了不支持的 taskType".to_string()),
    }
}

fn edit_metadata_options(
    cover_path_by_file: BTreeMap<String, String>,
    metadata_by_file: BTreeMap<String, wire::Book>,
) -> EditMetadataOptions {
    EditMetadataOptions {
        cover_path_by_file,
        metadata_by_file: metadata_by_file
            .into_iter()
            .map(|(path, book)| (path, book.into()))
            .collect(),
    }
}

fn file_issue(issue: CoreFileIssue) -> FileIssue {
    FileIssue {
        input_file: issue.input_file,
        message: issue.message,
    }
}

fn to_u32(value: usize, field: &str) -> Result<u32, String> {
    u32::try_from(value).map_err(|_| format!("{field} 超出 Protobuf uint32 范围"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_protocol::v2::{
        task_options, EmptyOptions, FontFamilies, FontOptions, TaskOptions as WireTaskOptions,
    };

    #[test]
    fn converts_wire_request_to_typed_task_spec() {
        let request = RunTaskRequest {
            task_id: "task-1".to_string(),
            task_type: WireTaskType::DecryptFont as i32,
            input_files: vec!["book.epub".to_string()],
            output_dir: Some("output".to_string()),
            options: Some(WireTaskOptions {
                kind: Some(task_options::Kind::Font(FontOptions {
                    target_font_families_by_file: [(
                        "book.epub".to_string(),
                        FontFamilies {
                            values: vec!["Example Font".to_string()],
                        },
                    )]
                    .into_iter()
                    .collect(),
                    target_font_families: Vec::new(),
                    ocr_char_policy: Some("external".to_string()),
                    min_ocr_confidence: None,
                })),
            }),
        };

        let converted = task_spec(&request).expect("request should convert");
        assert_eq!(converted.task_type, TaskType::DecryptFont);
        assert_eq!(
            converted
                .options
                .font()
                .unwrap()
                .target_font_families_by_file["book.epub"],
            ["Example Font"]
        );
        assert_eq!(
            converted.options.font().unwrap().ocr_char_policy,
            Some(OcrCharPolicy::Compatible)
        );
    }

    #[test]
    fn rejects_mismatched_option_kind() {
        let request = RunTaskRequest {
            task_id: "task-1".to_string(),
            task_type: WireTaskType::ReformatEpub as i32,
            input_files: Vec::new(),
            output_dir: None,
            options: Some(WireTaskOptions {
                kind: Some(task_options::Kind::Font(FontOptions::default())),
            }),
        };
        assert!(task_spec(&request).is_err());

        let mut valid = request;
        valid.options = Some(WireTaskOptions {
            kind: Some(task_options::Kind::Empty(EmptyOptions {})),
        });
        assert!(task_spec(&valid).is_ok());
    }

    #[test]
    fn serializes_empty_task_result_collections_and_zero_summary_counts() {
        let result = WireTaskResult {
            ok: true,
            status: "success".to_string(),
            outputs: Vec::new(),
            errors: Vec::new(),
            skipped: Vec::new(),
            summary: Some(WireTaskSummary {
                total: 1,
                success: 1,
                failed: 0,
                skipped: 0,
            }),
            log_path: Some("task.log".to_string()),
        };

        let value = serde_json::to_value(result).expect("task result should serialize");

        assert_eq!(value["outputs"], serde_json::json!([]));
        assert_eq!(value["errors"], serde_json::json!([]));
        assert_eq!(value["skipped"], serde_json::json!([]));
        assert_eq!(value["summary"]["failed"], serde_json::json!(0));
        assert_eq!(value["summary"]["skipped"], serde_json::json!(0));
    }

    #[test]
    fn typeset_rejects_batch_artwork() {
        let options = serde_json::json!({
            "images": [{"role": "cover", "path": "shared.png"}]
        });
        assert!(serde_json::from_value::<wire::TypesetOptions>(options).is_err());
    }

    #[test]
    fn typeset_maps_raised_initial_and_indent() {
        let options: wire::TypesetOptions = serde_json::from_value(serde_json::json!({
            "dropSize": 3.0, "initialRaised": true, "initialIndent": 1.5
        }))
        .unwrap();
        let options = core::TypesetOptions::from(options);
        assert!(options.initial_raised);
        assert_eq!(options.initial_indent, 1.5);
        assert_eq!(options.drop_size, 3.0);
    }

    #[test]
    fn typeset_preserves_epub_cover_choice_and_preview_source() {
        let edit: wire::BookEdit =
            serde_json::from_value(serde_json::json!({"path":"book.epub","removeCover":true}))
                .unwrap();
        assert!(core::BookEdit::from(edit).remove_cover);
        let preview: wire::ChapterPreviewRequest = serde_json::from_value(serde_json::json!({
            "sourcePath": "book.epub", "chapter": {"text": "正文"}, "options": {},
            "artwork": [{"role":"header", "path":"Images/banner.png", "sourceKey":"7-1234abcd"}]
        }))
        .unwrap();
        let request = core::ChapterPreviewRequest::try_from(preview).unwrap();
        assert_eq!(request.source_path, "book.epub");
        assert_eq!(request.artwork[0].source_key, "7-1234abcd");
        assert_eq!(request.artwork[0].path, "Images/banner.png");
    }

    #[test]
    fn typeset_images_do_not_require_an_edited_book() {
        let wire: RunTaskRequest = serde_json::from_value(serde_json::json!({
            "taskId": "artwork", "taskType": "TASK_TYPE_TYPESET",
            "inputFiles": ["a.txt", "b.txt"],
            "options": {"typeset": {"edits": [{
                "path": "b.txt", "images": [{"role": "cover", "path": "b.png"}]
            }]}}
        }))
        .unwrap();
        let TaskOptions::Typeset(options) = task_spec(&wire).unwrap().options else {
            panic!("expected typeset");
        };
        assert_eq!(options.edits.len(), 1);
        assert_eq!(options.edits[0].path, "b.txt");
        assert!(options.edits[0].book.is_none());
        assert_eq!(options.edits[0].images[0].path, "b.png");
    }

    #[test]
    fn accepts_task_options_for_all_tasks() {
        use serde_json::json;
        for (name, number, options) in [
            (
                "TYPESET",
                11,
                json!({"typeset":{"edits":[{"path":"book.txt","book":{"chapters":[{"title":"第一章","text":"正文"}]}}],"fonts":[{"slot":"body","path":"font.ttf"}],"targetKb":2048}}),
            ),
            (
                "CREATE_COMIC_EPUB",
                12,
                json!({"createComicEpub":{"books":{"book.cbz":{"title":"漫画","rtl":true,"splitWide":true,"pages":[{"path":"book.cbz","member":"01.png"}]}}}}),
            ),
            ("REFORMAT_EPUB", 1, json!({"empty": {}})),
            ("DECRYPT_EPUB", 2, json!({"empty": {}})),
            ("ENCRYPT_EPUB", 3, json!({"empty": {}})),
            (
                "WEBP_TO_IMG",
                6,
                json!({"imageConversion": {"quality": 82, "pngQuantize": false}}),
            ),
            (
                "IMAGE_COMPRESS",
                7,
                json!({"imageCompress": {"jpegQuality": 82, "webpQuality": 82, "pngToJpg": false, "pngQuantize": false}}),
            ),
            (
                "IMAGE_TO_WEBP",
                8,
                json!({"imageConversion": {"quality": 82, "pngQuantize": false}}),
            ),
            (
                "CHINESE_CONVERT",
                9,
                json!({"chineseConvert": {"direction": "s2t"}}),
            ),
            (
                "EDIT_METADATA",
                10,
                json!({"editMetadata": {"coverPathByFile": {"/cache/book.epub": "/cache/image.cover"}}}),
            ),
        ] {
            let wire: RunTaskRequest = serde_json::from_value(json!({
                "taskId": "mobile-1", "taskType": format!("TASK_TYPE_{name}"),
                "inputFiles": ["/cache/book.epub"], "options": options
            }))
            .unwrap();
            assert_eq!(wire.task_type, number);
            let task = task_spec(&wire).unwrap();
            assert_eq!(task.task_type.as_str(), name.to_ascii_lowercase());
            if let TaskOptions::CreateComicEpub(books) = &task.options {
                assert!(books["book.cbz"].rtl && books["book.cbz"].split_wide);
                assert_eq!(books["book.cbz"].pages[0].member, "01.png");
            }
            if let TaskOptions::Image(options) = task.options {
                assert_eq!(options.png_quantize, Some(false));
                if number == 7 {
                    assert_eq!(options.jpeg_quality, Some(82));
                    assert_eq!(options.webp_quality, Some(82));
                    assert_eq!(options.png_to_jpg, Some(false));
                } else {
                    assert_eq!(options.quality, Some(82));
                }
            }
        }
    }
}
