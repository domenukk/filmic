use rayon::prelude::*;

pub enum AwbMethod {
    GrayWorld,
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

pub fn calculate_awb_gains(
    raw_buffer: &[u8],
    width: u32,
    _height: u32,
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
        AwbMethod::GrayWorld => {
            let (sum_r, sum_g, sum_b, total_weight) = raw_buffer
                .par_chunks_exact(4)
                .enumerate()
                .map(|(idx, pixel)| {
                    let x = (idx as u32) % width;
                    let y = (idx as u32) / width;

                    let is_inside_face = has_face
                        && x >= bbox.x_min
                        && x <= bbox.x_max
                        && y >= bbox.y_min
                        && y <= bbox.y_max;
                    let w = if is_inside_face {
                        face_weight as f64
                    } else {
                        1.0f64
                    };

                    (
                        pixel[0] as f64 * w,
                        pixel[1] as f64 * w,
                        pixel[2] as f64 * w,
                        w,
                    )
                })
                .reduce(
                    || (0.0, 0.0, 0.0, 0.0),
                    |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3),
                );

            let avg_r = sum_r / total_weight;
            let avg_g = sum_g / total_weight;
            let avg_b = sum_b / total_weight;

            let gray = (avg_r + avg_g + avg_b) / 3.0;

            let g_r = if avg_r > 0.0 {
                (gray / avg_r) as f32
            } else {
                1.0
            };
            let g_g = if avg_g > 0.0 {
                (gray / avg_g) as f32
            } else {
                1.0
            };
            let g_b = if avg_b > 0.0 {
                (gray / avg_b) as f32
            } else {
                1.0
            };

            AwbGains {
                r: g_r,
                g: g_g,
                b: g_b,
            }
        }
        AwbMethod::WhitePatch => {
            let (max_r, max_g, max_b) = raw_buffer
                .par_chunks_exact(4)
                .map(|pixel| (pixel[0] as f32, pixel[1] as f32, pixel[2] as f32))
                .reduce(
                    || (1.0, 1.0, 1.0),
                    |a, b| (a.0.max(b.0), a.1.max(b.1), a.2.max(b.2)),
                );

            let max_all = max_r.max(max_g).max(max_b);

            let g_r = max_all / max_r;
            let g_g = max_all / max_g;
            let g_b = max_all / max_b;

            AwbGains {
                r: g_r,
                g: g_g,
                b: g_b,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gray_world_awb_no_face() {
        let raw_buffer: Vec<u8> = vec![
            200, 100, 100, 255, 200, 100, 100, 255, 200, 100, 100, 255, 200, 100, 100, 255,
        ];
        let gains = calculate_awb_gains(&raw_buffer, 2, 2, AwbMethod::GrayWorld, None, 1.0);
        assert!(gains.r < gains.g);
        assert!(gains.r < gains.b);
        assert_eq!(gains.g, gains.b);
    }

    #[test]
    fn test_gray_world_awb_with_face() {
        let raw_buffer: Vec<u8> = vec![
            200, 100, 100, 255, // (0,0)
            100, 200, 100, 255, // (1,0)
            200, 100, 100, 255, // (0,1)
            200, 100, 100, 255, // (1,1)
        ];

        let face_bounds = Some(BoundingBox {
            x_min: 1,
            y_min: 0,
            x_max: 1,
            y_max: 0,
        });

        let gains_no_weight =
            calculate_awb_gains(&raw_buffer, 2, 2, AwbMethod::GrayWorld, face_bounds, 1.0);
        let gains_weighted =
            calculate_awb_gains(&raw_buffer, 2, 2, AwbMethod::GrayWorld, face_bounds, 10.0);

        assert!(gains_weighted.g < gains_no_weight.g);
    }

    #[test]
    fn test_white_patch_awb() {
        let raw_buffer: Vec<u8> = vec![
            100, 100, 200, 255, 100, 200, 100, 255, 200, 100, 100, 255, 100, 100, 100, 255,
        ];
        let gains = calculate_awb_gains(&raw_buffer, 2, 2, AwbMethod::WhitePatch, None, 1.0);
        assert_eq!(gains.r, 1.0);
        assert_eq!(gains.g, 1.0);
        assert_eq!(gains.b, 1.0);
    }
}
