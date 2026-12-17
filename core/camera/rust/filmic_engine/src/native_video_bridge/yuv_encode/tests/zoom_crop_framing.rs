//! Zoom-crop framing: recorded frames sample exactly the viewfinder's upright window.

use super::{
    super::{YuvSampleFormat, YuvToRgbParams},
    fused_yuv420::{CameraPlanes, OutputLayout, fused_output},
};
use crate::constants::RGB_CHANNELS;

/// Camera luma `GRADIENT_BASE + GRADIENT_STEP * index` along one sensor axis (neutral
/// chroma), so a converted pixel reveals which sensor column or row it sampled.
const GRADIENT_BASE: i32 = 20;
const GRADIENT_STEP: i32 = 3;
const NEUTRAL_CHROMA: u8 = 128;
/// Limited-range luma floor and excursion of the 8-bit encoder output.
const LIMITED_LUMA_FLOOR: f64 = 16.0;
const LIMITED_LUMA_SPAN: f64 = 219.0;
const FULL_RANGE_SPAN: f64 = 255.0;
/// Allowed deviation (sensor pixels) of a sampled position from the ideal window: covers
/// nearest-neighbour index flooring and integer centering, while a missing, doubled or
/// off-center zoom crop lands several pixels away at the frame edges.
const POSITION_TOLERANCE: f64 = 2.5;
/// Gradient sensor of the zoom-crop framing test (4:3 landscape, like Android main cameras).
const GRADIENT_SENSOR: (u32, u32) = (64, 48);

/// `NV21` camera planes of [`GRADIENT_SENSOR`] (see [`CameraPlanes::new`]) holding a luma
/// gradient along the sensor columns (`along_x`) or rows.
fn gradient_camera_planes(along_x: bool) -> (Vec<u8>, usize, Vec<u8>, usize) {
    let (width, height) = (GRADIENT_SENSOR.0 as usize, GRADIENT_SENSOR.1 as usize);
    let code = |index: usize| {
        u8::try_from(GRADIENT_BASE + GRADIENT_STEP * i32::try_from(index).unwrap_or(i32::MAX))
            .expect("gradient index fits in 8-bit luma")
    };
    let y = (0..height)
        .flat_map(|row| (0..width).map(move |col| code(if along_x { col } else { row })))
        .collect();
    let c = vec![NEUTRAL_CHROMA; width * (height / 2) + 2];
    (y, width, c, width)
}

/// Sensor index decoded from a full-range camera luma code (`R′ = G′ = B′ = Y′` for neutral
/// chroma).
fn gradient_index(full_range_luma: f64) -> f64 {
    (full_range_luma - f64::from(GRADIENT_BASE)) / f64::from(GRADIENT_STEP)
}

/// Upright `(width, height)` of the sensor frame of `params`.
fn upright_size(params: &YuvToRgbParams) -> (f64, f64) {
    let (sensor_w, sensor_h) = (f64::from(params.src_width), f64::from(params.src_height));
    if params.sensor_orientation_degrees.rem_euclid(180) == 0 {
        (sensor_w, sensor_h)
    } else {
        (sensor_h, sensor_w)
    }
}

/// Upright source window shown by a viewfinder / recording frame.
#[derive(Clone, Copy, Debug)]
struct UprightWindow {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl UprightWindow {
    /// The ideal window of `params`: the target-aspect center crop of the upright sensor
    /// frame, narrowed around its center by the zoom `crop_factor`.
    fn ideal(params: &YuvToRgbParams) -> Self {
        let (upright_w, upright_h) = upright_size(params);
        let (target_w, target_h) = (
            f64::from(params.target_width),
            f64::from(params.target_height),
        );
        let (aspect_w, aspect_h) = if upright_w * target_h > upright_h * target_w {
            (upright_h * target_w / target_h, upright_h)
        } else {
            (upright_w, upright_w * target_h / target_w)
        };
        let (width, height) = (aspect_w / params.crop_factor, aspect_h / params.crop_factor);
        Self {
            left: (upright_w - width) / 2.0,
            top: (upright_h - height) / 2.0,
            width,
            height,
        }
    }

    fn center(self) -> (f64, f64) {
        (self.left + self.width / 2.0, self.top + self.height / 2.0)
    }
}

/// Sensor pixel `(sx, sy)` shown at upright position `(ux, uy)` by the sensor of `params`
/// (mounted `sensor_orientation_degrees` clockwise from upright, optionally mirrored).
fn sensor_xy_for_upright(params: &YuvToRgbParams, (ux, uy): (f64, f64)) -> (f64, f64) {
    let (sensor_w, sensor_h) = (f64::from(params.src_width), f64::from(params.src_height));
    let ux = if params.mirror_horizontal {
        upright_size(params).0 - 1.0 - ux
    } else {
        ux
    };
    match params.sensor_orientation_degrees.rem_euclid(360) {
        90 => (uy, sensor_h - 1.0 - ux),
        180 => (sensor_w - 1.0 - ux, sensor_h - 1.0 - uy),
        270 => (sensor_w - 1.0 - uy, ux),
        _ => (ux, uy),
    }
}

/// Checks that every destination pixel `(dx, dy)` of `params`' target frame sampled the
/// sensor pixel of [`UprightWindow::ideal`]; `sampled(dx, dy)` returns the decoded `(sx, sy)`.
fn assert_samples_ideal_window(
    params: &YuvToRgbParams,
    label: &str,
    sampled: &dyn Fn(usize, usize) -> (f64, f64),
) {
    let window = UprightWindow::ideal(params);
    let (tw, th) = (params.target_width, params.target_height);
    for dy in 0..th {
        for dx in 0..tw {
            let ux = window.left + f64::from(dx) * window.width / f64::from(tw);
            let uy = window.top + f64::from(dy) * window.height / f64::from(th);
            let (ex, ey) = sensor_xy_for_upright(params, (ux, uy));
            let (sx, sy) = sampled(dx as usize, dy as usize);
            assert!(
                (sx - ex).abs() <= POSITION_TOLERANCE && (sy - ey).abs() <= POSITION_TOLERANCE,
                "{label} ({dx},{dy}) sampled sensor ({sx:.1},{sy:.1}), ideal ({ex:.1},{ey:.1}): \
                 {params:?}"
            );
        }
    }
}

/// The fused camera → encoder conversion (live recording) of `params` samples its ideal window.
fn assert_recording_samples_ideal_window(
    [cols, rows]: [&CameraPlanes<'_>; 2],
    params: &YuvToRgbParams,
) {
    let layout = OutputLayout {
        dst_w: params.target_width as usize,
        dst_h: params.target_height as usize,
        format: YuvSampleFormat::Sdr8,
        interleaved: true,
    };
    let (encoded_cols, encoded_rows) = (
        fused_output(cols, params, layout),
        fused_output(rows, params, layout),
    );
    let decode = |code: i32| {
        gradient_index((f64::from(code) - LIMITED_LUMA_FLOOR) * FULL_RANGE_SPAN / LIMITED_LUMA_SPAN)
            .round()
    };
    assert_samples_ideal_window(params, "recording", &|dx, dy| {
        (
            decode(layout.luma(&encoded_cols, dx, dy)),
            decode(layout.luma(&encoded_rows, dx, dy)),
        )
    });
}

/// The viewfinder (preview `RGB8`) conversion of `params` samples its ideal window.
fn assert_viewfinder_samples_ideal_window(
    [cols, rows]: [&CameraPlanes<'_>; 2],
    params: &YuvToRgbParams,
) {
    let width = params.target_width as usize;
    let rgb_len = width * params.target_height as usize * RGB_CHANNELS;
    let convert = |camera: &CameraPlanes<'_>| {
        let mut rgb = vec![0_u8; rgb_len];
        assert!(crate::yuv_preview::yuv420_to_rgb_cpu_into(
            camera.y, camera.u, camera.v, params, &mut rgb
        ));
        rgb
    };
    let (rgb_cols, rgb_rows) = (convert(cols), convert(rows));
    assert_samples_ideal_window(params, "viewfinder", &|dx, dy| {
        let idx = (dy * width + dx) * RGB_CHANNELS;
        (
            gradient_index(f64::from(rgb_cols[idx])),
            gradient_index(f64::from(rgb_rows[idx])),
        )
    });
}

/// The digital zoom crop of a live recording frames the same window as the viewfinder: for
/// back (90°), mirrored front (270°), landscape (0°) and upside-down (180°) sensors at zoom
/// crops of 1×, 1.6× and 2×, the encoder samples the ideal 9:16 window and the preview
/// samples the ideal 3:4 window, which share their center and long edge (the recording is the
/// viewfinder frame's 9:16 center).
#[test]
fn recording_zoom_crop_frames_the_viewfinder_window() {
    let (col_planes, row_planes) = (gradient_camera_planes(true), gradient_camera_planes(false));
    let sensor_h = GRADIENT_SENSOR.1 as usize;
    let col_camera = CameraPlanes::new(sensor_h, 2, &col_planes);
    let row_camera = CameraPlanes::new(sensor_h, 2, &row_planes);
    let cameras = [&col_camera, &row_camera];
    for (rot, mirror) in [(90, false), (270, true), (0, false), (180, false)] {
        let portrait = rot % 180 != 0;
        let (video, viewfinder) = if portrait {
            ((18, 32), (24, 32))
        } else {
            ((32, 18), (32, 24))
        };
        for crop in [1.0, 1.6, 2.0] {
            let params_for = |(target_width, target_height): (u32, u32)| YuvToRgbParams {
                src_width: GRADIENT_SENSOR.0,
                src_height: GRADIENT_SENSOR.1,
                target_width,
                target_height,
                sensor_orientation_degrees: rot,
                mirror_horizontal: mirror,
                crop_factor: crop,
            };
            let (video_params, viewfinder_params) = (params_for(video), params_for(viewfinder));
            assert_recording_samples_ideal_window(cameras, &video_params);
            assert_viewfinder_samples_ideal_window(cameras, &viewfinder_params);

            let recorded = UprightWindow::ideal(&video_params);
            let framed = UprightWindow::ideal(&viewfinder_params);
            let (recorded_center, framed_center) = (recorded.center(), framed.center());
            let (rec_long, vf_long) = if portrait {
                (recorded.height, framed.height)
            } else {
                (recorded.width, framed.width)
            };
            assert!(
                (recorded_center.0 - framed_center.0).abs() < 1e-9
                    && (recorded_center.1 - framed_center.1).abs() < 1e-9
                    && (rec_long - vf_long).abs() < 1e-9,
                "recording {recorded:?} is the viewfinder {framed:?} center: rot={rot} crop={crop}"
            );
        }
    }
}
