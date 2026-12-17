//! Opt-in regression test against real-world RAW / DNG camera files.
//!
//! To protect host memory and avoid bundling multi-megabyte binary RAWs inside git, this test
//! **skips immediately (`0 ms`, zero allocations)** unless the environment variable
//! `FILMIC_REAL_RAW_CORPUS` points to a directory containing RAW files (for example downloaded
//! via `python3 scripts/raw_corpus.py fetch --tier all`).
//!
//! Example invocation:
//! ```text
//! FILMIC_REAL_RAW_CORPUS=captures/raw_corpus cargo test -p filmic_engine --release \
//!     --test real_raw_corpus_test -- --nocapture --test-threads=1
//! ```

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use filmic_engine::{
    capture::develop::{
        DecodedRawPreviewPlane, RawPreviewPlaneDomain, decode_raw_preview_plane,
        render_ungraded_raw_preview_rgb,
    },
    constants::RGB_CHANNELS,
    cpu_reference::{
        cpu_grade_float_plane_reference, cpu_grade_scene_rec2020_plane_with_noise_reference,
    },
    pipeline::grading::grade_scene_rec2020_plane_into_or_fallback,
    presets::{FilmStockId, preset_for_stock, resolve_active_lut},
    recipe::FilmRecipe,
};

const ENV_CORPUS_DIR: &str = "FILMIC_REAL_RAW_CORPUS";
/// Downscaled preview long-edge ceiling so every full RAW decodes once and grades inside `< 3 MB`.
const PREVIEW_MAX_LONG_EDGE: u32 = 640;
const RAW_EXTENSIONS: [&str; 10] = [
    "dng", "arw", "cr2", "cr3", "nef", "orf", "rw2", "raf", "pef", "srw",
];

const CORPUS_STOCKS: [FilmStockId; 8] = [
    FilmStockId::Standard,
    FilmStockId::Golden200,
    FilmStockId::NostalgicSun,
    FilmStockId::StreetNeg,
    FilmStockId::Chrome64,
    FilmStockId::Vivid400,
    FilmStockId::SundayMorning,
    FilmStockId::ClassicBw,
];

const MIN_MEAN_LUMA_RGB8: f64 = 4.0;
const MAX_MEAN_LUMA_RGB8: f64 = 248.0;
/// Maximum allowed monochrome mean channel spread `max(R,G,B) - min(R,G,B)` for `ClassicBw`.
const MAX_MONO_MEAN_CHROMA_SPREAD: f64 = 3.5;
/// Ceiling for raw magenta highlight-clipping delta above the baseline `ungraded` preview (% of pixels).
const MAX_MAGENTA_INCREASE_PCT: f64 = 3.0;
/// Maximum GPU vs CPU mean absolute RGB delta (in 8-bit LSB) for noise-free `Standard` grading.
const MAX_GPU_CPU_MEAN_DIFF_LSB: f64 = 2.5;
/// Minimum mean absolute delta confirming stylized stocks differ visibly from `Standard`.
const MIN_STOCK_DIFFERENCE_LSB: f64 = 0.25;

#[derive(Debug, Clone, Copy)]
struct RgbStats {
    mean_r: f64,
    mean_g: f64,
    mean_b: f64,
    mean_luma: f64,
    hi_clip_pct: f64,
    red_only_clip_pct: f64,
    magenta_pct: f64,
    mean_chroma_spread: f64,
}

fn is_raw_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| RAW_EXTENSIONS.iter().any(|k| ext.eq_ignore_ascii_case(k)))
}

fn collect_raw_files(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("failed to read {ENV_CORPUS_DIR} '{}': {err}", dir.display()))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_raw_file(path))
        .collect();
    paths.sort();
    paths
}

fn compute_rgb_stats(rgb: &[u8]) -> RgbStats {
    let (chunks, remainder) = rgb.as_chunks::<RGB_CHANNELS>();
    assert!(
        remainder.is_empty(),
        "RGB buffer length must be a multiple of 3"
    );
    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    let mut spread_sum = 0.0_f64;
    let mut hi_clip_px = 0_u32;
    let mut red_only_clip_px = 0_u32;
    let mut magenta_px = 0_u32;
    let mut pixel_count = 0_u32;

    for &[r, g, b] in chunks {
        sum_r += f64::from(r);
        sum_g += f64::from(g);
        sum_b += f64::from(b);
        let hi = r.max(g).max(b);
        let lo = r.min(g).min(b);
        spread_sum += f64::from(hi - lo);
        if r >= 253 && g >= 253 && b >= 253 {
            hi_clip_px = hi_clip_px.saturating_add(1);
        } else if r >= 252 && g < 225 && b < 225 {
            red_only_clip_px = red_only_clip_px.saturating_add(1);
        }
        let min_rb = r.min(b);
        if r >= 220 && b >= 180 && min_rb.saturating_sub(g) >= 55 {
            magenta_px = magenta_px.saturating_add(1);
        }
        pixel_count = pixel_count.saturating_add(1);
    }

    let denom = f64::from(pixel_count.max(1));
    let mean_r = sum_r / denom;
    let mean_g = sum_g / denom;
    let mean_b = sum_b / denom;
    let mean_luma = 0.2126 * mean_r + 0.7152 * mean_g + 0.0722 * mean_b;
    let hi_clip_pct = 100.0 * f64::from(hi_clip_px) / denom;
    let red_only_clip_pct = 100.0 * f64::from(red_only_clip_px) / denom;
    let magenta_pct = 100.0 * f64::from(magenta_px) / denom;
    let mean_chroma_spread = spread_sum / denom;
    RgbStats {
        mean_r,
        mean_g,
        mean_b,
        mean_luma,
        hi_clip_pct,
        red_only_clip_pct,
        magenta_pct,
        mean_chroma_spread,
    }
}

fn mean_abs_rgb_diff(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len(), "RGB buffers must share identical length");
    let mut total = 0.0_f64;
    let mut count = 0_u32;
    for (&va, &vb) in a.iter().zip(b.iter()) {
        total += f64::from(va.abs_diff(vb));
        count = count.saturating_add(1);
    }
    total / f64::from(count.max(1))
}

fn recipe_for_deterministic_grade(stock: FilmStockId) -> FilmRecipe {
    let mut recipe = preset_for_stock(stock).recipe;
    recipe.film_stock = Some(stock);
    recipe.grain_amount = 0.0;
    recipe
}

fn grade_plane(decoded: &DecodedRawPreviewPlane, stock: FilmStockId) -> (Vec<u8>, String) {
    let recipe = recipe_for_deterministic_grade(stock);
    let byte_len = (decoded.size.width as usize) * (decoded.size.height as usize) * RGB_CHANNELS;
    match decoded.domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => {
            let mut dst = vec![0_u8; byte_len];
            let lut = resolve_active_lut(Some(stock)).map(|l| l.floats);
            let backend = grade_scene_rec2020_plane_into_or_fallback(
                &decoded.plane,
                &mut dst,
                (decoded.size.width, decoded.size.height),
                &recipe,
                lut.as_deref().map(Vec::as_slice),
                Some(stock),
                decoded.dng_noise,
            );
            (dst, backend)
        }
        RawPreviewPlaneDomain::DisplaySrgb => {
            let graded = cpu_grade_float_plane_reference(
                &decoded.plane,
                decoded.size.width,
                decoded.size.height,
                &recipe,
                Some(stock),
            );
            (graded, "CPU DisplaySrgb".to_string())
        }
    }
}

fn assert_finite_plane(plane: &[[f32; RGB_CHANNELS]], label: &str) {
    for (idx, px) in plane.iter().enumerate() {
        assert!(
            px[0].is_finite() && px[1].is_finite() && px[2].is_finite(),
            "{label}: non-finite decoded pixel at index {idx}: {px:?}"
        );
    }
}

fn verify_single_raw_file(path: &Path) {
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown");
    let raw_bytes =
        fs::read(path).unwrap_or_else(|err| panic!("failed to read '{}': {err}", path.display()));
    let base_recipe = FilmRecipe::default();
    let decoded = decode_raw_preview_plane(&raw_bytes, &base_recipe, PREVIEW_MAX_LONG_EDGE)
        .unwrap_or_else(|err| panic!("decode_raw_preview_plane failed for {label}: {err}"));
    // Drop raw camera bytes right after decoding to keep peak RSS minimal.
    drop(raw_bytes);

    assert!(
        decoded.size.width > 0 && decoded.size.height > 0,
        "{label}: empty decoded dimensions"
    );
    let expected_px = (decoded.size.width as usize) * (decoded.size.height as usize);
    assert_eq!(
        decoded.plane.len(),
        expected_px,
        "{label}: float plane length mismatch"
    );
    assert_finite_plane(&decoded.plane, label);

    let ungraded = render_ungraded_raw_preview_rgb(&decoded.plane, decoded.size, decoded.domain);
    let ungraded_stats = compute_rgb_stats(&ungraded);
    assert!(
        (MIN_MEAN_LUMA_RGB8..=MAX_MEAN_LUMA_RGB8).contains(&ungraded_stats.mean_luma),
        "{label}: ungraded mean luma {:.2} out of sane range [{MIN_MEAN_LUMA_RGB8}, {MAX_MEAN_LUMA_RGB8}]",
        ungraded_stats.mean_luma
    );

    let (standard_rgb, std_backend) = grade_plane(&decoded, FilmStockId::Standard);
    let std_stats = compute_rgb_stats(&standard_rgb);

    // Real-RAW GPU vs CPU parity check on noise-free Standard grade.
    let parity_diff = if decoded.domain == RawPreviewPlaneDomain::SceneLinearRec2020 {
        let std_recipe = recipe_for_deterministic_grade(FilmStockId::Standard).for_raw_input();
        let cpu_std = cpu_grade_scene_rec2020_plane_with_noise_reference(
            &decoded.plane,
            decoded.size.width,
            decoded.size.height,
            &std_recipe,
            Some(FilmStockId::Standard),
            decoded.dng_noise,
        );
        let diff = mean_abs_rgb_diff(&standard_rgb, &cpu_std);
        assert!(
            diff <= MAX_GPU_CPU_MEAN_DIFF_LSB,
            "{label}: GPU vs CPU Standard parity diverged: mean abs diff = {diff:.3} LSB (limit {MAX_GPU_CPU_MEAN_DIFF_LSB})"
        );
        diff
    } else {
        0.0
    };

    eprintln!(
        "  {label:38} {}x{} {:?} | ungraded L={:5.1} M={:5.3}% | STD L={:5.1} RGB=({:5.1},{:5.1},{:5.1}) Hi={:4.2}% Rclip={:4.2}% M={:5.3}% parity={:.3}LSB [{std_backend}]",
        decoded.size.width,
        decoded.size.height,
        decoded.domain,
        ungraded_stats.mean_luma,
        ungraded_stats.magenta_pct,
        std_stats.mean_luma,
        std_stats.mean_r,
        std_stats.mean_g,
        std_stats.mean_b,
        std_stats.hi_clip_pct,
        std_stats.red_only_clip_pct,
        std_stats.magenta_pct,
        parity_diff,
    );

    for stock in CORPUS_STOCKS {
        let (graded, _) = if stock == FilmStockId::Standard {
            (standard_rgb.clone(), std_backend.clone())
        } else {
            grade_plane(&decoded, stock)
        };
        assert_eq!(graded.len(), expected_px * RGB_CHANNELS);
        let stats = compute_rgb_stats(&graded);
        assert!(
            (MIN_MEAN_LUMA_RGB8..=MAX_MEAN_LUMA_RGB8).contains(&stats.mean_luma),
            "{label} ({stock:?}): mean luma {:.2} out of bounds",
            stats.mean_luma
        );
        let mag_delta = stats.magenta_pct - ungraded_stats.magenta_pct;
        assert!(
            mag_delta <= MAX_MAGENTA_INCREASE_PCT,
            "{label} ({stock:?}): magenta highlight-clip jump +{mag_delta:.2}% (base {:.2}%, stock {:.2}%)",
            ungraded_stats.magenta_pct,
            stats.magenta_pct,
        );
        if stock == FilmStockId::ClassicBw {
            assert!(
                stats.mean_chroma_spread <= MAX_MONO_MEAN_CHROMA_SPREAD,
                "{label} (ClassicBw): residual color cast mean spread {:.2} > {MAX_MONO_MEAN_CHROMA_SPREAD}",
                stats.mean_chroma_spread
            );
        } else if stock != FilmStockId::Standard {
            let diff = mean_abs_rgb_diff(&standard_rgb, &graded);
            assert!(
                diff >= MIN_STOCK_DIFFERENCE_LSB,
                "{label} ({stock:?}): grade is unexpectedly identical to Standard (diff {diff:.3} LSB)"
            );
        }
    }
}

#[test]
fn real_raw_corpus_decodes_grades_and_holds_color_sanity() {
    let Some(dir_os) = env::var_os(ENV_CORPUS_DIR) else {
        eprintln!("skipping real_raw_corpus_test: set {ENV_CORPUS_DIR}=<path/to/raws> to enable");
        return;
    };
    if dir_os.is_empty() {
        eprintln!("skipping real_raw_corpus_test: {ENV_CORPUS_DIR} is empty");
        return;
    }
    let corpus_dir = PathBuf::from(dir_os);
    assert!(
        corpus_dir.is_dir(),
        "{ENV_CORPUS_DIR} does not point to an existing directory: '{}'",
        corpus_dir.display()
    );
    let files = collect_raw_files(&corpus_dir);
    assert!(
        !files.is_empty(),
        "no RAW files found inside '{}'",
        corpus_dir.display()
    );
    eprintln!(
        "real_raw_corpus_test: testing {} RAW file(s) sequentially (long edge <= {PREVIEW_MAX_LONG_EDGE}px):",
        files.len()
    );
    for path in &files {
        verify_single_raw_file(path);
    }
}
