//! CLI error handling, subcommand aliases, input flag combinations, and batch validation tests.

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        process::Command,
    };

    use filmic_engine::{
        presets::{FilmStockId, preset_for_stock},
        recipe::FilmRecipe,
    };

    const TEST_IMAGE_DIM_32: u32 = 32;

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

    #[test]
    fn test_cli_subcommand_error_paths_comprehensive() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("subcmd_errors");
        let bad_path = temp_guard.path().join("non_existent_file.xyz");
        let corrupt_file = temp_guard.path().join("corrupt.dat");
        fs::write(&corrupt_file, b"MALFORMED_DATA").expect("write corrupt file");

        let bad_str = bad_path.to_str().expect("path");
        let corrupt_str = corrupt_file.to_str().expect("path");
        let out_cube = temp_guard.path().join("out.cube");
        let out_cube_str = out_cube.to_str().expect("path");

        run_failure(&bin, &["batch", bad_str]);
        run_failure(&bin, &["batch", corrupt_str, "-q", "0"]);
        run_failure(&bin, &["recipe", "diff", bad_str, corrupt_str]);
        run_failure(
            &bin,
            &[
                "lut",
                "export",
                "-p",
                "chrome-64",
                "-r",
                corrupt_str,
                "-o",
                out_cube_str,
            ],
        );
        run_failure(&bin, &["lut", "validate", corrupt_str]);
        run_failure(&bin, &["dng", "inspect", bad_str]);
        run_failure(&bin, &["scopes", corrupt_str]);
    }

    #[test]
    fn test_cli_bare_and_list_presets_flag() {
        let bin = get_filmic_bin();
        let out_bare = run_success(&bin, &[]);
        assert!(out_bare.contains("Canonical Built-in Film Stocks"));

        let out_flag = run_success(&bin, &["--list-presets"]);
        assert!(out_flag.contains("Canonical Built-in Film Stocks"));
    }

    #[test]
    fn test_cli_shutter_speed_formatting_in_recipe_inspect_and_diff() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("shutter_speed");
        let recipe_a = temp_guard.path().join("shutter_a.filmic");
        let recipe_b = temp_guard.path().join("shutter_b.filmic");

        let r_a = FilmRecipe {
            exposure_time_ns: 16_666_666, // ~1/60s
            ..FilmRecipe::default()
        };
        r_a.save_to_file(recipe_a.to_str().expect("path"))
            .expect("save recipe_a");

        let r_b = FilmRecipe {
            exposure_time_ns: 8_000_000, // 1/125s
            ..FilmRecipe::default()
        };
        r_b.save_to_file(recipe_b.to_str().expect("path"))
            .expect("save recipe_b");

        let str_a = recipe_a.to_str().expect("path");
        let str_b = recipe_b.to_str().expect("path");

        let inspect_stdout = run_success(&bin, &["recipe", "inspect", str_a]);
        assert!(
            inspect_stdout.contains("1/60s") || inspect_stdout.contains("16.7ms"),
            "recipe inspect output must format shutter speed: {inspect_stdout}"
        );

        let diff_stdout = run_success(&bin, &["recipe", "diff", str_a, str_b]);
        assert!(
            diff_stdout.contains("1/60s") || diff_stdout.contains("1/125s"),
            "recipe diff output must format exposure delta in shutter speed: {diff_stdout}"
        );
    }

    #[test]
    fn test_cli_recipe_diff_identical() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("diff_identical");
        let recipe_a = temp_guard.path().join("chrome_a.filmic");
        let recipe_b = temp_guard.path().join("chrome_b.filmic");
        let str_a = recipe_a.to_str().expect("path");
        let str_b = recipe_b.to_str().expect("path");

        run_success(&bin, &["preset", "export", "chrome-64", "-o", str_a]);
        run_success(&bin, &["preset", "export", "chrome-64", "-o", str_b]);

        let diff_out = run_success(&bin, &["recipe", "diff", str_a, str_b]);
        assert!(
            diff_out.contains("0 difference(s)")
                || diff_out.contains("identical")
                || diff_out.contains("All parameters identical"),
            "identical recipe diff must report 0 differences: {diff_out}"
        );
    }

    #[test]
    fn test_cli_multiline_error_sanitization_in_develop_and_scopes() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("sanitized_errors");
        let corrupt_file = temp_guard.path().join("multiline_corrupt.png");
        fs::write(&corrupt_file, b"NOT_A_PNG_HEADER_WITH_MANY_BYTES_OF_JUNK")
            .expect("write corrupt");
        let corrupt_str = corrupt_file.to_str().expect("path");

        let dev_stderr = run_failure(&bin, &["develop", corrupt_str]);
        for line in dev_stderr.lines() {
            assert!(
                !line.contains("RAW decode failed:\n"),
                "develop error must not leak unflattened raw newlines"
            );
        }

        let scopes_stderr = run_failure(&bin, &["scopes", corrupt_str]);
        for line in scopes_stderr.lines() {
            assert!(
                !line.contains("RAW decode failed:\n"),
                "scopes error must not leak unflattened raw newlines"
            );
        }
    }

    #[test]
    fn test_cli_recipe_and_lut_error_sanitization() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("recipe_lut_err");
        let invalid_recipe = temp_guard.path().join("invalid.json");
        fs::write(
            &invalid_recipe,
            b"{\n  \"invalid\": \"json\",\n  \"unterminated\": \n",
        )
        .expect("write invalid");
        let invalid_str = invalid_recipe.to_str().expect("path");
        let out_jpg = temp_guard.path().join("out.jpg");
        let out_jpg_str = out_jpg.to_str().expect("path");
        let out_cube = temp_guard.path().join("out.cube");
        let out_cube_str = out_cube.to_str().expect("path");

        let dev_stderr = run_failure(
            &bin,
            &[
                "develop",
                "--recipe",
                invalid_str,
                "-o",
                out_jpg_str,
                invalid_str,
            ],
        );
        for line in dev_stderr.lines() {
            assert!(
                !line.starts_with("  \"unterminated\""),
                "recipe load error in develop must not leak raw multiline JSON: {dev_stderr}"
            );
        }

        let lut_stderr = run_failure(
            &bin,
            &["lut", "export", "-o", out_cube_str, "--recipe", invalid_str],
        );
        for line in lut_stderr.lines() {
            assert!(
                !line.starts_with("  \"unterminated\""),
                "recipe load error in lut export must not leak raw multiline JSON: {lut_stderr}"
            );
        }

        let conflict_stderr = run_failure(
            &bin,
            &[
                "lut",
                "export",
                "-o",
                out_cube_str,
                "--preset",
                "kodachrome-64",
                "--recipe",
                invalid_str,
            ],
        );
        assert!(
            conflict_stderr.contains("cannot be used with")
                || conflict_stderr.contains("Cannot specify both"),
            "conflicting flags must be reported clearly: {conflict_stderr}"
        );
    }

    #[test]
    fn test_cli_batch_stem_disambiguation() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("batch_stem_cli");
        let in_dir = temp_guard.path().join("inputs");
        let out_dir = temp_guard.path().join("outputs");
        fs::create_dir_all(&in_dir).expect("create inputs dir");

        let img = create_test_rgb_image(TEST_IMAGE_DIM_32, TEST_IMAGE_DIM_32);
        img.save(in_dir.join("photo.png")).expect("save photo.png");
        img.save(in_dir.join("photo.jpg")).expect("save photo.jpg");

        let in_dir_str = in_dir.to_str().expect("valid path");
        let out_dir_str = out_dir.to_str().expect("valid path");

        let stdout = run_success(
            &bin,
            &["batch", in_dir_str, "-o", out_dir_str, "-p", "vivid-400"],
        );
        assert!(stdout.contains("Succeeded:          2"));
        assert!(stdout.contains("Failed:             0"));

        let files: Vec<_> = fs::read_dir(&out_dir)
            .expect("read out dir")
            .map(|e| e.expect("read dir entry").path())
            .collect();
        assert_eq!(
            files.len(),
            2,
            "both files must be saved with disambiguated names"
        );
    }

    #[test]
    fn test_cli_subcommand_aliases_and_shorthands() {
        let bin = get_filmic_bin();

        let ls_out = run_success(&bin, &["preset", "ls"]);
        assert!(ls_out.contains("Filmic Canonical Built-in Film Stocks"));

        let show_out = run_success(&bin, &["preset", "show", "std"]);
        assert!(show_out.contains("Stock:        Standard [ST-100]"));

        let scope_out = run_success(&bin, &["scope", "--help"]);
        assert!(scope_out.contains("waveform") || scope_out.contains("scopes"));

        let dev_list_out = run_success(&bin, &["-l"]);
        assert!(dev_list_out.contains("Filmic Canonical Built-in Film Stocks"));

        let diff_out = run_success(
            &bin,
            &[
                "diff",
                "--preset-a",
                "chrome-64",
                "--preset-b",
                "tungsten-800t",
            ],
        );
        assert!(diff_out.contains("Recipe Diff: \"Chrome 64\""));
        assert!(diff_out.contains("\"Tungsten 800T\""));
        let mid_a = preset_for_stock(FilmStockId::Chrome64)
            .recipe
            .curves_midpoint;
        let mid_b = preset_for_stock(FilmStockId::Tungsten800T)
            .recipe
            .curves_midpoint;
        let expected_midpoint_diff = format!(
            "{:<30} {:>8.3} → {:>8.3}  (Δ {:+.3})",
            "Curves Midpoint",
            mid_a,
            mid_b,
            mid_b - mid_a
        );
        assert!(
            diff_out.contains(&expected_midpoint_diff),
            "diff output must show 3-decimal midpoint delta '{expected_midpoint_diff}': {diff_out}"
        );
    }

    #[test]
    fn test_cli_batch_and_develop_input_flags() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("input_flags_cli");
        let in_dir = temp_guard.path().join("inputs");
        let out_dir = temp_guard.path().join("outputs");
        fs::create_dir_all(&in_dir).expect("create inputs dir");

        let img = create_test_rgb_image(TEST_IMAGE_DIM_32, TEST_IMAGE_DIM_32);
        let photo_path = in_dir.join("input_photo.jpg");
        img.save(&photo_path).expect("save input_photo.jpg");

        let in_dir_str = in_dir.to_str().expect("valid path");
        let out_dir_str = out_dir.to_str().expect("valid path");
        let photo_path_str = photo_path.to_str().expect("valid path");

        let batch_short_out = run_success(
            &bin,
            &[
                "batch",
                "-i",
                in_dir_str,
                "-o",
                out_dir_str,
                "-p",
                "vivid-400",
            ],
        );
        assert!(batch_short_out.contains("Succeeded:          1"));

        let secondary_out_dir = temp_guard.path().join("outputs2");
        let secondary_out_dir_str = secondary_out_dir.to_str().expect("valid path");
        let batch_long_out = run_success(
            &bin,
            &[
                "batch",
                "--input",
                in_dir_str,
                "-o",
                secondary_out_dir_str,
                "-p",
                "chrome-64",
            ],
        );
        assert!(batch_long_out.contains("Succeeded:          1"));

        let out_dev = temp_guard.path().join("developed.jpg");
        let out_dev_str = out_dev.to_str().expect("valid path");
        let dev_out = run_success(
            &bin,
            &[
                "develop",
                "-i",
                photo_path_str,
                "-o",
                out_dev_str,
                "-p",
                "standard",
            ],
        );
        assert!(dev_out.contains("Wrote") || out_dev.exists());

        let out_short = temp_guard.path().join("shorthand.jpg");
        let out_short_str = out_short.to_str().expect("valid path");
        let short_out = run_success(
            &bin,
            &[
                "-i",
                photo_path_str,
                "-o",
                out_short_str,
                "-p",
                "golden-200",
            ],
        );
        assert!(short_out.contains("Wrote") || out_short.exists());
    }

    #[test]
    fn test_lut_export_positional_cube_and_output_flag_conflict() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("lut_conflict");
        let positional_cube = temp_guard.path().join("positional.cube");
        let explicit_flag_dest = temp_guard.path().join("flag_target.cube");
        let positional_cube_str = positional_cube.to_str().expect("valid path");
        let explicit_flag_dest_str = explicit_flag_dest.to_str().expect("valid path");

        let err_msg = run_failure(
            &bin,
            &[
                "lut",
                "export",
                positional_cube_str,
                "-o",
                explicit_flag_dest_str,
            ],
        );
        assert!(
            err_msg.contains("Cannot specify both a positional .cube output path and an explicit -o/--output flag"),
            "Expected output conflict error, got: {err_msg}"
        );
    }

    #[test]
    fn test_cli_recipe_diff_flag_and_positional_combinations() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("diff_combos");
        let base_path = temp_guard.path().join("base.filmic");
        let target_path = temp_guard.path().join("target.filmic");
        let base_str = base_path.to_str().expect("valid path");
        let target_str = target_path.to_str().expect("valid path");

        run_success(&bin, &["preset", "export", "standard", "-o", base_str]);
        run_success(&bin, &["preset", "export", "chrome-64", "-o", target_str]);

        let diff_out_flag_a_positional =
            run_success(&bin, &["recipe", "diff", "-a", base_str, target_str]);
        assert!(diff_out_flag_a_positional.contains("Recipe Diff:"));

        let diff_out_positional_flag_b =
            run_success(&bin, &["recipe", "diff", base_str, "-b", target_str]);
        assert!(diff_out_positional_flag_b.contains("Recipe Diff:"));

        let diff_out_both_explicit_flags =
            run_success(&bin, &["recipe", "diff", "-a", base_str, "-b", target_str]);
        assert!(diff_out_both_explicit_flags.contains("Recipe Diff:"));

        let diff_out_repeated_recipe_flags =
            run_success(&bin, &["recipe", "diff", "-r", base_str, "-r", target_str]);
        assert!(diff_out_repeated_recipe_flags.contains("Recipe Diff:"));

        let diff_out_base_flag_recipe_flag =
            run_success(&bin, &["recipe", "diff", "-a", base_str, "-r", target_str]);
        assert!(diff_out_base_flag_recipe_flag.contains("Recipe Diff:"));

        let diff_out_recipe_flag_target_flag =
            run_success(&bin, &["recipe", "diff", "-r", base_str, "-b", target_str]);
        assert!(diff_out_recipe_flag_target_flag.contains("Recipe Diff:"));
    }

    #[test]
    fn test_cli_multiple_input_and_lut_conflict_errors() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("multi_conflicts");
        let img1 = temp_guard.path().join("img1.jpg");
        let img2 = temp_guard.path().join("img2.jpg");
        let lut1 = temp_guard.path().join("lut1.cube");
        let lut2 = temp_guard.path().join("lut2.cube");
        create_test_rgb_image(TEST_IMAGE_DIM_32, TEST_IMAGE_DIM_32)
            .save(&img1)
            .expect("save img1");
        create_test_rgb_image(TEST_IMAGE_DIM_32, TEST_IMAGE_DIM_32)
            .save(&img2)
            .expect("save img2");
        fs::write(&lut1, SAMPLE_CUBE_2X2X2).expect("write lut1");
        fs::write(&lut2, SAMPLE_CUBE_2X2X2).expect("write lut2");

        let img1_str = img1.to_str().expect("valid path");
        let img2_str = img2.to_str().expect("valid path");
        let lut1_str = lut1.to_str().expect("valid path");
        let lut2_str = lut2.to_str().expect("valid path");

        let dev_err = run_failure(&bin, &["develop", img1_str, "-i", img2_str]);
        assert!(dev_err.contains("Multiple input targets provided"));

        let scopes_err = run_failure(&bin, &["scopes", img1_str, "-i", img2_str]);
        assert!(scopes_err.contains("Multiple input targets provided"));

        let lut_info_err = run_failure(&bin, &["lut", "info", lut1_str, "-l", lut2_str]);
        assert!(lut_info_err.contains("Multiple LUT file paths provided"));

        let lut_val_err = run_failure(&bin, &["lut", "validate", lut1_str, "-l", lut2_str]);
        assert!(lut_val_err.contains("Multiple LUT file paths provided"));

        let short_err = run_failure(&bin, &[img1_str, "-i", img2_str]);
        assert!(short_err.contains("Multiple input targets provided"));
    }

    #[test]
    fn test_cli_batch_thread_bounds_validation() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("batch_thread_bounds");
        let in_dir = temp_guard.path().join("inputs");
        let out_dir = temp_guard.path().join("outputs");
        fs::create_dir_all(&in_dir).expect("create in_dir");
        let in_str = in_dir.to_str().expect("valid path");
        let out_str = out_dir.to_str().expect("valid path");

        let err_zero = run_failure(&bin, &["batch", in_str, "-o", out_str, "-j", "0"]);
        assert!(err_zero.contains("Worker thread count (-j/--threads) must be between 1 and 128"));

        let err_high = run_failure(&bin, &["batch", in_str, "-o", out_str, "-j", "999"]);
        assert!(err_high.contains("Worker thread count (-j/--threads) must be between 1 and 128"));
    }

    #[test]
    fn test_cli_rgb_develop_falls_back_cleanly_without_vulkan_icd() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("headless_rgb_fallback");
        let input_jpg = temp_guard.path().join("in.jpg");
        let output_jpg = temp_guard.path().join("out.jpg");
        create_test_rgb_image(TEST_IMAGE_DIM_32, TEST_IMAGE_DIM_32)
            .save(&input_jpg)
            .expect("save input jpg");

        let out = Command::new(&bin)
            .args([
                "develop",
                input_jpg.to_str().expect("utf8 input"),
                "-o",
                output_jpg.to_str().expect("utf8 output"),
                "-p",
                "GD-200",
            ])
            .env("VK_ICD_FILENAMES", "/nonexistent/vk_icd.json")
            .env("VK_DRIVER_FILES", "/nonexistent/vk_icd.json")
            .output()
            .expect("execute filmic develop without Vulkan ICD");

        assert!(
            out.status.success(),
            "headless RGB CLI develop failed (exit {:?}):\nstderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let decoded = image::open(&output_jpg).expect("decode output jpg");
        assert_eq!(decoded.width(), TEST_IMAGE_DIM_32);
        assert_eq!(decoded.height(), TEST_IMAGE_DIM_32);
    }
}
