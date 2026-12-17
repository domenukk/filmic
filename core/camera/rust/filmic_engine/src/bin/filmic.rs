//! `filmic` — Cinema Film Simulation & RAW Darkroom Studio CLI binary.
//!
//! Thin presentation entrypoint delegating 100% of argument parsing and execution to the
//! canonical [`filmic_engine::cli`] Single Source of Truth.

use std::process::ExitCode;

use clap::Parser;
use filmic_engine::cli::{Cli, run_parsed_cli, sanitize_error};

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(parsed) => parsed,
        Err(clap_err) => {
            let is_err_exit = clap_err.use_stderr();
            if let Err(io_err) = clap_err.print() {
                eprintln!("{io_err}");
                return ExitCode::FAILURE;
            }
            return if is_err_exit {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            };
        }
    };
    match run_parsed_cli(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{}", sanitize_error(err));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use clap::{CommandFactory, Parser};
    use filmic_engine::{
        capture::{
            develop::encode_finished_jpeg_with_metadata,
            exif_xmp::{PhotoExifMetadata, extract_recipe_from_photo_xmp},
            image_ops::decode_upright_rgb_from_encoded_bytes,
            photo_frame::{
                PhotoFrameStyle,
                cli_framing::{
                    FrameAspectArg, FrameCliArgs, FrameStyleArg, InputExifTelemetry,
                    ResolvedPresetIdentity, apply_aspect_and_photo_frame, build_photo_frame_spec,
                    extract_input_exif_telemetry, resolve_active_preset_identity,
                },
            },
        },
        cli::{Cli, Commands, PresetCommands, run_from_args},
        constants::RGB_CHANNELS,
        pipeline::RgbBuffer,
        presets::FilmStockId,
        recipe::FilmRecipe,
    };

    const TEST_SRC_W: u32 = 120;
    const TEST_SRC_H: u32 = 90;
    const TEST_E2E_W: u32 = 80;
    const TEST_E2E_H: u32 = 60;
    const TEST_JPEG_QUALITY: u8 = 92;
    const TEST_ISO_400: u32 = 400;
    const TEST_SHUTTER_DENOM_250: u32 = 250;
    const TEST_FOCAL_35MM: u16 = 35;
    const FLOAT_EPSILON: f32 = 1e-3;

    fn sample_rgb(width: u32, height: u32) -> RgbBuffer {
        let mut pixels = vec![0_u8; (width as usize) * (height as usize) * RGB_CHANNELS];
        for (idx, chunk) in pixels
            .as_chunks_mut::<RGB_CHANNELS>()
            .0
            .iter_mut()
            .enumerate()
        {
            let v = u8::try_from(48 + (idx % 160)).unwrap_or(120);
            *chunk = [v, 96, 148];
        }
        RgbBuffer {
            width,
            height,
            pixels,
        }
    }

    #[test]
    fn cli_command_factory_debug_assert_passes() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parse_develop_and_batch_frame_and_explanation_flags() {
        for (raw_style, expected_style) in [
            ("none", FrameStyleArg::None),
            ("gallery-white", FrameStyleArg::GalleryWhite),
            ("obsidian-matte", FrameStyleArg::ObsidianMatte),
            ("instant-caption", FrameStyleArg::InstantCaption),
            ("film-rebate-35mm", FrameStyleArg::FilmRebate35mm),
        ] {
            let parsed = Cli::try_parse_from([
                "filmic",
                "develop",
                "photo.dng",
                "--frame-style",
                raw_style,
                "--frame-aspect",
                "4:5",
                "--frame-caption",
                "TOKYO 2026",
                "--explanation",
                "Afternoon golden hour study.",
                "--hide-frame-sim",
                "--hide-frame-exif",
            ])
            .unwrap();
            let Some(Commands::Develop { shared, .. }) = parsed.command else {
                panic!("expected develop command");
            };
            assert_eq!(shared.framing.frame_style, expected_style);
            assert_eq!(shared.framing.frame_aspect, FrameAspectArg::Ratio4x5);
            assert_eq!(shared.emulsion.frame_caption.as_deref(), Some("TOKYO 2026"));
            assert_eq!(
                shared.emulsion.explanation.as_deref(),
                Some("Afternoon golden hour study.")
            );
            assert!(shared.framing.hide_frame_sim && shared.framing.hide_frame_exif);
        }

        for (raw_aspect, expected_aspect) in [
            ("original", FrameAspectArg::Original),
            ("1:1", FrameAspectArg::Ratio1x1),
            ("4:5", FrameAspectArg::Ratio4x5),
            ("3:2", FrameAspectArg::Ratio3x2),
            ("16:9", FrameAspectArg::Ratio16x9),
        ] {
            let parsed = Cli::try_parse_from([
                "filmic",
                "batch",
                "roll_dir",
                "--frame-style",
                "gallery-white",
                "--frame-aspect",
                raw_aspect,
                "--frame-caption",
                "ROLL #4",
                "--description",
                "Studio contact sheet.",
            ])
            .unwrap();
            let Some(Commands::Batch { shared, .. }) = parsed.command else {
                panic!("expected batch command");
            };
            assert_eq!(shared.framing.frame_style, FrameStyleArg::GalleryWhite);
            assert_eq!(shared.framing.frame_aspect, expected_aspect);
            assert_eq!(shared.emulsion.frame_caption.as_deref(), Some("ROLL #4"));
            assert_eq!(
                shared.emulsion.explanation.as_deref(),
                Some("Studio contact sheet.")
            );
        }

        assert!(
            Cli::try_parse_from(["filmic", "develop", "a.dng", "--frame-style", "bogus"]).is_err()
        );
        assert!(
            Cli::try_parse_from(["filmic", "develop", "a.dng", "--frame-aspect", "7:3"]).is_err()
        );
    }

    #[test]
    fn cli_aliases_presets_recipes_luts_and_flat_info_extract_parse_cleanly() {
        let plural_alias = Cli::try_parse_from(["filmic", "presets"]).unwrap();
        assert!(matches!(
            plural_alias.command,
            Some(Commands::Preset { command: None })
        ));
        let singular_cmd = Cli::try_parse_from(["filmic", "preset"]).unwrap();
        assert!(matches!(
            singular_cmd.command,
            Some(Commands::Preset { command: None })
        ));
        let preset_list = Cli::try_parse_from(["filmic", "preset", "list"]).unwrap();
        assert!(matches!(
            preset_list.command,
            Some(Commands::Preset {
                command: Some(PresetCommands::List)
            })
        ));
        assert!(Cli::try_parse_from(["filmic", "recipes", "info", "chrome-64"]).is_ok());
        assert!(Cli::try_parse_from(["filmic", "luts", "info", "grade.cube"]).is_ok());
        assert!(Cli::try_parse_from(["filmic", "preset-info", "chrome-64"]).is_ok());
        assert!(Cli::try_parse_from(["filmic", "recipe-info", "chrome-64"]).is_ok());
        assert!(Cli::try_parse_from(["filmic", "recipe-extract", "shot.dng"]).is_ok());
    }

    #[test]
    fn shorthand_missing_file_fails_cleanly_before_recipe_resolution() {
        let err = run_from_args(["filmic", "nonexistent_mistyped_subcommand"])
            .expect_err("missing shorthand target must fail cleanly");
        assert!(err.contains("does not exist"));
        assert!(!err.contains('\n'));
    }

    #[test]
    fn photo_frame_spec_populates_preset_exif_caption_and_visibility_flags() {
        let recipe = FilmRecipe {
            iso: TEST_ISO_400,
            ..FilmRecipe::default()
        };
        let exif = PhotoExifMetadata {
            exposure_time_num: 1,
            exposure_time_den: TEST_SHUTTER_DENOM_250,
            iso_speed: u16::try_from(TEST_ISO_400).unwrap(),
            focal_length_mm: 24.0,
            focal_length_35mm_equiv: TEST_FOCAL_35MM,
            ..PhotoExifMetadata::default()
        };
        let tagged_jpeg = encode_finished_jpeg_with_metadata(
            &sample_rgb(32, 24),
            TEST_JPEG_QUALITY,
            &exif,
            &recipe,
            Some(FilmStockId::Chrome64),
        )
        .unwrap();

        let identity = resolve_active_preset_identity(Some("chrome-64"), None, &recipe);
        let telemetry = extract_input_exif_telemetry(&tagged_jpeg, &recipe);
        let framing = FrameCliArgs {
            frame_style: FrameStyleArg::ObsidianMatte,
            frame_aspect: FrameAspectArg::Ratio3x2,
            hide_frame_sim: false,
            hide_frame_exif: true,
        };
        let spec = build_photo_frame_spec(
            PhotoFrameStyle::ObsidianMatte,
            &identity,
            telemetry,
            Some("  ROLL #2 · 14A  "),
            framing,
        );
        assert_eq!(spec.style, PhotoFrameStyle::ObsidianMatte);
        assert_eq!(spec.film_simulation, "Chrome 64");
        assert_eq!(spec.stock_code, "CH-64");
        assert!((spec.focal_length_mm - f32::from(TEST_FOCAL_35MM)).abs() < FLOAT_EPSILON);
        assert!((spec.shutter_speed_s - (1.0 / f64::from(TEST_SHUTTER_DENOM_250))).abs() < 1e-6);
        assert_eq!(spec.iso, TEST_ISO_400);
        assert_eq!(spec.caption_label, "ROLL #2 · 14A");
        assert!(
            spec.show_film_simulation && !spec.show_exposure_metadata && spec.show_caption_label
        );
    }

    #[test]
    fn frame_rgb_pipeline_crops_aspect_and_expands_border_dimensions() {
        let src = sample_rgb(TEST_SRC_W, TEST_SRC_H);
        let identity = ResolvedPresetIdentity {
            display_name: "Chrome 64".to_string(),
            stock_code: "CH-64".to_string(),
            stock_id: Some(FilmStockId::Chrome64),
        };
        let telemetry = InputExifTelemetry {
            focal_length_mm: 35.0,
            aperture_f_number: 2.0,
            shutter_speed_s: 1.0 / 125.0,
            iso: TEST_ISO_400,
        };

        let none_spec = build_photo_frame_spec(
            PhotoFrameStyle::None,
            &identity,
            telemetry,
            None,
            FrameCliArgs::default(),
        );
        let sq = apply_aspect_and_photo_frame(src.clone(), FrameAspectArg::Ratio1x1, &none_spec)
            .unwrap();
        assert_eq!((sq.width, sq.height), (90, 90));

        let gallery_spec = build_photo_frame_spec(
            PhotoFrameStyle::GalleryWhite,
            &identity,
            telemetry,
            Some("2026-11-04"),
            FrameCliArgs::default(),
        );
        let gallery =
            apply_aspect_and_photo_frame(src.clone(), FrameAspectArg::Original, &gallery_spec)
                .unwrap();
        assert!(gallery.width > TEST_SRC_W && gallery.height > TEST_SRC_H);
        assert_eq!(&gallery.pixels[0..3], &[250, 248, 243]);

        let obsidian_spec = build_photo_frame_spec(
            PhotoFrameStyle::ObsidianMatte,
            &identity,
            telemetry,
            None,
            FrameCliArgs::default(),
        );
        let obs_sq =
            apply_aspect_and_photo_frame(src, FrameAspectArg::Ratio1x1, &obsidian_spec).unwrap();
        assert!(obs_sq.width > 90 && obs_sq.width < TEST_SRC_W);
        assert!(obs_sq.height > obs_sq.width);
        assert_eq!(&obs_sq.pixels[0..3], &[14, 14, 16]);
    }

    #[test]
    fn end_to_end_develop_and_batch_write_framed_jpegs_and_embed_custom_explanation() {
        let tmp = tempfile::tempdir().unwrap();
        let in_dir = tmp.path().join("in");
        let batch_out_dir = tmp.path().join("batch_out");
        fs::create_dir_all(&in_dir).unwrap();

        let src_buf = sample_rgb(TEST_E2E_W, TEST_E2E_H);
        let src_img =
            image::RgbImage::from_raw(src_buf.width, src_buf.height, src_buf.pixels).unwrap();
        let in_png = in_dir.join("shot_01.png");
        src_img.save(&in_png).unwrap();
        let dev_jpg = tmp.path().join("framed_rebate.jpg");

        run_from_args([
            "filmic",
            "develop",
            in_png.to_str().unwrap(),
            "-o",
            dev_jpg.to_str().unwrap(),
            "-p",
            "chrome-64",
            "--frame-style",
            "film-rebate-35mm",
            "--frame-aspect",
            "1:1",
            "--frame-caption",
            "ROLL #1 · 1A",
            "--explanation",
            "Overcast street test in Shinjuku.",
        ])
        .unwrap();
        let dev_bytes = fs::read(&dev_jpg).unwrap();
        let decoded_dev = decode_upright_rgb_from_encoded_bytes(&dev_bytes).unwrap();
        assert_eq!((decoded_dev.width, decoded_dev.height), (76, 92));
        let extracted_dev = extract_recipe_from_photo_xmp(&dev_bytes).unwrap();
        assert_eq!(
            extracted_dev.explanation(),
            "Overcast street test in Shinjuku."
        );

        run_from_args([
            "filmic",
            "batch",
            in_dir.to_str().unwrap(),
            "-o",
            batch_out_dir.to_str().unwrap(),
            "-p",
            "golden-200",
            "--frame-style",
            "instant-caption",
            "--frame-aspect",
            "3:2",
            "--frame-caption",
            "KYOTO",
            "--description",
            "Afternoon walk roll.",
            "--hide-frame-exif",
            "-j",
            "2",
        ])
        .unwrap();
        let batch_jpg = batch_out_dir.join("shot_01.jpg");
        let batch_bytes = fs::read(&batch_jpg).unwrap();
        let decoded_batch = decode_upright_rgb_from_encoded_bytes(&batch_bytes).unwrap();
        assert!(decoded_batch.width > TEST_E2E_W && decoded_batch.height > 53);
        let extracted_batch = extract_recipe_from_photo_xmp(&batch_bytes).unwrap();
        assert_eq!(extracted_batch.explanation(), "Afternoon walk roll.");

        // Multi-source `recipe-info` / `recipe info`: preset slug, .jpg XMP, and .filmic file.
        run_from_args(["filmic", "presets"]).unwrap();
        run_from_args(["filmic", "preset"]).unwrap();
        run_from_args(["filmic", "preset-info", "CH-64"]).unwrap();
        run_from_args(["filmic", "recipe-info", "chrome-64"]).unwrap();
        run_from_args(["filmic", "recipe-info", dev_jpg.to_str().unwrap()]).unwrap();
    }

    #[test]
    fn unframed_develop_preserves_source_camera_exif_and_encodes_real_png() {
        let tmp = tempfile::tempdir().unwrap();
        let src_exif = PhotoExifMetadata {
            make: "Leitz Camera".to_string(),
            model: "M-D Rangefinder".to_string(),
            exposure_time_num: 1,
            exposure_time_den: 500,
            iso_speed: 160,
            focal_length_mm: 35.0,
            focal_length_35mm_equiv: 35,
            lens_model: "35mm f/2 APO".to_string(),
            orientation: 1,
            gps: None,
            ..PhotoExifMetadata::default()
        };
        let in_jpg = tmp.path().join("camera_source.jpg");
        let tagged = encode_finished_jpeg_with_metadata(
            &sample_rgb(TEST_E2E_W, TEST_E2E_H),
            TEST_JPEG_QUALITY,
            &src_exif,
            &FilmRecipe::default(),
            None,
        )
        .unwrap();
        fs::write(&in_jpg, &tagged).unwrap();

        let out_jpg = tmp.path().join("unframed_out.jpg");
        run_from_args([
            "filmic",
            "develop",
            in_jpg.to_str().unwrap(),
            "-o",
            out_jpg.to_str().unwrap(),
            "-p",
            "chrome-64",
        ])
        .unwrap();
        let preserved = filmic_engine::capture::exif_xmp::parse_jpeg_exif_metadata(
            &fs::read(&out_jpg).unwrap(),
        )
        .unwrap();
        assert_eq!(preserved.make, "Leitz Camera");
        assert_eq!(preserved.model, "M-D Rangefinder");
        assert_eq!(preserved.exposure_time_num, 1);
        assert_eq!(preserved.exposure_time_den, 500);
        assert_eq!(preserved.iso_speed, 160);
        assert_eq!(preserved.focal_length_35mm_equiv, 35);
        assert_eq!(preserved.lens_model, "35mm f/2 APO");

        let out_png = tmp.path().join("unframed_out.png");
        run_from_args([
            "filmic",
            "develop",
            in_jpg.to_str().unwrap(),
            "-o",
            out_png.to_str().unwrap(),
            "-p",
            "chrome-64",
        ])
        .unwrap();
        let png_bytes = fs::read(&out_png).unwrap();
        assert!(
            png_bytes.starts_with(&filmic_engine::constants::PNG_MAGIC),
            "unframed -o out.png must write real PNG bytes, not JPEG"
        );
    }

    #[test]
    fn cli_help_texts_contain_descriptions_and_zero_raw_backticks_or_trademarks() {
        let mut root_cmd = Cli::command();
        let root_help = root_cmd.render_long_help().to_string();
        assert!(root_help.contains("Input image file"));
        assert!(root_help.contains("Output file path"));
        assert!(
            !root_help.contains('`'),
            "root --help must not contain raw markdown backticks:\n{root_help}"
        );

        for sub in root_cmd.get_subcommands_mut() {
            let sub_help = sub.render_long_help().to_string();
            assert!(
                !sub_help.contains('`'),
                "subcommand '{}' --help leaked raw backtick:\n{sub_help}",
                sub.get_name()
            );
            let lower = sub_help.to_ascii_lowercase();
            for forbidden in [
                "kodachrome",
                "cinestill",
                "polaroid",
                "aerochrome",
                "filmic pro",
            ] {
                assert!(
                    !lower.contains(forbidden),
                    "subcommand '{}' --help leaked trademark '{forbidden}'",
                    sub.get_name()
                );
            }
        }
    }
}
