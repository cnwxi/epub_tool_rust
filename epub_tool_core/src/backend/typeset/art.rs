use crate::typeset::{Artwork, TypesetOptions};
use image::{imageops::FilterType, DynamicImage, ImageFormat};
use std::io::Cursor;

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
        let mut end = h;
        while end > 1
            && data
                .rows()
                .nth((end - 1) as usize)
                .is_some_and(|mut row| row.all(|p| p[3] < 16 || p.0[..3].iter().all(|c| *c > 243)))
        {
            end -= 1
        }
        if end > 1 && end < h {
            return DynamicImage::ImageRgba8(
                image::imageops::crop_imm(&data, 0, 0, w, end).to_image(),
            );
        }
    }
    DynamicImage::ImageRgba8(data)
}

fn palette(img: &DynamicImage, colors: u32) -> Result<Vec<u8>, String> {
    let pixels = img.to_rgba8();
    let q = color_quant::NeuQuant::new(10, colors.clamp(64, 256) as usize, pixels.as_raw());
    let indexes = pixels
        .pixels()
        .map(|p| q.index_of(&p.0) as u8)
        .collect::<Vec<_>>();
    let mut data = vec![];
    let mut encoder = png::Encoder::new(&mut data, img.width(), img.height());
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

pub fn encode(
    a: &Artwork,
    o: &TypesetOptions,
    step: u32,
) -> Result<(&'static str, Vec<u8>), String> {
    let bytes = std::fs::read(&a.path).map_err(|e| format!("读取图片失败 {}：{e}", a.path))?;
    let format = image::guess_format(&bytes).map_err(|e| e.to_string())?;
    let mut img = image::load_from_memory_with_format(&bytes, format).map_err(|e| e.to_string())?;
    let header = a.role == "header";
    let mut max = img.width().max(img.height());
    if o.longest > 0 {
        max = max.min(o.longest)
    }
    max = (max * (100 - step * 18) / 100).max(1);
    let width = if a.role == "cover" && o.cover_width > 0 {
        o.cover_width.min(max)
    } else {
        max
    };
    let mut changed = false;
    if img.width() > width || img.height() > max {
        img = img.resize(width, max, FilterType::Lanczos3);
        changed = true;
    }
    if header && (o.trim || o.fade > 0 || !matches!(o.edge.as_str(), "" | "方正")) {
        img = mask(img, o);
        changed = true;
    }
    let quality = if o.quality == 0 {
        100
    } else {
        o.quality.min(100)
    }
    .saturating_sub(12 * step)
    .max(10);
    if !changed && quality == 100 && o.colors == 0 {
        match format {
            ImageFormat::Jpeg => return Ok(("jpg", bytes)),
            ImageFormat::Png => return Ok(("png", bytes)),
            _ => {}
        }
    }
    let mut out = Cursor::new(Vec::new());
    if img.color().has_alpha() || (format == ImageFormat::Png && o.colors > 0) {
        if o.colors > 0 {
            return Ok(("png", palette(&img, o.colors)?));
        }
        img.write_to(&mut out, ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(("png", out.into_inner()))
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality as u8)
            .encode_image(&img)
            .map_err(|e| e.to_string())?;
        Ok(("jpg", out.into_inner()))
    }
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
