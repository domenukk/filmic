/*! ---
name: bayer_common
description: "Shared raw Bayer sensor black-level clamped pixel loader"
--- */

fn clamped_bayer_load(c: vec2<i32>, dims: vec2<i32>) -> f32 {
    let clamped_c = clamp(c, vec2<i32>(0), dims - vec2<i32>(1));
    let index = u32(clamped_c.y) * u32(dims.x) + u32(clamped_c.x);
    let input_len = arrayLength(&input_pixels);
    let safe_index = min(index, max(input_len, 1u) - 1u);
    let val = input_pixels[safe_index];
    let black_lvl = pc_black_level();
    let divisor = max(1.0 - black_lvl, 1e-5);
    return clamp((val - black_lvl) / divisor, 0.0, 1.0);
}

fn scene_linear_bayer_load(c: vec2<i32>, dims: vec2<i32>) -> f32 {
    let clamped_c = clamp(c, vec2<i32>(0), dims - vec2<i32>(1));
    let index = u32(clamped_c.y) * u32(dims.x) + u32(clamped_c.x);
    let input_len = arrayLength(&input_pixels);
    let safe_index = min(index, max(input_len, 1u) - 1u);
    return input_pixels[safe_index] - pc_black_level();
}
