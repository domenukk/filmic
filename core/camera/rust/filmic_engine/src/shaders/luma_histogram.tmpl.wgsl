/*! ---
name: luma_histogram
description: "Workgroup-privatized 256-bin Rec.709 display luminance histogram over RGBA32F film_grade_image output"
--- */

const WG_SIZE: u32 = 256u;
const HIST_BINS: u32 = 256u;
const U8_MAX_F32: f32 = 255.0;
const ROUND_HALF: f32 = 0.5;
const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;

struct LumaHistParams {
    pixel_count: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
}

@group(0) @binding(0) var<storage, read> pixels: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> global_hist: array<atomic<u32>>;
@group(0) @binding(2) var<uniform> params: LumaHistParams;

var<workgroup> local_hist: array<atomic<u32>, HIST_BINS>;

fn quantize_u8_f32(c: f32) -> f32 {
    var clamped = 0.0;
    if (c >= 0.0) {
        clamped = min(c, 1.0);
    }
    return floor(clamped * U8_MAX_F32 + ROUND_HALF);
}

@compute @workgroup_size(WG_SIZE, 1, 1)
fn main(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(num_workgroups) num_wgs: vec3<u32>,
) {
    let tid = lid.x;
    atomicStore(&local_hist[tid], 0u);
    workgroupBarrier();

    let stride = num_wgs.x * WG_SIZE;
    var idx = gid.x;
    while (idx < params.pixel_count) {
        let px = pixels[idx];
        let r8 = quantize_u8_f32(px.r);
        let g8 = quantize_u8_f32(px.g);
        let b8 = quantize_u8_f32(px.b);
        let luma = clamp(LUMA_R * r8 + LUMA_G * g8 + LUMA_B * b8, 0.0, U8_MAX_F32);
        let bin = min(u32(floor(luma + ROUND_HALF)), HIST_BINS - 1u);
        atomicAdd(&local_hist[bin], 1u);
        idx = idx + stride;
    }
    workgroupBarrier();

    let count = atomicLoad(&local_hist[tid]);
    if (count > 0u) {
        atomicAdd(&global_hist[tid], count);
    }
}
