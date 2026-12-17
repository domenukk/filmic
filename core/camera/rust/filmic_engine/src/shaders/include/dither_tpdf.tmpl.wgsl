/*! ---
name: dither_tpdf
description: "Deterministic 0-ULP 3-channel Roberts R2 quasirandom 1-LSB Triangular PDF (TPDF) dithering with monochrome-preserving chroma blend"
--- */

const DITHER_R2_STEP_X: u32 = 0xC13FA9A9u;
const DITHER_R2_STEP_Y: u32 = 0x91E10DA5u;

const DITHER_PHASE1_R: u32 = 0x159A55E5u;
const DITHER_PHASE1_G: u32 = 0x6AE9F96Eu;
const DITHER_PHASE1_B: u32 = 0xBF399CF7u;

const DITHER_PHASE2_R: u32 = 0x9E3779B9u;
const DITHER_PHASE2_G: u32 = 0xF3871D42u;
const DITHER_PHASE2_B: u32 = 0x48D6C0CBu;

const DITHER_INV_24BIT: f32 = 1.0 / 16777216.0;
const DITHER_U8_SCALE: f32 = 255.0;
const DITHER_INV_U8_SCALE: f32 = 1.0 / 255.0;

fn clean_unit_dither_input(c: f32) -> f32 {
    if (c >= 0.0) {
        return min(c, 1.0);
    }
    return 0.0;
}

fn r2_tpdf_sample_channel(ux: u32, uy: u32, phase1: u32, phase2: u32) -> f32 {
    let h1 = ux * DITHER_R2_STEP_X + uy * DITHER_R2_STEP_Y + phase1;
    let h2 = ux * DITHER_R2_STEP_Y - uy * DITHER_R2_STEP_X + phase2;
    let u1 = f32(h1 >> 8u) * DITHER_INV_24BIT;
    let u2 = f32(h2 >> 8u) * DITHER_INV_24BIT;
    return u1 - u2;
}

fn apply_tpdf_dither_with_tri(clean: f32, tri: f32) -> f32 {
    let amp = clamp(min(clean, 1.0 - clean) * DITHER_U8_SCALE, 0.0, 1.0);
    return clamp(clean + amp * tri * DITHER_INV_U8_SCALE, 0.0, 1.0);
}

fn apply_tpdf_dither_rgb(color: vec3<f32>, coords: vec2<i32>) -> vec3<f32> {
    let r = clean_unit_dither_input(color.r);
    let g = clean_unit_dither_input(color.g);
    let b = clean_unit_dither_input(color.b);
    let ux = bitcast<u32>(coords.x);
    let uy = bitcast<u32>(coords.y);

    let tri_g = r2_tpdf_sample_channel(ux, uy, DITHER_PHASE1_G, DITHER_PHASE2_G);
    let max_c = max(max(r, g), b);
    let min_c = min(min(r, g), b);
    let chroma_mix = clamp((max_c - min_c) * DITHER_U8_SCALE, 0.0, 1.0);
    if (chroma_mix <= 0.0) {
        return vec3<f32>(
            apply_tpdf_dither_with_tri(r, tri_g),
            apply_tpdf_dither_with_tri(g, tri_g),
            apply_tpdf_dither_with_tri(b, tri_g),
        );
    }
    let tri_r = mix(tri_g, r2_tpdf_sample_channel(ux, uy, DITHER_PHASE1_R, DITHER_PHASE2_R), chroma_mix);
    let tri_b = mix(tri_g, r2_tpdf_sample_channel(ux, uy, DITHER_PHASE1_B, DITHER_PHASE2_B), chroma_mix);
    return vec3<f32>(
        apply_tpdf_dither_with_tri(r, tri_r),
        apply_tpdf_dither_with_tri(g, tri_g),
        apply_tpdf_dither_with_tri(b, tri_b),
    );
}
