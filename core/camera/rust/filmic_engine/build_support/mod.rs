//! Modular build-script helpers extracted from `build.rs`: embedded 33³ `.cube` LUT compression,
//! byte-plane-transposed opcode-aligned SPIR-V delta compression, and Vulkan
//! `VkSamplerYcbcrConversion` SPIR-V combined-image-sampler folding.

pub(crate) mod spirv_codec;

const OP_NAME: u16 = 5;
const OP_ENTRY_POINT: u16 = 15;
const OP_TYPE_IMAGE: u16 = 25;
const OP_TYPE_SAMPLER: u16 = 26;
const OP_TYPE_SAMPLED_IMAGE: u16 = 27;
const OP_TYPE_POINTER: u16 = 32;
const OP_VARIABLE: u16 = 59;
const OP_LOAD: u16 = 61;
const OP_DECORATE: u16 = 71;
const OP_SAMPLED_IMAGE: u16 = 86;
const OP_IMAGE: u16 = 100;
const STORAGE_CLASS_UNIFORM_CONSTANT: u32 = 0;

struct SeparateSamplerIds {
    sampled_image_ty: u32,
    img_ty: u32,
    ptr_img_ty: u32,
    img_var: u32,
    sampler_var: u32,
    sampled_img_load_id: u32,
    sampled_img_load_used_elsewhere: bool,
    sampler_load_id: u32,
    sampled_image_res_id: u32,
}

pub(crate) fn zlib_compress_best(raw: &[u8]) -> Vec<u8> {
    use std::io::Write as _;

    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(raw).expect("zlib write failed");
    encoder.finish().expect("zlib finish failed")
}

/// Rewrites `path` only when its bytes change, so unchanged outputs keep their mtime.
pub(crate) fn write_if_changed(path: &str, bytes: &[u8]) {
    let unchanged = std::fs::read(path).is_ok_and(|previous| previous == bytes);
    if !unchanged {
        std::fs::write(path, bytes).unwrap_or_else(|e| panic!("Failed to write {path}: {e}"));
    }
}

pub(crate) fn unescape_rust_debug_str(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut chars = escaped.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') | None => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('0') => out.push('\0'),
            Some('u') => {
                assert_eq!(chars.next(), Some('{'), "expected '{{' in unicode escape");
                let mut hex = String::new();
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    hex.push(c);
                }
                let code = u32::from_str_radix(&hex, 16).expect("valid hex in unicode escape");
                out.push(char::from_u32(code).expect("valid char in unicode escape"));
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

/// Pre-parses the 4 built-in `33³` `.cube` LUTs into compact per-channel delta-`u16`
/// hi/lo byte-plane-transposed zlib blobs with an exact 8-byte `(min_f32, inv_u16_scale_f32)`
/// header (`OUT_DIR/lut_*.u16z` + `OUT_DIR/embedded_luts.rs`, `<= 7.63e-6` quantization error).
pub(crate) fn emit_compressed_embedded_luts(out_dir: &str) {
    use std::fmt::Write as _;

    const LUT_DIM: usize = 33;
    const RGB_CHANNELS: usize = 3;
    const GRID_POINTS: usize = LUT_DIM * LUT_DIM * LUT_DIM;
    const EXPECTED_FLOATS: usize = GRID_POINTS * RGB_CHANNELS;
    const HEADER_BYTES: usize = 8;
    const U16_MAX_F32: f32 = 65_535.0;
    const LUT_FILES: [(&str, &str, &str); 4] = [
        ("CHROME_64", "chrome_64", "luts/chrome_64.cube"),
        ("CLASSIC_BW", "classic_bw", "luts/classic_bw.cube"),
        ("GOLDEN_200", "golden_200", "luts/golden_200.cube"),
        ("M_MONOCHROME", "m_monochrome", "luts/m_monochrome.cube"),
    ];

    let mut rs = String::with_capacity(512);
    for (const_suffix, stem, rel_path) in LUT_FILES {
        println!("cargo:rerun-if-changed={rel_path}");
        let text = std::fs::read_to_string(rel_path)
            .unwrap_or_else(|e| panic!("Failed to read {rel_path}: {e}"));
        let mut floats = Vec::with_capacity(EXPECTED_FLOATS);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('#')
                || trimmed.as_bytes()[0].is_ascii_alphabetic()
            {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let (Some(r), Some(g), Some(b), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                panic!("Malformed RGB triple in {rel_path}: {trimmed}");
            };
            floats.push(r.parse::<f32>().expect("valid LUT R float"));
            floats.push(g.parse::<f32>().expect("valid LUT G float"));
            floats.push(b.parse::<f32>().expect("valid LUT B float"));
        }
        assert_eq!(
            floats.len(),
            EXPECTED_FLOATS,
            "{rel_path} must contain exactly 33^3 RGB triples"
        );
        let min_raw = floats.iter().copied().fold(f32::INFINITY, f32::min);
        let max_raw = floats.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            min_raw.is_finite() && max_raw.is_finite(),
            "{rel_path} contains non-finite entry"
        );
        let (min_val, span_val) = if min_raw >= 0.0 && max_raw <= 1.0 {
            (0.0_f32, 1.0_f32)
        } else {
            (min_raw, (max_raw - min_raw).max(1.0e-6))
        };
        let quant_mul = U16_MAX_F32 / span_val;
        let dequant_step = span_val / U16_MAX_F32;

        let mut payload = vec![0_u8; HEADER_BYTES + EXPECTED_FLOATS * 2];
        payload[0..4].copy_from_slice(&min_val.to_le_bytes());
        payload[4..8].copy_from_slice(&dequant_step.to_le_bytes());
        let (lo_plane, hi_plane) = payload[HEADER_BYTES..].split_at_mut(EXPECTED_FLOATS);
        let mut prev = [0_u16; RGB_CHANNELS];
        for pt in 0..GRID_POINTS {
            let base = pt * RGB_CHANNELS;
            for ch in 0..RGB_CHANNELS {
                let norm = ((floats[base + ch] - min_val) * quant_mul)
                    .clamp(0.0, U16_MAX_F32)
                    .round();
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped rounded [0.0, 65535.0] fits exact u16"
                )]
                let q = norm as u16;
                let delta = q.wrapping_sub(prev[ch]);
                prev[ch] = q;
                let [lo, hi] = delta.to_le_bytes();
                lo_plane[base + ch] = lo;
                hi_plane[base + ch] = hi;
            }
        }
        let compressed = zlib_compress_best(&payload);
        let out_bin = format!("{out_dir}/lut_{stem}.u16z");
        write_if_changed(&out_bin, &compressed);
        writeln!(
            rs,
            "const EMBEDDED_LUT_{const_suffix}_Z: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/lut_{stem}.u16z\"));"
        )
        .expect("write embedded_luts.rs");
    }
    write_if_changed(&format!("{out_dir}/embedded_luts.rs"), rs.as_bytes());
}

/// Compiles `src/shaders/ycbcr_convert.tmpl.wgsl` from `filmic_shaders.rs` and folds
/// `@binding(0)` (`texture_2d<f32>`) + `@binding(2)` (`sampler`) into a single `@binding(0)`
/// `OpTypeSampledImage` (`VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER`) required by Vulkan's
/// `VkSamplerYcbcrConversion` spec.
pub(crate) fn compile_ycbcr_combined_sampler_spv(out_dir: &str) {
    use naga::{
        back::spv,
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };

    let shaders_rs_path = format!("{out_dir}/filmic_shaders.rs");
    let contents =
        std::fs::read_to_string(&shaders_rs_path).expect("Failed to read filmic_shaders.rs");
    let ycbcr_mod_marker = "pub mod ycbcr_convert {";
    let vk_prefix = "vulkan_source: \"";
    let vk_suffix = "\",\n                webgpu_source:";
    let mod_pos = contents
        .find(ycbcr_mod_marker)
        .expect("Failed to locate pub mod ycbcr_convert in filmic_shaders.rs");
    let vk_start = contents[mod_pos..]
        .find(vk_prefix)
        .expect("Failed to locate vulkan_source in pub mod ycbcr_convert")
        + mod_pos
        + vk_prefix.len();
    let vk_end = contents[vk_start..]
        .find(vk_suffix)
        .expect("Failed to locate webgpu_source after ycbcr_convert vulkan_source")
        + vk_start;
    let expanded = unescape_rust_debug_str(&contents[vk_start..vk_end]);

    let module = wgsl::parse_str(&expanded).expect("Failed to parse ycbcr_convert.tmpl.wgsl");
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    let info = validator
        .validate(&module)
        .expect("Failed to validate ycbcr_convert.tmpl.wgsl");
    let mut spv_words = spv::write_vec(
        &module,
        &info,
        &spv::Options {
            lang_version: (1, 0),
            ..spv::Options::default()
        },
        None,
    )
    .expect("Failed to generate SPIR-V for ycbcr_convert.tmpl.wgsl");
    wgsl_tmpl::build_support::strip_non_explicit_spirv_array_strides(&mut spv_words);

    let combined_words = fold_separate_sampler_into_combined_image_sampler(&spv_words);
    let bytes: Vec<u8> = combined_words
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    write_if_changed(&format!("{out_dir}/ycbcr_convert.spv"), &bytes);
}

fn locate_separate_sampler_ids(insts: &[(u16, &[u32])]) -> SeparateSamplerIds {
    let mut sampled_image_ty = 0u32;
    let mut img_ty = 0u32;
    let mut sampler_ty = 0u32;
    for &(op, w) in insts {
        if op == OP_TYPE_SAMPLED_IMAGE {
            sampled_image_ty = w[1];
            img_ty = w[2];
        } else if op == OP_TYPE_SAMPLER {
            sampler_ty = w[1];
        }
    }

    let mut ptr_img_ty = 0u32;
    let mut ptr_sampler_ty = 0u32;
    for &(op, w) in insts {
        if op == OP_TYPE_POINTER && w[2] == STORAGE_CLASS_UNIFORM_CONSTANT {
            if w[3] == img_ty {
                ptr_img_ty = w[1];
            } else if w[3] == sampler_ty {
                ptr_sampler_ty = w[1];
            }
        }
    }

    let mut img_var = 0u32;
    let mut sampler_var = 0u32;
    for &(op, w) in insts {
        if op == OP_VARIABLE && w[3] == STORAGE_CLASS_UNIFORM_CONSTANT {
            if w[1] == ptr_img_ty {
                img_var = w[2];
            } else if w[1] == ptr_sampler_ty {
                sampler_var = w[2];
            }
        }
    }

    let mut img_load_ids = Vec::new();
    let mut sampler_load_id = 0u32;
    for &(op, w) in insts {
        if op == OP_LOAD {
            if w[1] == img_ty && w[3] == img_var {
                img_load_ids.push(w[2]);
            } else if w[1] == sampler_ty && w[3] == sampler_var {
                sampler_load_id = w[2];
            }
        }
    }

    let mut sampled_img_load_id = 0u32;
    let mut sampled_image_res_id = 0u32;
    for &(op, w) in insts {
        if op == OP_SAMPLED_IMAGE && img_load_ids.contains(&w[3]) && w[4] == sampler_load_id {
            sampled_img_load_id = w[3];
            sampled_image_res_id = w[2];
        }
    }

    let sampled_img_load_used_elsewhere = insts.iter().any(|&(op, w)| {
        if (op == OP_LOAD && w.get(2) == Some(&sampled_img_load_id))
            || (op == OP_SAMPLED_IMAGE && w.get(2) == Some(&sampled_image_res_id))
        {
            return false;
        }
        w.iter()
            .skip(1)
            .any(|&operand| operand == sampled_img_load_id)
    });

    assert!(
        sampled_image_ty != 0
            && img_var != 0
            && sampler_var != 0
            && sampled_img_load_id != 0
            && sampler_load_id != 0
            && sampled_image_res_id != 0,
        "Could not locate separate image/sampler pattern in ycbcr_convert SPIR-V"
    );

    SeparateSamplerIds {
        sampled_image_ty,
        img_ty,
        ptr_img_ty,
        img_var,
        sampler_var,
        sampled_img_load_id,
        sampled_img_load_used_elsewhere,
        sampler_load_id,
        sampled_image_res_id,
    }
}

fn fold_separate_sampler_into_combined_image_sampler(words: &[u32]) -> Vec<u32> {
    let mut insts: Vec<(u16, &[u32])> = Vec::new();
    let mut idx = 5;
    while idx < words.len() {
        let wc = (words[idx] >> 16) as usize;
        let op = u16::try_from(words[idx] & 0xFFFF).expect("SPIR-V opcode fits in u16");
        insts.push((op, &words[idx..idx + wc]));
        idx += wc;
    }

    let ids = locate_separate_sampler_ids(&insts);
    let mut out: Vec<u32> = Vec::with_capacity(words.len() + 16);
    out.extend_from_slice(&words[0..5]);
    let mut next_id = words[3];

    for (op, w) in insts {
        if (op == OP_NAME || op == OP_DECORATE) && w[1] == ids.sampler_var {
            continue;
        }
        if op == OP_ENTRY_POINT {
            let mut patched: Vec<u32> = w
                .iter()
                .enumerate()
                .filter_map(|(i, &word)| {
                    if i >= 3 && word == ids.sampler_var {
                        None
                    } else {
                        Some(word)
                    }
                })
                .collect();
            let word_count =
                u32::try_from(patched.len()).expect("SPIR-V OpEntryPoint word count fits in u32");
            patched[0] = (word_count << 16) | u32::from(OP_ENTRY_POINT);
            out.extend_from_slice(&patched);
            continue;
        }
        if (op == OP_TYPE_POINTER
            && w[1] == ids.ptr_img_ty
            && w[2] == STORAGE_CLASS_UNIFORM_CONSTANT
            && w[3] == ids.img_ty)
            || (op == OP_TYPE_SAMPLED_IMAGE && w[1] == ids.sampled_image_ty)
        {
            continue;
        }
        if (op == OP_VARIABLE && w[2] == ids.sampler_var)
            || (op == OP_LOAD && w[2] == ids.sampler_load_id)
            || (op == OP_SAMPLED_IMAGE && w[2] == ids.sampled_image_res_id)
        {
            continue;
        }
        if op == OP_LOAD && w[1] == ids.img_ty && w[3] == ids.img_var {
            if w[2] == ids.sampled_img_load_id {
                out.push((4u32 << 16) | u32::from(OP_LOAD));
                out.push(ids.sampled_image_ty);
                out.push(ids.sampled_image_res_id);
                out.push(ids.img_var);
                if ids.sampled_img_load_used_elsewhere {
                    out.push((4u32 << 16) | u32::from(OP_IMAGE));
                    out.push(ids.img_ty);
                    out.push(ids.sampled_img_load_id);
                    out.push(ids.sampled_image_res_id);
                }
            } else {
                let fresh_si = next_id;
                next_id = next_id
                    .checked_add(1)
                    .expect("SPIR-V ID bound overflow in ycbcr_convert folding");
                out.push((4u32 << 16) | u32::from(OP_LOAD));
                out.push(ids.sampled_image_ty);
                out.push(fresh_si);
                out.push(ids.img_var);
                out.push((4u32 << 16) | u32::from(OP_IMAGE));
                out.push(ids.img_ty);
                out.push(w[2]);
                out.push(fresh_si);
            }
            continue;
        }
        if op == OP_TYPE_IMAGE && w[1] == ids.img_ty {
            out.extend_from_slice(w);
            out.extend_from_slice(&[
                (3u32 << 16) | u32::from(OP_TYPE_SAMPLED_IMAGE),
                ids.sampled_image_ty,
                ids.img_ty,
                (4u32 << 16) | u32::from(OP_TYPE_POINTER),
                ids.ptr_img_ty,
                STORAGE_CLASS_UNIFORM_CONSTANT,
                ids.sampled_image_ty,
            ]);
            continue;
        }
        out.extend_from_slice(w);
    }

    out[3] = next_id;
    assert_spirv_variable_types_defined_before_use(&out);
    out
}

fn assert_spirv_variable_types_defined_before_use(words: &[u32]) {
    const OP_TYPE_VOID: u16 = 19;
    const OP_TYPE_FORWARD_POINTER: u16 = 39;
    let mut defined_types = std::collections::HashSet::new();
    let mut idx = 5;
    while idx < words.len() {
        let wc = (words[idx] >> 16) as usize;
        let op = u16::try_from(words[idx] & 0xFFFF).expect("SPIR-V opcode fits in u16");
        let w = &words[idx..idx + wc];
        if (OP_TYPE_VOID..=OP_TYPE_FORWARD_POINTER).contains(&op) && op != OP_TYPE_FORWARD_POINTER {
            defined_types.insert(w[1]);
        } else if op == OP_VARIABLE {
            assert!(
                defined_types.contains(&w[1]),
                "ycbcr_convert SPIR-V forward-references undefined type %{} in OpVariable %{}",
                w[1],
                w[2],
            );
        }
        idx += wc;
    }
}
