//! Track S75.3 Part 3: empirical non-DNG optical-black and intra-quad sensor noise estimation,
//! WB channel scaling across preview/export/loupe, `0xC761` authority, and real RAW corpus checks.

use super::super::*;

fn build_synthetic_rawloader_image(
    (true_a, true_b): (f32, f32),
    ob_margin: usize,
    seed: u64,
) -> dng_io::RawImage {
    let (full_w, full_h) = (
        NPROF_ACTIVE_W + 2 * ob_margin,
        NPROF_ACTIVE_H + 2 * ob_margin,
    );
    let mut rng = SplitMix64(seed);
    let mut data = vec![RAW_BLACK_U16; full_w * full_h];
    for row in 0..full_h {
        for col in 0..full_w {
            let in_active = row >= ob_margin
                && row < ob_margin + NPROF_ACTIVE_H
                && col >= ob_margin
                && col < ob_margin + NPROF_ACTIVE_W;
            let signal = if in_active {
                let (ax, ay) = (col - ob_margin, row - ob_margin);
                if ax < CHECKER_PATCH_DIM && ay < CHECKER_PATCH_DIM {
                    if (((ax / 2) + (ay / 2)) & 1) == 0 {
                        CHECKER_HI
                    } else {
                        CHECKER_LO
                    }
                } else {
                    #[expect(clippy::cast_precision_loss, reason = "320x240 fits in f32")]
                    let ramp_t = (ax as f32 / (NPROF_ACTIVE_W - 1) as f32) * RAMP_WEIGHT_X
                        + (ay as f32 / (NPROF_ACTIVE_H - 1) as f32) * RAMP_WEIGHT_Y;
                    RAMP_MIN_NORM * (RAMP_MAX_NORM / RAMP_MIN_NORM).powf(ramp_t)
                }
            } else {
                0.0
            };
            let std_dev = (true_a * signal.max(0.0) + true_b).sqrt();
            let raw_f = RAW_BLACK_F32 + (signal + std_dev * rng.next_gaussian()) * RAW_SPAN_F32;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "u16 ADC"
            )]
            {
                data[row * full_w + col] = raw_f.round().clamp(0.0, U16_FULL_F32) as u16;
            }
        }
    }
    dng_io::RawImage {
        make: "SyntheticCam".to_string(),
        model: "S75_3".to_string(),
        clean_make: "SyntheticCam".to_string(),
        clean_model: "S75_3".to_string(),
        width: full_w,
        height: full_h,
        cpp: 1,
        wb_coeffs: SYNTH_WB_COEFFS,
        whitelevels: [RAW_WHITE_U16; PHASE_SLOTS],
        blacklevels: [RAW_BLACK_U16, RAW_BLACK_U16, RAW_BLACK_U16, 0],
        xyz_to_cam: SYNTH_XYZ_TO_CAM,
        cfa: dng_io::RawCfa::new("RGGB"),
        crops: [ob_margin; PHASE_SLOTS],
        blackareas: Vec::new(),
        orientation: dng_io::RawOrientation::Normal,
        data: dng_io::RawImageData::Integer(data),
    }
}

fn scrub_dng_version_tag_to_vendor_tiff_cfa(mut bytes: Vec<u8>) -> Vec<u8> {
    let ifd0 = u32::from_le_bytes(
        bytes[TIFF_IFD0_OFFSET_POS..TIFF_IFD0_OFFSET_POS + 4]
            .try_into()
            .unwrap(),
    ) as usize;
    let count =
        u16::from_le_bytes(bytes[ifd0..ifd0 + TIFF_IFD_COUNT_BYTES].try_into().unwrap()) as usize;
    let mut scrubbed = false;
    for idx in 0..count {
        let pos = ifd0 + TIFF_IFD_COUNT_BYTES + idx * TIFF_IFD_ENTRY_BYTES;
        let tag = u16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap());
        if tag == DNG_VERSION_TAG {
            bytes[pos..pos + 2].copy_from_slice(&SCRUBBED_NON_DNG_TAG.to_le_bytes());
            scrubbed = true;
            break;
        }
    }
    assert!(
        scrubbed,
        "IFD0 must contain DNG_VERSION_TAG before scrubbing"
    );
    assert!(!dng_io::is_true_adobe_dng(&bytes));
    bytes
}

fn write_noisy_cfa_container(
    (width, height): (u32, u32),
    layout: RawCfaLayout,
    (true_a, true_b): (f32, f32),
    noise_profile: Option<&[f64]>,
    scrub_to_non_dng: bool,
) -> Vec<u8> {
    let (wu, hu) = (width as usize, height as usize);
    let mut rng = SplitMix64(SEED_NON_DNG_TIFF);
    let mut raw_le = Vec::with_capacity(wu * hu * BYTES_PER_U16);
    for row in 0..hu {
        for col in 0..wu {
            #[expect(clippy::cast_precision_loss, reason = "324x240 fits in f32")]
            let ramp_t = (col as f32 / (wu - 1) as f32) * RAMP_WEIGHT_X
                + (row as f32 / (hu - 1) as f32) * RAMP_WEIGHT_Y;
            let post_wb = RAMP_MIN_NORM * (RAMP_MAX_NORM / RAMP_MIN_NORM).powf(ramp_t);
            let (yu, xu) = (u32::try_from(row).unwrap(), u32::try_from(col).unwrap());
            let ch_wb = match layout.color_at(yu, xu) {
                CfaColor::Red => DAYLIGHT_WB_GAINS[0],
                CfaColor::Green => DAYLIGHT_WB_GAINS[1],
                CfaColor::Blue => DAYLIGHT_WB_GAINS[2],
            };
            let pre_wb = post_wb / ch_wb;
            let std_dev = (true_a * pre_wb + true_b).sqrt();
            let raw_f = RAW_BLACK_F32 + (pre_wb + std_dev * rng.next_gaussian()) * RAW_SPAN_F32;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped u16"
            )]
            let code = raw_f.round().clamp(0.0, U16_FULL_F32) as u16;
            raw_le.extend_from_slice(&code.to_le_bytes());
        }
    }
    let meta = daylight_dng_metadata(
        layout.as_bayer().unwrap_or(BayerCfa::Rggb),
        Some(NPROF_EXIF_ISO_U16),
    );
    let optical = SensorDngOpticalCalibration {
        noise_profile,
        ..SensorDngOpticalCalibration::default()
    };
    let spec = DngProfileAndCfaSpec {
        cfa_layout: Some(layout),
        profile_tables: None,
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize { width, height },
        &meta,
        PostRawExposureMetadata::default(),
        optical,
        spec,
    )
    .expect("write noisy CFA container");
    if scrub_to_non_dng {
        scrub_dng_version_tag_to_vendor_tiff_cfa(out)
    } else {
        out
    }
}

fn assert_wb_scaled_noise_ratios(
    nm: DngNoiseModel,
    wb: [f32; RGB_CHANNELS],
    per_channel_ob_read: bool,
) {
    let shot_red_ratio = nm.noise_a_rgb[0] / nm.noise_a_rgb[1];
    let shot_blue_ratio = nm.noise_a_rgb[2] / nm.noise_a_rgb[1];
    let read_red_ratio = nm.noise_b_rgb[0] / nm.noise_b_rgb[1];
    let read_blue_ratio = nm.noise_b_rgb[2] / nm.noise_b_rgb[1];
    let expected_read_red = (wb[0] * wb[0]) / (wb[1] * wb[1]);
    let expected_read_blue = (wb[2] * wb[2]) / (wb[1] * wb[1]);
    assert!(
        (shot_red_ratio - wb[0] / wb[1]).abs() <= WB_RATIO_TOL
            && (shot_blue_ratio - wb[2] / wb[1]).abs() <= WB_RATIO_TOL,
        "shot noise_a_rgb not WB-scaled: {:?}",
        nm.noise_a_rgb
    );
    let read_ok = if per_channel_ob_read {
        (read_red_ratio - expected_read_red).abs() <= WB_OB_READ_REL_TOL * expected_read_red
            && (read_blue_ratio - expected_read_blue).abs()
                <= WB_OB_READ_REL_TOL * expected_read_blue
    } else {
        (read_red_ratio - expected_read_red).abs() <= WB_RATIO_TOL
            && (read_blue_ratio - expected_read_blue).abs() <= WB_RATIO_TOL
    };
    assert!(
        read_ok,
        "read noise_b_rgb not WB^2-scaled: {:?}",
        nm.noise_b_rgb
    );
}

fn verify_synthetic_non_dng_exif_iso_and_explicit_0xc761_authority() {
    let nominal = DngNoiseModel::from_iso(NPROF_TEST_ISO);
    let nominal_wb = nominal.with_wb_gains(DAYLIGHT_WB_GAINS);
    let noisy_4x = (
        NON_DNG_4X_NOISE_MULT * nominal.noise_a,
        NON_DNG_4X_NOISE_MULT * nominal.noise_b,
    );
    let bayer_dims = (
        u32::try_from(NPROF_ACTIVE_W).unwrap(),
        u32::try_from(NPROF_ACTIVE_H).unwrap(),
    );
    let bayer_non_dng = write_noisy_cfa_container(
        bayer_dims,
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        noisy_4x,
        None,
        true,
    );
    assert!(dng_io::extract_explicit_dng_noise_profile_model(&bayer_non_dng).is_none());
    assert!(dng_io::extract_optional_dng_noise_model(&bayer_non_dng).is_some());
    assert_eq!(
        dng_io::extract_dng_noise_and_iso(&bayer_non_dng),
        (None, Some(NPROF_TEST_ISO))
    );

    let mosaic = decode_and_normalize_mosaic(&bayer_non_dng).expect("decode non-DNG Bayer TIFF");
    let mosaic_nm = mosaic.dng_noise.expect("empirical mosaic noise");
    assert!(
        mosaic_nm.noise_a > MIN_NON_DNG_EMPIRICAL_OVER_NOMINAL * nominal_wb.noise_a
            && mosaic_nm.noise_b > MIN_NON_DNG_EMPIRICAL_OVER_NOMINAL * nominal_wb.noise_b,
        "EXIF-ISO non-DNG short-circuited to nominal: {mosaic_nm:?} vs {nominal_wb:?}"
    );
    assert_wb_scaled_noise_ratios(mosaic_nm, DAYLIGHT_WB_GAINS, false);

    let recipe = FilmRecipe {
        film_stock: Some(FilmStockId::Standard),
        denoise_luma: DENOISE_STRENGTH_STRONG,
        denoise_chroma: DENOISE_STRENGTH_STRONG,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let prev_bayer = decode_raw_preview_plane(&bayer_non_dng, &recipe, CORPUS_PREVIEW_EDGE)
        .expect("non-DNG Bayer preview");
    let prev_nm = prev_bayer.dng_noise.expect("preview empirical noise");
    assert!(prev_nm.noise_a > MIN_NON_DNG_EMPIRICAL_OVER_NOMINAL * nominal_wb.noise_a);
    assert_wb_scaled_noise_ratios(prev_nm, DAYLIGHT_WB_GAINS, false);
    assert_loupe_center_preserves_full_res_parity(&bayer_non_dng, &recipe);

    let xtrans_non_dng = write_noisy_cfa_container(
        (NPROF_XTRANS_W, NPROF_XTRANS_H),
        RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT),
        noisy_4x,
        None,
        true,
    );
    let prev_xtrans = decode_raw_preview_plane(&xtrans_non_dng, &recipe, CORPUS_PREVIEW_EDGE)
        .expect("non-DNG X-Trans preview");
    let xtrans_nm = prev_xtrans.dng_noise.expect("X-Trans empirical noise");
    assert!(xtrans_nm.noise_a > MIN_NON_DNG_EMPIRICAL_OVER_NOMINAL * nominal_wb.noise_a);
    assert_wb_scaled_noise_ratios(xtrans_nm, DAYLIGHT_WB_GAINS, false);

    let explicit_4x_dng = write_noisy_cfa_container(
        bayer_dims,
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        noisy_4x,
        Some(&[EXPLICIT_TAG_A, EXPLICIT_TAG_B]),
        false,
    );
    let explicit_only = dng_io::extract_explicit_dng_noise_profile_model(&explicit_4x_dng)
        .expect("explicit 0xC761 model");
    let prev_explicit = decode_raw_preview_plane(&explicit_4x_dng, &recipe, CORPUS_PREVIEW_EDGE)
        .expect("explicit 0xC761 preview");
    let dec_nm = prev_explicit.dng_noise.expect("explicit dng_noise");
    #[expect(
        clippy::cast_possible_truncation,
        reason = "f64 test constant fits in f32"
    )]
    let (exp_a, exp_b) = (EXPLICIT_TAG_A as f32, EXPLICIT_TAG_B as f32);
    assert!(
        (dec_nm.noise_a - exp_a).abs() < EXPLICIT_TAG_TOL
            && (dec_nm.noise_b - exp_b).abs() < EXPLICIT_TAG_TOL
            && (dec_nm.noise_a_rgb[0] - explicit_only.noise_a_rgb[0]).abs() < EXPLICIT_TAG_TOL,
        "0xC761 must remain authoritative over 4x sensor noise: {dec_nm:?}"
    );
}

fn assert_loupe_center_preserves_full_res_parity(raw_bytes: &[u8], recipe: &FilmRecipe) {
    let roi = render_dng_full_res_roi_crop_bmp(
        raw_bytes.to_vec(),
        recipe.clone(),
        Some(FilmStockId::Standard),
        LOUPE_CENTER_NORM,
        LOUPE_CENTER_NORM,
        LOUPE_ROI_EDGE,
        LOUPE_ROI_EDGE,
    )
    .expect("loupe ROI on non-DNG");
    let roi_rgb = decode_upright_rgb_from_encoded_bytes(&roi.bmp_bytes).expect("decode BMP");
    let full = develop_raw_or_fallback(
        raw_bytes,
        recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("full-res non-DNG develop");
    let (rw, rh) = (roi.width as usize, roi.height as usize);
    let (fw, fh) = (full.graded.width as usize, full.graded.height as usize);
    let (x0, y0) = ((fw - rw) / 2, (fh - rh) / 2);
    let mut max_diff = 0_u8;
    for ry in LOUPE_BORDER_SKIP..(rh - LOUPE_BORDER_SKIP) {
        for rx in LOUPE_BORDER_SKIP..(rw - LOUPE_BORDER_SKIP) {
            let r_base = (ry * rw + rx) * RGB_CHANNELS;
            let f_base = ((y0 + ry) * fw + (x0 + rx)) * RGB_CHANNELS;
            for ch in 0..RGB_CHANNELS {
                max_diff = max_diff
                    .max(roi_rgb.pixels[r_base + ch].abs_diff(full.graded.pixels[f_base + ch]));
            }
        }
    }
    assert!(
        max_diff <= MAX_LOUPE_VS_FULL_LSB,
        "non-DNG loupe vs full-res noise model mismatch: max_diff={max_diff}"
    );
}

fn verify_real_corpus_empirical_vs_explicit_noise() {
    let corpus_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../captures/raw_corpus");
    if !corpus_dir.is_dir() {
        return;
    }
    let recipe = FilmRecipe::default();
    let mut verified_exif_iso_non_dng = 0_usize;
    for rel_non_dng in [
        "canon_eos_6d.cr2",
        "playraw_birthday_lowlight.nef",
        "sony_a7s.arw",
        "playraw_sunset_portrait_rw2.rw2",
    ] {
        let path = corpus_dir.join(rel_non_dng);
        if !path.is_file() {
            continue;
        }
        let bytes = fs::read(&path).expect("read non-DNG corpus file");
        assert!(
            dng_io::extract_explicit_dng_noise_profile_model(&bytes).is_none(),
            "{rel_non_dng} must not carry explicit 0xC761"
        );
        let (_, exif_iso) = dng_io::extract_dng_noise_and_iso(&bytes);
        let dec = decode_raw_preview_plane(&bytes, &recipe, CORPUS_PREVIEW_EDGE)
            .expect("decode non-DNG corpus preview");
        let nm = dec.dng_noise.expect("empirical noise model populated");
        assert!(nm.noise_a.is_finite() && nm.noise_a > 0.0 && nm.noise_b > 0.0);
        if let Some(iso) = exif_iso {
            verified_exif_iso_non_dng += 1;
            let raw_mosaic =
                decode_and_normalize_mosaic(&bytes).expect("decode non-DNG corpus full mosaic");
            let mosaic_nm = raw_mosaic
                .dng_noise
                .expect("non-DNG corpus mosaic empirical noise");
            let wb = raw_mosaic
                .scene_linear
                .as_ref()
                .map_or([1.0; RGB_CHANNELS], |sl| sl.calibration.wb_gains);
            let nominal_wb = DngNoiseModel::from_iso(iso).with_wb_gains(wb);
            let rel_diff_a = (mosaic_nm.noise_a - nominal_wb.noise_a).abs() / nominal_wb.noise_a;
            let rel_diff_b = (mosaic_nm.noise_b - nominal_wb.noise_b).abs() / nominal_wb.noise_b;
            assert!(
                rel_diff_a > MIN_CORPUS_EMPIRICAL_VS_NOMINAL_REL_DIFF
                    || rel_diff_b > MIN_CORPUS_EMPIRICAL_VS_NOMINAL_REL_DIFF,
                "{rel_non_dng} (ISO {iso}) short-circuited to nominal from_iso: {mosaic_nm:?} vs {nominal_wb:?}"
            );
        }
    }
    assert!(
        verified_exif_iso_non_dng > 0,
        "corpus must include at least one .cr2/.nef/.arw with EXIF ISO and no 0xC761"
    );
    let pixel_dng = corpus_dir.join("google_pixel_7_pro.dng");
    if pixel_dng.is_file() {
        let bytes = fs::read(&pixel_dng).expect("read google_pixel_7_pro.dng");
        let explicit = dng_io::extract_explicit_dng_noise_profile_model(&bytes)
            .expect("google_pixel_7_pro.dng carries explicit 0xC761 NoiseProfile");
        let dec = decode_raw_preview_plane(&bytes, &recipe, CORPUS_PREVIEW_EDGE)
            .expect("decode google_pixel_7_pro.dng preview");
        let nm = dec.dng_noise.expect("explicit noise model preserved");
        assert!(nm.noise_a > 0.0 && nm.iso == explicit.iso);
    }
}

#[test]
fn s75_3_empirical_optical_black_and_intra_quad_noise_estimation_and_real_corpus() {
    let nominal = DngNoiseModel::from_iso(NPROF_TEST_ISO);
    let low_true = (
        LOW_SENSOR_A_MULT * nominal.noise_a,
        LOW_SENSOR_B_MULT * nominal.noise_b,
    );
    let high_true = (
        HIGH_SENSOR_A_MULT * nominal.noise_a,
        HIGH_SENSOR_B_MULT * nominal.noise_b,
    );

    let img_low_ob = build_synthetic_rawloader_image(low_true, NPROF_OB_MARGIN, SEED_LOW_OB);
    let est_low = {
        let dng_io::RawImageData::Integer(ref samples) = img_low_ob.data else {
            panic!("expected integer raw samples");
        };
        let (shot_rgb, read_rgb) = DngNoiseModel::estimate_unclamped_bayer_u16_rgb(
            samples,
            (img_low_ob.width, img_low_ob.height),
            img_low_ob.crops,
            BayerCfa::Rggb,
            (
                img_low_ob.blacklevels.map(f32::from),
                img_low_ob.whitelevels.map(f32::from),
            ),
        )
        .expect("low OB empirical RGB noise");
        DngNoiseModel::from_empirical_rgb_and_iso(shot_rgb, read_rgb, NPROF_TEST_ISO)
    };

    let img_high_ob = build_synthetic_rawloader_image(high_true, NPROF_OB_MARGIN, SEED_HIGH_OB);
    let mosaic_high = normalized_mosaic(img_high_ob).expect("normalized_mosaic pre-crop noise");
    let sl_high = mosaic_high
        .scene_linear
        .as_ref()
        .expect("scene_linear payload");
    let est_high =
        sl_high.resolve_empirical_noise_model(mosaic_high.size, mosaic_high.cfa, NPROF_TEST_ISO);
    assert_wb_scaled_noise_ratios(est_high, DAYLIGHT_WB_GAINS, true);

    let mut img_high_no_ob = build_synthetic_rawloader_image(high_true, 0, SEED_HIGH_NO_OB);
    let mut empty_ops = DngOpcodeLists::default();
    crop_raw_image_to_active_area(&mut img_high_no_ob, &mut empty_ops);
    let est_no_ob = {
        let dng_io::RawImageData::Integer(ref samples) = img_high_no_ob.data else {
            panic!("expected integer raw samples");
        };
        let (shot_rgb, read_rgb) = DngNoiseModel::estimate_unclamped_bayer_u16_rgb(
            samples,
            (img_high_no_ob.width, img_high_no_ob.height),
            img_high_no_ob.crops,
            BayerCfa::Rggb,
            (
                img_high_no_ob.blacklevels.map(f32::from),
                img_high_no_ob.whitelevels.map(f32::from),
            ),
        )
        .expect("no OB empirical RGB noise");
        DngNoiseModel::from_empirical_rgb_and_iso(shot_rgb, read_rgb, NPROF_TEST_ISO)
    };

    for (label, est, truth) in [
        ("low_with_OB", est_low, low_true),
        ("high_with_OB_pipeline", est_high, high_true),
        ("high_no_OB", est_no_ob, high_true),
    ] {
        let err_a = (est.noise_a - truth.0).abs() / truth.0;
        let err_b = (est.noise_b - truth.1).abs() / truth.1;
        assert!(
            err_a <= MAX_EMPIRICAL_REL_ERR && err_b <= MAX_EMPIRICAL_REL_ERR,
            "{label}: got ({}, {}) vs {truth:?} (err_a={err_a:.2}, err_b={err_b:.2})",
            est.noise_a,
            est.noise_b
        );
    }

    let (ratio_a, ratio_b) = (
        est_high.noise_a / est_low.noise_a,
        est_high.noise_b / est_low.noise_b,
    );
    assert!(
        (MIN_HIGH_OVER_LOW_RATIO..=MAX_HIGH_OVER_LOW_RATIO).contains(&ratio_a)
            && (MIN_HIGH_OVER_LOW_RATIO..=MAX_HIGH_OVER_LOW_RATIO).contains(&ratio_b),
        "expected ~4x regime separation: ratio_a={ratio_a:.2}, ratio_b={ratio_b:.2}"
    );

    verify_synthetic_non_dng_exif_iso_and_explicit_0xc761_authority();
    verify_real_corpus_empirical_vs_explicit_noise();
}
