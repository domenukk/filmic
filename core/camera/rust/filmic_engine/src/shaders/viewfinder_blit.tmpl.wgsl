/*! ---
name: viewfinder_blit
description: "Full-screen triangle viewfinder blit with A/B split curtain, selfie mirror, and crop zoom"
--- */

// Viewfinder blit: full-screen triangle that samples the graded live frame into the canvas
// surface (or a readback target). The A/B split curtain shows the ungraded camera frame left of
// `split_ratio` in screen space; the selfie mirror and crop zoom are applied in source space.

struct BlitParams {
    split_ratio: f32,
    split_enabled: u32,
    mirror_x: u32,
    crop_scale: f32,
};

@group(0) @binding(0) var graded_tex: texture_2d<f32>;
@group(0) @binding(1) var ungraded_tex: texture_2d<f32>;
@group(0) @binding(2) var linear_samp: sampler;
@group(0) @binding(3) var<uniform> params: BlitParams;

const FRAME_CENTER: vec2<f32> = vec2<f32>(0.5, 0.5);
const OPAQUE_ALPHA: f32 = 1.0;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) screen_uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOut {
    // Vertices (0,0), (2,0), (0,2) in uv space cover the whole viewport with one triangle.
    let uv = vec2<f32>(f32((vertex_index << 1u) & 2u), f32(vertex_index & 2u));
    var out: VertexOut;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.screen_uv = uv;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let safe_scale = max(params.crop_scale, 1e-4);
    var source_uv = (in.screen_uv - FRAME_CENTER) / safe_scale + FRAME_CENTER;
    if (params.mirror_x != 0u) {
        source_uv.x = 1.0 - source_uv.x;
    }
    let show_ungraded = params.split_enabled != 0u && in.screen_uv.x < params.split_ratio;
    if (show_ungraded) {
        let ungraded = textureSampleLevel(ungraded_tex, linear_samp, source_uv, 0.0).rgb;
        return vec4<f32>(ungraded, OPAQUE_ALPHA);
    }
    let graded = textureSampleLevel(graded_tex, linear_samp, source_uv, 0.0).rgb;
    return vec4<f32>(graded, OPAQUE_ALPHA);
}
