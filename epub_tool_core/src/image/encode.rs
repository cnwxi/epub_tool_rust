//! Encoders shared by image processing and fixed-layout export.
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageFormat};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
};
pub(crate) fn encode_image(
    image: &DynamicImage,
    format: ImageFormat,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let mut output = Cursor::new(Vec::new());
    if format == ImageFormat::Jpeg {
        let rgb = image.to_rgb8();
        JpegEncoder::new_with_quality(&mut output, quality)
            .encode_image(&DynamicImage::ImageRgb8(rgb))
            .map_err(|error| format!("编码 JPEG 失败: {error}"))?;
    } else {
        image
            .write_to(&mut output, format)
            .map_err(|error| format!("编码图片失败: {error}"))?;
    }
    Ok(output.into_inner())
}

pub(super) fn encode_webp(image: &DynamicImage, quality: u8) -> Vec<u8> {
    let rgba = image.to_rgba8();
    webp::Encoder::from_rgba(rgba.as_raw(), image.width(), image.height())
        .encode(quality as f32)
        .to_vec()
}

pub(super) fn has_transparency(image: &DynamicImage) -> bool {
    image.to_rgba8().pixels().any(|pixel| pixel.0[3] < u8::MAX)
}

pub(super) fn encode_quantized_png(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let rgba = image.to_rgba8();
    let alpha_values: BTreeSet<u8> = rgba.pixels().map(|pixel| pixel.0[3]).collect();
    let alpha_levels: Vec<u8> = alpha_values.iter().copied().collect();
    let use_alpha = alpha_values.iter().any(|alpha| *alpha < u8::MAX);
    let mut colors = BTreeSet::new();
    for pixel in rgba.pixels() {
        colors.insert(quantized_color(pixel.0, &alpha_levels, use_alpha));
    }
    let palette: Vec<[u8; 4]> = colors.into_iter().collect();
    if palette.is_empty() || palette.len() > 256 {
        return Err("PNG 调色板量化失败：颜色数量超出限制".to_string());
    }
    let palette_indexes: BTreeMap<[u8; 4], u8> = palette
        .iter()
        .copied()
        .enumerate()
        .map(|(index, color)| (color, index as u8))
        .collect();
    let indexes: Vec<u8> = rgba
        .pixels()
        .map(|pixel| palette_indexes[&quantized_color(pixel.0, &alpha_levels, use_alpha)])
        .collect();
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, image.width(), image.height());
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_palette(
        palette
            .iter()
            .flat_map(|color| [color[0], color[1], color[2]])
            .collect::<Vec<_>>(),
    );
    if use_alpha {
        encoder.set_trns(palette.iter().map(|color| color[3]).collect::<Vec<_>>());
    }
    let mut writer = encoder
        .write_header()
        .map_err(|error| format!("创建 PNG 编码器失败: {error}"))?;
    writer
        .write_image_data(&indexes)
        .map_err(|error| format!("写入量化 PNG 失败: {error}"))?;
    drop(writer);
    Ok(output)
}

fn quantized_color(pixel: [u8; 4], alpha_levels: &[u8], use_alpha: bool) -> [u8; 4] {
    if !use_alpha {
        return [
            quantize_channel(pixel[0], 3),
            quantize_channel(pixel[1], 3),
            quantize_channel(pixel[2], 2),
            u8::MAX,
        ];
    }
    if alpha_levels.len() <= 4 {
        return [
            quantize_channel(pixel[0], 2),
            quantize_channel(pixel[1], 2),
            quantize_channel(pixel[2], 2),
            nearest_alpha(pixel[3], alpha_levels),
        ];
    }
    [
        quantize_channel(pixel[0], 2),
        quantize_channel(pixel[1], 2),
        quantize_channel(pixel[2], 2),
        quantize_channel(pixel[3], 2),
    ]
}

fn quantize_channel(value: u8, bits: u8) -> u8 {
    let levels = (1_u16 << bits) - 1;
    let level = (value as u16 * levels + 127) / 255;
    ((level * 255) / levels) as u8
}

fn nearest_alpha(value: u8, alpha_levels: &[u8]) -> u8 {
    alpha_levels
        .iter()
        .copied()
        .min_by_key(|candidate| value.abs_diff(*candidate))
        .unwrap_or(u8::MAX)
}
