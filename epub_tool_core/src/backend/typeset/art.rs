use crate::typeset::{Artwork, TypesetOptions};
use image::{imageops::FilterType, DynamicImage, ImageFormat};

pub fn applies(a: &Artwork, n: usize) -> Result<bool, String> {
    if a.every > 0 && !n.is_multiple_of(a.every as usize) {
        return Ok(false);
    }
    if a.chapters.trim().is_empty() {
        return Ok(true);
    }
    let mut found = false;
    for r in a.chapters.split([',', '，']).map(str::trim) {
        let (start, end) = r.split_once('-').unwrap_or((r, r));
        let parse = |s: &str| {
            s.trim()
                .parse::<usize>()
                .map_err(|_| format!("无效章节范围：{r}"))
        };
        let (lo, hi) = (parse(start)?, parse(end)?);
        if lo == 0 || lo > hi {
            return Err(format!("无效章节范围：{r}"));
        }
        found |= (lo..=hi).contains(&n);
    }
    Ok(found)
}

fn mask(img: DynamicImage, o: &TypesetOptions) -> DynamicImage {
    let mut data = img.into_rgba8();
    let (w, h) = data.dimensions();
    let fade = o.fade.min(100) as f32 / 100.;
    for (x, y, p) in data.enumerate_pixels_mut() {
        let u = (x as f32 + 0.5) / w as f32;
        let v = (y as f32 + 0.5) / h as f32;
        let side = u.min(1. - u);
        let top = v.min(1. - v);
        let rim = side.min(top);
        let noise = (x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263)).wrapping_mul(1274126177)
            as f32
            / u32::MAX as f32;
        let wave = (u * 32.).sin() * 0.026 + (u * 63.).cos() * 0.018;
        let oval = 1. - ((2. * u - 1.).powi(2) + (2. * v - 1.).powi(2)).sqrt();
        let alpha = match o.edge.as_str() {
            "云边" => (1. - v + wave - 0.06) * 45.,
            "雾边" => (1. - v + wave) * 3.,
            "拖墨" => (1. - v - 0.1 * u + wave - noise * 0.04) * 18.,
            "糙圆" => (oval - noise * 0.09) * 30.,
            "晕染" => (oval + wave + noise * 0.17) * 3.,
            "胶片" if top < 0.09 => {
                p.0 = [26, 26, 26, 255];
                if top > 0.025 && top < 0.065 && (u * 24.).fract() < 0.5 {
                    0.
                } else {
                    1.
                }
            }
            "撕边" => (side - 0.03 - 0.018 * (v * 41.).sin() - noise * 0.016) * 120.,
            "撕框" => (rim - 0.04 - wave * 0.5 - noise * 0.018) * 100.,
            "笔刷" => (rim - 0.05 * (v * 175.).sin().abs() - noise * 0.035) * 22.,
            "毛边" => (rim - noise * 0.04) * 65.,
            _ => 1.,
        };
        let bottom = if fade > 0. {
            ((1. - v) / fade).min(1.)
        } else {
            1.
        };
        p[3] = (p[3] as f32 * alpha.clamp(0., 1.) * bottom).round() as u8;
    }
    if o.trim {
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        for (x, y, _) in data.enumerate_pixels().filter(|(_, _, p)| p[3] > 40) {
            left = left.min(x.saturating_sub(2));
            top = top.min(y.saturating_sub(2));
            right = right.max((x + 3).min(w));
            bottom = bottom.max((y + 3).min(h));
        }
        if right.saturating_sub(left) < (w * 3).div_ceil(10)
            || bottom.saturating_sub(top) < h.div_ceil(5)
        {
            return DynamicImage::ImageRgba8(data);
        }
        // Measure darkness against a white page, keeping at least 60% of the image.
        let limit = top + ((bottom - top) * 3).div_ceil(5);
        let mut end = bottom;
        while end > limit {
            let darkness: u64 = (left..right)
                .map(|x| {
                    let [r, g, b, a] = data.get_pixel(x, end - 1).0.map(u64::from);
                    (25500 - 30 * r - 59 * g - 11 * b) * a
                })
                .sum();
            if darkness > 15 * 255 * 100 * u64::from(right - left) {
                break;
            }
            end -= 1;
        }
        if end == limit {
            end = bottom;
        }
        if (left, top, right, end) != (0, 0, w, h) {
            return DynamicImage::ImageRgba8(
                image::imageops::crop_imm(&data, left, top, right - left, end - top).to_image(),
            );
        }
    }
    DynamicImage::ImageRgba8(data)
}

fn palette(img: DynamicImage, colors: u32) -> Result<Vec<u8>, String> {
    let pixels = img.into_rgba8();
    let q = color_quant::NeuQuant::new(10, colors.clamp(16, 256) as usize, pixels.as_raw());
    let indexes = pixels
        .pixels()
        .map(|p| q.index_of(&p.0) as u8)
        .collect::<Vec<_>>();
    let mut data = vec![];
    let mut encoder = png::Encoder::new(&mut data, pixels.width(), pixels.height());
    encoder.set_compression(png::Compression::High);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_palette(q.color_map_rgb());
    encoder.set_trns(
        q.color_map_rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| c[3])
            .collect::<Vec<_>>(),
    );
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&indexes))
        .map_err(|e| e.to_string())?;
    Ok(data)
}

fn progressive_jpeg(img: DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let width = u16::try_from(img.width()).map_err(|_| "JPEG 宽度过大，请限制图片最长边")?;
    let height = u16::try_from(img.height()).map_err(|_| "JPEG 高度过大，请限制图片最长边")?;
    let mut data = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut data, quality);
    encoder.set_progressive(true);
    encoder.set_optimized_huffman_tables(true);
    encoder
        .encode(
            img.into_rgb8().as_raw(),
            width,
            height,
            jpeg_encoder::ColorType::Rgb,
        )
        .map_err(|e| e.to_string())?;
    Ok(data)
}

#[derive(Debug, PartialEq)]
struct Geometry {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    max_width: u32,
    max_height: u32,
}

impl Geometry {
    fn plan(role: &str, o: &TypesetOptions, edge: u32, (w, h): (u32, u32)) -> Self {
        let (width, height) = match role {
            "header" => (o.header_width, o.header_height),
            "cover" => (o.cover_width, 0),
            "inline" => (o.inline_width, 0),
            "toc" => (o.toc_background_width, 0),
            "full" => (o.full_width, o.full_height),
            _ => (0, 0),
        };
        let limit = |size: u32, cap: u32| if cap == 0 { size } else { size.min(cap) };
        let ratio = |a: u32, b: u32, c: u32| {
            (u64::from(a) * u64::from(b) / u64::from(c)).clamp(1, u64::from(u32::MAX)) as u32
        };
        let (mut x, mut y, mut cw, mut ch) = (0, 0, w, h);
        if role == "header" && o.crop_header && width > 0 && height > 0 {
            if u64::from(w) * u64::from(height) > u64::from(h) * u64::from(width) {
                cw = ratio(h, width, height);
                x = (w - cw) / 2;
            } else {
                ch = ratio(w, height, width);
                y = (h - ch) / 2;
            }
        } else if role == "full" && o.crop_full && height > 0 {
            // Crop in source coordinates so later compression tiers retain the same framing.
            ch = h.min(ratio(height, w, limit(w, width)));
        }
        Self {
            x,
            y,
            width: cw,
            height: ch,
            max_width: limit(limit(cw, width), edge),
            max_height: limit(limit(ch, height), edge),
        }
    }

    fn apply(&self, mut img: DynamicImage) -> DynamicImage {
        if self.width != img.width() || self.height != img.height() {
            img = img.crop_imm(self.x, self.y, self.width, self.height);
        }
        if self.width > self.max_width || self.height > self.max_height {
            img = img.resize(self.max_width, self.max_height, FilterType::Lanczos3);
        }
        img
    }
}

pub(super) enum ImageData {
    Original(std::fs::File, u64),
    Encoded(Vec<u8>),
}

pub(super) fn tier(o: &TypesetOptions, step: u32) -> (u32, u32, u32) {
    let (mut edge, mut quality, mut colors) = (
        o.longest,
        if o.quality == 0 {
            100
        } else {
            o.quality.clamp(10, 100)
        },
        o.colors,
    );
    for _ in 0..step {
        if edge > 0 {
            edge = ((edge as u64 * 85 / 100) as u32).max(1);
        }
        quality = quality.saturating_sub(10).max(45).min(quality);
        colors = if colors == 0 {
            128
        } else {
            (colors / 2).max(32).min(colors)
        };
    }
    (edge, quality, colors)
}

pub(super) fn encode(
    a: &Artwork,
    o: &TypesetOptions,
    step: u32,
) -> Result<(&'static str, ImageData), String> {
    use std::io::{BufReader, Seek};
    let mut input =
        std::fs::File::open(&a.path).map_err(|e| format!("读取图片失败 {}：{e}", a.path))?;
    let size = input.metadata().map_err(|e| e.to_string())?.len();
    let reader = image::ImageReader::new(BufReader::new(&mut input))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let format = reader.format().ok_or("无法识别图片格式")?;
    let original_ext = match format {
        ImageFormat::Png => Some("png"),
        ImageFormat::Jpeg => Some("jpg"),
        _ => None,
    };
    let header = a.role == "header";
    let (edge, quality, colors) = tier(o, step);
    let masking = header && (o.trim || o.fade > 0 || !matches!(o.edge.as_str(), "" | "方正"));
    let dimensions = reader.into_dimensions().map_err(|e| e.to_string())?;
    if dimensions.0 == 0 || dimensions.1 == 0 {
        return Err("图片尺寸无效".into());
    }
    let geometry = Geometry::plan(&a.role, o, edge, dimensions);
    let changed = masking || (geometry.max_width, geometry.max_height) != dimensions;
    input.rewind().map_err(|e| e.to_string())?;
    if let Some(ext) = original_ext.filter(|_| !changed && quality == 100 && colors == 0) {
        return Ok((ext, ImageData::Original(input, size)));
    }
    let decoded = image::ImageReader::with_format(BufReader::new(&mut input), format)
        .decode()
        .map_err(|e| e.to_string())?;
    let mut img = geometry.apply(decoded);
    if masking {
        img = mask(img, o);
    }
    let mut alpha = [0u64; 256];
    if img.color().has_alpha() {
        use image::GenericImageView;
        for (_, _, p) in img.pixels() {
            alpha[p[3] as usize] += 1;
        }
    }
    let transparent = alpha[..255].iter().any(|n| *n > 0);
    let threshold = u64::from(img.width()) * u64::from(img.height()) / 2000;
    let gradient = alpha.iter().filter(|n| **n > threshold).count() > 3;
    let encoded = if transparent || (format == ImageFormat::Png && quality == 100) {
        if colors > 0 && !gradient {
            ("png", palette(img, colors)?)
        } else {
            use image::codecs::png::{CompressionType, FilterType, PngEncoder};
            let mut out = Vec::new();
            img.write_with_encoder(PngEncoder::new_with_quality(
                &mut out,
                CompressionType::Best,
                FilterType::Adaptive,
            ))
            .map_err(|e| e.to_string())?;
            ("png", out)
        }
    } else {
        ("jpg", progressive_jpeg(img, quality as u8)?)
    };
    if let Some(ext) = original_ext.filter(|_| !changed && size <= encoded.1.len() as u64) {
        input.rewind().map_err(|e| e.to_string())?;
        return Ok((ext, ImageData::Original(input, size)));
    }
    Ok((encoded.0, ImageData::Encoded(encoded.1)))
}

pub fn icon(name: &str) -> Result<&'static [u8], String> {
    macro_rules! icons {
        ($($name:literal),*) => {
            match name {
                $($name => Ok(include_bytes!(concat!("icons/", $name, ".png")))),*,
                _ => Err("未知脚注图标".into())
            }
        }
    }
    icons!("查看", "船", "书", "树", "树叶", "数据", "小鸟", "音符")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn artwork_limits_and_crops_respect_global_compression() {
        let mut o = TypesetOptions {
            header_width: 80,
            header_height: 40,
            full_width: 40,
            full_height: 60,
            inline_width: 25,
            cover_width: 70,
            toc_background_width: 55,
            ..Default::default()
        };
        let dimensions = |role: &str, opts: &TypesetOptions, edge: u32, w: u32, h: u32| {
            let im = Geometry::plan(role, opts, edge, (w, h)).apply(DynamicImage::new_rgb8(w, h));
            (im.width(), im.height())
        };
        assert_eq!(dimensions("cover", &o, 0, 140, 240), (70, 120));
        assert_eq!(dimensions("toc", &o, 0, 110, 60), (55, 30));
        assert_eq!(dimensions("inline", &o, 0, 100, 80), (25, 20));
        assert_eq!(dimensions("inline", &o, 0, 12, 10), (12, 10));
        assert_eq!(dimensions("header", &o, 0, 120, 120), (40, 40));
        assert_eq!(dimensions("full", &o, 0, 80, 240), (20, 60));
        o.crop_header = true;
        o.crop_full = true;
        let header = Geometry::plan("header", &o, 0, (120, 120));
        assert_eq!(
            (header.x, header.y, header.width, header.height),
            (0, 30, 120, 60)
        );
        assert_eq!(dimensions("header", &o, 0, 120, 120), (80, 40));
        assert_eq!(dimensions("full", &o, 0, 80, 240), (40, 60));
        assert_eq!(dimensions("full", &o, 30, 80, 240), (20, 30));
        assert_eq!(Geometry::plan("full", &o, 30, (80, 240)).height, 120);
    }

    #[test]
    fn progressive_jpeg_decodes_with_original_dimensions() {
        for (w, h) in [(1, 1), (123, 95), (480, 320)] {
            let pixels = image::RgbImage::from_fn(w, h, |x, y| {
                image::Rgb([x as u8, y as u8, (x ^ y) as u8])
            });
            let data = progressive_jpeg(pixels.into(), 80).unwrap();
            assert!(data.windows(2).any(|m| m == [0xff, 0xc2]));
            let decoded = image::load_from_memory(&data).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (w, h));
        }
    }

    #[test]
    fn preserves_gradient_during_compression() {
        let a = Artwork {
            role: "header".into(),
            path: concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/src/backend/typeset/icons/书.png"
            )
            .into(),
            ..Default::default()
        };
        let o = TypesetOptions {
            fade: 100,
            colors: 32,
            ..Default::default()
        };
        let expected = mask(image::open(&a.path).unwrap(), &o).into_rgba8();
        let (ext, ImageData::Encoded(bytes)) = encode(&a, &o, 5).unwrap() else {
            panic!("未应用渐隐")
        };
        assert_eq!(ext, "png");
        let out = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert!(expected
            .pixels()
            .map(|p| p[3])
            .eq(out.pixels().map(|p| p[3])));
    }

    #[test]
    fn trims_transparent_margins_and_white_tail() {
        let options = TypesetOptions {
            trim: true,
            ..Default::default()
        };
        let source = image::RgbaImage::from_fn(40, 40, |x, y| {
            image::Rgba(if !(6..34).contains(&x) || y < 6 {
                [0; 4]
            } else if y >= 32 {
                [255; 4]
            } else {
                [10, 20, 30, 255]
            })
        });
        let out = mask(source.into(), &options);
        assert_eq!((out.width(), out.height()), (32, 28));
        let blank = image::RgbaImage::from_pixel(40, 40, image::Rgba([255; 4]));
        assert_eq!(mask(blank.into(), &options).height(), 40);
    }
    #[test]
    fn header_masks_preserve_dimensions() {
        let source = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(168, 84, |x, y| {
            let height = 42. + (x as f32 / 17.).sin() * 10. + (x as f32 / 6.).sin() * 4.;
            let color = if (y as f32) > height + 17. - x as f32 / 8. {
                [38, 87, 107, 255]
            } else if y as f32 > height - 12. {
                [121, 162, 175, 255]
            } else if (x as i32 - 119).pow(2) + (y as i32 - 19).pow(2) < 105 {
                [255, 250, 224, 255]
            } else {
                [207, 226, 230, 255]
            };
            image::Rgba(color)
        }));
        for edge in [
            "方正", "云边", "雾边", "拖墨", "糙圆", "晕染", "胶片", "撕边", "撕框", "笔刷", "毛边",
        ] {
            let preview = mask(
                source.clone(),
                &TypesetOptions {
                    edge: edge.into(),
                    ..Default::default()
                },
            );
            assert_eq!((preview.width(), preview.height()), (168, 84));
            if let Some(dir) = std::env::var_os("EPUB_TOOL_EDGE_PREVIEW_DIR") {
                preview
                    .save(std::path::Path::new(&dir).join(format!("{edge}.png")))
                    .unwrap();
            }
        }
    }
}
