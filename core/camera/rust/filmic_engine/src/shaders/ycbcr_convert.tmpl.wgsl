/*! ---
name: ycbcr_convert
description: "YCbCr to RGBA8 conversion pass using hardware YCbCr sampler with sensor orientation, selfie mirror, and center zoom crop"
--- */

const WG_SIZE: u32 = 16u;
const UV_PIXEL_CENTER_OFFSET: f32 = 0.5;
const UV_CENTER: f32 = 0.5;
const UV_MAX: f32 = 1.0;
const MIN_CROP_SCALE: f32 = 1.0;
const MIN_DIM_F32: f32 = 1.0;
const ASPECT_MISMATCH_EPS: f32 = 1.0e-3;
const ROT_90: u32 = 1u;
const ROT_180: u32 = 2u;
const ROT_270: u32 = 3u;

struct YcbcrPushConstants {
    width: u32,
    height: u32,
    rotation_quadrants: u32,
    mirror_x: u32,
    crop_scale: f32,
    src_width: u32,
    src_height: u32,
    pad2: u32,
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

    // Compute normalized display UV at pixel center.
    let disp_uv = (vec2<f32>(coords) + vec2<f32>(UV_PIXEL_CENTER_OFFSET))
        / vec2<f32>(f32(pc.width), f32(pc.height));

    // Apply horizontal selfie mirror in display space before cover & zoom crop.
    var u = disp_uv.x;
    if (pc.mirror_x != 0u) {
        u = UV_MAX - u;
    }
    let v = disp_uv.y;

    // Symmetric center-crop (`cover`) aspect matching between post-rotation source and
    // destination dimensions so anamorphic stretching is mathematically impossible.
    var src_dims = vec2<f32>(textureDimensions(ycbcr_input));
    if (pc.src_width > 0u && pc.src_height > 0u) {
        src_dims = vec2<f32>(f32(pc.src_width), f32(pc.src_height));
    }
    var rot_src_dims = src_dims;
    if (pc.rotation_quadrants == ROT_90 || pc.rotation_quadrants == ROT_270) {
        rot_src_dims = vec2<f32>(src_dims.y, src_dims.x);
    }
    let src_aspect = rot_src_dims.x / max(rot_src_dims.y, MIN_DIM_F32);
    let dst_aspect = f32(pc.width) / max(f32(pc.height), MIN_DIM_F32);
    var cover_scale = vec2<f32>(UV_MAX, UV_MAX);
    if (abs(src_aspect - dst_aspect) > ASPECT_MISMATCH_EPS) {
        if (src_aspect > dst_aspect) {
            cover_scale = vec2<f32>(dst_aspect / src_aspect, UV_MAX);
        } else {
            cover_scale = vec2<f32>(UV_MAX, src_aspect / dst_aspect);
        }
    }

    let inv_crop = UV_MAX / max(pc.crop_scale, MIN_CROP_SCALE);
    let u_crop = (u - UV_CENTER) * (inv_crop * cover_scale.x) + UV_CENTER;
    let v_crop = (v - UV_CENTER) * (inv_crop * cover_scale.y) + UV_CENTER;

    // Exact inverse sensor rotation matching `yuv_preview::yuv420_to_rgb_into`:
    //   0°: (u, v), 90° CW: (v, 1 - u), 180°: (1 - u, 1 - v), 270° CW: (1 - v, u).
    var src_uv = vec2<f32>(u_crop, v_crop);
    if (pc.rotation_quadrants == ROT_90) {
        src_uv = vec2<f32>(v_crop, UV_MAX - u_crop);
    } else if (pc.rotation_quadrants == ROT_180) {
        src_uv = vec2<f32>(UV_MAX - u_crop, UV_MAX - v_crop);
    } else if (pc.rotation_quadrants == ROT_270) {
        src_uv = vec2<f32>(UV_MAX - v_crop, u_crop);
    }

    // Sample with the hardware YCbCr sampler — the driver converts YUV→RGB automatically.
    let color = textureSampleLevel(ycbcr_input, ycbcr_sampler, src_uv, 0.0);

    textureStore(rgba_output, coords, color);
}
