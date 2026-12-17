/*! ---
name: advanced_color_apply
description: "Post-grade 3-way OKab color balance wheels and targeted OKLCH point-color slices on unquantized RGBA32F output pixels before R2-TPDF dithering"
params:
  - HAS_SLICES = i32 := 1
test-matrix:
  - { HAS_SLICES: 0 }
  - { HAS_SLICES: 1 }
--- */

//!include "./include/transfer_curves.tmpl.wgsl"
//!include "./include/oklab_core.tmpl.wgsl"
//!include "./include/advanced_color_core.tmpl.wgsl"

const WG_SIZE: u32 = 16u;

@group(0) @binding(0) var<storage, read_write> pixels: array<vec4<f32>>;
@group(0) @binding(1) var<uniform> params: AdvancedColorGpuParams;
//!if HAS_SLICES != 0
@group(0) @binding(2) var<storage, read> slices: array<AdvancedColorSliceGpu>;
//!endif

fn adv_color_slice_capacity() -> u32 {
//!if HAS_SLICES != 0
    return arrayLength(&slices);
//!else
    return 0u;
//!endif
}

fn adv_color_load_slice(idx: u32) -> AdvancedColorSliceGpu {
//!if HAS_SLICES != 0
    return slices[idx];
//!else
    let z = f32(idx) * 0.0;
    return AdvancedColorSliceGpu(z, z, z, 1.0, z, z, z, z, 0u, 0u, 0u, 0u);
//!endif
}

@compute @workgroup_size(WG_SIZE, WG_SIZE)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    if (global_id.x >= params.width || global_id.y >= params.height) {
        return;
    }
    let idx = global_id.y * params.width + global_id.x;
    let orig = pixels[idx];
    let out_rgb = eval_advanced_color_rgb(orig.rgb, params);
    pixels[idx] = vec4<f32>(out_rgb, orig.a);
}
