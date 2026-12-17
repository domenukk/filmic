use super::*;

const TEST_W: u32 = 64;
const TEST_H: u32 = 64;

fn make_test_mosaic(val: u16) -> RawMosaic {
    let count = (TEST_W as usize) * (TEST_H as usize);
    RawMosaic {
        size: PixelSize {
            width: TEST_W,
            height: TEST_H,
        },
        cfa: BayerCfa::Rggb,
        samples: vec![val; count],
        dng_noise: None,
        scene_linear: None,
    }
}

#[test]
fn test_composite_additive_auto_gain() {
    let f1 = make_test_mosaic(20_000);
    let f2 = make_test_mosaic(20_000);
    let config = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Additive,
        ev_compensation: EvCompensationMode::Auto, // 1/2 gain
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let result = composite_raw_mosaics(&[f1, f2], &config).expect("composite succeeds");
    // (20000 * 0.5) + (20000 * 0.5) = 20000
    assert_eq!(result.samples[0], 20_000);
}

#[test]
fn test_composite_additive_unattenuated() {
    let f1 = make_test_mosaic(20_000);
    let f2 = make_test_mosaic(20_000);
    let config = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Additive,
        ev_compensation: EvCompensationMode::None, // 1.0x gain
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let result = composite_raw_mosaics(&[f1, f2], &config).expect("composite succeeds");
    // 20000 + 20000 = 40000
    assert_eq!(result.samples[0], 40_000);
}

#[test]
fn test_composite_darken_and_lighten() {
    let f1 = make_test_mosaic(15_000);
    let f2 = make_test_mosaic(35_000);

    let darken_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Darken,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let darken_res =
        composite_raw_mosaics(&[f1.clone(), f2.clone()], &darken_cfg).expect("darken ok");
    assert_eq!(darken_res.samples[0], 15_000);

    let lighten_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Lighten,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let lighten_res = composite_raw_mosaics(&[f1, f2], &lighten_cfg).expect("lighten ok");
    assert_eq!(lighten_res.samples[0], 35_000);
}

#[test]
fn test_composite_screen_blend() {
    let f1 = make_test_mosaic(32_768); // ~0.50
    let f2 = make_test_mosaic(32_768); // ~0.50
    let screen_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Screen,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let res = composite_raw_mosaics(&[f1, f2], &screen_cfg).expect("screen ok");
    // 1 - (1 - 0.5) * (1 - 0.5) = 1 - 0.25 = 0.75 * 65535 = 49151
    assert!((i32::from(res.samples[0]) - 49151).abs() <= 2);
}

#[test]
fn test_composite_rgb_buffers() {
    let count = (TEST_W as usize) * (TEST_H as usize) * 3;
    let b1 = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![100; count],
    };
    let b2 = RgbBuffer {
        width: TEST_W,
        height: TEST_H,
        pixels: vec![100; count],
    };
    let avg_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Average,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let res = composite_rgb_buffers(&[b1, b2], &avg_cfg).expect("rgb composite ok");
    assert_eq!(res.pixels[0], 100);
}

#[test]
fn test_composite_multiply_blend() {
    let f1 = make_test_mosaic(32_768); // ~0.50
    let f2 = make_test_mosaic(32_768); // ~0.50
    let mul_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Multiply,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let res = composite_raw_mosaics(&[f1, f2], &mul_cfg).expect("multiply ok");
    // (32768 * 32768) / 65535 = 16384.25 -> 16384
    assert!((i32::from(res.samples[0]) - 16384).abs() <= 2);
}

#[test]
fn test_composite_photometric_gaussian_hat() {
    let f_mid1 = make_test_mosaic(32_768);
    let f_mid2 = make_test_mosaic(32_768);
    let photo_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Photometric,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let res_mid = composite_raw_mosaics(&[f_mid1, f_mid2], &photo_cfg).expect("photo mid ok");
    assert_eq!(res_mid.samples[0], 32_768);

    // Frame 1 is dark noise (0, weight ~ 0.0439), Frame 2 is midtone (32768, weight = 1.0)
    let f_dark = make_test_mosaic(0);
    let f_mid = make_test_mosaic(32_768);
    let res_mixed = composite_raw_mosaics(&[f_dark, f_mid], &photo_cfg).expect("photo mixed ok");
    // Expected: (0 * 0.0439 + 32768 * 1.0) / (0.0439 + 1.0) = 31390
    assert!((i32::from(res_mixed.samples[0]) - 31390).abs() <= 50);
}

#[test]
fn test_composite_hdr_bracketing_manual_ev() {
    let f1 = make_test_mosaic(10_000);
    let f2 = make_test_mosaic(10_000);
    let bracketing_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Additive,
        ev_compensation: EvCompensationMode::Manual(2.0), // +2 EV = 4.0x gain on frame 2
        registration: RegistrationMode::None,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let res = composite_raw_mosaics(&[f1, f2], &bracketing_cfg).expect("bracketing ok");
    // 10000 * 1.0 + 10000 * 4.0 = 50000
    assert_eq!(res.samples[0], 50_000);
}

#[test]
fn test_composite_with_registration_alignment() {
    const REG_W: u32 = 160;
    const REG_H: u32 = 160;
    let count = (REG_W as usize) * (REG_H as usize);
    let mut f1 = RawMosaic {
        size: PixelSize {
            width: REG_W,
            height: REG_H,
        },
        cfa: BayerCfa::Rggb,
        samples: vec![10_000; count],
        dng_noise: None,
        scene_linear: None,
    };
    let mut f2 = f1.clone();
    let cx = (REG_W as usize) / 2;
    let cy = (REG_H as usize) / 2;
    for dy in 0..16 {
        for dx in 0..16 {
            f1.samples[(cy + dy) * (REG_W as usize) + (cx + dx)] = 40_000;
            f2.samples[(cy + dy + 4) * (REG_W as usize) + (cx + dx + 2)] = 40_000;
        }
    }
    let reg_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Additive,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::PhaseLockedBayer,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let res = composite_raw_mosaics(&[f1, f2], &reg_cfg).expect("reg composite ok");
    let center_idx = cy * (REG_W as usize) + cx;
    assert_eq!(res.samples[center_idx], 65_535);
}

#[test]
fn test_composite_rgb_with_registration_alignment() {
    const REG_W: u32 = 160;
    const REG_H: u32 = 160;
    let count = (REG_W as usize) * (REG_H as usize) * RGB_CHANNELS;
    let mut b1 = RgbBuffer {
        width: REG_W,
        height: REG_H,
        pixels: vec![50; count],
    };
    let mut b2 = b1.clone();
    let cx = (REG_W as usize) / 2;
    let cy = (REG_H as usize) / 2;
    for dy in 0..16 {
        for dx in 0..16 {
            let idx1 = ((cy + dy) * (REG_W as usize) + (cx + dx)) * RGB_CHANNELS;
            let idx2 = ((cy + dy + 4) * (REG_W as usize) + (cx + dx + 2)) * RGB_CHANNELS;
            b1.pixels[idx1] = 200;
            b1.pixels[idx1 + 1] = 200;
            b1.pixels[idx1 + 2] = 200;
            b2.pixels[idx2] = 200;
            b2.pixels[idx2 + 1] = 200;
            b2.pixels[idx2 + 2] = 200;
        }
    }
    let reg_cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Additive,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::StandardRgb,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let res = composite_rgb_buffers(&[b1, b2], &reg_cfg).expect("rgb reg composite ok");
    let center_idx = (cy * (REG_W as usize) + cx) * RGB_CHANNELS;
    assert_eq!(res.pixels[center_idx], 255);
}
