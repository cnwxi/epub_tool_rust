use crate::typeset::{Artwork, TypesetOptions};
use image::{imageops::FilterType, DynamicImage, ImageFormat};

pub fn applies(a: &Artwork, n: usize) -> Result<bool, String> {
    if a.every > 0 && !n.is_multiple_of(a.every as usize) {
        return Ok(false);
    }
    if a.chapters.trim().is_empty() {
        return Ok(true);
    }
    ranges(a).try_fold(false, |found, range| {
        let (lo, hi) = range?;
        Ok(found || (lo..=hi).contains(&n))
    })
}

fn ranges(a: &Artwork) -> impl Iterator<Item = Result<(usize, usize), String>> + '_ {
    a.chapters.split([',', '，']).map(str::trim).map(|r| {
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
        Ok((lo, hi))
    })
}

pub(super) fn prior_chapters(a: &Artwork, n: usize) -> Result<usize, String> {
    let every = a.every.max(1) as usize;
    let end = n.saturating_sub(1) / every;
    if a.chapters.trim().is_empty() {
        return Ok(end);
    }
    let mut multiples = Vec::new();
    for range in ranges(a) {
        let (lo, hi) = range?;
        let first = lo.div_ceil(every);
        let last = (hi / every).min(end);
        if first <= last {
            multiples.push((first, last));
        }
    }
    multiples.sort_unstable();
    let mut covered = 0;
    let mut count = 0;
    for (first, last) in multiples {
        let start = first.max(covered + 1);
        if start <= last {
            count += last - start + 1;
            covered = last;
        }
    }
    Ok(count)
}

// Fit the entire photograph inside the frame, including when the output
// dimensions have already been reduced by a compression trial.
fn film(data: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = data.dimensions();
    let border = (h / 17).min(w / 5);
    if border == 0 {
        return data;
    }
    let photo = DynamicImage::ImageRgba8(data)
        .resize(w - 2 * border, h - 3 * border, FilterType::Lanczos3)
        .into_rgba8();
    let width = photo.width() + 2 * border;
    let height = photo.height() + 3 * border;
    let mut frame = image::RgbaImage::from_pixel(width, height, image::Rgba([15, 15, 15, 255]));
    image::imageops::replace(
        &mut frame,
        &photo,
        border.into(),
        (border + border / 2).into(),
    );
    let hole_w = (border / 2).max(1);
    let hole_h = (border / 3).max(1);
    let radius = border / 10;
    let count = photo.width().div_ceil(2 * hole_w);
    let start = (width - (2 * count - 1) * hole_w) / 2;
    for i in 0..count {
        for y in 0..hole_h {
            for x in 0..hole_w {
                let dx = radius.saturating_sub(x.min(hole_w - x - 1));
                let dy = radius.saturating_sub(y.min(hole_h - y - 1));
                if dx * dx + dy * dy <= radius * radius {
                    let px = start + i * 2 * hole_w + x;
                    let py = border / 4 + y;
                    for row in [py, height - 1 - py] {
                        frame.put_pixel(px, row, image::Rgba([245, 245, 245, 255]));
                    }
                }
            }
        }
    }
    frame
}

fn mask(img: DynamicImage, o: &TypesetOptions, header_index: usize) -> DynamicImage {
    // Trim the source before adding soft edges. A white-page brightness
    // threshold applied afterwards would cut through the gradient.
    let mut data = img.into_rgba8();
    if o.trim {
        data = trim(data);
    }
    if o.edge == "胶片" {
        data = film(data);
    }
    super::edges::apply(&mut data, &o.edge, o.fade, header_index);
    // The cloud already includes a gradient, controlled by its strip height.
    if o.fade > 0 && o.edge != "云边" {
        let span = data.height() as f32 * o.fade.min(100) as f32 / 100.;
        for (y, row) in data.rows_mut().rev().take(span.ceil() as usize).enumerate() {
            let factor = ((y as f32 + 0.5) / span).min(1.);
            for p in row {
                p[3] = (p[3] as f32 * factor).round() as u8;
            }
        }
    }
    DynamicImage::ImageRgba8(data)
}

fn trim(data: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = data.dimensions();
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
        return data;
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
        return image::imageops::crop_imm(&data, left, top, right - left, end - top).to_image();
    }
    data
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
    header_index: usize,
) -> Result<(&'static str, ImageData), String> {
    use std::io::{BufReader, Seek};
    let mut input =
        std::fs::File::open(&a.path).map_err(|e| format!("读取图片失败 {}：{e}", a.path))?;
    let size = input.metadata().map_err(|e| e.to_string())?.len();
    let reader = image::ImageReader::new(BufReader::new(&mut input))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let format = reader.format().ok_or("无法识别图片格式")?;
    if a.role == "source-page" {
        let ext = match format {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Gif => "gif",
            ImageFormat::WebP => "webp",
            ImageFormat::Bmp => "bmp",
            _ => return Err("不支持的图页格式".into()),
        };
        input.rewind().map_err(|e| e.to_string())?;
        return Ok((ext, ImageData::Original(input, size)));
    }
    if format == ImageFormat::Gif {
        input.rewind().map_err(|e| e.to_string())?;
        return Ok(("gif", ImageData::Original(input, size)));
    }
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
        img = mask(img, o, header_index);
    }
    let mut alpha = [0u64; 256];
    if img.color().has_alpha() {
        use image::GenericImageView;
        for (_, _, p) in img.pixels() {
            alpha[p[3] as usize] += 1;
        }
    }
    let transparent = alpha[..255].iter().any(|n| *n > 0);
    // Thin strokes may span hundreds of alpha levels with only a handful
    // of pixels at each level. Quantizing those edges erases the strokes.
    let threshold = if masking {
        0
    } else {
        u64::from(img.width()) * u64::from(img.height()) / 2000
    };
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
    fn prior_chapters_counts_only_eligible_full_page_rotations() {
        let artwork = Artwork {
            role: "full".into(),
            every: 3,
            ..Default::default()
        };
        assert_eq!(prior_chapters(&artwork, 1).unwrap(), 0);
        assert_eq!(prior_chapters(&artwork, 3).unwrap(), 0);
        assert_eq!(prior_chapters(&artwork, 6).unwrap(), 1);
        assert_eq!(prior_chapters(&artwork, 11).unwrap(), 3);
    }

    #[test]
    fn prior_chapters_respects_ranges_and_merges_overlaps() {
        let artwork = Artwork {
            role: "full".into(),
            chapters: "2-8,5-11，14".into(),
            every: 2,
            ..Default::default()
        };
        // Before chapter 12, chapters 2, 4, 6, 8, and 10 qualify.
        assert_eq!(prior_chapters(&artwork, 12).unwrap(), 5);
        // Chapter 14 qualifies, while chapter 12 does not.
        assert_eq!(prior_chapters(&artwork, 14).unwrap(), 5);
        assert_eq!(prior_chapters(&artwork, 15).unwrap(), 6);
    }

    #[test]
    fn prior_chapters_rejects_invalid_ranges() {
        let artwork = Artwork {
            role: "full".into(),
            chapters: "1-3,0".into(),
            ..Default::default()
        };
        assert!(prior_chapters(&artwork, 4).is_err());
    }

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
        let expected = mask(image::open(&a.path).unwrap(), &o, 0).into_rgba8();
        let (ext, ImageData::Encoded(bytes)) = encode(&a, &o, 5, 0).unwrap() else {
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
        let out = mask(source.into(), &options, 0);
        assert_eq!((out.width(), out.height()), (32, 28));
        let blank = image::RgbaImage::from_pixel(40, 40, image::Rgba([255; 4]));
        assert_eq!(mask(blank.into(), &options, 0).height(), 40);
    }
    #[test]
    fn soft_edges_survive_trim_and_preserve_source_alpha() {
        let source = image::RgbaImage::from_pixel(240, 120, image::Rgba([20, 30, 40, 128]));
        let render = |edge: &str, fade| {
            mask(
                source.clone().into(),
                &TypesetOptions {
                    edge: edge.into(),
                    fade,
                    trim: true,
                    ..Default::default()
                },
                0,
            )
            .into_rgba8()
        };
        let cloud = render("云边", 0);
        assert_eq!(cloud.dimensions(), source.dimensions());
        assert_eq!(cloud, render("云边", 18));
        assert!(cloud.pixels().all(|p| p[3] <= 128));
        assert!(cloud.rows().next_back().unwrap().all(|p| p[3] < 5));
        assert_eq!(cloud.get_pixel(120, 90)[3], 128);
        // A deeper fade reaches above the default band. The exact height
        // of a lobe varies across the row.
        assert!(render("云边", 40)
            .rows()
            .take(98)
            .flatten()
            .any(|p| p[3] < 128));
        let mist = render("雾边", 0);
        assert!(mist.rows().next().unwrap().any(|p| p[3] < 64));
        assert_eq!(mist.get_pixel(120, 60)[3], 128);
        let paper = render("毛边", 0);
        assert!(paper.rows().take(110).flatten().all(|p| p[3] == 128));
        assert!(paper.rows().next_back().unwrap().any(|p| p[3] < 64));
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
                0,
            );
            if edge == "胶片" {
                assert!(preview.width() <= 168 && preview.height() <= 84);
                let photo = preview.as_rgba8().unwrap();
                assert_eq!(photo.get_pixel(0, 42).0, [15, 15, 15, 255]);
                assert!(photo
                    .rows()
                    .next()
                    .unwrap()
                    .chain(photo.rows().nth(1).unwrap())
                    .any(|p| p[0] == 245));
            } else {
                assert_eq!((preview.width(), preview.height()), (168, 84));
            }
            if let Some(dir) = std::env::var_os("EPUB_TOOL_EDGE_PREVIEW_DIR") {
                preview
                    .save(std::path::Path::new(&dir).join(format!("{edge}.png")))
                    .unwrap();
            }
        }
    }
}
