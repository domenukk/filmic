use super::*;
use crate::color_science::right_mul_color_matrix_4x4_by_mat3;

#[test]
fn cli_framing_glass_filter_overrides_clear_stale_sodium_notch() {
    struct GlassFilterCase<'a> {
        override_flt: Option<SpectralGlassFilter>,
        expected_flt: SpectralGlassFilter,
        mat_2020: &'a [f32],
        mat_709: &'a [f32],
    }

    let base = FilmRecipe::default();
    let sodium = FilmRecipe {
        spectral_glass_filter: SpectralGlassFilter::DidymiumSodiumNotch,
        ..base.clone()
    };
    let expected_2020 = right_mul_color_matrix_4x4_by_mat3(
        base.color_matrix_array(),
        SpectralGlassFilter::Wratten8Yellow.spectral_filter_matrix_rec2020(),
    )
    .to_vec();
    let expected_709 = right_mul_color_matrix_4x4_by_mat3(
        base.color_matrix_array(),
        SpectralGlassFilter::Wratten8Yellow.spectral_filter_matrix_rec709(),
    )
    .to_vec();
    assert_ne!(expected_2020, expected_709);

    let check = |out: FilmRecipe, expected_flt: SpectralGlassFilter, expected_mat: &[f32]| {
        assert_eq!(out.spectral_glass_filter, expected_flt);
        assert_eq!(out.color_matrix, expected_mat);
    };
    let cases = [
        GlassFilterCase {
            override_flt: None,
            expected_flt: SpectralGlassFilter::DidymiumSodiumNotch,
            mat_2020: &base.color_matrix,
            mat_709: &base.color_matrix,
        },
        GlassFilterCase {
            override_flt: Some(SpectralGlassFilter::None),
            expected_flt: SpectralGlassFilter::None,
            mat_2020: &base.color_matrix,
            mat_709: &base.color_matrix,
        },
        GlassFilterCase {
            override_flt: Some(SpectralGlassFilter::Wratten8Yellow),
            expected_flt: SpectralGlassFilter::None,
            mat_2020: &expected_2020,
            mat_709: &expected_709,
        },
        GlassFilterCase {
            override_flt: Some(SpectralGlassFilter::DidymiumSodiumNotch),
            expected_flt: SpectralGlassFilter::DidymiumSodiumNotch,
            mat_2020: &base.color_matrix,
            mat_709: &base.color_matrix,
        },
    ];
    for case in cases {
        check(
            apply_glass_filter_rec2020(&sodium, case.override_flt),
            case.expected_flt,
            case.mat_2020,
        );
        check(
            apply_glass_filter_rec709(&sodium, case.override_flt),
            case.expected_flt,
            case.mat_709,
        );
    }
}
