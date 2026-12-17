use super::*;

const TOLERANCE: f32 = 1e-4;

#[test]
fn test_brown_conrady_zero_is_identity() {
    let uv = [0.25, 0.75];
    let distorted = apply_brown_conrady_uv(uv, 1.7778, 0.0, 0.0);
    assert!((distorted[0] - uv[0]).abs() < TOLERANCE);
    assert!((distorted[1] - uv[1]).abs() < TOLERANCE);
}

#[test]
fn test_brown_conrady_barrel_distortion() {
    // Negative k1 = barrel distortion, compresses periphery towards center (0.5, 0.5)
    let uv = [0.90, 0.90];
    let distorted = apply_brown_conrady_uv(uv, 1.0, -0.20, 0.0);
    assert!(distorted[0] < uv[0], "Barrel distortion must pull X inward");
    assert!(distorted[1] < uv[1], "Barrel distortion must pull Y inward");
}

#[test]
fn test_brown_conrady_pincushion_distortion() {
    // Positive k1 = pincushion distortion, pushes periphery outwards
    let uv = [0.90, 0.90];
    let distorted = apply_brown_conrady_uv(uv, 1.0, 0.20, 0.0);
    assert!(
        distorted[0] > uv[0],
        "Pincushion distortion must push X outward"
    );
    assert!(
        distorted[1] > uv[1],
        "Pincushion distortion must push Y outward"
    );
}

#[test]
fn test_brown_conrady_aspect_ratio_circular_symmetry() {
    // At 16:9 (1.7778), horizontal distance is scaled by aspect ratio so circular lens symmetry is preserved
    let uv_diag1 = [0.80, 0.50];
    let uv_diag2 = [0.50, 0.80];
    let d1 = apply_brown_conrady_uv(uv_diag1, 16.0 / 9.0, 0.10, 0.02);
    let d2 = apply_brown_conrady_uv(uv_diag2, 16.0 / 9.0, 0.10, 0.02);
    assert!(d1[0] > uv_diag1[0]);
    assert!(d2[1] > uv_diag2[1]);
}

#[test]
fn test_anamorphic_desqueeze_scaling() {
    let uv_edge = [0.80, 0.50];
    let desqueezed_2x = apply_anamorphic_desqueeze_uv(uv_edge, AnamorphicDesqueeze::Desqueeze2_00x);
    // u = 0.5 + (0.8 - 0.5) / 2.0 = 0.5 + 0.15 = 0.65
    assert!((desqueezed_2x[0] - 0.65).abs() < TOLERANCE);
    assert!((desqueezed_2x[1] - 0.50).abs() < TOLERANCE);

    let desqueezed_1x = apply_anamorphic_desqueeze_uv(uv_edge, AnamorphicDesqueeze::Spherical1_0x);
    assert!((desqueezed_1x[0] - 0.80).abs() < TOLERANCE);
}

#[test]
fn test_framing_mask_letterbox_bounds() {
    // 16:9 sensor (1.7778) with CinemaScope 2.39:1 framing -> letterbox
    let (x_bounds, y_bounds) =
        calculate_framing_bounds(16.0 / 9.0, FramingAspectRatio::Ratio2_39x1);
    assert!((x_bounds[0] - 0.0).abs() < TOLERANCE && (x_bounds[1] - 1.0).abs() < TOLERANCE);
    assert!(y_bounds[0] > 0.0 && y_bounds[0] < 0.25);
    assert!(y_bounds[1] > 0.75 && y_bounds[1] < 1.0);
    assert!(((y_bounds[1] - y_bounds[0]) - (16.0 / 9.0) / 2.39).abs() < 0.01);
}

#[test]
fn test_framing_mask_pillarbox_bounds() {
    // 16:9 sensor (1.7778) with 1:1 Square framing -> pillarbox
    let (x_bounds, y_bounds) = calculate_framing_bounds(16.0 / 9.0, FramingAspectRatio::Ratio1x1);
    assert!((y_bounds[0] - 0.0).abs() < TOLERANCE && (y_bounds[1] - 1.0).abs() < TOLERANCE);
    assert!(x_bounds[0] > 0.0 && x_bounds[0] < 0.30);
    assert!(x_bounds[1] > 0.70 && x_bounds[1] < 1.0);
    assert!(((x_bounds[1] - x_bounds[0]) - 1.0 / (16.0 / 9.0)).abs() < 0.01);
}

#[test]
fn test_framing_mask_cpu_application() {
    use crate::{
        constants::RGB_CHANNELS, cpu_reference::cpu_grade_rgb_reference, recipe::FilmRecipe,
    };

    const W: usize = 16;
    const H: usize = 9;
    const W_U32: u32 = 16;
    const H_U32: u32 = 9;
    let image = vec![255u8; W * H * RGB_CHANNELS];
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        smart_exposure: false,
        smart_awb: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: FramingMaskOpacity::Solid100,
        ..FilmRecipe::default()
    };
    let masked = cpu_grade_rgb_reference(&image, W_U32, H_U32, &recipe, None);
    // Center pixel (8, 4) should remain 255
    let center_idx = (4 * W + 8) * RGB_CHANNELS;
    assert_eq!(masked[center_idx], 255);

    // Top edge pixel (8, 0) should be masked to 0
    let top_idx = 8 * RGB_CHANNELS;
    assert_eq!(masked[top_idx], 0);
}
