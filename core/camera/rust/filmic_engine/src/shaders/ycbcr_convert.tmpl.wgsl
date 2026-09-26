/*! ---
name: ycbcr_convert
description: "YCbCr to RGBA8 conversion pass using hardware YCbCr sampler"
--- */

const WG_SIZE: u32 = 16u;
const UV_PIXEL_CENTER_OFFSET: f32 = 0.5;

struct YcbcrPushConstants {
    width: u32,
    height: u32,
}
var<push_constant> pc: YcbcrPushConstants;

@group(0) @binding(0) var ycbcr_input: texture_2d<f32>;
@group(0) @binding(1) var rgba_output: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var ycbcr_sampler: sampler;

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let coords = vec2<i32>(global_id.xy);
    if (coords.x >= i32(pc.width) || coords.y >= i32(pc.height)) {
        return;
    }

    // Compute normalized UV coordinates (center of pixel).
    let uv = (vec2<f32>(coords) + vec2<f32>(UV_PIXEL_CENTER_OFFSET)) / vec2<f32>(f32(pc.width), f32(pc.height));

    // Sample with the YCbCr sampler — the driver converts YUV→RGB automatically.
    let color = textureSampleLevel(ycbcr_input, ycbcr_sampler, uv, 0.0);

    textureStore(rgba_output, coords, color);
}
