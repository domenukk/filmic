//! Comprehensive integration tests for the Filmic CLI binary (`filmic`).
//!
//! Validates `preset list`, `preset info`, `preset export`, `recipe inspect`,
//! `recipe validate`, `recipe format`, `lut info`, `scopes`, `develop`, and
//! error reporting paths across JPEG, PNG, and .filmic inputs.

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        process::Command,
    };

    use filmic_engine::constants::JPEG_SOI_MARKER;

    const ALL_PRESET_SLUGS: &[&str] = &[
        "standard",
        "nostalgic-sun",
        "golden-200",
        "vivid-400",
        "chrome-64",
        "sunday-morning",
        "tungsten-800t",
        "iron-and-silver",
        "classic-bw",
        "faded-newsprint",
    ];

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
    fn test_cli_help_and_version() {
        let bin = get_filmic_bin();

        let help_output = Command::new(&bin)
            .arg("--help")
            .output()
            .expect("failed to execute filmic --help");
        assert!(help_output.status.success(), "--help must exit with 0");
        let help_text = String::from_utf8_lossy(&help_output.stdout);
        assert!(
            help_text.contains("develop"),
            "--help must mention develop subcommand"
        );
        assert!(
            help_text.contains("preset"),
            "--help must mention preset subcommand"
        );
        assert!(
            help_text.contains("recipe"),
            "--help must mention recipe subcommand"
        );
        assert!(
            help_text.contains("lut"),
            "--help must mention lut subcommand"
        );
        assert!(
            help_text.contains("scopes"),
            "--help must mention scopes subcommand"
        );

        let version_output = Command::new(&bin)
            .arg("--version")
            .output()
            .expect("failed to execute filmic --version");
        assert!(
            version_output.status.success(),
            "--version must exit with 0"
        );
        let version_text = String::from_utf8_lossy(&version_output.stdout);
        assert!(
            version_text.contains("filmic"),
            "--version must output filmic binary name"
        );
    }

    #[test]
    fn test_cli_preset_list() {
        let bin = get_filmic_bin();

        let output = Command::new(&bin)
            .args(["preset", "list"])
            .output()
            .expect("failed to execute filmic preset list");
        assert!(output.status.success(), "preset list must succeed");
        let text = String::from_utf8_lossy(&output.stdout);

        for slug in ALL_PRESET_SLUGS {
            assert!(
                text.contains(slug),
                "preset list must contain preset slug '{slug}'"
            );
        }
    }

    #[test]
    fn test_cli_preset_info_all_10() {
        let bin = get_filmic_bin();

        for slug in ALL_PRESET_SLUGS {
            let output = Command::new(&bin)
                .args(["preset", "info", slug])
                .output()
                .expect("failed to execute filmic preset info");
            assert!(
                output.status.success(),
                "preset info for '{slug}' must succeed"
            );
            let text = String::from_utf8_lossy(&output.stdout);
            assert!(
                text.contains("Stock:"),
                "preset info must output 'Stock:' header"
            );
            assert!(
                text.contains("Native ISO:"),
                "preset info must output native ISO sensitivity"
            );
            assert!(
                text.contains("Characteristics:"),
                "preset info must output color science characteristics"
            );
        }
    }

    #[test]
    fn test_cli_preset_export_inspect_and_validate() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("export");

        for slug in ALL_PRESET_SLUGS {
            let export_file = temp_guard.path().join(format!("{slug}.filmic"));
            let export_output = Command::new(&bin)
                .args([
                    "preset",
                    "export",
                    slug,
                    "-o",
                    export_file.to_str().expect("valid path"),
                ])
                .output()
                .expect("failed to execute filmic preset export");
            assert!(
                export_output.status.success(),
                "preset export for '{slug}' must succeed"
            );
            assert!(
                export_file.exists(),
                "exported .filmic file '{slug}.filmic' must exist on disk"
            );

            // Validate using `filmic recipe validate`
            let val_output = Command::new(&bin)
                .args([
                    "recipe",
                    "validate",
                    export_file.to_str().expect("valid path"),
                ])
                .output()
                .expect("failed to execute filmic recipe validate");
            assert!(
                val_output.status.success(),
                "recipe validate on exported '{slug}.filmic' must succeed"
            );
            let val_text = String::from_utf8_lossy(&val_output.stdout);
            assert!(
                val_text.contains("strictly valid"),
                "recipe validate output must indicate valid status"
            );

            // Inspect using `filmic recipe inspect`
            let inspect_output = Command::new(&bin)
                .args([
                    "recipe",
                    "inspect",
                    export_file.to_str().expect("valid path"),
                ])
                .output()
                .expect("failed to execute filmic recipe inspect");
            assert!(
                inspect_output.status.success(),
                "recipe inspect on exported '{slug}.filmic' must succeed"
            );
            let inspect_text = String::from_utf8_lossy(&inspect_output.stdout);
            assert!(
                inspect_text.contains("Status: Valid"),
                "recipe inspect must confirm physical bounds validity"
            );
        }
    }

    #[test]
    fn test_cli_recipe_format() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("format");
        let src_file = temp_guard.path().join("src_recipe.filmic");
        let dst_file = temp_guard.path().join("dst_recipe.filmic");

        // Export a recipe first
        let export_output = Command::new(&bin)
            .args([
                "preset",
                "export",
                "chrome-64",
                "-o",
                src_file.to_str().expect("valid path"),
            ])
            .output()
            .expect("export failed");
        assert!(export_output.status.success());

        // Format to destination
        let format_output = Command::new(&bin)
            .args([
                "recipe",
                "format",
                src_file.to_str().expect("valid path"),
                "-o",
                dst_file.to_str().expect("valid path"),
            ])
            .output()
            .expect("failed to execute recipe format");
        assert!(format_output.status.success(), "recipe format must succeed");
        assert!(dst_file.exists(), "formatted recipe file must exist");

        let content = fs::read_to_string(&dst_file).expect("must read formatted file");
        assert!(content.contains("\"format\": \"filmic-recipe-v1\""));
    }

    #[test]
    fn test_cli_lut_info() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("lut");
        let lut_file = temp_guard.path().join("test.cube");
        fs::write(&lut_file, SAMPLE_CUBE_2X2X2).expect("failed to write cube LUT");

        let output = Command::new(&bin)
            .args(["lut", "info", lut_file.to_str().expect("valid path")])
            .output()
            .expect("failed to execute lut info");
        assert!(
            output.status.success(),
            "lut info must succeed on valid cube"
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            text.contains("Test 2x2x2"),
            "lut info must display cube title"
        );
        assert!(text.contains("2³"), "lut info must display 2³ dimension");
        assert!(
            text.contains("8 lattice points"),
            "lut info must display point count"
        );

        // Non-existent LUT file must fail loudly
        let bad_file = temp_guard.path().join("non_existent.cube");
        let bad_output = Command::new(&bin)
            .args(["lut", "info", bad_file.to_str().expect("valid path")])
            .output()
            .expect("failed to execute lut info on bad file");
        assert!(
            !bad_output.status.success(),
            "lut info on missing file must fail"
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

        // Test scopes on PNG
        let png_output = Command::new(&bin)
            .args(["scopes", png_path.to_str().expect("valid path")])
            .output()
            .expect("failed to execute scopes on PNG");
        assert!(png_output.status.success(), "scopes on PNG must succeed");
        let png_text = String::from_utf8_lossy(&png_output.stdout);
        assert!(png_text.contains("Frame Scopes Analysis:"));
        assert!(png_text.contains("Focus Sharpness Score:"));
        assert!(png_text.contains("Dynamic Range:"));
        assert!(png_text.contains("AWB (Gray-World):"));

        // Test scopes on JPEG
        let jpeg_output = Command::new(&bin)
            .args(["scopes", jpeg_path.to_str().expect("valid path")])
            .output()
            .expect("failed to execute scopes on JPEG");
        assert!(jpeg_output.status.success(), "scopes on JPEG must succeed");
        let jpeg_text = String::from_utf8_lossy(&jpeg_output.stdout);
        assert!(jpeg_text.contains("Frame Scopes Analysis:"));
        assert!(jpeg_text.contains("Focus Sharpness Score:"));
    }

    #[test]
    fn test_cli_develop_workflow() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("develop");
        let test_img = create_test_rgb_image(64, 48);

        let input_png = temp_guard.path().join("input.png");
        let output_jpg = temp_guard.path().join("output_developed.jpg");
        test_img.save(&input_png).expect("failed to save input.png");

        // Develop subcommand
        let dev_output = Command::new(&bin)
            .args([
                "develop",
                input_png.to_str().expect("valid path"),
                "-p",
                "kodachrome-64",
                "-o",
                output_jpg.to_str().expect("valid path"),
                "-q",
                "92",
            ])
            .output()
            .expect("failed to execute filmic develop");
        assert!(dev_output.status.success(), "filmic develop must succeed");
        assert!(output_jpg.exists(), "developed output JPEG must exist");

        let out_bytes = fs::read(&output_jpg).expect("must read developed output JPEG");
        assert!(
            out_bytes.starts_with(&JPEG_SOI_MARKER),
            "output must be a valid JPEG starting with SOI"
        );
        assert!(out_bytes.len() > 100, "output JPEG must be non-trivial");

        // Shorthand develop syntax: `filmic input.png -p gold-200 -o shorthand.jpg`
        let shorthand_jpg = temp_guard.path().join("shorthand.jpg");
        let short_output = Command::new(&bin)
            .args([
                input_png.to_str().expect("valid path"),
                "-p",
                "gold-200",
                "-o",
                shorthand_jpg.to_str().expect("valid path"),
            ])
            .output()
            .expect("failed to execute shorthand develop");
        assert!(
            short_output.status.success(),
            "shorthand develop must succeed"
        );
        assert!(shorthand_jpg.exists(), "shorthand output JPEG must exist");
    }

    #[test]
    fn test_cli_error_paths() {
        let bin = get_filmic_bin();
        let temp_guard = TempDirGuard::new("errors");

        // Corrupt JSON recipe file
        let corrupt_recipe = temp_guard.path().join("corrupted.filmic");
        fs::write(&corrupt_recipe, "{ invalid json: 123 ]")
            .expect("failed to write corrupted recipe");
        let corrupt_val = Command::new(&bin)
            .args([
                "recipe",
                "validate",
                corrupt_recipe.to_str().expect("valid path"),
            ])
            .output()
            .expect("failed to execute");
        assert!(
            !corrupt_val.status.success(),
            "corrupt JSON recipe must fail validation"
        );

        // Unknown preset
        let unknown_preset = Command::new(&bin)
            .args(["preset", "info", "non-existent-emulsion-123"])
            .output()
            .expect("failed to execute");
        assert!(
            !unknown_preset.status.success(),
            "unknown preset must exit with non-zero code"
        );

        // Missing input file for develop
        let missing_input = Command::new(&bin)
            .args(["develop", "/non/existent/image.jpg"])
            .output()
            .expect("failed to execute");
        assert!(
            !missing_input.status.success(),
            "missing input file must fail develop"
        );

        // Missing input file for scopes
        let missing_scopes = Command::new(&bin)
            .args(["scopes", "/non/existent/image.png"])
            .output()
            .expect("failed to execute");
        assert!(
            !missing_scopes.status.success(),
            "missing input file must fail scopes"
        );
    }
}
