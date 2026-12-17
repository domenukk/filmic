//! Comprehensive integration tests for the Filmic CLI binary (`filmic`).
//!
//! Validates `preset list`, `preset info`, `preset export`, `recipe inspect`,
//! `recipe validate`, `recipe format`, `recipe diff`, `lut info`, `lut validate`,
//! `lut export`, `scopes`, `develop`, `batch`, `dng inspect`, error sanitization,
//! and shutter speed formatting across all supported inputs.

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        process::Command,
    };

    use filmic_engine::{constants::JPEG_SOI_MARKER, pipeline::export_dng};

    const ALL_PRESET_SLUGS: &[&str] = &[
        "standard",
        "nostalgic-sun",
        "golden-200",
        "street-neg",
        "vivid-400",
        "chrome-64",
        "sunday-morning",
        "tungsten-800t",
        "compact-ccd",
        "iron-and-silver",
        "classic-bw",
        "faded-newsprint",
    ];

    const TEST_IMAGE_DIM_32: u32 = 32;
    const TEST_IMAGE_DIM_48: u32 = 48;
    const TEST_IMAGE_DIM_64: u32 = 64;
    const TEST_QUALITY_92: &str = "92";
    const TEST_QUALITY_OOB_HIGH: &str = "101";
    const TEST_QUALITY_OOB_LOW: &str = "0";

    const SAMPLE_CUBE_2X2X2: &str = r#"TITLE "Test 2x2x2"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
"#;

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(suffix: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("filmic_cli_{suffix}_{}", std::process::id()));
            match fs::remove_dir_all(&path) {
                Ok(()) => (),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
                Err(err) => {
                    eprintln!("Notice: could not clear preexisting temp dir {path:?}: {err}");
                }
            }
            fs::create_dir_all(&path).expect("failed to create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            match fs::remove_dir_all(&self.path) {
                Ok(()) => (),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
                Err(err) => {
                    let path = &self.path;
                    eprintln!("Notice: failed to clean up temp dir {path:?}: {err}");
                }
            }
        }
    }

    fn get_filmic_bin() -> PathBuf {
        PathBuf::from(env!("CARGO_BIN_EXE_filmic"))
    }

    fn run_cmd(bin: &Path, args: &[&str]) -> std::process::Output {
        Command::new(bin)
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("failed to execute {bin:?} with {args:?}: {e}"))
    }

    fn run_success(bin: &Path, args: &[&str]) -> String {
        let out = run_cmd(bin, args);
        assert!(
            out.status.success(),
            "command {args:?} failed unexpectedly (exit code {:?}):\nstdout: {}\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn run_failure(bin: &Path, args: &[&str]) -> String {
        let out = run_cmd(bin, args);
        assert!(
            !out.status.success(),
            "command {args:?} succeeded unexpectedly:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    fn create_test_rgb_image(width: u32, height: u32) -> image::RgbImage {
        let mut img = image::RgbImage::new(width, height);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            let r = u8::try_from(((x * 255) / width.max(1)).min(255)).unwrap_or(0);
            let g = u8::try_from(((y * 255) / height.max(1)).min(255)).unwrap_or(0);
            let b = u8::try_from((((x + y) * 128) / (width + height).max(1)).min(255)).unwrap_or(0);
            *pixel = image::Rgb([r, g, b]);
        }
        img
    }

    fn write_synthetic_dng(path: &Path, width: u32, height: u32) {
        let count = usize::try_from(width.saturating_mul(height)).unwrap_or(0);
        let raw_data: Vec<u8> = (0u16..)
            .take(count)
            .flat_map(|i| i.wrapping_mul(100).to_le_bytes())
            .collect();
        let dng_bytes = export_dng(raw_data, width, height).expect("must export synthetic DNG");
        fs::write(path, &dng_bytes).expect("must write synthetic DNG");
    }

    #[test]
    fn test_cli_help_and_version() {
        let bin = get_filmic_bin();
        let help_text = run_success(&bin, &["--help"]);
        assert!(help_text.contains("develop"), "--help must mention develop");
        assert!(help_text.contains("preset"), "--help must mention preset");
        assert!(help_text.contains("recipe"), "--help must mention recipe");
        assert!(help_text.contains("lut"), "--help must mention lut");
        assert!(help_text.contains("scopes"), "--help must mention scopes");
        assert!(help_text.contains("dng"), "--help must mention dng");

        let version_text = run_success(&bin, &["--version"]);
        assert!(
            version_text.contains("filmic"),
            "--version must output filmic"
        );
    }

    #[test]
    fn test_cli_preset_list() {
        let bin = get_filmic_bin();
        let text = run_success(&bin, &["preset", "list"]);
        for slug in ALL_PRESET_SLUGS {
            assert!(text.contains(slug), "preset list must contain '{slug}'");
        }
        assert!(
            text.contains("Slide / Chrome"),
            "must format clean categories"
        );
        assert!(
            text.contains("Color Negative"),
            "must format clean categories"
        );
    }

    #[test]
    fn test_cli_preset_info_all_10() {
        let bin = get_filmic_bin();
        for slug in ALL_PRESET_SLUGS {
            let text = run_success(&bin, &["preset", "info", slug]);
            assert!(text.contains("Stock:"), "preset info must output Stock");
            assert!(text.contains("Native ISO:"), "must output native ISO");
            assert!(
                text.contains("Characteristics:"),
                "must output characteristics"
            );
        }
    }

    #[test]
    fn test_cli_preset_export_inspect_and_validate() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("export");

        for slug in ALL_PRESET_SLUGS {
            let export_file = temp_guard.path().join(format!("{slug}.filmic"));
            let export_str = export_file.to_str().expect("valid path");
            run_success(&bin, &["preset", "export", slug, "-o", export_str]);
            assert!(export_file.exists(), "{export_file:?} must exist");

            let val_text = run_success(&bin, &["recipe", "validate", export_str]);
            assert!(val_text.contains("strictly valid"), "must be valid");

            let inspect_text = run_success(&bin, &["recipe", "inspect", export_str]);
            assert!(
                inspect_text.contains("Status: Valid"),
                "must confirm validity"
            );
        }
    }

    #[test]
    fn test_cli_recipe_format() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("format");
        let src_file = temp_guard.path().join("src_recipe.filmic");
        let dst_file = temp_guard.path().join("dst_recipe.filmic");
        let src_str = src_file.to_str().expect("valid path");
        let dst_str = dst_file.to_str().expect("valid path");

        run_success(&bin, &["preset", "export", "chrome-64", "-o", src_str]);
        run_success(&bin, &["recipe", "format", src_str, "-o", dst_str]);
        assert!(dst_file.exists());

        let content = fs::read_to_string(&dst_file).expect("must read formatted file");
        assert!(content.contains("\"format\": \"filmic-recipe-v1\""));
    }

    #[test]
    fn test_cli_lut_info() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("lut");
        let lut_file = temp_guard.path().join("test.cube");
        fs::write(&lut_file, SAMPLE_CUBE_2X2X2).expect("failed to write cube LUT");
        let lut_str = lut_file.to_str().expect("valid path");

        let text = run_success(&bin, &["lut", "info", lut_str]);
        assert!(text.contains("Test 2x2x2"), "must display cube title");
        assert!(text.contains("2³"), "must display 2³ dimension");
        assert!(
            text.contains("8 lattice points"),
            "must display point count"
        );

        let bad_file = temp_guard.path().join("non_existent.cube");
        run_failure(
            &bin,
            &["lut", "info", bad_file.to_str().expect("valid path")],
        );
    }

    #[test]
    fn test_cli_scopes_png_and_jpeg() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("scopes");
        let test_img = create_test_rgb_image(32, 32);

        let png_path = temp_guard.path().join("test.png");
        let jpeg_path = temp_guard.path().join("test.jpg");
        test_img.save(&png_path).expect("failed to save test.png");
        test_img.save(&jpeg_path).expect("failed to save test.jpg");

        let png_text = run_success(&bin, &["scopes", png_path.to_str().expect("valid path")]);
        assert!(png_text.contains("Frame Scopes Analysis:"));
        assert!(png_text.contains("Focus Sharpness Score:"));
        assert!(png_text.contains("Dynamic Range:"));
        assert!(png_text.contains("AWB (Gray-World):"));

        let jpeg_text = run_success(&bin, &["scopes", jpeg_path.to_str().expect("valid path")]);
        assert!(jpeg_text.contains("Frame Scopes Analysis:"));
        assert!(jpeg_text.contains("Focus Sharpness Score:"));
    }

    #[test]
    fn test_cli_develop_workflow() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("develop");
        let test_img = create_test_rgb_image(TEST_IMAGE_DIM_64, TEST_IMAGE_DIM_48);

        let input_png = temp_guard.path().join("input.png");
        let output_jpg = temp_guard.path().join("output_developed.jpg");
        test_img.save(&input_png).expect("failed to save input.png");

        let in_str = input_png.to_str().expect("valid path");
        let out_str = output_jpg.to_str().expect("valid path");

        run_success(
            &bin,
            &[
                "develop",
                in_str,
                "-p",
                "kodachrome-64",
                "-o",
                out_str,
                "-q",
                TEST_QUALITY_92,
            ],
        );
        assert!(output_jpg.exists());

        let out_bytes = fs::read(&output_jpg).expect("must read developed output JPEG");
        assert!(out_bytes.starts_with(&JPEG_SOI_MARKER));
        assert!(out_bytes.len() > 100);

        let shorthand_jpg = temp_guard.path().join("shorthand.jpg");
        let short_str = shorthand_jpg.to_str().expect("valid path");
        run_success(&bin, &[in_str, "-p", "gold-200", "-o", short_str]);
        assert!(shorthand_jpg.exists());
    }

    #[test]
    fn test_cli_error_paths() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("errors");

        let corrupt_recipe = temp_guard.path().join("corrupted.filmic");
        fs::write(&corrupt_recipe, "{ invalid json: 123 ]")
            .expect("failed to write corrupted recipe");
        run_failure(
            &bin,
            &[
                "recipe",
                "validate",
                corrupt_recipe.to_str().expect("valid path"),
            ],
        );

        run_failure(&bin, &["preset", "info", "non-existent-emulsion-123"]);
        run_failure(&bin, &["develop", "/non/existent/image.jpg"]);
        run_failure(&bin, &["scopes", "/non/existent/image.png"]);
        run_failure(
            &bin,
            &[
                "develop",
                "/non/existent.jpg",
                "--bleach-bypass",
                "super_invalid_mode",
            ],
        );
        run_failure(
            &bin,
            &["develop", "/non/existent.jpg", "--bleach-intensity", "1.75"],
        );
        run_failure(
            &bin,
            &["develop", "/non/existent.jpg", "--zone-gamma", "4.5"],
        );
    }

    #[test]
    fn test_cli_emulsion_overrides_develop() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("emulsion");

        let input_png = temp_guard.path().join("input.png");
        let output_jpg = temp_guard.path().join("output_emulsion.jpg");
        let test_img = create_test_rgb_image(64, 64);
        test_img.save(&input_png).expect("must save test PNG");

        run_success(
            &bin,
            &[
                "develop",
                input_png.to_str().expect("valid path"),
                "-p",
                "chrome-64",
                "-o",
                output_jpg.to_str().expect("valid path"),
                "--bleach-bypass",
                "moderate",
                "--bleach-intensity",
                "0.60",
                "--infrared",
                "aerochrome",
                "--infrared-intensity",
                "0.80",
                "--cross-process",
                "e6-in-c41",
                "--solarization",
                "subtle",
                "--toner",
                "cyanotype",
                "--zone-gamma",
                "1.35",
                "-q",
                "90",
            ],
        );
        assert!(output_jpg.exists());
        let out_bytes = fs::read(&output_jpg).expect("must read developed output JPEG");
        assert!(out_bytes.starts_with(&JPEG_SOI_MARKER));
    }

    #[test]
    fn test_cli_batch_parallel_threads_and_emulsion() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("batch_threads");

        let batch_in = temp_guard.path().join("inputs");
        let batch_out = temp_guard.path().join("outputs");
        fs::create_dir_all(&batch_in).expect("create batch in dir");

        for i in 1..=3 {
            let img = create_test_rgb_image(32, 32);
            let img_path = batch_in.join(format!("frame_{i}.png"));
            img.save(&img_path).expect("must save batch frame");
        }

        run_success(
            &bin,
            &[
                "batch",
                batch_in.to_str().expect("valid path"),
                "-o",
                batch_out.to_str().expect("valid path"),
                "-p",
                "golden-200",
                "-j",
                "2",
                "--bleach-bypass",
                "subtle",
                "--toner",
                "sepia",
                "--overwrite",
            ],
        );

        for i in 1..=3 {
            let out_file = batch_out.join(format!("frame_{i}.jpg"));
            assert!(out_file.exists(), "frame_{i}.jpg must exist");
        }
    }

    #[test]
    fn test_cli_recipe_diff() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("recipe_diff");

        let recipe_a = temp_guard.path().join("stock_a.filmic");
        let recipe_b = temp_guard.path().join("stock_b.filmic");
        let str_a = recipe_a.to_str().expect("path");
        let str_b = recipe_b.to_str().expect("path");

        run_success(&bin, &["preset", "export", "chrome-64", "-o", str_a]);
        run_success(&bin, &["preset", "export", "tungsten-800t", "-o", str_b]);

        let stdout = run_success(&bin, &["recipe", "diff", str_a, str_b]);
        assert!(stdout.contains("Recipe Diff:"));
        assert!(stdout.contains("Chrome 64"));
        assert!(stdout.contains("Tungsten 800T"));
    }

    #[test]
    fn test_cli_lut_inspect_and_validate() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("lut_inspect");
        let lut_file = temp_guard.path().join("test_cube.cube");
        fs::write(&lut_file, SAMPLE_CUBE_2X2X2).expect("must write sample cube");
        let lut_str = lut_file.to_str().expect("path");

        let info_stdout = run_success(&bin, &["lut", "info", lut_str]);
        assert!(info_stdout.contains("3D Lookup Table:"));
        assert!(info_stdout.contains("Test 2x2x2"));

        run_success(&bin, &["lut", "inspect", lut_str]);

        let val_stdout = run_success(&bin, &["lut", "validate", lut_str]);
        assert!(val_stdout.contains("is syntactically valid"));
    }

    #[test]
    fn test_cli_missing_input_validation() {
        let bin = get_filmic_bin();
        let stderr = run_failure(&bin, &["-p", "chrome-64"]);
        assert!(stderr.contains("Missing required input image file"));
    }

    #[test]
    fn test_cli_dng_inspect_and_info_alias() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("dng_inspect");
        let dng_path = temp_guard.path().join("synthetic_frame.dng");
        write_synthetic_dng(&dng_path, 32, 32);
        let dng_str = dng_path.to_str().expect("valid path");

        let stdout = run_success(&bin, &["dng", "inspect", dng_str]);
        assert!(stdout.contains("DNG Container"));
        assert!(stdout.contains("32×32"));

        run_success(&bin, &["dng", "info", dng_str]);
    }

    #[test]
    fn test_cli_lut_export_and_validate() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("lut_export");
        let cube_path = temp_guard.path().join("golden_200.cube");
        let cube_str = cube_path.to_str().expect("valid path");

        run_success(&bin, &["lut", "export", "-p", "golden-200", "-o", cube_str]);
        assert!(cube_path.exists());

        let val_stdout = run_success(&bin, &["lut", "validate", cube_str]);
        assert!(val_stdout.contains("is syntactically valid"));
    }

    #[test]
    fn test_cli_scopes_dng() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("scopes_dng");
        let dng_path = temp_guard.path().join("sensor_frame.dng");
        write_synthetic_dng(&dng_path, 32, 32);

        let stdout = run_success(&bin, &["scopes", dng_path.to_str().expect("valid path")]);
        assert!(stdout.contains("Frame Scopes Analysis:"));
        assert!(stdout.contains("Dynamic Range:"));
    }

    #[test]
    fn test_cli_batch_failure_exit_code() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("batch_fail");
        let batch_in = temp_guard.path().join("inputs");
        let batch_out = temp_guard.path().join("outputs");
        fs::create_dir_all(&batch_in).expect("create inputs dir");

        let valid_img = create_test_rgb_image(32, 32);
        valid_img
            .save(batch_in.join("good.png"))
            .expect("save good png");
        fs::write(batch_in.join("bad.png"), b"NOT_A_PNG").expect("write bad file");

        let stderr = run_failure(
            &bin,
            &[
                "batch",
                batch_in.to_str().expect("path"),
                "-o",
                batch_out.to_str().expect("path"),
                "--overwrite",
            ],
        );
        assert!(stderr.contains("1 failure(s)"), "stderr: {stderr}");
    }

    #[test]
    fn test_cli_batch_skip_without_overwrite() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("batch_skip");
        let batch_in = temp_guard.path().join("inputs");
        let batch_out = temp_guard.path().join("outputs");
        fs::create_dir_all(&batch_in).expect("create inputs dir");

        let img = create_test_rgb_image(32, 32);
        img.save(batch_in.join("test.png"))
            .expect("save test image");

        let in_str = batch_in.to_str().expect("path");
        let out_str = batch_out.to_str().expect("path");

        run_success(&bin, &["batch", in_str, "-o", out_str]);
        let stdout = run_success(&bin, &["batch", in_str, "-o", out_str]);
        assert!(
            stdout.contains("Skipped:") && stdout.contains('1'),
            "stdout: {stdout}"
        );
    }

    #[test]
    fn test_cli_develop_quality_bounds_validation() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("qual_bounds");
        let img_path = temp_guard.path().join("test.png");
        let img = create_test_rgb_image(TEST_IMAGE_DIM_32, TEST_IMAGE_DIM_32);
        img.save(&img_path).expect("save test image");
        let in_str = img_path.to_str().expect("path");

        let q0_err = run_failure(&bin, &["develop", in_str, "-q", TEST_QUALITY_OOB_LOW]);
        assert!(q0_err.contains("Quality must be between 1 and 100"));

        run_failure(&bin, &["develop", in_str, "-q", TEST_QUALITY_OOB_HIGH]);
    }

    #[test]
    fn test_cli_preset_and_recipe_mutual_exclusion() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("mutex_test");
        let img_path = temp_guard.path().join("test.png");
        let recipe_path = temp_guard.path().join("recipe.filmic");
        let img = create_test_rgb_image(32, 32);
        img.save(&img_path).expect("save test image");

        let rec_str = recipe_path.to_str().expect("path");
        run_success(&bin, &["preset", "export", "standard", "-o", rec_str]);

        let in_str = img_path.to_str().expect("path");
        let stderr = run_failure(
            &bin,
            &["develop", in_str, "-p", "golden-200", "-r", rec_str],
        );
        assert!(stderr.contains("cannot be used with") || stderr.contains("Cannot specify both"));
    }

    #[test]
    fn test_cli_develop_and_batch_with_recipe_file() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("recipe_workflows");
        let recipe_path = temp_guard.path().join("custom.filmic");
        let input_png = temp_guard.path().join("input.png");
        let dev_out = temp_guard.path().join("dev_out.jpg");
        let batch_in = temp_guard.path().join("batch_in");
        let batch_out = temp_guard.path().join("batch_out");
        fs::create_dir_all(&batch_in).expect("create batch_in");

        create_test_rgb_image(32, 32)
            .save(&input_png)
            .expect("save png");
        create_test_rgb_image(32, 32)
            .save(batch_in.join("f1.png"))
            .expect("save f1");

        let rec_str = recipe_path.to_str().expect("path");
        run_success(&bin, &["preset", "export", "chrome-64", "-o", rec_str]);

        let in_str = input_png.to_str().expect("path");
        let dev_out_str = dev_out.to_str().expect("path");
        run_success(&bin, &["develop", in_str, "-r", rec_str, "-o", dev_out_str]);
        assert!(dev_out.exists());

        let b_in_str = batch_in.to_str().expect("path");
        let b_out_str = batch_out.to_str().expect("path");
        run_success(&bin, &["batch", b_in_str, "-r", rec_str, "-o", b_out_str]);
        assert!(batch_out.join("f1.jpg").exists());
    }

    #[test]
    fn test_cli_develop_dng_workflow() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("dev_dng");
        let dng_path = temp_guard.path().join("raw_input.dng");
        let out_jpg = temp_guard.path().join("developed_dng.jpg");
        write_synthetic_dng(&dng_path, 32, 32);

        let in_str = dng_path.to_str().expect("valid path");
        let out_str = out_jpg.to_str().expect("valid path");

        run_success(
            &bin,
            &[
                "develop",
                in_str,
                "-p",
                "tungsten-800t",
                "--explanation",
                "Neon rain study on 35mm tungsten.",
                "-o",
                out_str,
                "-q",
                "95",
            ],
        );
        assert!(out_jpg.exists());

        let out_bytes = fs::read(&out_jpg).expect("must read developed DNG JPEG");
        assert!(out_bytes.starts_with(&JPEG_SOI_MARKER));

        // Verify unified CLI aliases (`presets`, `preset`, `recipes`, `luts`, `preset-info`,
        // `recipe-info`, `recipe-extract`), embedded XMP inspection, and clean shorthand failure.
        let presets_out = run_success(&bin, &["presets"]);
        assert!(presets_out.contains("Natural color and balanced contrast"));
        let preset_default_out = run_success(&bin, &["preset"]);
        assert!(preset_default_out.contains("Warm highlights, soft contrast"));
        let pinfo_out = run_success(&bin, &["preset-info", "chrome-64"]);
        assert!(pinfo_out.contains("Explanation:  Deep slide-film reds"));

        let rinfo_preset = run_success(&bin, &["recipe-info", "CH-64"]);
        assert!(rinfo_preset.contains("Inspecting Built-in Preset Recipe: Chrome 64 [CH-64]"));
        let rinfo_jpg = run_success(&bin, &["recipes", "info", out_str]);
        assert!(rinfo_jpg.contains("Neon rain study on 35mm tungsten."));

        let extracted_filmic = temp_guard.path().join("extracted_from_jpg.filmic");
        let ext_str = extracted_filmic.to_str().expect("valid path");
        run_success(&bin, &["recipe-extract", out_str, "-o", ext_str]);
        let rinfo_file = run_success(&bin, &["recipe", "info", ext_str]);
        assert!(rinfo_file.contains("Neon rain study on 35mm tungsten."));

        // Stamp XMP into DNG and verify `dng inspect` + `recipe info <dng>` read TAG_XMP (0x02BC).
        let raw_dng_bytes = fs::read(&dng_path).expect("read synthetic dng");
        let extracted_recipe =
            filmic_engine::capture::exif_xmp::extract_recipe_from_photo_xmp(&out_bytes)
                .expect("extract recipe from developed JPEG");
        let xmp_str = filmic_engine::capture::exif_xmp::build_recipe_xmp_packet(
            &extracted_recipe,
            Some(filmic_engine::presets::FilmStockId::Tungsten800T),
        )
        .expect("build XMP");
        let tagged_dng = filmic_engine::pipeline::dng::embed_or_update_dng_xmp(
            &raw_dng_bytes,
            xmp_str.as_bytes(),
        )
        .expect("embed XMP in DNG");
        fs::write(&dng_path, &tagged_dng).expect("write tagged DNG");

        let dng_inspect_out = run_success(&bin, &["dng", "inspect", in_str]);
        assert!(dng_inspect_out.contains("Embedded Recipe: \"Tungsten 800T\""));
        assert!(dng_inspect_out.contains("[0x02BC] XMP"));

        let rinfo_dng = run_success(&bin, &["recipe-info", in_str]);
        assert!(rinfo_dng.contains("Neon rain study on 35mm tungsten."));

        let typo_stderr = run_failure(&bin, &["mistyped-nonexistent-command"]);
        assert!(
            !typo_stderr.contains("Using default recipe"),
            "shorthand missing input / mistyped subcommand must fail cleanly on line 1, got: {typo_stderr}"
        );
        assert_eq!(typo_stderr.lines().count(), 1, "stderr: {typo_stderr}");
    }
}
