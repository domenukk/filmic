//! Behavioral & differential verification suite for Track S79.6a (`yuv-log`):
//! - ARRI `LogC4` (`ARRI Wide Gamut 4`), RED `Log3G10` (`REDWideGamutRGB`), Blackmagic `DaVinci`
//!   Intermediate (`DaVinci Wide Gamut`), and `FilmLight` `T-Log` (`E-Gamut`) published anchors,
//!   signed-toe continuity, round-trip accuracy, gamut `3×3` matrices, and `wide::f32x8` SIMD parity.
//! - Cancellation-safe ITU-R BT.2100 PQ (SMPTE ST-2084) OETF/EOTF (`10,000 cd/m²` reference white),
//!   `wide::f32x8` SIMD parity, and `PQ10` full/limited 10-bit code value helpers.

use wide::f32x8;
use yuv_log::{
    CinemaColorGamut, CinemaLogCurve, PQ_DIFFUSE_WHITE_NITS, PQ_REFERENCE_PEAK_NITS,
    PQ10_LIMITED_BLACK, PQ10_LIMITED_PEAK, Pq10Range, decode_arri_logc4, decode_arri_logc4_simd,
    decode_cinema_log_plane_to_linear_rec2020_simd, decode_davinci_intermediate,
    decode_davinci_intermediate_simd, decode_filmlight_tlog, decode_filmlight_tlog_simd,
    decode_red_log3g10, decode_red_log3g10_simd, encode_arri_logc4, encode_arri_logc4_simd,
    encode_davinci_intermediate, encode_davinci_intermediate_simd, encode_filmlight_tlog,
    encode_filmlight_tlog_simd, encode_linear_rec2020_plane_to_cinema_log_simd, encode_red_log3g10,
    encode_red_log3g10_simd, pq_st2084_decode_10bit, pq_st2084_encode_10bit, pq_st2084_eotf,
    pq_st2084_eotf_nits, pq_st2084_eotf_simd, pq_st2084_oetf, pq_st2084_oetf_nits,
    pq_st2084_oetf_simd,
};

struct ScalarCurvePair {
    name: &'static str,
    encode: fn(f32) -> f32,
    decode: fn(f32) -> f32,
}

struct SimdCurvePair {
    name: &'static str,
    encode_scalar: fn(f32) -> f32,
    encode_simd: fn(f32x8) -> f32x8,
    decode_scalar: fn(f32) -> f32,
    decode_simd: fn(f32x8) -> f32x8,
}

const ANCHOR_TOL: f32 = 1.0e-4;
const SIMD_PARITY_TOL: f32 = 5.0e-6;
const MATRIX_TOL: f32 = 2.0e-5;
const MIDDLE_GREY: f32 = 0.18;
const ARRI_LOGC4_MID_GREY_REF: f32 = 0.278_395_8;
const ARRI_LOGC4_BLACK_REF: f32 = 95.0 / 1_023.0;
const RED_LOG3G10_MID_GREY_REF: f32 = 1.0 / 3.0;
const DAVINCI_INT_MID_GREY_REF: f32 = 0.336_043_3;
const DAVINCI_INT_LIN_CUT_REF: f32 = 0.002_624_09;
const DAVINCI_INT_LOG_CUT_REF: f32 = 0.027_406_68;
const FILMLIGHT_TLOG_BLACK_REF: f32 = 0.075;
const FILMLIGHT_TLOG_MID_GREY_REF: f32 = 0.396_567_8;
const FILMLIGHT_TLOG_WHITE_CEILING: f32 = 128.0;
const PQ_100_NITS: f32 = 100.0;
const PQ_1000_NITS: f32 = 1_000.0;
const PQ_100_NITS_SIGNAL_REF: f32 = 0.508_078_4;
const PQ_203_NITS_SIGNAL_REF: f32 = 0.580_688_9;
const PQ_1000_NITS_SIGNAL_REF: f32 = 0.751_827_1;
const PLANE_ODD_PIXELS: usize = 29;

#[test]
fn cinema_log_idts_match_published_anchors_continuity_and_roundtrips() {
    // 1. ARRI LogC4 published anchors.
    assert!((encode_arri_logc4(0.0) - ARRI_LOGC4_BLACK_REF).abs() < ANCHOR_TOL);
    assert!((encode_arri_logc4(MIDDLE_GREY) - ARRI_LOGC4_MID_GREY_REF).abs() < ANCHOR_TOL);
    assert!((encode_arri_logc4(-0.018_056_996)).abs() < ANCHOR_TOL);
    assert_eq!(
        CinemaLogCurve::ArriLogC4.native_gamut(),
        CinemaColorGamut::ArriWideGamut4
    );

    // 2. RED Log3G10 published anchors (18% grey = exact 1/3; -0.01 = 0.0).
    assert!((encode_red_log3g10(MIDDLE_GREY) - RED_LOG3G10_MID_GREY_REF).abs() < ANCHOR_TOL);
    assert!(encode_red_log3g10(-0.01).abs() < ANCHOR_TOL);
    assert_eq!(
        CinemaLogCurve::RedLog3G10.native_gamut(),
        CinemaColorGamut::RedWideGamutRgb
    );

    // 3. DaVinci Intermediate published anchors + cut continuity.
    assert!(encode_davinci_intermediate(0.0).abs() < 1.0e-7);
    assert!(
        (encode_davinci_intermediate(MIDDLE_GREY) - DAVINCI_INT_MID_GREY_REF).abs() < ANCHOR_TOL
    );
    assert!(
        (encode_davinci_intermediate(DAVINCI_INT_LIN_CUT_REF) - DAVINCI_INT_LOG_CUT_REF).abs()
            < ANCHOR_TOL
    );
    assert_eq!(
        CinemaLogCurve::DaVinciIntermediate.native_gamut(),
        CinemaColorGamut::DaVinciWideGamut
    );

    // 4. FilmLight T-Log published anchors (0.0 -> 0.075, 0.18 -> ~0.396568, 128.0 -> 1.0).
    assert!((encode_filmlight_tlog(0.0) - FILMLIGHT_TLOG_BLACK_REF).abs() < ANCHOR_TOL);
    assert!((encode_filmlight_tlog(MIDDLE_GREY) - FILMLIGHT_TLOG_MID_GREY_REF).abs() < ANCHOR_TOL);
    assert!((encode_filmlight_tlog(FILMLIGHT_TLOG_WHITE_CEILING) - 1.0).abs() < ANCHOR_TOL);
    assert_eq!(
        CinemaLogCurve::FilmLightTLog.native_gamut(),
        CinemaColorGamut::FilmLightEGamut
    );

    // 5. Monotonicity, signed-toe round-trip, extreme HDR (>1.0), and NaN/Inf safety.
    let signed_samples: &[f32] = &[
        -0.025,
        -0.005,
        0.0,
        0.001,
        0.005,
        0.05,
        MIDDLE_GREY,
        0.5,
        1.0,
        4.0,
        16.0,
        64.0,
        128.0,
    ];
    let fns = [
        ScalarCurvePair {
            name: "ArriLogC4",
            encode: encode_arri_logc4,
            decode: decode_arri_logc4,
        },
        ScalarCurvePair {
            name: "RedLog3G10",
            encode: encode_red_log3g10,
            decode: decode_red_log3g10,
        },
        ScalarCurvePair {
            name: "DaVinciIntermediate",
            encode: encode_davinci_intermediate,
            decode: decode_davinci_intermediate,
        },
        ScalarCurvePair {
            name: "FilmLightTLog",
            encode: encode_filmlight_tlog,
            decode: decode_filmlight_tlog,
        },
    ];
    for ScalarCurvePair {
        name,
        encode: enc,
        decode: dec,
    } in fns
    {
        let mut prev = f32::NEG_INFINITY;
        for &lin in signed_samples {
            let code = enc(lin);
            assert!(code.is_finite(), "{name} non-finite code at {lin}");
            assert!(
                code > prev,
                "{name} not strictly monotonic at {lin}: {code} <= {prev}"
            );
            prev = code;
            let back = dec(code);
            let tol = lin.abs().max(0.05) * 2.0e-4;
            assert!(
                (back - lin).abs() <= tol,
                "{name} signed roundtrip drift at {lin}: got {back} (tol {tol})"
            );
        }
        assert_eq!(enc(f32::NAN), 0.0);
        assert_eq!(enc(f32::INFINITY), 0.0);
        assert_eq!(dec(f32::NAN), 0.0);
        assert_eq!(dec(f32::NEG_INFINITY), 0.0);
    }
}

#[test]
fn pq_st2084_oetf_eotf_cancellation_safety_and_pq10_code_values() {
    // Exact boundary and published ITU-R BT.2100 / BT.2408 reference anchors.
    assert_eq!(pq_st2084_oetf(0.0), 0.0);
    assert_eq!(pq_st2084_eotf(0.0), 0.0);
    assert_eq!(pq_st2084_oetf(1.0), 1.0);
    assert_eq!(pq_st2084_eotf(1.0), 1.0);
    assert_eq!(pq_st2084_oetf(-0.5), 0.0);
    assert_eq!(pq_st2084_oetf(f32::NAN), 0.0);
    assert_eq!(pq_st2084_eotf(f32::INFINITY), 0.0);

    assert!((pq_st2084_oetf_nits(PQ_100_NITS) - PQ_100_NITS_SIGNAL_REF).abs() < ANCHOR_TOL);
    assert!(
        (pq_st2084_oetf_nits(PQ_DIFFUSE_WHITE_NITS) - PQ_203_NITS_SIGNAL_REF).abs() < ANCHOR_TOL
    );
    assert!((pq_st2084_oetf_nits(PQ_1000_NITS) - PQ_1000_NITS_SIGNAL_REF).abs() < ANCHOR_TOL);
    assert!((pq_st2084_eotf_nits(1.0) - PQ_REFERENCE_PEAK_NITS).abs() < 1.0e-3);

    // Near-peak cancellation stability & strict monotonicity across 0..=1.
    let pq_sweep: &[f32] = &[
        0.0, 1.0e-6, 1.0e-4, 0.001, 0.01, 0.0203, 0.1, 0.5, 0.9, 0.99, 0.999_9, 1.0,
    ];
    let mut prev = -1.0_f32;
    for &lin in pq_sweep {
        let sig = pq_st2084_oetf(lin);
        assert!(sig > prev, "PQ OETF non-monotonic at {lin}");
        prev = sig;
        let back = pq_st2084_eotf(sig);
        let tol = lin.max(1.0e-4) * 5.0e-4;
        assert!(
            (back - lin).abs() <= tol,
            "PQ roundtrip drift at {lin}: sig={sig} back={back}"
        );
    }

    // PQ10 Full (0..=1023) & Limited studio (64..=940) helpers.
    assert_eq!(pq_st2084_encode_10bit(0.0, Pq10Range::Full), 0);
    assert_eq!(pq_st2084_encode_10bit(1.0, Pq10Range::Full), 1_023);
    assert_eq!(
        pq_st2084_encode_10bit(0.0, Pq10Range::Limited),
        PQ10_LIMITED_BLACK
    );
    assert_eq!(
        pq_st2084_encode_10bit(1.0, Pq10Range::Limited),
        PQ10_LIMITED_PEAK
    );

    let diffuse_norm = PQ_DIFFUSE_WHITE_NITS / PQ_REFERENCE_PEAK_NITS;
    let code_full = pq_st2084_encode_10bit(diffuse_norm, Pq10Range::Full);
    let code_lim = pq_st2084_encode_10bit(diffuse_norm, Pq10Range::Limited);
    assert_eq!(code_full, 594);
    assert_eq!(code_lim, 573);
    assert!(
        (pq_st2084_decode_10bit(code_full, Pq10Range::Full) * PQ_REFERENCE_PEAK_NITS
            - PQ_DIFFUSE_WHITE_NITS)
            .abs()
            < 2.0
    );
    assert!(
        (pq_st2084_decode_10bit(code_lim, Pq10Range::Limited) * PQ_REFERENCE_PEAK_NITS
            - PQ_DIFFUSE_WHITE_NITS)
            .abs()
            < 2.0
    );
    // Out-of-range studio codes clamp cleanly without panicking.
    assert_eq!(pq_st2084_decode_10bit(0, Pq10Range::Limited), 0.0);
    assert_eq!(pq_st2084_decode_10bit(1_023, Pq10Range::Limited), 1.0);
}

#[test]
fn cinema_gamut_matrices_preserve_d65_white_and_invert_cleanly() {
    let gamuts = [
        CinemaColorGamut::Rec2020,
        CinemaColorGamut::SonySGamut3Cine,
        CinemaColorGamut::PanasonicVGamut,
        CinemaColorGamut::ArriWideGamut3,
        CinemaColorGamut::ArriWideGamut4,
        CinemaColorGamut::RedWideGamutRgb,
        CinemaColorGamut::DaVinciWideGamut,
        CinemaColorGamut::FilmLightEGamut,
        CinemaColorGamut::AcesAp1,
        CinemaColorGamut::DisplayP3,
        CinemaColorGamut::Srgb,
    ];
    assert_eq!(
        CinemaLogCurve::SonySLog3.native_gamut(),
        CinemaColorGamut::SonySGamut3Cine
    );
    assert_eq!(
        CinemaLogCurve::PanasonicVLog.native_gamut(),
        CinemaColorGamut::PanasonicVGamut
    );
    assert_eq!(
        CinemaLogCurve::ArriLogC3.native_gamut(),
        CinemaColorGamut::ArriWideGamut3
    );
    assert_eq!(
        CinemaLogCurve::FujiFLog2.native_gamut(),
        CinemaColorGamut::Rec2020
    );
    let samples = [
        [1.0_f32, 1.0, 1.0],
        [0.8, 0.25, 0.1],
        [0.15, 0.7, 0.9],
        [4.5, 2.0, 0.5],
    ];
    for gamut in gamuts {
        let white = gamut.to_linear_rec2020([1.0, 1.0, 1.0]);
        for (ch, &val) in white.iter().enumerate() {
            assert!(
                (val - 1.0).abs() < MATRIX_TOL,
                "{gamut:?} D65 white drift on ch {ch}: {val}"
            );
        }
        for sample in samples {
            let rec = gamut.to_linear_rec2020(sample);
            let back = gamut.from_linear_rec2020(rec);
            for ch in 0..3 {
                assert!(
                    (back[ch] - sample[ch]).abs() < sample[ch].max(1.0) * MATRIX_TOL,
                    "{gamut:?} inverse matrix drift on {sample:?} ch {ch}: got {}",
                    back[ch]
                );
            }
        }
    }
}

#[test]
fn simd_f32x8_curves_and_pq_match_scalar_across_edge_lanes() {
    let lin_lanes = [
        -0.02_f32,
        0.0,
        0.002,
        0.05,
        MIDDLE_GREY,
        1.0,
        12.5,
        f32::NAN,
    ];
    let vec_in = f32x8::from(lin_lanes);

    let pairs = [
        SimdCurvePair {
            name: "LogC4",
            encode_scalar: encode_arri_logc4,
            encode_simd: encode_arri_logc4_simd,
            decode_scalar: decode_arri_logc4,
            decode_simd: decode_arri_logc4_simd,
        },
        SimdCurvePair {
            name: "Log3G10",
            encode_scalar: encode_red_log3g10,
            encode_simd: encode_red_log3g10_simd,
            decode_scalar: decode_red_log3g10,
            decode_simd: decode_red_log3g10_simd,
        },
        SimdCurvePair {
            name: "DaVinciInt",
            encode_scalar: encode_davinci_intermediate,
            encode_simd: encode_davinci_intermediate_simd,
            decode_scalar: decode_davinci_intermediate,
            decode_simd: decode_davinci_intermediate_simd,
        },
        SimdCurvePair {
            name: "TLog",
            encode_scalar: encode_filmlight_tlog,
            encode_simd: encode_filmlight_tlog_simd,
            decode_scalar: decode_filmlight_tlog,
            decode_simd: decode_filmlight_tlog_simd,
        },
    ];
    for pair in pairs {
        let got_enc = (pair.encode_simd)(vec_in).to_array();
        for (l, &x) in lin_lanes.iter().enumerate() {
            let exp = (pair.encode_scalar)(x);
            assert!(
                (got_enc[l] - exp).abs() <= SIMD_PARITY_TOL,
                "{} encode SIMD parity fail lane {l} ({x}): got={} exp={exp}",
                pair.name,
                got_enc[l]
            );
        }
        let got_dec = (pair.decode_simd)(f32x8::from(got_enc)).to_array();
        for (l, &y) in got_enc.iter().enumerate() {
            let exp = (pair.decode_scalar)(y);
            let tol = exp.abs().max(1.0) * SIMD_PARITY_TOL;
            assert!(
                (got_dec[l] - exp).abs() <= tol,
                "{} decode SIMD parity fail lane {l} ({y}): got={} exp={exp}",
                pair.name,
                got_dec[l]
            );
        }
    }

    // PQ SIMD vs scalar parity across [0, 1] + out-of-range/NaN lanes.
    let pq_in = [0.0_f32, 1.0e-4, 0.0203, 0.1, 0.5, 1.0, -0.2, f32::NAN];
    let pq_enc_v = pq_st2084_oetf_simd(f32x8::from(pq_in)).to_array();
    for (l, &x) in pq_in.iter().enumerate() {
        assert!((pq_enc_v[l] - pq_st2084_oetf(x)).abs() <= SIMD_PARITY_TOL);
    }
    let pq_dec_v = pq_st2084_eotf_simd(f32x8::from(pq_enc_v)).to_array();
    for (l, &y) in pq_enc_v.iter().enumerate() {
        assert!((pq_dec_v[l] - pq_st2084_eotf(y)).abs() <= SIMD_PARITY_TOL);
    }
}

#[test]
fn cinema_log_plane_simd_idt_roundtrips_odd_pixel_count() {
    // Plane-level SIMD round-trip on odd pixel count (29 px = 3 SIMD blocks + 5 tail).
    let scene: Vec<[f32; 3]> = (0..PLANE_ODD_PIXELS)
        .map(|i| {
            let v = f32::from(u16::try_from(i + 1).unwrap()) * 0.25;
            [v, v * 0.75, v * 0.5]
        })
        .collect();
    for curve in [
        CinemaLogCurve::ArriLogC4,
        CinemaLogCurve::RedLog3G10,
        CinemaLogCurve::DaVinciIntermediate,
        CinemaLogCurve::FilmLightTLog,
    ] {
        let gamut = curve.native_gamut();
        let encoded = encode_linear_rec2020_plane_to_cinema_log_simd(&scene, curve, gamut);
        let decoded = decode_cinema_log_plane_to_linear_rec2020_simd(&encoded, curve, gamut);
        assert_eq!(decoded.len(), PLANE_ODD_PIXELS);
        for (i, (&orig, &got)) in scene.iter().zip(&decoded).enumerate() {
            for ch in 0..3 {
                let tol = orig[ch].max(0.1) * 5.0e-4;
                assert!(
                    (got[ch] - orig[ch]).abs() <= tol,
                    "{curve:?} plane SIMD roundtrip drift px {i} ch {ch}: got={} orig={}",
                    got[ch],
                    orig[ch]
                );
            }
        }
    }
}
