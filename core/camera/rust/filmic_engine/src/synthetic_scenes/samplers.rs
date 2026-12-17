//! Procedural scene radiance samplers and OLPF kernels for synthetic camera scenes.

use crate::scopes::SyntheticScenePreset;

const MACBETH_PATCHES: [[f32; 3]; 24] = [
    [0.45, 0.32, 0.27], // Dark skin
    [0.76, 0.58, 0.50], // Light skin
    [0.36, 0.48, 0.62], // Blue sky
    [0.34, 0.42, 0.26], // Foliage
    [0.51, 0.50, 0.69], // Blue flower
    [0.40, 0.74, 0.67], // Bluish green
    [0.84, 0.49, 0.18], // Orange
    [0.29, 0.36, 0.65], // Purplish blue
    [0.76, 0.33, 0.38], // Moderate red
    [0.36, 0.24, 0.42], // Purple
    [0.62, 0.74, 0.25], // Yellow green
    [0.88, 0.64, 0.18], // Orange yellow
    [0.18, 0.24, 0.58], // Blue
    [0.27, 0.58, 0.28], // Green
    [0.69, 0.20, 0.22], // Red
    [0.91, 0.78, 0.12], // Yellow
    [0.73, 0.34, 0.58], // Magenta
    [0.12, 0.52, 0.65], // Cyan
    [0.95, 0.95, 0.94], // White 9.5
    [0.78, 0.78, 0.78], // Neutral 8
    [0.62, 0.62, 0.62], // Neutral 6.5
    [0.44, 0.44, 0.44], // Neutral 5
    [0.27, 0.27, 0.27], // Neutral 3.5
    [0.10, 0.10, 0.10], // Black 2
];

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn feathered_rect_mask(
    u: f32,
    v: f32,
    (u0, u1): (f32, f32),
    (v0, v1): (f32, f32),
    feather: f32,
) -> f32 {
    let mu = smoothstep(u0 - feather, u0 + feather, u)
        * (1.0 - smoothstep(u1 - feather, u1 + feather, u));
    let mv = smoothstep(v0 - feather, v0 + feather, v)
        * (1.0 - smoothstep(v1 - feather, v1 + feather, v));
    mu * mv
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

#[inline]
pub(super) fn sample_scene_olpf(
    scene: SyntheticScenePreset,
    uv: (f32, f32),
    step: (f32, f32),
    defocus: (f32, f32),
    time_sec: f32,
) -> [f32; 3] {
    let (u_coord, v_coord) = uv;
    let (step_u, step_v) = step;
    let (subject_defocus, bg_defocus) = defocus;
    let u_m = (u_coord - step_u).clamp(0.0, 1.0);
    let u_p = (u_coord + step_u).clamp(0.0, 1.0);
    let v_m = (v_coord - step_v).clamp(0.0, 1.0);
    let v_p = (v_coord + step_v).clamp(0.0, 1.0);

    let center = sample_scene_linear(
        scene,
        u_coord,
        v_coord,
        subject_defocus,
        bg_defocus,
        time_sec,
    );
    let north = sample_scene_linear(scene, u_coord, v_m, subject_defocus, bg_defocus, time_sec);
    let south = sample_scene_linear(scene, u_coord, v_p, subject_defocus, bg_defocus, time_sec);
    let west = sample_scene_linear(scene, u_m, v_coord, subject_defocus, bg_defocus, time_sec);
    let east = sample_scene_linear(scene, u_p, v_coord, subject_defocus, bg_defocus, time_sec);
    let tl = sample_scene_linear(scene, u_m, v_m, subject_defocus, bg_defocus, time_sec);
    let tr = sample_scene_linear(scene, u_p, v_m, subject_defocus, bg_defocus, time_sec);
    let bl = sample_scene_linear(scene, u_m, v_p, subject_defocus, bg_defocus, time_sec);
    let br = sample_scene_linear(scene, u_p, v_p, subject_defocus, bg_defocus, time_sec);

    std::array::from_fn(|c| {
        0.25 * center[c]
            + 0.125 * (north[c] + south[c] + west[c] + east[c])
            + 0.0625 * (tl[c] + tr[c] + bl[c] + br[c])
    })
}

fn sample_scene_linear(
    scene: SyntheticScenePreset,
    u: f32,
    v: f32,
    subject_defocus: f32,
    bg_defocus: f32,
    time_sec: f32,
) -> [f32; 3] {
    match scene {
        SyntheticScenePreset::ColorCheckerStudio => {
            sample_color_checker_studio(u, v, subject_defocus, bg_defocus)
        }
        SyntheticScenePreset::NeonNightStreet => {
            sample_neon_night_street(u, v, subject_defocus, bg_defocus, time_sec)
        }
        SyntheticScenePreset::GoldenHourPortrait => {
            sample_golden_hour_portrait(u, v, subject_defocus, bg_defocus)
        }
        SyntheticScenePreset::HighContrastArchitecture => {
            sample_high_contrast_architecture(u, v, subject_defocus, bg_defocus)
        }
        SyntheticScenePreset::MonochromeStillLife => {
            let zone = ((u * 11.0).floor() / 10.0).clamp(0.0, 1.0);
            let mut val = 0.06 + 0.72 * zone.powf(1.6) * (0.85 - 0.25 * v);
            // Brushed silver cylinder on the left-center
            let cyl_offset_u = (u - 0.38).abs();
            let cyl_offset_v = (v - 0.52).abs();
            let cyl_mask = (1.0 - smoothstep(0.11, 0.12 + 0.02 * subject_defocus, cyl_offset_u))
                * (1.0 - smoothstep(0.24, 0.25 + 0.02 * subject_defocus, cyl_offset_v));
            if cyl_mask > 0.0 {
                let cyl_norm = ((u - 0.38) / 0.12 * std::f32::consts::FRAC_PI_2)
                    .cos()
                    .max(0.0);
                let fine_etch = ((v * 180.0).sin() * 0.07) * (1.0 - subject_defocus);
                let cyl_val = (0.10 + 0.86 * cyl_norm.powf(1.3) + fine_etch).clamp(0.0, 1.15);
                val = val * (1.0 - cyl_mask) + cyl_val * cyl_mask;
            }
            // Glass sphere on the right-center with specular highlight
            let sph_offset_u = u - 0.64;
            let sph_offset_v = (v - 0.58) * 0.85;
            let sph_r = (sph_offset_u * sph_offset_u + sph_offset_v * sph_offset_v).sqrt();
            let sph_mask = 1.0 - smoothstep(0.13, 0.14 + 0.02 * subject_defocus, sph_r);
            if sph_mask > 0.0 {
                let rim = (sph_r / 0.14).clamp(0.0, 1.0).powi(2);
                let spec_d = ((u - 0.60).powi(2) + (v - 0.51).powi(2)).sqrt();
                let spec = (1.0 - smoothstep(0.01, 0.035 + 0.02 * subject_defocus, spec_d)) * 0.95;
                let sph_val = (0.18 + 0.52 * rim + spec).clamp(0.0, 1.15);
                val = val * (1.0 - sph_mask) + sph_val * sph_mask;
            }
            [val, val, val]
        }
    }
}

// SAFETY-OF-CAST: Clamped [0.0, 0.9999] chart UV coordinates map into 6x4 Macbeth grid indices.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 0.9999] chart UV coordinates map into 6x4 Macbeth grid indices"
)]
fn sample_color_checker_studio(u: f32, v: f32, subject_defocus: f32, bg_defocus: f32) -> [f32; 3] {
    let dx = u - 0.5;
    let dy = v - 0.5;
    let dist = (dx * dx + dy * dy).sqrt();
    let mut rgb = [
        0.15 * (1.0 - 0.48 * dist),
        0.15 * (1.0 - 0.48 * dist),
        0.16 * (1.0 - 0.40 * dist),
    ];

    // Warm tungsten studio key lamp with smooth inverse-square bloom
    let bulb_d_sq = (u - 0.84).powi(2) + (v - 0.15).powi(2);
    let bulb_radius = 0.055 + 0.035 * bg_defocus;
    if bulb_d_sq < bulb_radius * bulb_radius {
        let bulb_d = bulb_d_sq.sqrt();
        let falloff = (1.0 - smoothstep(0.0, bulb_radius, bulb_d)).powi(2);
        rgb[0] += 1.35 * falloff;
        rgb[1] += 1.08 * falloff;
        rgb[2] += 0.78 * falloff;
    }

    // Smooth matte chart holder surround
    let chart_feather = 0.008 + 0.015 * subject_defocus;
    let chart_mask = feathered_rect_mask(u, v, (0.14, 0.86), (0.20, 0.79), chart_feather);

    if chart_mask > 0.001 {
        let cu = ((u - 0.15) / 0.70).clamp(0.0, 0.9999);
        let cv = ((v - 0.22) / 0.55).clamp(0.0, 0.9999);
        let col = ((cu * 6.0).floor() as usize).min(5);
        let row = ((cv * 4.0).floor() as usize).min(3);
        let cell_u = (cu * 6.0).fract();
        let cell_v = (cv * 4.0).fract();
        let border = 0.065 + 0.10 * subject_defocus;
        let patch_color = MACBETH_PATCHES[row * 6 + col];

        let edge_dist = cell_u.min(1.0 - cell_u).min(cell_v.min(1.0 - cell_v));
        let blend = smoothstep(0.02, border, edge_dist);
        let frame_gray = [0.045, 0.045, 0.048];
        let chart_rgb = lerp_rgb(frame_gray, patch_color, blend);
        rgb = lerp_rgb(rgb, chart_rgb, chart_mask);
    }

    // Continuous + stepped densitometer wedge below the Macbeth chart
    let wedge_mask = feathered_rect_mask(u, v, (0.14, 0.86), (0.825, 0.915), chart_feather);
    if wedge_mask > 0.001 {
        let ramp = ((u - 0.15) / 0.70).clamp(0.0, 1.0);
        let wedge_rgb = [ramp, ramp, ramp];
        rgb = lerp_rgb(rgb, wedge_rgb, wedge_mask);
    }

    rgb
}

fn sample_neon_night_street(
    u: f32,
    v: f32,
    subject_defocus: f32,
    bg_defocus: f32,
    time_sec: f32,
) -> [f32; 3] {
    let horizon = 0.54;
    let horizon_blend = smoothstep(horizon - 0.02, horizon + 0.02, v);
    let sky_ratio = (v / horizon).clamp(0.0, 1.0);
    let sky_rgb = [
        0.025 + 0.06 * sky_ratio,
        0.035 + 0.09 * sky_ratio,
        0.09 + 0.18 * sky_ratio,
    ];
    let mut rgb = if horizon_blend > 0.0 {
        let road_ratio = ((v - horizon) / (1.0 - horizon)).clamp(0.0, 1.0);
        let ripple =
            ((v * 115.0 + time_sec * 2.0).sin() * 0.5 + 0.5) * (1.0 - subject_defocus * 0.7);
        // Wet asphalt reflections of left magenta neon and right cyan neon
        let left_refl = (-((u - 0.27) / 0.14).powi(2)).exp() * (1.0 - road_ratio * 0.55);
        let right_refl = (-((u - 0.73) / 0.14).powi(2)).exp() * (1.0 - road_ratio * 0.55);
        let road_rgb = [
            0.03 + (0.14 + 0.42 * left_refl) * ripple,
            0.04 + (0.10 + 0.34 * right_refl) * ripple,
            0.07 + (0.18 + 0.18 * left_refl + 0.46 * right_refl) * ripple,
        ];
        lerp_rgb(sky_rgb, road_rgb, horizon_blend)
    } else {
        sky_rgb
    };

    let feather = 0.012 + 0.022 * subject_defocus;

    // Left warm crimson/magenta neon sign with soft halation aura
    let left_mask = feathered_rect_mask(u, v, (0.16, 0.38), (0.20, 0.44), feather);
    if left_mask > 0.001 {
        let grill = ((v * 120.0).sin().abs()) * (1.0 - 0.85 * subject_defocus);
        let sign_rgb = [1.18 * (0.70 + 0.30 * grill), 0.18, 0.28];
        rgb = lerp_rgb(rgb, sign_rgb, left_mask);
    }

    // Right electric cyan/teal neon sign with soft aura
    let right_mask = feathered_rect_mask(u, v, (0.62, 0.84), (0.24, 0.46), feather);
    if right_mask > 0.001 {
        let grill = ((u * 120.0).cos().abs()) * (1.0 - 0.85 * subject_defocus);
        let sign_rgb = [0.14, 0.88 * (0.70 + 0.30 * grill), 1.14];
        rgb = lerp_rgb(rgb, sign_rgb, right_mask);
    }

    // Distant streetlamp & taillight bokeh orbs
    let rad = 0.026 + 0.042 * bg_defocus;
    let rad_sq = rad * rad;
    for (bx, by, col) in [
        (0.46_f32, 0.48_f32, [1.25, 0.34, 0.14]),
        (0.54_f32, 0.45_f32, [1.15, 0.86, 0.30]),
        (0.50_f32, 0.51_f32, [0.26, 0.82, 1.18]),
    ] {
        let dist_sq = (u - bx).powi(2) + (v - by).powi(2);
        if dist_sq < rad_sq {
            let dist = dist_sq.sqrt();
            let edge_fade = 1.0 - smoothstep(rad * 0.65, rad, dist);
            let intensity = edge_fade * (1.0 - 0.35 * bg_defocus);
            rgb[0] += col[0] * intensity;
            rgb[1] += col[1] * intensity;
            rgb[2] += col[2] * intensity;
        }
    }

    rgb
}

fn sample_golden_hour_backdrop(u: f32, v: f32, bg_defocus: f32) -> [f32; 3] {
    let mut rgb = [
        (0.78 - 0.40 * v).clamp(0.10, 0.90),
        (0.50 - 0.26 * v).clamp(0.08, 0.70),
        (0.30 - 0.12 * v).clamp(0.06, 0.50),
    ];
    let hill_line = 0.66 + 0.03 * (u * 5.5).sin();
    let hill_mask = smoothstep(hill_line - 0.03, hill_line + 0.03, v);
    let hill_rgb = [0.22, 0.15, 0.14];
    rgb = lerp_rgb(rgb, hill_rgb, hill_mask * 0.65);

    // Setting golden sun & soft background bokeh circles at 4.5m
    let sun_d = ((u - 0.24).powi(2) + (v - 0.22).powi(2)).sqrt();
    let sun_r = 0.085 + 0.045 * bg_defocus;
    if sun_d < sun_r {
        let glow = (1.0 - smoothstep(0.0, sun_r, sun_d)).powi(2);
        rgb[0] += 1.15 * glow;
        rgb[1] += 0.86 * glow;
        rgb[2] += 0.42 * glow;
    }
    for (bx, by, b_rad, b_col) in [
        (0.18_f32, 0.48_f32, 0.042_f32, [0.45, 0.32, 0.16]),
        (0.80_f32, 0.34_f32, 0.050_f32, [0.42, 0.28, 0.18]),
        (0.76_f32, 0.60_f32, 0.038_f32, [0.38, 0.26, 0.15]),
    ] {
        let bd = ((u - bx).powi(2) + (v - by).powi(2)).sqrt();
        let rad = b_rad + 0.025 * bg_defocus;
        if bd < rad {
            let fade = 1.0 - smoothstep(rad * 0.55, rad, bd);
            rgb[0] += b_col[0] * fade;
            rgb[1] += b_col[1] * fade;
            rgb[2] += b_col[2] * fade;
        }
    }
    rgb
}

fn sample_portrait_eyes(u: f32, v: f32, subject_defocus: f32, mut face_rgb: [f32; 3]) -> [f32; 3] {
    for eye_cx in [0.470_f32, 0.570_f32] {
        let brow_d = (((u - eye_cx) / 0.028).powi(2) + ((v - 0.418) / 0.007).powi(2)).sqrt();
        let brow_w = 1.0 - smoothstep(0.70, 1.15 + subject_defocus, brow_d);
        face_rgb = lerp_rgb(face_rgb, [0.18, 0.12, 0.10], brow_w * 0.75);

        let eye_d = (((u - eye_cx) / 0.020).powi(2) + ((v - 0.445) / 0.011).powi(2)).sqrt();
        let eye_w = 1.0 - smoothstep(0.75, 1.10 + subject_defocus * 0.8, eye_d);
        if eye_w > 0.001 {
            // Sclera: clean, natural warm white
            face_rgb = lerp_rgb(face_rgb, [0.86, 0.83, 0.80], eye_w);
            let iris_d = (((u - eye_cx) / 0.0125).powi(2) + ((v - 0.445) / 0.0095).powi(2)).sqrt();
            // Limbal ring: dark, crisp outer iris perimeter
            let limbal_w = 1.0 - smoothstep(0.85, 1.06 + 0.35 * subject_defocus, iris_d);
            face_rgb = lerp_rgb(face_rgb, [0.12, 0.08, 0.06], limbal_w);
            // Iris: rich warm amber-brown
            let iris_w = 1.0 - smoothstep(0.68, 0.92 + 0.35 * subject_defocus, iris_d);
            face_rgb = lerp_rgb(face_rgb, [0.26, 0.16, 0.11], iris_w);
            // Pupil: solid deep dark core
            let pupil_w = 1.0 - smoothstep(0.35, 0.52 + 0.35 * subject_defocus, iris_d);
            face_rgb = lerp_rgb(face_rgb, [0.03, 0.02, 0.02], pupil_w);
            // Catchlight: crisp, sparkling specular highlight from upper-left key light
            let catch_d = (((u - (eye_cx - 0.0035)) / 0.0045).powi(2)
                + ((v - 0.4415) / 0.0038).powi(2))
            .sqrt();
            let catch_w = (1.0 - smoothstep(0.30, 0.75 + 0.5 * subject_defocus, catch_d))
                * (1.0 - 0.6 * subject_defocus)
                * iris_w;
            face_rgb = lerp_rgb(face_rgb, [0.98, 0.96, 0.94], catch_w * 0.88);
        }
    }
    face_rgb
}

fn sample_golden_hour_portrait(u: f32, v: f32, subject_defocus: f32, bg_defocus: f32) -> [f32; 3] {
    let mut rgb = sample_golden_hour_backdrop(u, v, bg_defocus);
    let feather = 0.010 + 0.024 * subject_defocus;

    // Shoulders & collar silhouette (v in 0.72..1.0)
    let shoulder_u = (u - 0.52) / 0.29;
    let shoulder_v = (v - 0.96) / 0.28;
    let sh_d = (shoulder_u * shoulder_u + shoulder_v * shoulder_v).sqrt();
    let shoulder_mask = 1.0 - smoothstep(1.0 - feather * 2.5, 1.0 + feather * 2.5, sh_d);
    if shoulder_mask > 0.001 {
        let rim = (1.0 - shoulder_u.clamp(-1.0, 1.0)) * 0.12;
        let jacket_rgb = [0.16 + rim, 0.14 + rim * 0.7, 0.15 + rim * 0.4];
        rgb = lerp_rgb(rgb, jacket_rgb, shoulder_mask);
    }

    // Neck column with soft chin shadow
    let neck_dx = (u - 0.52).abs();
    let neck_in_v = smoothstep(0.60, 0.64, v) * (1.0 - smoothstep(0.78, 0.83, v));
    let neck_mask = (1.0 - smoothstep(0.058 - feather, 0.058 + feather, neck_dx)) * neck_in_v;
    if neck_mask > 0.001 {
        let chin_shadow = smoothstep(0.62, 0.74, v);
        let neck_light = 0.52 + 0.26 * chin_shadow - (u - 0.52) * 1.1;
        let neck_rgb = [0.74 * neck_light, 0.54 * neck_light, 0.42 * neck_light];
        rgb = lerp_rgb(rgb, neck_rgb, neck_mask);
    }

    // Hair silhouette & warm golden rim-light around head
    let hx = (u - 0.52) / 0.195;
    let hy = (v - 0.45) / 0.235;
    let hd = (hx * hx + hy * hy).sqrt();
    let hair_mask = 1.0 - smoothstep(1.0 - feather * 2.0, 1.0 + feather * 2.0, hd);
    if hair_mask > 0.001 {
        let strand = ((u * 95.0 + v * 30.0).sin() * 0.045) * (1.0 - subject_defocus);
        let rim_sun = ((-hx).max(0.0) * (-hy + 0.3).max(0.0)).powf(1.4) * 0.55;
        let hair_rgb = [
            (0.20 + rim_sun * 0.95 + strand).clamp(0.05, 1.0),
            (0.13 + rim_sun * 0.62 + strand * 0.7).clamp(0.04, 0.85),
            (0.10 + rim_sun * 0.28 + strand * 0.4).clamp(0.03, 0.65),
        ];
        rgb = lerp_rgb(rgb, hair_rgb, hair_mask);
    }

    // Sculpted 3D Face oval with eyes, catchlights, eyebrows, nose bridge, and lips
    let fx = (u - 0.52) / 0.145;
    let fy = (v - 0.47) / 0.185;
    let fd = (fx * fx + fy * fy).sqrt();
    let face_mask = 1.0 - smoothstep(1.0 - feather * 2.2, 1.0 + feather * 2.2, fd);
    if face_mask > 0.001 {
        let nz = (1.0 - (fd.min(1.0)).powi(2)).sqrt();
        let key_light = (-fx * 0.42 - fy * 0.22 + nz * 0.82).clamp(0.28, 1.12);
        let pore_tex = ((u * 72.0).sin() * (v * 72.0).cos()) * 0.015 * (1.0 - subject_defocus);
        let cheek_blush = (-((fx.abs() - 0.45).powi(2) + (fy - 0.12).powi(2)) * 12.0).exp() * 0.06;
        let mut face_rgb = [
            (0.80 * key_light + cheek_blush + pore_tex).clamp(0.08, 1.05),
            (0.59 * key_light + pore_tex).clamp(0.06, 0.96),
            (0.46 * key_light + pore_tex).clamp(0.05, 0.88),
        ];

        face_rgb = sample_portrait_eyes(u, v, subject_defocus, face_rgb);

        let nose_bridge = (-((u - 0.516) / 0.010).powi(2)).exp()
            * smoothstep(0.44, 0.47, v)
            * (1.0 - smoothstep(0.51, 0.54, v));
        face_rgb[0] += 0.07 * nose_bridge;
        face_rgb[1] += 0.05 * nose_bridge;
        face_rgb[2] += 0.04 * nose_bridge;

        let lip_d =
            (((u - eye_lip_center()) / 0.032).powi(2) + ((v - 0.562) / 0.013).powi(2)).sqrt();
        let lip_w = 1.0 - smoothstep(0.7, 1.15 + subject_defocus * 0.6, lip_d);
        face_rgb = lerp_rgb(face_rgb, [0.58, 0.32, 0.30], lip_w * 0.65);

        let bang_mask = (1.0 - smoothstep(0.30, 0.37, v + (u - 0.48) * 0.25)) * face_mask;
        face_rgb = lerp_rgb(face_rgb, [0.22, 0.14, 0.11], bang_mask * 0.85);

        rgb = lerp_rgb(rgb, face_rgb, face_mask);
    }

    rgb
}

fn sample_high_contrast_architecture(
    u: f32,
    v: f32,
    subject_defocus: f32,
    bg_defocus: f32,
) -> [f32; 3] {
    let feather = 0.006 + 0.025 * subject_defocus;
    let bg_feather = 0.008 + 0.035 * bg_defocus;

    // 1. Exterior sunlit sky & distant modernist facade visible through the central archway
    let sky_grad = (1.0 - (v / 0.70).clamp(0.0, 1.0)).powf(0.70);
    let sun_horiz_delta = u - 0.44;
    let sun_vert_delta = v - 0.24;
    let sun_dist = (sun_horiz_delta * sun_horiz_delta + sun_vert_delta * sun_vert_delta).sqrt();
    let sun_bloom = (1.0 - smoothstep(0.03, 0.30 + bg_feather, sun_dist)) * 0.85;
    let mut exterior_luma = (0.98 + 0.55 * sky_grad + sun_bloom).clamp(0.0, 1.95);

    // Central stepped architectural tower silhouette inside the arch opening (right-of-center)
    let tower_horiz_mask = smoothstep(0.54 - feather, 0.54 + feather, u)
        * (1.0 - smoothstep(0.72 - feather, 0.72 + feather, u));
    let tower_vert_mask =
        smoothstep(0.32 - feather, 0.32 + feather, v) * (1.0 - smoothstep(0.68, 0.70, v));
    let tower_mask = tower_horiz_mask * tower_vert_mask;
    if tower_mask > 0.001 {
        let window_grid =
            ((u * 85.0).sin().abs().min((v * 95.0).sin().abs())) * (1.0 - 0.85 * subject_defocus);
        let sunlit_west_face = if u < 0.60 { 0.58 } else { 0.16 };
        let tower_luma = sunlit_west_face + 0.12 * window_grid;
        exterior_luma = exterior_luma * (1.0 - tower_mask) + tower_luma * tower_mask;
    }

    // 2. Monumental Roman / Brutalist semicircular arch opening (u in 0.24..0.76, v in 0.14..0.68)
    let arch_half_w = 0.26;
    let arch_spring_v = 0.38;
    let arch_floor_v = 0.68;
    let dx_arch = (u - 0.50).abs();
    let arch_radius_norm = if v < arch_spring_v {
        let dy = (arch_spring_v - v) / 0.22;
        let dx = dx_arch / arch_half_w;
        (dx * dx + dy * dy).sqrt()
    } else {
        dx_arch / arch_half_w
    };
    let in_arch_vertical = 1.0 - smoothstep(arch_floor_v - feather, arch_floor_v + feather, v);
    let arch_opening_mask =
        (1.0 - smoothstep(1.0 - feather, 1.0 + feather, arch_radius_norm)) * in_arch_vertical;

    // 3. Foreground brutalist concrete colonnade piers, coffered lintel, and inner sunlit reveal
    let inner_reveal_ring = (1.0 - smoothstep(1.0, 1.13 + feather, arch_radius_norm))
        * smoothstep(0.95 - feather, 1.0, arch_radius_norm)
        * in_arch_vertical;
    let reveal_sun = if u > 0.48 { 0.68 } else { 0.24 };

    // Horizontal board-formed concrete seams & vertical pier fluting on the surrounding wall
    let seam_v = (1.0 - ((v * 14.0 * std::f32::consts::PI).cos().abs()).powi(12))
        * 0.045
        * (1.0 - subject_defocus);
    let flute_u = ((u * 28.0 * std::f32::consts::PI).sin() * 0.030) * (1.0 - subject_defocus);
    let wall_gradient = 0.08 + 0.09 * (1.0 - v) + 0.05 * (1.0 - dx_arch);
    let mut concrete_luma = (wall_gradient - seam_v + flute_u).clamp(0.03, 0.55);
    concrete_luma = concrete_luma * (1.0 - inner_reveal_ring) + reveal_sun * inner_reveal_ring;

    // 4. Perspective stone plaza floor (v >= 0.68) with sunlit trapezoid cast through the arch
    if v >= arch_floor_v - feather {
        let floor_t = ((v - arch_floor_v) / (1.0 - arch_floor_v)).clamp(0.0, 1.0);
        let floor_blend = smoothstep(arch_floor_v - feather, arch_floor_v + feather, v);
        let sun_corridor_half_w = 0.26 + floor_t * 0.15;
        let sun_shift_u = u - (0.50 + floor_t * 0.08);
        let in_sun_carpet = 1.0
            - smoothstep(
                sun_corridor_half_w - feather * 2.0,
                sun_corridor_half_w + feather * 2.0,
                sun_shift_u.abs(),
            );
        // Perspective pavement joint lines
        let persp_u = (u - 0.50) / (0.35 + floor_t * 0.85);
        let tile_joint = ((persp_u * 10.0 * std::f32::consts::PI).cos().abs().powi(16)
            + ((floor_t.powf(0.65)) * 8.0 * std::f32::consts::PI)
                .cos()
                .abs()
                .powi(16))
        .clamp(0.0, 1.0)
            * 0.06
            * (1.0 - subject_defocus);
        let floor_luma =
            (0.05 + 0.32 * in_sun_carpet * (1.0 - 0.25 * floor_t) - tile_joint).clamp(0.03, 0.52);
        concrete_luma = concrete_luma * (1.0 - floor_blend) + floor_luma * floor_blend;
    }

    let final_luma = concrete_luma * (1.0 - arch_opening_mask) + exterior_luma * arch_opening_mask;
    [final_luma * 1.02, final_luma * 0.99, final_luma * 0.95]
}

#[inline]
const fn eye_lip_center() -> f32 {
    0.52
}

#[inline]
// SAFETY-OF-CAST: 24-bit masked integer (n & 0x00FF_FFFF) fits losslessly in f32 mantissa.
#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit masked integer (n & 0x00FF_FFFF) fits losslessly in 24-bit f32 mantissa"
)]
pub(super) fn pseudo_noise(x: u32, y: u32, frame: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(frame.wrapping_mul(2_147_483_647));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00FF_FFFF) as f32 / 16_777_215.0
}
