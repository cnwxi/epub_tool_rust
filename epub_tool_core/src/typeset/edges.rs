//! Procedural chapter edges. Coordinates and texture frequencies are relative
//! to the image, so a compression retry samples the same drawing at a new size.
use image::RgbaImage;

const PREVIEW_SEED: u64 = 7;

#[derive(Clone, Copy)]
struct Noise(u64);

impl Noise {
    // SplitMix64 finalizer. Address each lattice point independently so
    // clipping, row order and output resolution never advance a shared RNG.
    fn at(self, x: u64, y: u64) -> f32 {
        let mut v =
            self.0 ^ x.wrapping_mul(0x9e3779b97f4a7c15) ^ y.wrapping_mul(0xd1b54a32d192ed03);
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((v ^ (v >> 31)) >> 40) as f32 / 8388608. - 1.
    }

    fn line(self, x: f32, lane: u64) -> f32 {
        let i = x.floor() as i64 as u64;
        let a = self.at(i, lane);
        a + (self.at(i.wrapping_add(1), lane) - a) * smooth(x - x.floor())
    }

    fn field(self, x: f32, y: f32) -> f32 {
        let j = y.floor() as i64 as u64;
        let a = self.line(x, j);
        a + (self.line(x, j.wrapping_add(1)) - a) * smooth(y - y.floor())
    }
}

fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn feather(distance: f32, width: f32) -> f32 {
    smooth(0.5 + distance / width)
}

// Union of overlapping lobes. A softer wash follows the scalloped boundary.
fn cloud(n: Noise, x: f32, depth: f32) -> f32 {
    let mut rim = 0.72;
    let pos = x * 7. + 0.36 * n.at(0, 5) + 0.5;
    for i in (pos as u64)..=(pos as u64 + 2) {
        let dx = (pos + 1. - i as f32 - 0.16 * n.at(i, 1)) / (0.65 + 0.12 * n.at(i, 2));
        let arch = smooth(1. - dx.abs() * 0.82);
        rim = (0.66 - 0.46 * arch + 0.13 * n.at(i, 3)).min(rim);
    }
    let d = depth - rim - 0.018 * n.line(x * 25., 4);
    (0.77 * feather(d, 0.19) + 0.23 * feather(d, 0.67)) * smooth(depth * 4.)
}

// Layer tapered, slanted strokes below a soft continuous ink wash.
fn ink(n: Noise, x: f32, y: f32) -> f32 {
    let slope = 0.065 + 0.035 * n.at(0, 1);
    let mut alpha = feather(0.855 + slope * x + 0.016 * n.line(5. * x, 2) - y, 0.07);
    for i in 0..6 {
        let dx = (x - (0.14 + i as f32 * 0.16 + 0.05 * n.at(i, 3))) / (0.26 + 0.09 * n.at(i, 4));
        if dx.abs() < 1. {
            let axis = 0.868 + 0.021 * n.at(i, 5) + slope * x + dx * (0.044 + 0.017 * n.at(i, 6));
            let radius = (0.036 + 0.012 * n.at(i, 7)) * (1. - dx * dx).sqrt();
            let streak = n.field(x * 7., (y - axis) * 175.) * 0.009;
            let tip = smooth((1. - dx.abs()) * 8.);
            alpha = alpha.max(tip * feather(radius + streak - (y - axis).abs(), 0.065));
        }
    }
    alpha * smooth((1. - y) * 17.)
}

fn oval(n: Noise, x: f32, y: f32, wash: bool) -> f32 {
    let radius = ((2. * x - 1.).powi(2) + (2. * y - 1.).powi(2)).sqrt();
    if radius < 0.44 {
        return 1.;
    }
    let contour = n.field(x * 7., y * 4.);
    let grain = n.field(x * 230., y * 120.);
    if wash {
        let d = 0.82 - radius + 0.105 * contour + 0.045 * n.field(x * 24., y * 12.) + 0.03 * grain;
        0.7 * feather(d, 0.36) + 0.3 * feather(d + 0.07, 0.42)
    } else {
        feather(
            0.932 - radius + 0.023 * contour + 0.012 * n.field(x * 55., y * 32.) + 0.026 * grain,
            0.095,
        )
    }
}

#[derive(Clone, Copy)]
enum Frame {
    Mist,
    Torn,
    Brush,
}

// d measures distance from one side, t runs along it. The four sides use
// independent noise, and only pixels near the edge need texture samples.
fn side(n: Noise, style: Frame, t: f32, d: f32, pixel: f32) -> f32 {
    if d > 0.26 {
        return 1.;
    }
    match style {
        Frame::Mist => {
            let fog = 0.06 * n.line(5. * t, 1) + 0.027 * n.field(17. * t, d * 12.);
            feather(d - 0.059 + fog, 0.22)
        }
        Frame::Torn => {
            let tear = 0.022 * n.line(t * 9., 1)
                + 0.014 * n.line(t * 37., 2)
                + 0.007 * n.line(t * 105., 3)
                + 0.004 * n.line(t * 310., 4);
            feather(d - 0.056 - tear, 0.008 + pixel)
        }
        Frame::Brush => {
            let sweep = d + 0.012 * n.line(t * 5., 1);
            let bristles =
                n.field(t * 9., sweep * 220.) * 0.026 + n.field(t * 25., sweep * 90.) * 0.011;
            feather(sweep - 0.062 + bristles, 0.022 + pixel)
        }
    }
}

pub(super) fn apply(data: &mut RgbaImage, edge: &str, fade: u32, index: usize) {
    let seed = PREVIEW_SEED + index as u64;
    let noise = Noise(seed);
    let (w, h) = data.dimensions();
    let px = 1. / w as f32;
    let py = 1. / h as f32;
    let mut paint = |from: f32, alpha: &dyn Fn(f32, f32) -> f32| {
        for (row, pixels) in data.rows_mut().enumerate().skip((from * h as f32) as usize) {
            let y = (row as f32 + 0.5) * py;
            for (col, p) in pixels.enumerate() {
                let x = (col as f32 + 0.5) * px;
                p[3] = (p[3] as f32 * alpha(x, y)).round() as u8;
            }
        }
    };
    match edge {
        "云边" => {
            let span = if fade == 0 {
                0.18
            } else {
                fade.min(100) as f32 / 100.
            };
            paint(1. - span, &|x, y| cloud(noise, x, (1. - y) / span));
        }
        "拖墨" => paint(0.78, &|x, y| ink(noise, x, y)),
        "毛边" => paint(0.93, &|x, y| {
            let fibers = 0.018 * noise.line(x * 410., 1) + 0.008 * noise.line(x * 90., 2);
            feather(0.969 + fibers - y, 0.01 + py)
        }),
        "糙圆" | "晕染" => paint(0., &|x, y| oval(noise, x, y, edge == "晕染")),
        "雾边" | "撕边" | "撕框" | "笔刷" => {
            let style = match edge {
                "雾边" => Frame::Mist,
                "笔刷" => Frame::Brush,
                _ => Frame::Torn,
            };
            let scale = if edge == "撕边" { 1.45 } else { 2. };
            let sides = [0, 1, 2, 3].map(|i| Noise(seed ^ (i << 32)));
            paint(0., &|x, y| {
                let horizontal = side(sides[0], style, y, x * scale, px * scale)
                    * side(sides[1], style, y, (1. - x) * scale, px * scale);
                if edge == "撕边" {
                    return horizontal;
                }
                horizontal
                    * side(sides[2], style, x * 2., y, py)
                    * side(sides[3], style, x * 2., 1. - y, py)
            });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(edge: &str, seed: usize) -> Vec<u8> {
        let mut pixels = RgbaImage::from_pixel(360, 180, image::Rgba([20, 30, 40, 255]));
        apply(&mut pixels, edge, 18, seed);
        pixels.pixels().map(|p| p[3]).collect()
    }

    #[test]
    fn generated_edges_are_repeatable_and_vary_by_image_index() {
        for edge in [
            "云边", "雾边", "拖墨", "糙圆", "晕染", "撕边", "撕框", "笔刷", "毛边",
        ] {
            let first = alpha(edge, 0);
            assert_eq!(first, alpha(edge, 0), "{edge}");
            assert_ne!(first, alpha(edge, 1), "{edge}");
        }
    }

    #[test]
    fn cloud_oval_and_deckle_keep_their_distinct_shapes() {
        let cloud = alpha("云边", 0);
        let watercolor = alpha("晕染", 0);
        let deckle = alpha("毛边", 0);
        let px = |data: &[u8], x: usize, y: usize| data[y * 360 + x];
        assert_eq!(px(&cloud, 180, 100), 255);
        assert!(px(&cloud, 180, 176) < 5);
        assert!(px(&watercolor, 8, 90) < 255);
        assert_eq!(px(&watercolor, 180, 90), 255);
        assert_eq!(px(&deckle, 180, 90), 255);
        assert!(deckle[179 * 360..].iter().any(|a| *a < 255));
    }
}
