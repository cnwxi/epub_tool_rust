use super::encode::{encode_image, encode_quantized_png, encode_webp, has_transparency};
use crate::{
    backend::{
        epub::{extension_of, rewrite_references, EpubWorkspace},
        EpubTask, TaskOutcome, TaskUpdate,
    },
    EngineConfig, TaskOptions, TaskType,
};
use image::{ImageFormat, ImageReader};
use std::{collections::BTreeSet, io::Cursor, path::Path};

const IMAGE_EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "bmp"];
const MAX_IMAGE_PIXELS: u64 = 40_000_000;

#[derive(Debug, Clone, Copy)]
pub enum ImageTask {
    Compress,
    ToWebp,
    WebpToImage,
}

impl EpubTask for ImageTask {
    fn task_type(&self) -> TaskType {
        match self {
            ImageTask::Compress => TaskType::ImageCompress,
            ImageTask::ToWebp => TaskType::ImageToWebp,
            ImageTask::WebpToImage => TaskType::WebpToImg,
        }
    }

    fn supports_options(&self, options: &TaskOptions) -> bool {
        options.image().is_some_and(|options| {
            [options.quality, options.jpeg_quality, options.webp_quality]
                .into_iter()
                .flatten()
                .all(|quality| (1..=100).contains(&quality))
        })
    }

    fn process(
        &self,
        _input: &Path,
        workspace: &mut EpubWorkspace,
        options: &TaskOptions,
        _config: &EngineConfig,
        update: &mut dyn FnMut(TaskUpdate),
    ) -> Result<TaskOutcome, String> {
        let mut log = |message: String| update(TaskUpdate::message(message));
        let options = options
            .image()
            .ok_or_else(|| "图片任务需要 image options".to_string())?;
        let quality = if matches!(self, Self::Compress) {
            options.jpeg_quality.unwrap_or(80)
        } else {
            options.quality.unwrap_or(80)
        };
        let webp_quality = options.webp_quality.unwrap_or(80);
        let png_to_jpg = options.png_to_jpg.unwrap_or(false);
        let png_quantize = options.png_quantize.unwrap_or(false);

        let mut replacements = Vec::new();
        let member_names = workspace.member_names();
        let mut existing: BTreeSet<String> = member_names.iter().cloned().collect();
        let mut candidates = 0_u32;
        let mut processed = 0_u32;
        let mut kept = 0_u32;
        let mut failed = 0_u32;
        let mut saved: i64 = 0;

        for source in member_names {
            let extension = extension_of(&source);
            if !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
                continue;
            }
            if matches!(self, Self::WebpToImage) && extension != "webp" {
                continue;
            }
            candidates += 1;
            if matches!(self, Self::ToWebp) && extension == "webp" {
                kept += 1;
                continue;
            }
            let original = workspace.read_member(&source)?;
            let converted = match convert_image(
                &original,
                &extension,
                *self,
                quality,
                webp_quality,
                png_to_jpg,
                png_quantize,
            ) {
                Ok(converted) => converted,
                Err(error) => {
                    failed += 1;
                    log(format!("跳过无法处理的图片 {source}: {error}"));
                    continue;
                }
            };
            if matches!(self, Self::Compress) && converted.bytes.len() >= original.len() {
                kept += 1;
                continue;
            }
            let target = if converted.extension == extension {
                source.clone()
            } else {
                let target = converted_path(&source, &converted.extension, &existing);
                existing.remove(&source);
                existing.insert(target.clone());
                replacements.push((source.clone(), target.clone()));
                let _ = workspace.take_member_storage(&source);
                target
            };
            saved += original.len() as i64 - converted.bytes.len() as i64;
            workspace.insert_member(target, converted.bytes)?;
            processed += 1;
        }

        if matches!(self, Self::WebpToImage) {
            if candidates == 0 {
                log("没有找到需要转换的 WebP 图片".to_string());
                return Ok(TaskOutcome::Skip);
            }
            if failed > 0 {
                return Err(format!("WebP 图片转换失败：{failed} 个文件无法处理"));
            }
        }
        if !replacements.is_empty() {
            rewrite_references(workspace, &replacements)?;
        }
        log(format!(
            "图片处理完成：处理 {processed}，保留 {kept}，失败 {failed}，节省 {:.2} MB",
            saved as f64 / (1024.0 * 1024.0)
        ));
        Ok(TaskOutcome::Success)
    }
}

struct ConvertedImage {
    bytes: Vec<u8>,
    extension: String,
}

fn convert_image(
    original: &[u8],
    extension: &str,
    mode: ImageTask,
    quality: u8,
    webp_quality: u8,
    png_to_jpg: bool,
    png_quantize: bool,
) -> Result<ConvertedImage, String> {
    let reader = ImageReader::new(Cursor::new(original))
        .with_guessed_format()
        .map_err(|error| format!("识别图片格式失败: {error}"))?;
    let detected_format = reader
        .format()
        .ok_or_else(|| "无法识别图片格式".to_string())?;
    let image = reader
        .decode()
        .map_err(|error| format!("解码图片失败: {error}"))?;
    if image.width() as u64 * image.height() as u64 > MAX_IMAGE_PIXELS {
        return Err("图片像素数超过安全限制".to_string());
    }
    match mode {
        ImageTask::ToWebp => Ok(ConvertedImage {
            bytes: encode_webp(&image, quality),
            extension: "webp".to_string(),
        }),
        ImageTask::WebpToImage => {
            if has_transparency(&image) {
                Ok(ConvertedImage {
                    bytes: if png_quantize {
                        encode_quantized_png(&image)?
                    } else {
                        encode_image(&image, ImageFormat::Png, quality)?
                    },
                    extension: "png".to_string(),
                })
            } else {
                Ok(ConvertedImage {
                    bytes: encode_image(&image, ImageFormat::Jpeg, quality)?,
                    extension: "jpg".to_string(),
                })
            }
        }
        ImageTask::Compress => {
            if extension == "bmp" {
                return Ok(ConvertedImage {
                    bytes: original.to_vec(),
                    extension: extension.to_string(),
                });
            }
            if extension == "png" && png_to_jpg && !image.color().has_alpha() {
                return Ok(ConvertedImage {
                    bytes: encode_image(&image, ImageFormat::Jpeg, quality)?,
                    extension: "jpg".to_string(),
                });
            }
            if extension == "png" && png_quantize {
                return Ok(ConvertedImage {
                    bytes: encode_quantized_png(&image)?,
                    extension: extension.to_string(),
                });
            }
            let target_format = detected_format;
            Ok(ConvertedImage {
                bytes: if target_format == ImageFormat::WebP {
                    encode_webp(&image, webp_quality)
                } else {
                    encode_image(&image, target_format, quality)?
                },
                extension: extension.to_string(),
            })
        }
    }
}

fn converted_path(source: &str, extension: &str, existing: &BTreeSet<String>) -> String {
    let (base, _) = source.rsplit_once('.').unwrap_or((source, ""));
    let candidate = format!("{base}.{extension}");
    if candidate == source || !existing.contains(&candidate) {
        return candidate;
    }
    let mut index = 2;
    loop {
        let candidate = format!("{base}-{index}.{extension}");
        if !existing.contains(&candidate) {
            return candidate;
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{convert_image, EpubTask, ImageTask, TaskOutcome};
    use crate::backend::epub::EpubWorkspace;
    use crate::task::{ImageTaskOptions, TaskOptions};
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::{collections::BTreeMap, io::Cursor};

    #[test]
    fn webp_conversion_updates_manifest_and_references() {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([220, 20, 20, 128])));
        let mut image_bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut image_bytes, image::ImageFormat::WebP)
            .unwrap();
        let mut members = BTreeMap::new();
        members.insert("mimetype".to_string(), b"application/epub+zip".to_vec());
        members.insert(
            "OPS/package.opf".to_string(),
            br#"<package><manifest><item id="cover" href="Images/cover.webp" media-type="image/webp"/></manifest></package>"#.to_vec(),
        );
        members.insert(
            "OPS/chapter.xhtml".to_string(),
            br#"<html><body><img src="Images/cover.webp?rev=1#hero"/></body></html>"#.to_vec(),
        );
        members.insert(
            "OPS/Images/cover.webp".to_string(),
            image_bytes.into_inner(),
        );
        let mut workspace = EpubWorkspace::from_members(members, "OPS/package.opf".to_string());

        let outcome = ImageTask::WebpToImage
            .process(
                std::path::Path::new("book.epub"),
                &mut workspace,
                &TaskOptions::Image(ImageTaskOptions {
                    quality: Some(82),
                    ..ImageTaskOptions::default()
                }),
                &crate::EngineConfig::new("test.log"),
                &mut |_| {},
            )
            .unwrap();

        assert!(matches!(outcome, TaskOutcome::Success));
        assert!(workspace.contains_member("OPS/Images/cover.png"));
        assert!(!workspace.contains_member("OPS/Images/cover.webp"));
        assert!(
            std::str::from_utf8(&workspace.read_member("OPS/package.opf").unwrap())
                .unwrap()
                .contains("media-type=\"image/png\"")
        );
        assert!(
            std::str::from_utf8(&workspace.read_member("OPS/chapter.xhtml").unwrap())
                .unwrap()
                .contains("Images/cover.png?rev=1#hero")
        );
    }

    #[test]
    fn compression_preserves_detected_png_format_when_member_is_named_jpg() {
        let image = DynamicImage::ImageRgba8(RgbaImage::from_pixel(2, 2, Rgba([20, 30, 40, 255])));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).unwrap();

        let converted = convert_image(
            &bytes.into_inner(),
            "jpg",
            ImageTask::Compress,
            82,
            82,
            false,
            false,
        )
        .unwrap();

        assert!(converted.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(converted.extension, "jpg");
    }
}
