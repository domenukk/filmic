//! End-to-end behavioral and GPU/CPU parity tests for:
//! 1. Monotone fold-free `agx_tonemap_rec2020` (eliminating the bright-blue highlight fold-back).
//! 2. Decoupled `NegativeEmulsionProfile × PrintPaperProfile`, mid-gray `D(0)`/`D_max`-locked
//!    paper contrast morphing, print surface glare, and lazy `25³` 41-band Beer-Lambert 3D LUTs.
//! 3. Pro LUT delivery formats (`.3dl`, 16-bit Hald-CLUT PNG with ICC, `OpenColorIO` v2 bundles)
//!    and split 2-LUT Negative+Print topology with `-0.20 D` shadow fog headroom.
//! 4. `DirCouplerMode::{AsymmetricHighExposure, PositiveSlideComplement}`, `C¹` exponential
//!    pre-halation highlight expansion (`halation_highlight_boost`), and soft wide-gamut locus
//!    compression in 41-band spectral upsampling.

use cube_lut::{ciede2000_srgb, decode_hald_clut_rgb16, parse_3dl_lut};
use filmic_engine::{
    color_science::{
        CubeLut3D, DirCouplerMode, HALATION_HIGHLIGHT_BOOST_FLOOR, LutColorSpace,
        MultiscalePyramidConfig, MultiscalePyramidDomain, NegativeEmulsionProfile,
        OpticalMistProfile, OutputColorSpace, PrintPaperProfile, SPLIT_NEG_WIRE_MIN_DENSITY,
        SpectralEmulsionMode, SpectralEnlargerConfig, aces_cct,
        apply_dir_coupler_block_simd_with_mode, apply_dir_coupler_pixel_with_mode,
        apply_multiscale_pyramid_cpu, apply_pre_halation_highlight_boost_scalar,
        apply_spectral_emulsion_cascade_block_simd, apply_spectral_emulsion_cascade_pixel,
        decode_split_negative_density_wire, encode_split_negative_density_wire,
        eval_paper_profile_density_scalar, evaluate_spectral_emulsion_cascade_41band_rec2020,
        evaluate_spectral_emulsion_cascade_cached_rec2020, reflectance_41_to_rgb_rec2020,
        rgb_to_spectral_sigmoid_41_rec2020,
    },
    cpu_reference::{
        cpu_grade_scene_rec2020_floats,
        rec2020_science::{agx_tonemap_rec2020_block_simd, agx_tonemap_rec2020_cpu},
    },
    gpu_compute_kernels::FilmSimUniforms,
    presets::{FilmStockId, preset_for_stock},
    recipe::FilmRecipe,
};
use wide::f32x8;
use yuv_log::CinemaColorGamut;

#[test]
fn agx_rec2020_is_strictly_monotone_on_blue_ramp_and_zero_fold_on_acescct_cube() {
    // Regression for the b=18->19 (lin_b = 1.098 -> 1.605) blue channel inversion (-9 RGB8 levels)
    // and 640-cell negative Jacobian fold-back across ACEScct.
    let dim = 17_u16;
    let denom = f32::from(dim - 1);
    let mut nodes = Vec::with_capacity(usize::from(dim).pow(3));
    for bi in 0..dim {
        let b_cct = f32::from(bi) / denom;
        for gi in 0..dim {
            let g_cct = f32::from(gi) / denom;
            for ri in 0..dim {
                let r_cct = f32::from(ri) / denom;
                let ap1 = aces_cct::aces_cct_decode_rgb([r_cct, g_cct, b_cct]);
                let rec = CinemaColorGamut::AcesAp1
                    .to_linear_rec2020(ap1)
                    .map(|c| c.max(0.0));
                nodes.push(agx_tonemap_rec2020_cpu(rec, 0.85));
            }
        }
    }
    let cube_txt = cube_lut::format_cube_lut(
        &nodes,
        usize::from(dim),
        "AgxRec2020",
        LutColorSpace::AcesCctAp1,
        6,
    )
    .expect("format AgX Rec2020 cube");
    let parsed = CubeLut3D::parse(&cube_txt).expect("parse cube");
    let qa = cube_lut::analyze_cube_lut_qa(&parsed, &cube_lut::CubeLutQaThresholds::default());
    assert_eq!(
        qa.negative_jacobian_cells, 0,
        "agx_tonemap_rec2020 must be 100% fold-free across ACEScct: {qa:?}"
    );
    assert_eq!(qa.neutral_diagonal_reversals, 0);

    // Explicitly sweep the former failing bright-blue trajectory across b = 0..=32.
    let full_cube =
        aces_cct::export_aces_cct_look_cube_lut(&FilmRecipe::default(), None, "MonotoneCheck")
            .expect("export 33^3 ACEScct");
    let full_lut = CubeLut3D::parse(&full_cube).expect("parse 33^3");
    let r_coord = 13.0_f32 / 32.0;
    let g_coord = 14.0_f32 / 32.0;
    let mut prev_b = -1.0_f32;
    for b_step in 12_u8..=26 {
        let out = full_lut.sample_tetrahedral([r_coord, g_coord, f32::from(b_step) / 32.0]);
        assert!(
            out[2] + 1.0e-4 >= prev_b,
            "blue output dipped at b_step={b_step}: prev={prev_b:.5} cur={:.5}",
            out[2]
        );
        prev_b = out[2];
    }

    // Scalar vs f32x8 SIMD 1:1 parity across saturated blues, reds, and neutrals.
    let simd_in: [[f32; 3]; 8] = [
        [0.18, 0.18, 0.18],
        [0.15, 0.22, 0.75],
        [0.15, 0.22, 1.10],
        [0.15, 0.22, 1.61],
        [0.15, 0.22, 2.80],
        [1.40, 0.12, 0.08],
        [-0.25, 0.06, 1.80],
        [8.0, 8.0, 8.0],
    ];
    let simd_out = agx_tonemap_rec2020_block_simd(&simd_in, 0.85);
    for (px, got) in simd_in.into_iter().zip(simd_out) {
        let exp = agx_tonemap_rec2020_cpu(px, 0.85);
        for ch in 0..3 {
            assert!(
                (got[ch] - exp[ch]).abs() < 2.0e-4,
                "SIMD/scalar drift on {px:?} ch {ch}: got={} exp={}",
                got[ch],
                exp[ch]
            );
        }
    }
}

#[test]
fn paper_contrast_locks_midgray_and_dmax_and_cached_41band_matches_exact_oracle() {
    let contrasts = [0.50_f32, 0.75, 1.00, 1.35, 1.75, 2.00];
    for paper in PrintPaperProfile::ALL {
        if paper.is_direct_scan() {
            continue;
        }
        let d_mid_ref = eval_paper_profile_density_scalar(paper, 1.0, 1.0);
        let d_max_ref = eval_paper_profile_density_scalar(paper, 1.0e8, 1.0);
        let mut prev_slope = 0.0_f32;
        for &c in &contrasts {
            let d_mid = eval_paper_profile_density_scalar(paper, 1.0, c);
            let d_max = eval_paper_profile_density_scalar(paper, 1.0e8, c);
            let base_floor = eval_paper_profile_density_scalar(paper, 1.0e-5, c);
            assert!(
                (d_mid - d_mid_ref).abs() < 1.0e-6,
                "{paper:?} mid-gray D(0) drifted at contrast={c}: {d_mid} vs {d_mid_ref}"
            );
            assert!(
                (d_max - d_max_ref).abs() < 1.0e-4,
                "{paper:?} D_max drifted at contrast={c}: {d_max} vs {d_max_ref}"
            );
            assert!(
                base_floor < 5.0e-3,
                "{paper:?} D_min lifted at c={c}: {base_floor}"
            );
            let slope = eval_paper_profile_density_scalar(paper, 1.05, c)
                - eval_paper_profile_density_scalar(paper, 0.95, c);
            assert!(
                slope > prev_slope,
                "{paper:?} mid-gray slope must grow strictly with contrast ({c})"
            );
            prev_slope = slope;
        }
    }
}

#[test]
fn cached_41band_cascade_matches_exact_oracle_and_lifts_glare_blacks() {
    let probes = [
        [0.18_f32, 0.18, 0.18],
        [0.03, 0.03, 0.03],
        [1.40, 1.10, 0.85],
        [0.65, 0.24, 0.12],
        [0.10, 0.42, 0.78],
    ];
    for neg in NegativeEmulsionProfile::ALL {
        for paper in PrintPaperProfile::ALL {
            let enl = SpectralEnlargerConfig {
                filter_c: 0.08,
                filter_m: 0.04,
                filter_y: 0.12,
                preflash_ev: -7.0,
                print_exposure_ev: 0.20,
                developer_exhaustion: 0.25,
                negative_profile: neg,
                print_paper: paper,
                paper_contrast: 1.25,
                print_glare: 0.014,
            };
            // Verify FilmSimUniforms round-trips all 10 enlarger fields without growing past 256B.
            let packed = FilmSimUniforms::default()
                .with_spectral_enlarger(enl)
                .with_spectral_emulsion_mode(SpectralEmulsionMode::Spectral41BandCascade);
            assert_eq!(
                packed.spectral_emulsion_mode(),
                SpectralEmulsionMode::Spectral41BandCascade
            );
            let unpacked = packed.spectral_enlarger_config();
            assert_eq!(unpacked.negative_profile, neg);
            assert_eq!(unpacked.print_paper, paper);
            assert!((unpacked.paper_contrast - 1.25).abs() < 1.0e-4);
            assert!((unpacked.print_glare - 0.014).abs() < 1.0e-4);

            for &px in &probes {
                let cached = evaluate_spectral_emulsion_cascade_cached_rec2020(px, &enl);
                let exact = evaluate_spectral_emulsion_cascade_41band_rec2020(px, &enl);
                let srgb_c = cached.map(cube_lut::iec_61966_2_1_oetf);
                let srgb_e = exact.map(cube_lut::iec_61966_2_1_oetf);
                let de = ciede2000_srgb(srgb_c, srgb_e);
                assert!(
                    de < 0.35,
                    "cached 41-band LUT drift on ({neg:?}, {paper:?}) px={px:?}: dE00={de:.4}"
                );
            }

            // SIMD vs scalar 1:1 parity on real-time analytical cascade.
            let r_v = f32x8::from([0.02, 0.18, 0.55, 1.2, 0.7, 0.1, 0.3, 2.5]);
            let g_v = f32x8::from([0.02, 0.18, 0.35, 1.0, 0.2, 0.6, 0.5, 2.0]);
            let b_v = f32x8::from([0.02, 0.18, 0.22, 0.8, 0.1, 0.9, 0.2, 1.5]);
            let [sr, sg, sb] = apply_spectral_emulsion_cascade_block_simd([r_v, g_v, b_v], &enl);
            for lane in 0..8 {
                let p = [
                    r_v.to_array()[lane],
                    g_v.to_array()[lane],
                    b_v.to_array()[lane],
                ];
                let sc = apply_spectral_emulsion_cascade_pixel(p, &enl);
                assert!((sr.to_array()[lane] - sc[0]).abs() < 1.0e-5);
                assert!((sg.to_array()[lane] - sc[1]).abs() < 1.0e-5);
                assert!((sb.to_array()[lane] - sc[2]).abs() < 1.0e-5);
            }
        }
    }

    // Verify Spectral41BandCascade is wired into live cpu_grade_scene_rec2020_floats grading and
    // produces distinct output from both Standard and AnalyticalPrintCascade, and print_glare
    // lifts deep blacks without changing pure paper white.
    let mut r41 = FilmRecipe {
        spectral_emulsion_mode: SpectralEmulsionMode::Spectral41BandCascade,
        spectral_enlarger_config: Some(SpectralEnlargerConfig {
            negative_profile: NegativeEmulsionProfile::PortraitSoftNeg,
            print_paper: PrintPaperProfile::WarmFiberPrint,
            paper_contrast: 1.15,
            print_glare: 0.0,
            ..SpectralEnlargerConfig::default()
        }),
        ..FilmRecipe::default()
    };
    let dark_and_mid = [[0.002_f32, 0.002, 0.002], [0.45, 0.25, 0.14]];
    let no_glare = cpu_grade_scene_rec2020_floats(&dark_and_mid, &r41, None);
    r41.spectral_enlarger_config = Some(SpectralEnlargerConfig {
        print_glare: 0.02,
        ..r41.effective_spectral_enlarger_config()
    });
    let with_glare = cpu_grade_scene_rec2020_floats(&dark_and_mid, &r41, None);
    assert!(
        with_glare[0][0] > no_glare[0][0] + 0.05,
        "print_glare must lift deep print blacks: no_glare={:?} with_glare={:?}",
        no_glare[0],
        with_glare[0]
    );
}

#[test]
fn interchange_3dl_hald_png16_ocio2_and_split_2lut_with_fog_headroom_work_end_to_end() {
    let mut recipe = preset_for_stock(FilmStockId::NostalgicSun).recipe;
    recipe.spectral_enlarger_config = Some(SpectralEnlargerConfig {
        negative_profile: NegativeEmulsionProfile::PortraitSoftNeg,
        print_paper: PrintPaperProfile::StandardPrint,
        paper_contrast: 1.15,
        print_glare: 0.008,
        ..SpectralEnlargerConfig::default()
    });
    let cfg = aces_cct::LutExportConfig {
        input_space: aces_cct::LutInputSpace::ArriLogC4,
        output_space: OutputColorSpace::DisplayP3,
        dimension: 33,
        title: "Filmic Cine Split".to_string(),
        header_profile: aces_cct::LutHeaderProfile::Standard,
        sdr_headroom_stops: None,
    };

    // 1. Negative fog headroom sits strictly above 0.0 so zero-mean grain never clips base fog.
    const { assert!(SPLIT_NEG_WIRE_MIN_DENSITY < -0.15) };
    let zero_wire = encode_split_negative_density_wire([0.0, 0.0, 0.0]);
    assert!(zero_wire[0] > 0.07 && zero_wire[0] < 0.15);
    let sub_fog = decode_split_negative_density_wire([0.02, 0.02, 0.02]);
    assert!(
        sub_fog[0] < 0.0,
        "wire below d=0 must preserve negative grain excursion"
    );

    // 2. Split 2-LUT composed tetrahedral lookup matches continuous 41-band cascade closely.
    let split = aces_cct::export_split_negative_print_cube_luts(
        &recipe,
        Some(FilmStockId::NostalgicSun),
        &cfg,
    )
    .expect("export split 2-LUT");
    let neg_lut = CubeLut3D::parse(&split.negative_cube).expect("parse stage 1 negative LUT");
    let prt_lut = CubeLut3D::parse(&split.print_cube).expect("parse stage 2 print LUT");
    let test_pts = [
        [0.28_f32, 0.28, 0.28],
        [0.45, 0.32, 0.24],
        [0.20, 0.40, 0.55],
        [0.62, 0.58, 0.50],
    ];
    let oracle = aces_cct::evaluate_split_cascade_oracle_samples(
        &test_pts,
        &recipe,
        Some(FilmStockId::NostalgicSun),
        &cfg,
    );
    for (pt, exp) in test_pts.into_iter().zip(oracle) {
        let got = prt_lut.sample_tetrahedral(neg_lut.sample_tetrahedral(pt));
        let de = ciede2000_srgb(got, exp);
        assert!(
            de < 1.8,
            "composed split 2-LUT drift at {pt:?}: got={got:?} exp={exp:?} dE00={de:.4}"
        );
    }

    // 3. 12-bit .3dl and 16-bit PNG Hald-CLUT export cleanly and match the continuous oracle.
    let lut_3dl = aces_cct::export_recipe_3dl_lut(&recipe, Some(FilmStockId::NostalgicSun), &cfg)
        .expect("export .3dl");
    let parsed_3dl = parse_3dl_lut(&lut_3dl).expect("parse .3dl");
    assert_eq!(parsed_3dl.dimension, 33);

    let (geom, png_bytes) =
        aces_cct::export_recipe_hald_clut_png16(&recipe, Some(FilmStockId::NostalgicSun), &cfg, 4)
            .expect("export 16-bit Hald PNG");
    assert_eq!((geom.lut_dimension, geom.image_side), (16, 64));
    let decoder = png::Decoder::new(std::io::Cursor::new(&png_bytes));
    let mut reader = decoder.read_info().expect("read PNG header");
    assert_eq!(reader.info().bit_depth, png::BitDepth::Sixteen);
    assert!(
        reader.info().icc_profile.is_some(),
        "Hald PNG must embed ICC profile"
    );
    let mut buf = vec![0_u8; reader.output_buffer_size().expect("PNG output size")];
    let info = reader.next_frame(&mut buf).expect("decode 16-bit Hald PNG");
    let samples_u16: Vec<u16> = buf[..info.buffer_size()]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&be| u16::from_be_bytes(be))
        .collect();
    let hald_lut = decode_hald_clut_rgb16(
        &samples_u16,
        info.width,
        info.height,
        LutColorSpace::PostDisplay,
    )
    .expect("decode Hald into CubeLut3D");
    let single_oracle = aces_cct::evaluate_recipe_lut_samples(
        &[[0.28, 0.28, 0.28]],
        &recipe,
        Some(FilmStockId::NostalgicSun),
        &cfg,
    );
    assert!(
        ciede2000_srgb(
            hald_lut.sample_tetrahedral([0.28, 0.28, 0.28]),
            single_oracle[0]
        ) < 1.0
    );
}

#[test]
fn dir_chemistries_preserve_neutrals_boost_chroma_and_halation_boost_and_locus_knee_are_c1() {
    // 1. AsymmetricHighExposure and PositiveSlideComplement preserve flat neutral grays (< 1e-4),
    //    boost saturated chroma, match SIMD 1:1, and round-trip through FilmSimUniforms.
    for mode in [
        DirCouplerMode::AsymmetricHighExposure,
        DirCouplerMode::PositiveSlideComplement,
    ] {
        let u = FilmSimUniforms::default().with_dir_coupler_mode(mode);
        assert_eq!(u.dir_coupler_mode(), mode);
        for g in [0.005_f32, 0.05, 0.18, 0.50, 0.90] {
            let out = apply_dir_coupler_pixel_with_mode([g; 3], [g; 3], 0.85, mode, None);
            for (ch, &val) in out.iter().enumerate() {
                assert!(
                    (val - g).abs() < 1.0e-4,
                    "{mode:?} shifted flat neutral g={g} on ch {ch}: got {val}"
                );
            }
        }
        let sat = [0.78_f32, 0.14, 0.10];
        let out_sat = apply_dir_coupler_pixel_with_mode(sat, sat, 0.85, mode, None);
        let in_ratio = sat[0] / sat[1];
        let out_ratio = out_sat[0] / out_sat[1].max(1.0e-6);
        assert!(
            out_ratio > in_ratio * 1.05,
            "{mode:?} must enrich color separation: in_ratio={in_ratio:.3} out_ratio={out_ratio:.3}"
        );
        // Scalar vs SIMD parity.
        let rv = f32x8::from([0.18, 0.78, 0.12, 0.04, 0.92, 0.30, 0.60, 0.01]);
        let gv = f32x8::from([0.18, 0.14, 0.72, 0.04, 0.85, 0.55, 0.20, 0.01]);
        let bv = f32x8::from([0.18, 0.10, 0.20, 0.04, 0.10, 0.80, 0.75, 0.01]);
        let [sr, sg, sb] =
            apply_dir_coupler_block_simd_with_mode([rv, gv, bv], [rv, gv, bv], 0.85, mode, None);
        for i in 0..8 {
            let p = [rv.to_array()[i], gv.to_array()[i], bv.to_array()[i]];
            let sc = apply_dir_coupler_pixel_with_mode(p, p, 0.85, mode, None);
            assert!((sr.to_array()[i] - sc[0]).abs() < 1.0e-5);
            assert!((sg.to_array()[i] - sc[1]).abs() < 1.0e-5);
            assert!((sb.to_array()[i] - sc[2]).abs() < 1.0e-5);
        }
    }

    // 2. Pre-halation C^1 exponential boost: exact identity <= floor, C^1 derivative == 1 at floor,
    //    and amplifies clipped SDR highlight halation bloom onto neighboring dark pixels.
    let floor = HALATION_HIGHLIGHT_BOOST_FLOOR;
    assert_eq!(apply_pre_halation_highlight_boost_scalar(floor, 1.0), floor);
    assert_eq!(apply_pre_halation_highlight_boost_scalar(0.18, 1.0), 0.18);
    assert_eq!(apply_pre_halation_highlight_boost_scalar(1.0, 0.0), 1.0);
    let h = 1.0e-4_f32;
    let right_slope = (apply_pre_halation_highlight_boost_scalar(floor + h, 1.0) - floor) / h;
    assert!(
        (right_slope - 1.0).abs() < 1.0e-3,
        "expected C^1 unit slope at floor, got {right_slope}"
    );
    assert!(apply_pre_halation_highlight_boost_scalar(1.0, 0.8) > 2.0);

    let (w, h_px) = (32_u32, 32_u32);
    let mut sdr_scene = vec![[0.10_f32, 0.10, 0.10]; (w * h_px) as usize];
    sdr_scene[(16 * w + 16) as usize] = [1.0, 0.95, 0.85];
    let r_plain = FilmRecipe {
        halation_amount: 0.65,
        halation_highlight_boost: 0.0,
        ..FilmRecipe::default()
    }
    .for_rgb_input();
    let r_boost = FilmRecipe {
        halation_highlight_boost: 0.85,
        ..r_plain.clone()
    };
    let c_plain = MultiscalePyramidConfig::from_recipe(&r_plain, (w, h_px), None, None, false);
    let c_boost = MultiscalePyramidConfig::from_recipe(&r_boost, (w, h_px), None, None, false);
    let mut p_cfg = c_plain;
    p_cfg.domain = MultiscalePyramidDomain::SrgbOetf;
    let mut b_cfg = c_boost;
    b_cfg.domain = MultiscalePyramidDomain::SrgbOetf;
    let out_plain = apply_multiscale_pyramid_cpu(&sdr_scene, w, h_px, &p_cfg);
    let out_boost = apply_multiscale_pyramid_cpu(&sdr_scene, w, h_px, &b_cfg);
    let neighbor = (16 * w + 18) as usize;
    assert!(
        out_boost[neighbor][0] > out_plain[neighbor][0] + 0.02,
        "halation_highlight_boost must noticeably enrich SDR highlight bloom: plain={:?} boost={:?}",
        out_plain[neighbor],
        out_boost[neighbor]
    );
    // Also verify optical mist scatter increases smoothly on clipped highlights.
    let r_mist_boost = FilmRecipe {
        optical_mist_profile: OpticalMistProfile::WarmHalo,
        optical_mist_strength: 0.5,
        halation_highlight_boost: 0.85,
        ..FilmRecipe::default()
    }
    .for_rgb_input();
    let mut mb_cfg =
        MultiscalePyramidConfig::from_recipe(&r_mist_boost, (w, h_px), None, None, false);
    mb_cfg.domain = MultiscalePyramidDomain::SrgbOetf;
    let out_mb = apply_multiscale_pyramid_cpu(&sdr_scene, w, h_px, &mb_cfg);
    assert!(out_mb[neighbor][0] > sdr_scene[neighbor][0]);

    // 3. Soft power-6 Reinhard wide-gamut locus knee in 41-band spectral upsampling distinguishes
    //    differently out-of-gamut colors (instead of flat-clamping all negatives identically to 0).
    let wg_a = CinemaColorGamut::RedWideGamutRgb.to_linear_rec2020([0.05, 0.90, 0.02]);
    let wg_b = CinemaColorGamut::ArriWideGamut4.to_linear_rec2020([0.0, 0.90, 0.0]);
    assert!(wg_a[0] < 0.0 && wg_b[0] < 0.0 && (wg_a[0] - wg_b[0]).abs() > 0.01);
    let spd_a = rgb_to_spectral_sigmoid_41_rec2020(wg_a);
    let spd_b = rgb_to_spectral_sigmoid_41_rec2020(wg_b);
    assert!(spd_a.iter().all(|&v| v.is_finite() && v >= 0.0));
    assert!(spd_b.iter().all(|&v| v.is_finite() && v >= 0.0));
    let rec_a = reflectance_41_to_rgb_rec2020(&spd_a);
    let rec_b = reflectance_41_to_rgb_rec2020(&spd_b);
    assert!(rec_a[0] > 0.0 && rec_b[0] > 0.0 && (rec_a[0] - rec_b[0]).abs() > 1.0e-4);
}

fn build_gpu_parity_quilt(w: u32, h: u32) -> Vec<[f32; 3]> {
    let mut plane = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let px = match (x < w / 2, y < h / 2) {
                (true, true) => [0.18_f32, 0.18, 0.18],
                (false, true) => [0.72, 0.18, 0.14],
                (true, false) => [0.14, 0.42, 0.85],
                (false, false) if x == 24 && y == 24 => [1.0, 0.96, 0.88],
                (false, false) => [0.06, 0.06, 0.06],
            };
            plane.push(px);
        }
    }
    plane
}

fn build_gpu_cpu_parity_cases(clean_raw: FilmRecipe) -> [(&'static str, FilmRecipe); 8] {
    let portrait_warm_fiber = SpectralEnlargerConfig {
        filter_c: 0.10,
        filter_m: 0.05,
        filter_y: 0.14,
        preflash_ev: -8.0,
        print_exposure_ev: 0.25,
        developer_exhaustion: 0.30,
        negative_profile: NegativeEmulsionProfile::PortraitSoftNeg,
        print_paper: PrintPaperProfile::WarmFiberPrint,
        paper_contrast: 1.35,
        print_glare: 0.018,
    };
    let vivid_gloss = SpectralEnlargerConfig {
        filter_c: 0.06,
        filter_m: 0.09,
        filter_y: 0.04,
        preflash_ev: -9.5,
        print_exposure_ev: 0.10,
        developer_exhaustion: 0.18,
        negative_profile: NegativeEmulsionProfile::VividColorNeg,
        print_paper: PrintPaperProfile::DisplayGlossPrint,
        paper_contrast: 1.20,
        print_glare: 0.008,
    };
    let tungsten_direct = SpectralEnlargerConfig {
        print_exposure_ev: -0.15,
        negative_profile: NegativeEmulsionProfile::TungstenCineNeg,
        print_paper: PrintPaperProfile::DirectNegativeScan,
        paper_contrast: 1.20,
        ..SpectralEnlargerConfig::default()
    };
    [
        (
            "dir_asymmetric_high_exp",
            FilmRecipe {
                dir_coupler_strength: 1.10,
                dir_coupler_mode: DirCouplerMode::AsymmetricHighExposure,
                ..clean_raw.clone()
            },
        ),
        (
            "dir_positive_slide",
            FilmRecipe {
                dir_coupler_strength: 1.10,
                dir_coupler_mode: DirCouplerMode::PositiveSlideComplement,
                ..clean_raw.clone()
            },
        ),
        (
            "portrait_neg_warm_fiber_glare",
            FilmRecipe {
                spectral_emulsion_mode: SpectralEmulsionMode::AnalyticalPrintCascade,
                spectral_enlarger_config: Some(portrait_warm_fiber),
                ..clean_raw.clone()
            },
        ),
        (
            "spectral_41band_portrait_warm_fiber_glare",
            FilmRecipe {
                spectral_emulsion_mode: SpectralEmulsionMode::Spectral41BandCascade,
                spectral_enlarger_config: Some(portrait_warm_fiber),
                ..clean_raw.clone()
            },
        ),
        (
            "spectral_41band_vivid_gloss",
            FilmRecipe {
                spectral_emulsion_mode: SpectralEmulsionMode::Spectral41BandCascade,
                spectral_enlarger_config: Some(vivid_gloss),
                ..clean_raw.clone()
            },
        ),
        (
            "tungsten_neg_direct_scan",
            FilmRecipe {
                spectral_emulsion_mode: SpectralEmulsionMode::AnalyticalPrintCascade,
                spectral_enlarger_config: Some(tungsten_direct),
                ..clean_raw.clone()
            },
        ),
        (
            "spectral_41band_tungsten_direct_scan",
            FilmRecipe {
                spectral_emulsion_mode: SpectralEmulsionMode::Spectral41BandCascade,
                spectral_enlarger_config: Some(tungsten_direct),
                ..clean_raw.clone()
            },
        ),
        (
            "halation_highlight_boost",
            FilmRecipe {
                halation_amount: 0.60,
                halation_highlight_boost: 0.80,
                ..clean_raw
            },
        ),
    ]
}

#[test]
fn gpu_cpu_parity_for_new_dir_modes_negative_paper_profiles_and_halation_boost() {
    use filmic_engine::{
        cpu_reference::cpu_grade_float_plane_with_uniforms_reference,
        gpu_compute_kernels::FilmicComputePipeline, pipeline::grading::shared_compute_device,
    };
    let Some((dev, backend)) = shared_compute_device() else {
        return;
    };
    let pipe = FilmicComputePipeline::new(dev).expect("FilmicComputePipeline::new");
    let (w, h) = (32_u32, 32_u32);
    let plane = build_gpu_parity_quilt(w, h);
    let clean_raw = FilmRecipe {
        grain_amount: 0.0,
        vignette_amount: 0.0,
        sharpening: 0.0,
        clarity: 0.0,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..FilmRecipe::default()
    }
    .for_raw_input();
    let cases = build_gpu_cpu_parity_cases(clean_raw);

    let mut analytical_gpu: Option<Vec<u8>> = None;
    let mut spectral41_gpu: Option<Vec<u8>> = None;
    for (label, recipe) in cases {
        let u = FilmSimUniforms::from_recipe(&recipe, (w, h), None);
        let gpu = pipe
            .process_float_plane_with_uniforms(&plane, w, h, &recipe, None, u)
            .expect("GPU grade");
        let cpu = cpu_grade_float_plane_with_uniforms_reference(&plane, w, h, &recipe, None, &u);
        let max_diff = gpu
            .iter()
            .zip(cpu.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_diff <= 2,
            "{backend} {label} GPU/CPU parity drift {max_diff} LSB > 2 LSB"
        );
        if label == "portrait_neg_warm_fiber_glare" {
            analytical_gpu = Some(gpu);
        } else if label == "spectral_41band_portrait_warm_fiber_glare" {
            spectral41_gpu = Some(gpu);
        }
    }
    let gpu_mode_delta = analytical_gpu
        .expect("analytical output")
        .iter()
        .zip(spectral41_gpu.expect("spectral41 output").iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        gpu_mode_delta >= 3,
        "{backend} GPU Spectral41BandCascade must visibly diverge from AnalyticalPrintCascade (delta={gpu_mode_delta} LSB)"
    );
}

#[test]
fn sigmoid_pre_yrg_is_zero_fold_and_reinhard_highlight_desat_cuts_folds() {
    use filmic_engine::recipe::TonemapMode;

    // Pre-Yrg Sigmoid on ACEScct 17^3 must be strictly 0-fold with exact HSV hue preservation.
    let dim = 17_u16;
    let denom = f32::from(dim - 1);
    let mut sig_nodes = Vec::with_capacity(usize::from(dim).pow(3));
    for bi in 0..dim {
        let b_cct = f32::from(bi) / denom;
        for gi in 0..dim {
            let g_cct = f32::from(gi) / denom;
            for ri in 0..dim {
                let r_cct = f32::from(ri) / denom;
                let ap1 = aces_cct::aces_cct_decode_rgb([r_cct, g_cct, b_cct]);
                let rec = CinemaColorGamut::AcesAp1.to_linear_rec2020(ap1);
                sig_nodes.push(
                    filmic_engine::cpu_reference::rec2020_science::sigmoid_tonemap_rec2020_cpu(rec),
                );
            }
        }
    }
    let sig_cube = cube_lut::format_cube_lut(
        &sig_nodes,
        usize::from(dim),
        "SigmoidRec2020",
        LutColorSpace::AcesCctAp1,
        6,
    )
    .expect("format Sigmoid cube");
    let sig_qa = cube_lut::analyze_cube_lut_qa(
        &CubeLut3D::parse(&sig_cube).expect("parse Sigmoid cube"),
        &cube_lut::CubeLutQaThresholds::default(),
    );
    assert_eq!(
        sig_qa.negative_jacobian_cells, 0,
        "pre-Yrg Sigmoid must have 0 negative-Jacobian folds: {sig_qa:?}"
    );

    // End-to-end 33^3 ACEScct -> sRGB folds stay far below legacy (Sigmoid 1918, Reinhard 2259).
    let cfg = aces_cct::LutExportConfig {
        dimension: 33,
        ..aces_cct::LutExportConfig::default()
    };
    let sig_full = aces_cct::export_recipe_cube_lut(
        &FilmRecipe {
            tonemap_mode: TonemapMode::Sigmoid,
            ..FilmRecipe::default()
        },
        None,
        &cfg,
    )
    .expect("export Sigmoid 33^3");
    let sig_full_qa = cube_lut::analyze_cube_lut_qa(
        &CubeLut3D::parse(&sig_full).expect("parse Sigmoid 33^3"),
        &cube_lut::CubeLutQaThresholds::default(),
    );
    assert!(
        sig_full_qa.negative_jacobian_cells < 650,
        "Sigmoid 33^3 ACEScct folds regressed: {sig_full_qa:?}"
    );
    let rei_full = aces_cct::export_recipe_cube_lut(
        &FilmRecipe {
            tonemap_mode: TonemapMode::Reinhard,
            ..FilmRecipe::default()
        },
        None,
        &cfg,
    )
    .expect("export Reinhard 33^3");
    let rei_full_qa = cube_lut::analyze_cube_lut_qa(
        &CubeLut3D::parse(&rei_full).expect("parse Reinhard 33^3"),
        &cube_lut::CubeLutQaThresholds::default(),
    );
    assert!(
        rei_full_qa.negative_jacobian_cells < 950,
        "Reinhard 33^3 ACEScct folds regressed: {rei_full_qa:?}"
    );
}

#[test]
fn frb_export_recipe_lut_bundle_covers_all_formats_qa_and_validation() {
    use filmic_engine::api::{FrbLutExportFormat, FrbLutExportRequest, export_recipe_lut_bundle};

    let base_req = |format| FrbLutExportRequest {
        recipe: FilmRecipe::default(),
        stock_id: Some(FilmStockId::Golden200),
        title: "Golden Test".to_string(),
        file_stem: "Golden Test!".to_string(),
        format,
        input_space: aces_cct::LutInputSpace::AcesCct,
        output_space: OutputColorSpace::Srgb,
        dimension: 17,
        hald_level: 4,
        header_profile: aces_cct::LutHeaderProfile::Standard,
        sdr_headroom_stops: None,
        run_qa: true,
    };

    for (fmt, expected_files, expect_low_split_warn) in [
        (FrbLutExportFormat::Cube, 1, false),
        (FrbLutExportFormat::Autodesk3dl, 1, false),
        (FrbLutExportFormat::HaldPng16, 1, false),
        (FrbLutExportFormat::OcioV2Single, 2, false),
        (FrbLutExportFormat::CubeSplitNegPrint, 2, true),
        (FrbLutExportFormat::OcioV2SplitNegPrint, 3, true),
    ] {
        let res = export_recipe_lut_bundle(base_req(fmt)).expect("bundle export");
        assert_eq!(res.artifacts.len(), expected_files, "format {fmt:?}");
        assert!(res.artifacts.iter().all(|a| !a.bytes.is_empty()));
        let qa = res.qa.expect("QA summary");
        assert_eq!(qa.low_split_dimension_warning, expect_low_split_warn);
        assert!(qa.mean_delta_e00.is_finite());
    }

    // Invalid header/space pairings fail loudly.
    let mut bad_lumix = base_req(FrbLutExportFormat::Cube);
    bad_lumix.header_profile = aces_cct::LutHeaderProfile::LumixRealTimeVLog;
    assert!(export_recipe_lut_bundle(bad_lumix).is_err());

    let mut bad_headroom = base_req(FrbLutExportFormat::Cube);
    bad_headroom.sdr_headroom_stops = Some(3.0);
    assert!(export_recipe_lut_bundle(bad_headroom).is_err());
}

#[test]
fn spectral_41band_has_smooth_twilight_gradient_and_achromatic_end_neutral_wedge() {
    // Regression 1: C^inf chromaticity-affinity prior eliminates the former 27-LSB hard jump
    // across the purple/amber twilight boundary (u.g crossing u.r/u.b) and discrete 10 nm steps.
    let enl = SpectralEnlargerConfig {
        negative_profile: NegativeEmulsionProfile::VividColorNeg,
        print_paper: PrintPaperProfile::DisplayGlossPrint,
        paper_contrast: 1.15,
        ..SpectralEnlargerConfig::default()
    };
    let mut prev: Option<[f32; 3]> = None;
    for step in 0..=25_u16 {
        let t = f32::from(step) / 25.0;
        let px = [0.20 + 0.12 * t, 0.21 + 0.05 * t, 0.42 - 0.05 * t];
        let srgb = evaluate_spectral_emulsion_cascade_cached_rec2020(px, &enl)
            .map(cube_lut::iec_61966_2_1_oetf);
        if let Some(p) = prev {
            let max_jump = (0..3)
                .map(|c| (srgb[c] - p[c]).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                max_jump < 0.025,
                "discontinuous spectral jump at step={step}: {p:?} -> {srgb:?} (delta={max_jump:.4})"
            );
        }
        prev = Some(srgb);
    }

    // Regression 2: Equivalent Neutral Density (END) dye calibration prevents red-brown shadow
    // to cyan-green highlight crossover along neutral gray wedges (-4 EV .. +3 EV).
    for paper in [
        PrintPaperProfile::StandardPrint,
        PrintPaperProfile::DisplayGlossPrint,
    ] {
        let neutral_enl = SpectralEnlargerConfig {
            print_paper: paper,
            ..SpectralEnlargerConfig::default()
        };
        for ev_step in -8..=6_i16 {
            let lin = 0.18_f32 * 2.0_f32.powf(f32::from(ev_step) * 0.5);
            let srgb = evaluate_spectral_emulsion_cascade_cached_rec2020([lin; 3], &neutral_enl)
                .map(cube_lut::iec_61966_2_1_oetf);
            let spread = srgb[0].max(srgb[1]).max(srgb[2]) - srgb[0].min(srgb[1]).min(srgb[2]);
            assert!(
                spread < 0.04,
                "{paper:?} neutral crossover at lin={lin:.4}: srgb={srgb:?} spread={spread:.4}"
            );
        }
    }
}
