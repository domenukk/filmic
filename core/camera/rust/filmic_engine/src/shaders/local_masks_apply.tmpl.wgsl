/*! ---
name: local_masks_apply
description: "GPU-accelerated linear-light local adjustment layer evaluation using packed vec4<f32> ColorGuidedAffine grids"
--- */

const WG_SIZE: u32 = 16u;
const MASK_KIND_GUIDED_COLOR: u32 = 0u;
const MASK_KIND_LINEAR: u32 = 1u;
const MASK_KIND_RADIAL: u32 = 2u;
const MASK_KIND_LUMA: u32 = 3u;
const ACTIVITY_EPS: f32 = 0.0001;
const MIN_LUMA_FLOOR: f32 = 0.00001;
const GUIDE_CHROMA_SCALE: f32 = 2.6;
const THIRD_POWER: f32 = 1.0 / 3.0;
const REC709_LUMA_WEIGHTS: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);
const REC2020_LUMA_WEIGHTS: vec3<f32> = vec3<f32>(0.2627002, 0.6779981, 0.0593017);

struct LocalMaskLayerGpuParams {
    // Row 0: image & guide grid dimensions
    width: u32,
    height: u32,
    guide_width: u32,
    guide_height: u32,
    // Row 1: mode flags
    mask_kind: u32,
    invert_flag: u32,
    is_rec2020: u32,
    has_clarity: u32,
    // Row 2: normalized inverse image extents + opacity + feather/span
    inv_w: f32,
    inv_h: f32,
    opacity: f32,
    aux_param: f32,
    // Row 3: geometric mask parameters (Linear: ax, ay, abx, aby; Radial: cx, cy, inv_rx, inv_ry; Luma: lo, hi, span, 0)
    geom0: f32,
    geom1: f32,
    geom2: f32,
    geom3: f32,
    // Row 4: exposure + WB gains at weight = 1.0
    exp_gain_at_one: f32,
    wb_gain_r: f32,
    wb_gain_g: f32,
    wb_gain_b: f32,
    // Row 5: linear exposure/WB/dehaze controls
    exposure_ev: f32,
    temp_shift: f32,
    tint_shift: f32,
    dehaze: f32,
    // Row 6: tonal controls
    shadows: f32,
    highlights: f32,
    contrast: f32,
    clarity: f32,
    // Row 7: saturation + reserved padding (total = 128 bytes = 8 x vec4)
    saturation: f32,
    pad0: f32,
    pad1: f32,
    pad2: f32,
}

@group(0) @binding(0) var<storage, read_write> pixels: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> guided_affine: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> base_luma_grid: array<f32>;
@group(0) @binding(3) var<uniform> params: LocalMaskLayerGpuParams;

fn smoothstep_clamped(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if (abs(span) <= 0.000001) {
        if (x >= edge1) {
            return 1.0;
        }
        return 0.0;
    }
    let t = clamp((x - edge0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

fn to_linear_srgb(px: vec3<f32>) -> vec3<f32> {
    if (params.is_rec2020 == 0u) {
        return px;
    }
    return vec3<f32>(
        1.660491 * px.r - 0.5876411 * px.g - 0.0728499 * px.b,
        -0.1245505 * px.r + 1.1328999 * px.g - 0.0083494 * px.b,
        -0.0181508 * px.r - 0.1005789 * px.g + 1.1187297 * px.b
    );
}

fn perceptual_luma(lin_srgb: vec3<f32>) -> f32 {
    let y = max(dot(REC709_LUMA_WEIGHTS, lin_srgb), 0.0);
    return sqrt(y / (1.0 + y));
}

fn working_luma(px: vec3<f32>) -> f32 {
    if (params.is_rec2020 != 0u) {
        return dot(REC2020_LUMA_WEIGHTS, px);
    }
    return dot(REC709_LUMA_WEIGHTS, px);
}

fn safe_cbrt_nonneg(x: f32) -> f32 {
    if (x <= 1e-30) {
        return 0.0;
    }
    var y = bitcast<f32>(bitcast<u32>(x) / 3u + 0x2a517d47u);
    let two_x = 2.0 * x;
    let y3_a = y * y * y;
    y = y * ((y3_a + two_x) / (2.0 * y3_a + x));
    let y3_b = y * y * y;
    return y * ((y3_b + two_x) / (2.0 * y3_b + x));
}

fn guide_color_vec(lin_srgb: vec3<f32>) -> vec3<f32> {
    let pos = max(lin_srgb, vec3<f32>(0.0));
    let comp = pos / (vec3<f32>(1.0) + pos);
    let l_cone = max(0.41222147 * comp.r + 0.53633255 * comp.g + 0.051445995 * comp.b, 0.0);
    let m_cone = max(0.2119035 * comp.r + 0.6806995 * comp.g + 0.10739696 * comp.b, 0.0);
    let s_cone = max(0.08830246 * comp.r + 0.28171885 * comp.g + 0.6299787 * comp.b, 0.0);
    let lr = safe_cbrt_nonneg(l_cone);
    let mr = safe_cbrt_nonneg(m_cone);
    let sr = safe_cbrt_nonneg(s_cone);
    let l_ok = 0.21045426 * lr + 0.7936178 * mr - 0.004072047 * sr;
    let a_ok = 1.9779985 * lr - 2.4285922 * mr + 0.4505937 * sr;
    let b_ok = 0.025904037 * lr + 0.78277177 * mr - 0.80867577 * sr;
    return vec3<f32>(clamp(l_ok, 0.0, 1.0), a_ok * GUIDE_CHROMA_SCALE, b_ok * GUIDE_CHROMA_SCALE);
}

fn sample_guided_affine(norm_x: f32, norm_y: f32) -> vec4<f32> {
    let gw = max(params.guide_width, 1u);
    let gh = max(params.guide_height, 1u);
    let max_x = f32(gw - 1u);
    let max_y = f32(gh - 1u);
    let fx = clamp(norm_x, 0.0, 1.0) * max_x;
    let fy = clamp(norm_y, 0.0, 1.0) * max_y;
    let x0 = u32(floor(fx));
    let y0 = u32(floor(fy));
    let x1 = min(x0 + 1u, gw - 1u);
    let y1 = min(y0 + 1u, gh - 1u);
    let tx = fx - f32(x0);
    let ty = fy - f32(y0);
    let top = mix(guided_affine[y0 * gw + x0], guided_affine[y0 * gw + x1], tx);
    let bot = mix(guided_affine[y1 * gw + x0], guided_affine[y1 * gw + x1], tx);
    return mix(top, bot, ty);
}

fn sample_base_luma(norm_x: f32, norm_y: f32) -> f32 {
    let gw = max(params.guide_width, 1u);
    let gh = max(params.guide_height, 1u);
    let max_x = f32(gw - 1u);
    let max_y = f32(gh - 1u);
    let fx = clamp(norm_x, 0.0, 1.0) * max_x;
    let fy = clamp(norm_y, 0.0, 1.0) * max_y;
    let x0 = u32(floor(fx));
    let y0 = u32(floor(fy));
    let x1 = min(x0 + 1u, gw - 1u);
    let y1 = min(y0 + 1u, gh - 1u);
    let tx = fx - f32(x0);
    let ty = fy - f32(y0);
    let top = mix(base_luma_grid[y0 * gw + x0], base_luma_grid[y0 * gw + x1], tx);
    let bot = mix(base_luma_grid[y1 * gw + x0], base_luma_grid[y1 * gw + x1], tx);
    return mix(top, bot, ty);
}

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    if (global_id.x >= params.width || global_id.y >= params.height) {
        return;
    }
    let idx = global_id.y * params.width + global_id.x;
    let orig = pixels[idx];
    var px = orig.rgb;
    let nx = f32(global_id.x) * params.inv_w;
    let ny = (f32(global_id.y) + params.pad1) * params.inv_h;
    let lin_srgb = to_linear_srgb(px);
    let p_luma = perceptual_luma(lin_srgb);

    var raw_w = 0.0;
    if (params.mask_kind == MASK_KIND_GUIDED_COLOR) {
        let aff = sample_guided_affine(nx, ny);
        let g = guide_color_vec(lin_srgb);
        raw_w = clamp(dot(aff.xyz, g) + aff.w, 0.0, 1.0);
    } else if (params.mask_kind == MASK_KIND_LINEAR) {
        let proj = ((nx - params.geom0) * params.geom2 + (ny - params.geom1) * params.geom3) * params.aux_param;
        let feather = params.pad0;
        raw_w = 1.0 - smoothstep_clamped(0.5 - 0.5 * feather, 0.5 + 0.5 * feather, proj);
    } else if (params.mask_kind == MASK_KIND_RADIAL) {
        let dx = (nx - params.geom0) * params.geom2;
        let dy = (ny - params.geom1) * params.geom3;
        raw_w = 1.0 - smoothstep_clamped(params.aux_param, 1.0, length(vec2<f32>(dx, dy)));
    } else if (params.mask_kind == MASK_KIND_LUMA) {
        let lo = params.geom0;
        let hi = params.geom1;
        let span = params.geom2;
        var rise = 1.0;
        if (lo > 0.005) {
            rise = smoothstep_clamped(lo - span, lo + span, p_luma);
        }
        var fall = 1.0;
        if (hi < 0.995) {
            fall = 1.0 - smoothstep_clamped(hi - span, hi + span, p_luma);
        }
        raw_w = rise * fall;
    }

    if (params.invert_flag != 0u) {
        raw_w = 1.0 - raw_w;
    }
    let w = clamp(raw_w * params.opacity, 0.0, 1.0);
    if (w <= ACTIVITY_EPS) {
        return;
    }

    var base_luma = p_luma;
    if (params.has_clarity != 0u) {
        base_luma = sample_base_luma(nx, ny);
    }

    if (abs(params.exposure_ev) > ACTIVITY_EPS || abs(params.temp_shift) > ACTIVITY_EPS || abs(params.tint_shift) > ACTIVITY_EPS) {
        let exp_g = 1.0 + (params.exp_gain_at_one - 1.0) * w;
        px = vec3<f32>(
            px.r * exp_g * (1.0 + (params.wb_gain_r - 1.0) * w),
            px.g * exp_g * (1.0 + (params.wb_gain_g - 1.0) * w),
            px.b * exp_g * (1.0 + (params.wb_gain_b - 1.0) * w)
        );
    }

    if (abs(params.dehaze) > ACTIVITY_EPS) {
        let min_c = max(min(px.r, min(px.g, px.b)), 0.0);
        let veil = min_c * 0.48 * params.dehaze * w;
        let boost = 1.0 + 0.25 * params.dehaze * w;
        px = max((px - vec3<f32>(veil)) * boost, vec3<f32>(0.0));
    }

    if (abs(params.shadows) > ACTIVITY_EPS || abs(params.highlights) > ACTIVITY_EPS || abs(params.contrast) > ACTIVITY_EPS || abs(params.clarity) > ACTIVITY_EPS) {
        let y_lin = max(working_luma(px), MIN_LUMA_FLOOR);
        let y_comp = sqrt(y_lin / (1.0 + y_lin));
        let sh_mask = (1.0 - smoothstep_clamped(0.05, 0.58, y_comp)) * smoothstep_clamped(0.0, 0.06, y_comp);
        let hi_mask = smoothstep_clamped(0.42, 0.92, y_comp);
        var stops = w * params.shadows * sh_mask * 1.15 + w * params.highlights * hi_mask * 1.25;
        if (abs(params.contrast) > ACTIVITY_EPS) {
            stops = stops + w * params.contrast * (y_comp - 0.46) * 1.65;
        }
        if (abs(params.clarity) > ACTIVITY_EPS) {
            let detail = clamp(p_luma - base_luma, -0.35, 0.35);
            let mid_t = 2.0 * y_comp - 1.0;
            let mid_gate = 1.0 - mid_t * mid_t;
            stops = stops + w * params.clarity * detail * mid_gate * 3.4;
        }
        px = max(px * exp2(stops), vec3<f32>(0.0));
    }

    if (abs(params.saturation) > ACTIVITY_EPS) {
        let y_lin = working_luma(px);
        let sat = max(1.0 + w * params.saturation, 0.0);
        px = max(vec3<f32>(y_lin) + (px - vec3<f32>(y_lin)) * sat, vec3<f32>(0.0));
    }

    pixels[idx] = vec4<f32>(px, orig.a);
}
