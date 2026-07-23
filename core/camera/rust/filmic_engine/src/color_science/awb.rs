use rayon::prelude::*;

#[derive(Debug, Clone, Copy)]
pub enum AwbMethod {
    GrayWorld,
    WeightedGrayWorld,
    WhitePatch,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AwbGains {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub x_min: u32,
    pub y_min: u32,
    pub x_max: u32,
    pub y_max: u32,
}

/// Returns the face-weight multiplier for pixel (`x`, `y`).
///
/// Pixels inside `bbox` get `face_weight`; all others get `1.0`.
fn pixel_face_weight(x: u32, y: u32, bbox: &BoundingBox, face_weight: f32) -> f64 {
    let inside = x >= bbox.x_min && x <= bbox.x_max && y >= bbox.y_min && y <= bbox.y_max;
    if inside { f64::from(face_weight) } else { 1.0 }
}

/// Converts per-channel averages into AWB gains using the gray-world assumption.
///
/// Each gain is `gray / avg_channel` (or `1.0` when the average is zero).
fn gains_from_averages(avg_r: f64, avg_g: f64, avg_b: f64) -> AwbGains {
    let gray = (avg_r + avg_g + avg_b) / 3.0;

    let gain = |avg: f64| -> f32 {
        if avg > 0.0 {
            // AWB gain precision is sufficient at f32
            #[allow(clippy::cast_possible_truncation)]
            {
                (gray / avg) as f32
            }
        } else {
            1.0
        }
    };

    AwbGains {
        r: gain(avg_r),
        g: gain(avg_g),
        b: gain(avg_b),
    }
}

const UNITY_GAINS: AwbGains = AwbGains {
    r: 1.0,
    g: 1.0,
    b: 1.0,
};

/// Naive Gray World: every pixel contributes equally (face pixels boosted).
fn gray_world_gains(
    raw_buffer: &[u8],
    width: u32,
    bbox: &BoundingBox,
    has_face: bool,
    face_weight: f32,
) -> AwbGains {
    if !has_face {
        // Fast path: uniform weight — skip x/y coordinate computation entirely.
        let pixel_count = raw_buffer.len() / 3;
        if pixel_count == 0 {
            return UNITY_GAINS;
        }
        let (sum_r, sum_g, sum_b) =
            raw_buffer
                .chunks_exact(3)
                .fold((0.0_f64, 0.0_f64, 0.0_f64), |(r, g, b), chunk| {
                    (
                        r + f64::from(chunk[0]),
                        g + f64::from(chunk[1]),
                        b + f64::from(chunk[2]),
                    )
                });
        // Pixel count is always well within f64 precision for any real image.
        #[allow(clippy::cast_precision_loss)]
        let count = pixel_count as f64;
        return gains_from_averages(sum_r / count, sum_g / count, sum_b / count);
    }

    // Face-weighted path: need x/y to determine face region membership.
    let (sum_r, sum_g, sum_b, total_weight) = raw_buffer
        .par_chunks_exact(3)
        .enumerate()
        .map(|(idx, pixel)| {
            // Pixel index fits in u32 for any practical image
            #[allow(clippy::cast_possible_truncation)]
            let x = (idx as u32) % width;
            #[allow(clippy::cast_possible_truncation)]
            let y = (idx as u32) / width;

            let w = pixel_face_weight(x, y, bbox, face_weight);
            (
                f64::from(pixel[0]) * w,
                f64::from(pixel[1]) * w,
                f64::from(pixel[2]) * w,
                w,
            )
        })
        .reduce(
            || (0.0, 0.0, 0.0, 0.0),
            |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3),
        );

    if total_weight < 1.0 {
        return UNITY_GAINS;
    }

    gains_from_averages(
        sum_r / total_weight,
        sum_g / total_weight,
        sum_b / total_weight,
    )
}

/// Weighted Gray World: excludes near-black, near-white, and highly saturated
/// pixels to focus on neutral mid-luminance surfaces.
///
/// More robust than naive Gray World in scenes with colored objects or extreme
/// brightness values.
fn weighted_gray_world_gains(
    raw_buffer: &[u8],
    width: u32,
    bbox: &BoundingBox,
    has_face: bool,
    face_weight: f32,
) -> AwbGains {
    let (sum_r, sum_g, sum_b, total_weight) = raw_buffer
        .par_chunks_exact(3)
        .enumerate()
        .map(|(idx, pixel)| {
            let red = f64::from(pixel[0]);
            let green = f64::from(pixel[1]);
            let blue = f64::from(pixel[2]);

            // Exclude near-black and near-white (likely clipped or noisy)
            let luminance = f64::from(crate::pipeline::LUMA_R) * red
                + f64::from(crate::pipeline::LUMA_G) * green
                + f64::from(crate::pipeline::LUMA_B) * blue;
            if !(10.0..=245.0).contains(&luminance) {
                return (0.0, 0.0, 0.0, 0.0);
            }

            // Exclude highly saturated pixels (likely colored objects, not neutrals)
            let max_ch = red.max(green).max(blue);
            let min_ch = red.min(green).min(blue);
            let sat = if max_ch > 0.0 {
                (max_ch - min_ch) / max_ch
            } else {
                0.0
            };
            if sat > 0.5 {
                return (0.0, 0.0, 0.0, 0.0);
            }

            // Down-weight highly saturated pixels (gradual falloff)
            let chroma_w = 1.0 - sat;

            let face_w = if has_face {
                // Pixel index fits in u32 for any practical image
                #[allow(clippy::cast_possible_truncation)]
                let px = (idx as u32) % width;
                #[allow(clippy::cast_possible_truncation)]
                let py = (idx as u32) / width;
                pixel_face_weight(px, py, bbox, face_weight)
            } else {
                1.0
            };

            let weight = chroma_w * face_w;
            (red * weight, green * weight, blue * weight, weight)
        })
        .reduce(
            || (0.0, 0.0, 0.0, 0.0),
            |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3),
        );

    if total_weight < 1.0 {
        return UNITY_GAINS;
    }

    gains_from_averages(
        sum_r / total_weight,
        sum_g / total_weight,
        sum_b / total_weight,
    )
}

/// White Patch: normalises each channel by its global maximum.
fn white_patch_gains(raw_buffer: &[u8]) -> AwbGains {
    let (max_r, max_g, max_b) = raw_buffer
        .par_chunks_exact(3)
        .map(|pixel| {
            (
                f32::from(pixel[0]),
                f32::from(pixel[1]),
                f32::from(pixel[2]),
            )
        })
        .reduce(
            || (0.0_f32, 0.0_f32, 0.0_f32),
            |a, b| (a.0.max(b.0), a.1.max(b.1), a.2.max(b.2)),
        );

    // Exact zero-check is intentional: guards against division by zero
    #[allow(clippy::float_cmp)]
    let max_r = if max_r == 0.0 { 1.0 } else { max_r };
    #[allow(clippy::float_cmp)]
    let max_g = if max_g == 0.0 { 1.0 } else { max_g };
    #[allow(clippy::float_cmp)]
    let max_b = if max_b == 0.0 { 1.0 } else { max_b };

    let max_all = max_r.max(max_g).max(max_b);

    AwbGains {
        r: max_all / max_r,
        g: max_all / max_g,
        b: max_all / max_b,
    }
}

/// Computes per-channel auto white balance gains for an RGB image buffer.
///
/// Supports multiple algorithms via `method` and optionally boosts the
/// contribution of pixels inside `face_bounds` by `face_weight`.
#[must_use]
pub fn calculate_awb_gains(
    raw_buffer: &[u8],
    width: u32,
    method: AwbMethod,
    face_bounds: Option<BoundingBox>,
    face_weight: f32,
) -> AwbGains {
    let bbox = face_bounds.unwrap_or(BoundingBox {
        x_min: 0,
        y_min: 0,
        x_max: 0,
        y_max: 0,
    });
    let has_face = face_bounds.is_some();

    match method {
        AwbMethod::GrayWorld => gray_world_gains(raw_buffer, width, &bbox, has_face, face_weight),
        AwbMethod::WeightedGrayWorld => {
            weighted_gray_world_gains(raw_buffer, width, &bbox, has_face, face_weight)
        }
        AwbMethod::WhitePatch => white_patch_gains(raw_buffer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gray_world_awb_no_face() {
        let raw_buffer: Vec<u8> = vec![200, 100, 100, 200, 100, 100, 200, 100, 100, 200, 100, 100];
        let gains = calculate_awb_gains(&raw_buffer, 2, AwbMethod::GrayWorld, None, 1.0);
        assert!(gains.r < gains.g);
        assert!(gains.r < gains.b);
        assert!((gains.g - gains.b).abs() < f32::EPSILON);
    }

    #[test]
    fn test_gray_world_awb_with_face() {
        let raw_buffer: Vec<u8> = vec![
            200, 100, 100, // (0,0)
            100, 200, 100, // (1,0)
            200, 100, 100, // (0,1)
            200, 100, 100, // (1,1)
        ];

        let face_bounds = Some(BoundingBox {
            x_min: 1,
            y_min: 0,
            x_max: 1,
            y_max: 0,
        });

        let gains_no_weight =
            calculate_awb_gains(&raw_buffer, 2, AwbMethod::GrayWorld, face_bounds, 1.0);
        let gains_weighted =
            calculate_awb_gains(&raw_buffer, 2, AwbMethod::GrayWorld, face_bounds, 10.0);

        assert!(gains_weighted.g < gains_no_weight.g);
    }

    #[test]
    fn test_white_patch_awb() {
        let raw_buffer: Vec<u8> = vec![100, 100, 200, 100, 200, 100, 200, 100, 100, 100, 100, 100];
        let gains = calculate_awb_gains(&raw_buffer, 2, AwbMethod::WhitePatch, None, 1.0);
        assert!((gains.r - 1.0).abs() < f32::EPSILON);
        assert!((gains.g - 1.0).abs() < f32::EPSILON);
        assert!((gains.b - 1.0).abs() < f32::EPSILON);
    }
}
