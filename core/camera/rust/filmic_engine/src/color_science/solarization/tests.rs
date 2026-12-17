use super::*;

#[test]
fn test_solarization_continuity_at_threshold() {
    let threshold = 0.50;
    let intensity = 1.0;
    let at_threshold = apply_sabattier_scalar(threshold, intensity, threshold);
    let just_below = apply_sabattier_scalar(threshold - 1e-4, intensity, threshold);
    assert!((at_threshold - threshold).abs() < 1e-5);
    assert!((at_threshold - just_below).abs() < 2e-4);
}

#[test]
fn test_solarization_sub_threshold_identity() {
    let threshold = 0.60;
    let intensity = 1.0;
    let result = apply_sabattier_scalar(0.25, intensity, threshold);
    assert!((result - 0.25).abs() < 1e-6);
}

#[test]
fn test_solarization_mode_none() {
    let rgb = [0.2, 0.5, 0.8];
    let out = apply_sabattier_rgb(rgb, SolarizationMode::None, 0.8, 0.5);
    for (a, b) in out.iter().zip(rgb.iter()) {
        assert!((a - b).abs() < 1e-6);
    }
}
