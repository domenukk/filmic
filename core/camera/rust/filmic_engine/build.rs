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
const STORAGE_CLASS_UNIFORM_CONSTANT: u32 = 0;

struct SeparateSamplerIds {
    sampled_image_ty: u32,
    img_ty: u32,
    ptr_img_ty: u32,
    img_var: u32,
    sampler_var: u32,
    img_load_id: u32,
    sampler_load_id: u32,
    sampled_image_res_id: u32,
}

fn main() {
    if cfg!(target_os = "macos") {
        println!(
            "cargo:warning=To run Vulkan tests on macOS, you can use MoltenVK. Use `just test-rust` which sets the required environment variables: VK_ICD_FILENAMES and DYLD_LIBRARY_PATH."
        );
    }

    // Embed, validate, reflect, and pre-expand all `.tmpl.wgsl` templates in `src/shaders/`
    // via `wgsl-tmpl` (`OUT_DIR/filmic_shaders.rs`).
    wgsl_tmpl::build_support::embed_shader_dir("src/shaders", "filmic_shaders")
        .expect("Failed to embed and validate src/shaders via wgsl-tmpl");

    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
    compile_ycbcr_combined_sampler_spv(&out_dir);
}

/// Compiles `src/shaders/ycbcr_convert.tmpl.wgsl` via `wgsl-tmpl` + `naga` and folds
/// `@binding(0)` (`texture_2d<f32>`) + `@binding(2)` (`sampler`) into a single `@binding(0)`
/// `OpTypeSampledImage` (`VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER`) required by Vulkan's
/// `VkSamplerYcbcrConversion` spec.
fn compile_ycbcr_combined_sampler_spv(out_dir: &str) {
    use naga::{
        back::spv,
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };

    let tmpl_path = "src/shaders/ycbcr_convert.tmpl.wgsl";
    let push_path = "src/shaders/include/push_constants.tmpl.wgsl";
    let source =
        std::fs::read_to_string(tmpl_path).expect("Failed to read ycbcr_convert.tmpl.wgsl");
    let push_src =
        std::fs::read_to_string(push_path).expect("Failed to read push_constants.tmpl.wgsl");
    let expanded = wgsl_tmpl::Template::new(source)
        .include("push_constants", push_src)
        .expand()
        .expect("Failed to expand ycbcr_convert.tmpl.wgsl");

    let module = wgsl::parse_str(&expanded).expect("Failed to parse ycbcr_convert.tmpl.wgsl");
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    let info = validator
        .validate(&module)
        .expect("Failed to validate ycbcr_convert.tmpl.wgsl");
    let spv_words = spv::write_vec(
        &module,
        &info,
        &spv::Options {
            lang_version: (1, 0),
            ..spv::Options::default()
        },
        None,
    )
    .expect("Failed to generate SPIR-V for ycbcr_convert.tmpl.wgsl");

    let combined_words = fold_separate_sampler_into_combined_image_sampler(&spv_words);
    let bytes: Vec<u8> = combined_words
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let spv_path = format!("{out_dir}/ycbcr_convert.spv");
    let unchanged = std::fs::read(&spv_path).is_ok_and(|existing| existing == bytes);
    if !unchanged {
        std::fs::write(&spv_path, bytes).expect("Failed to write ycbcr_convert.spv");
    }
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

    let mut img_load_id = 0u32;
    let mut sampler_load_id = 0u32;
    for &(op, w) in insts {
        if op == OP_LOAD {
            if w[1] == img_ty && w[3] == img_var {
                img_load_id = w[2];
            } else if w[1] == sampler_ty && w[3] == sampler_var {
                sampler_load_id = w[2];
            }
        }
    }

    let mut sampled_image_res_id = 0u32;
    for &(op, w) in insts {
        if op == OP_SAMPLED_IMAGE && w[3] == img_load_id && w[4] == sampler_load_id {
            sampled_image_res_id = w[2];
        }
    }

    assert!(
        sampled_image_ty != 0
            && img_var != 0
            && sampler_var != 0
            && img_load_id != 0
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
        img_load_id,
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
    let mut out: Vec<u32> = Vec::with_capacity(words.len());
    out.extend_from_slice(&words[0..5]);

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
        if op == OP_TYPE_POINTER
            && w[1] == ids.ptr_img_ty
            && w[2] == STORAGE_CLASS_UNIFORM_CONSTANT
            && w[3] == ids.img_ty
        {
            continue;
        }
        if op == OP_TYPE_SAMPLED_IMAGE && w[1] == ids.sampled_image_ty {
            out.extend_from_slice(w);
            out.push((4u32 << 16) | u32::from(OP_TYPE_POINTER));
            out.push(ids.ptr_img_ty);
            out.push(STORAGE_CLASS_UNIFORM_CONSTANT);
            out.push(ids.sampled_image_ty);
            continue;
        }
        if (op == OP_VARIABLE && w[2] == ids.sampler_var)
            || (op == OP_LOAD && w[2] == ids.sampler_load_id)
            || (op == OP_SAMPLED_IMAGE && w[2] == ids.sampled_image_res_id)
        {
            continue;
        }
        if op == OP_LOAD && w[2] == ids.img_load_id {
            out.push((4u32 << 16) | u32::from(OP_LOAD));
            out.push(ids.sampled_image_ty);
            out.push(ids.sampled_image_res_id);
            out.push(ids.img_var);
            continue;
        }
        if op == OP_TYPE_IMAGE && w[1] == ids.img_ty {
            out.extend_from_slice(w);
            continue;
        }
        out.extend_from_slice(w);
    }

    out
}
