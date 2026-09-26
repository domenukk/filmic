/*! ---
name: bayer_common
description: "Shared raw Bayer sensor black-level clamped pixel loader"
--- */

fn clamped_bayer_load(c: vec2<i32>, dims: vec2<i32>) -> f32 {
    let clamped_c = clamp(c, vec2<i32>(0), dims - vec2<i32>(1));
    let index = u32(clamped_c.y) * u32(dims.x) + u32(clamped_c.x);
    let safe_index = min(index, arrayLength(&input_pixels) - 1u);
    let val = input_pixels[safe_index];
    let divisor = select(1.0 - pc.black_level, 1.0, pc.black_level >= 1.0);
    return clamp((val - pc.black_level) / divisor, 0.0, 1.0);
}
