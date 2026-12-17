use super::*;

#[test]
fn test_parse_windows_devices_and_options_in_rust() {
    let sample_devices = r#"
[dshow @ 000001] DirectShow video devices
[dshow @ 000001]  "Integrated Webcam" (video)
[dshow @ 000001]   Alternative name "@device_pnp_\\?\usb#vid_0c45"
[dshow @ 000001]  "Logitech Brio 4K" (video)
[dshow @ 000001] DirectShow audio devices
[dshow @ 000001]  "Microphone" (audio)
"#;
    let devs = parse_windows_camera_device_list(sample_devices);
    assert_eq!(devs.len(), 2);
    assert_eq!(devs[0].friendly_name, "Integrated Webcam");
    assert_eq!(devs[0].lens_facing, LensFacing::Front);
    assert!(
        devs[0]
            .alternative_name
            .as_deref()
            .unwrap_or("")
            .contains("vid_0c45")
    );
    assert_eq!(devs[1].friendly_name, "Logitech Brio 4K");
    assert_eq!(devs[1].lens_facing, LensFacing::External);

    let sample_opts = r"
[dshow @ 000001]   pixel_format=yuyv422  min s=640x480 fps=30 max s=640x480 fps=30
[dshow @ 000001]   vcodec=mjpeg  min s=1280x720 fps=30 max s=1920x1080 fps=60
";
    let opts = parse_windows_camera_format_options(sample_opts);
    assert_eq!(opts.len(), 2);
    let best = select_best_windows_camera_format(&opts);
    assert_eq!(best.codec_or_pixel_format, "mjpeg");
    assert_eq!(best.width, 1920);
    assert_eq!(best.height, 1080);
}

#[test]
fn test_parse_windows_devices_ignores_stderr_errors_pins_and_deduplicates_pnp() {
    let failed_probe = "device list probe unavailable\ndummy: Immediate exit requested\n";
    assert_eq!(parse_windows_camera_device_list(failed_probe).len(), 0);

    let with_none_and_pin = r#"
[dshow @ 000001] DirectShow video devices (some may be both video and audio devices)
[dshow @ 000001]  "Rear World-Facing Camera" (video)
[dshow @ 000001]  Pin "Capture" (alternative pin name "0")
[dshow @ 000001]  "OBS Virtual Camera" (none)
"#;
    let parsed = parse_windows_camera_device_list(with_none_and_pin);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].friendly_name, "Rear World-Facing Camera");
    assert_eq!(parsed[0].lens_facing, LensFacing::Back);

    let pnp = "\n Integrated Webcam \nLogitech Brio 4K\nIntegrated Webcam\n";
    let pnp_devs = parse_windows_pnp_camera_list(pnp);
    assert_eq!(pnp_devs.len(), 2);
    assert_eq!(pnp_devs[0].friendly_name, "Integrated Webcam");
    assert_eq!(pnp_devs[0].lens_facing, LensFacing::Front);
    assert_eq!(pnp_devs[1].friendly_name, "Logitech Brio 4K");
    assert_eq!(pnp_devs[1].lens_facing, LensFacing::External);
}

#[test]
fn test_build_dng_container_rejects_encoded_jpeg_and_8bit_rgb() {
    let fake_jpeg = vec![0xFF_u8, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0xD9];
    assert!(
        crate::api::video::build_dng_container_bytes(fake_jpeg, 8, 6).is_err(),
        "8-bit JPEG must never be synthesized into a fake 16-bit Bayer DNG"
    );
    let rgb = vec![128_u8; 8 * 6 * 3];
    assert!(
        crate::api::video::build_dng_container_bytes(rgb, 8, 6).is_err(),
        "8-bit RGB buffer must never be subsampled into a fake Bayer DNG"
    );
    let genuine_raw16 = vec![0_u8; 8 * 6 * 2];
    let dng = crate::api::video::build_dng_container_bytes(genuine_raw16, 8, 6)
        .expect("genuine 16-bit Bayer buffer must succeed");
    assert!(dng.starts_with(b"II*\0"));
}
