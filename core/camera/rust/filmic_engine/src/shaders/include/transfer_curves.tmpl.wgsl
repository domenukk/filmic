/*! ---
name: transfer_curves
description: "Canonical IEC 61966-2-1 sRGB EOTF/OETF constants and clamped/extended scalar & vector helpers shared across Filmic WGSL shaders"
--- */

const IEC_EOTF_CUT: f32 = 0.04045;
const IEC_OETF_CUT: f32 = 0.0031308;
const IEC_LINEAR_SLOPE: f32 = 12.92;
const IEC_GAMMA_SCALE: f32 = 1.055;
const IEC_GAMMA_OFFSET: f32 = 0.055;
const IEC_FORWARD_GAMMA: f32 = 2.4;
const IEC_INV_GAMMA: f32 = 1.0 / 2.4;

fn iec_clamp_unit_f32(c: f32) -> f32 {
    if (c >= 0.0) {
        return min(c, 1.0);
    }
    return 0.0;
}

fn iec_oetf_channel(lin: f32) -> f32 {
    let c = iec_clamp_unit_f32(lin);
    if (c <= IEC_OETF_CUT) {
        return iec_clamp_unit_f32(c * IEC_LINEAR_SLOPE);
    }
    return iec_clamp_unit_f32(IEC_GAMMA_SCALE * pow(c, IEC_INV_GAMMA) - IEC_GAMMA_OFFSET);
}

fn iec_eotf_channel(enc: f32) -> f32 {
    let c = iec_clamp_unit_f32(enc);
    if (c <= IEC_EOTF_CUT) {
        return c / IEC_LINEAR_SLOPE;
    }
    return pow((c + IEC_GAMMA_OFFSET) / IEC_GAMMA_SCALE, IEC_FORWARD_GAMMA);
}

fn iec_oetf_vec(lin: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(iec_oetf_channel(lin.r), iec_oetf_channel(lin.g), iec_oetf_channel(lin.b));
}

fn iec_eotf_vec(enc: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(iec_eotf_channel(enc.r), iec_eotf_channel(enc.g), iec_eotf_channel(enc.b));
}

fn iec_eotf_ext_ch(enc: f32) -> f32 {
    if (enc <= 0.0) {
        return 0.0;
    }
    if (enc <= IEC_EOTF_CUT) {
        return enc / IEC_LINEAR_SLOPE;
    }
    return pow((enc + IEC_GAMMA_OFFSET) / IEC_GAMMA_SCALE, IEC_FORWARD_GAMMA);
}

fn iec_oetf_ext_ch(lin: f32) -> f32 {
    if (lin <= 0.0) {
        return 0.0;
    }
    if (lin <= IEC_OETF_CUT) {
        return lin * IEC_LINEAR_SLOPE;
    }
    return IEC_GAMMA_SCALE * pow(lin, IEC_INV_GAMMA) - IEC_GAMMA_OFFSET;
}
