mod build_support;

use build_support::{
    compile_ycbcr_combined_sampler_spv, emit_compressed_embedded_luts,
    spirv_codec::{
        MIN_DELTA_WORDS, STANDALONE_BASE_INDEX, SpirvDeltaBase, encode_standalone_spirv,
    },
    unescape_rust_debug_str, write_if_changed,
};

struct ReflectedPrebakedKernel {
    words: Vec<u32>,
    workgroup_size: [u32; 3],
    push_constant_size: u32,
    bindings: Vec<&'static str>,
}

struct PrebakedRecord {
    fingerprint: u64,
    digest: [u8; 32],
    byte_offset: u32,
    compressed_len: u32,
    word_count: u32,
    base_index: u16,
    workgroup_size: [u32; 3],
    push_constant_size: u32,
    bindings: Vec<&'static str>,
}

fn main() {
    println!("cargo:rerun-if-env-changed=FILMIC_DISABLE_EMBEDDED_SPIRV");
    println!("cargo:rerun-if-env-changed=VK_ICD_FILENAMES");
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "macos" && std::env::var_os("VK_ICD_FILENAMES").is_none() {
        println!(
            "cargo:warning=To run Vulkan tests on macOS, you can use MoltenVK. Use `just test-rust` which sets the required environment variables: VK_ICD_FILENAMES and DYLD_LIBRARY_PATH."
        );
    }

    // Embed, validate, reflect, and pre-expand all `.tmpl.wgsl` templates in `src/shaders/`
    // via `wgsl-tmpl` (`OUT_DIR/filmic_shaders.rs`).
    let embed_cfg = wgsl_tmpl::build_support::EmbedConfig::with_precompiled_points(
        wgsl_tmpl::build_support::PrecompiledPointsMode::Always,
    );
    wgsl_tmpl::build_support::embed_shader_dir_with_config(
        "src/shaders",
        "filmic_shaders",
        embed_cfg.clone(),
    )
    .expect("Failed to embed and validate src/shaders via wgsl-tmpl");

    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
    inject_reflected_workgroup_constants(&format!("{out_dir}/filmic_shaders.rs"));
    emit_metering_shader_bridge(&out_dir, embed_cfg.clone());
    inject_crate_shader_reexports(&out_dir);

    let is_wasm = target_arch == "wasm32";
    emit_prebaked_spirv_table(&out_dir, is_wasm, &embed_cfg);
    emit_compressed_embedded_luts(&out_dir);
    if !is_wasm {
        compile_ycbcr_combined_sampler_spv(&out_dir);
    }
    strip_unused_target_dialect(
        &format!("{out_dir}/filmic_shaders.rs"),
        &target_arch,
        &target_os,
    );
    strip_unused_target_dialect(
        &format!("{out_dir}/_metering_shaders_bridge.rs"),
        &target_arch,
        &target_os,
    );
}

fn emit_metering_shader_bridge(out_dir: &str, embed_cfg: wgsl_tmpl::build_support::EmbedConfig) {
    let dir = std::path::Path::new("../../../../crates/camera-metering/src/shaders");
    let generated = wgsl_tmpl::build_support::embed_shader_dir_to_with_config(
        dir,
        "_metering_shaders_bridge",
        std::path::Path::new(out_dir),
        embed_cfg,
    )
    .expect("Failed to embed camera-metering shaders for filmic_shaders bridge");
    inject_reflected_workgroup_constants(
        generated
            .to_str()
            .expect("UTF-8 OUT_DIR/_metering_shaders_bridge.rs path"),
    );
}

/// Re-exports the 12 deduplicated compute shader modules owned by `raw-develop` (11) and
/// `camera-metering` (1) inside `pub mod filmic_shaders`, avoiding duplicate `.tmpl.wgsl` copies.
fn inject_crate_shader_reexports(out_dir: &str) {
    let shaders_rs_path = format!("{out_dir}/filmic_shaders.rs");
    let contents =
        std::fs::read_to_string(&shaders_rs_path).expect("Failed to read filmic_shaders.rs");
    if contents.contains("raw_develop::shaders::raw_develop_shaders") {
        return;
    }
    let reexports = "    pub use ::raw_develop::shaders::raw_develop_shaders::{\n\
                     \x20       auto_ca, bayer_prepare_and_hlrecon, burst_align_merge, ca_defringe, capture_deconv_rl, demosaic_neural, demosaic_rcd, demosaic_xtrans, denoise_mosaic, denoise_vst_atrous, hlrecon_pyramid,\n\
                     \x20   };\n\
                     \x20   include!(concat!(env!(\"OUT_DIR\"), \"/_metering_shaders_bridge.rs\"));\n\
                     \x20   pub use _metering_shaders_bridge::scopes_accumulate;\n";
    if let Some(last_brace) = contents.rfind("}\n") {
        let mut updated = String::with_capacity(contents.len() + reexports.len() + 8);
        updated.push_str(&contents[..last_brace]);
        updated.push_str(reexports);
        updated.push_str(&contents[last_brace..]);
        std::fs::write(&shaders_rs_path, updated)
            .expect("Failed to inject deduplicated crate shader re-exports");
    }
}

/// Strips dead dialect & redundant `PRECOMPILED_POINTS` / `PRECOMPILED_SHARED_*` string literals
/// per target (`wgsl_tmpl`'s `precompiled_for` falls back cleanly to `template.expand_for(dialect)`
/// whenever a stripped point string is empty, hitting `PREBAKED_SPIRV_INDEX` on native Vulkan
/// and expanding on demand from compact `SOURCE` templates on `wasm32` while preserving
/// `viewfinder_blit` for `VIEWFINDER_BLIT_WGSL`).
fn strip_unused_target_dialect(shaders_rs_path: &str, target_arch: &str, target_os: &str) {
    let contents =
        std::fs::read_to_string(shaders_rs_path).expect("Failed to read generated shaders.rs");
    let is_native_vulkan_only = matches!(target_os, "linux" | "android");
    let stripped = if target_arch == "wasm32" || is_native_vulkan_only {
        let keep = &["pub mod viewfinder_blit {"];
        let no_vk = strip_field_string_literals(&contents, "vulkan_source: \"");
        let no_wgpu = strip_field_except_modules(&no_vk, "webgpu_source: \"", keep);
        strip_shared_except_modules(&no_wgpu, keep)
    } else {
        strip_module_points_after(&contents, "pub mod film_grade_image {", 2)
    };
    std::fs::write(shaders_rs_path, stripped)
        .expect("Failed to write target-stripped generated shaders.rs");
}

fn strip_shared_except_modules(contents: &str, keep_mod_headers: &[&str]) -> String {
    let mut spans: Vec<(usize, usize)> = keep_mod_headers
        .iter()
        .filter_map(|hdr| find_module_span(contents, hdr))
        .collect();
    if spans.is_empty() {
        return strip_shared_point_literals(contents);
    }
    spans.sort_unstable_by_key(|&(start, _)| start);
    let mut out = String::with_capacity(contents.len());
    let mut cursor = 0_usize;
    for (keep_start, keep_end) in spans {
        if keep_start < cursor {
            continue;
        }
        out.push_str(&strip_shared_point_literals(&contents[cursor..keep_start]));
        out.push_str(&contents[keep_start..keep_end]);
        cursor = keep_end;
    }
    out.push_str(&strip_shared_point_literals(&contents[cursor..]));
    out
}

fn strip_shared_point_literals(src: &str) -> String {
    const PREFIX: &str = "const PRECOMPILED_SHARED_";
    const OPEN: &str = "= \"";
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0_usize;
    while let Some(rel) = src[cursor..].find(PREFIX) {
        let decl_start = cursor + rel;
        let Some(rel_open) = src[decl_start..].find(OPEN) else {
            break;
        };
        let lit_start = decl_start + rel_open + OPEN.len();
        if src[decl_start..lit_start].contains('\n') {
            out.push_str(&src[cursor..decl_start + PREFIX.len()]);
            cursor = decl_start + PREFIX.len();
            continue;
        }
        out.push_str(&src[cursor..lit_start]);
        let Some(lit_end) = find_string_literal_end(src, lit_start) else {
            cursor = lit_start;
            break;
        };
        out.push('"');
        cursor = lit_end + 1;
    }
    out.push_str(&src[cursor..]);
    out
}

fn find_module_span(contents: &str, mod_header: &str) -> Option<(usize, usize)> {
    let start = contents.find(mod_header)?;
    let open = contents[start..].find('{')? + start;
    let mut depth = 0usize;
    let bytes = contents.as_bytes();
    let mut i = open;
    let mut in_str = false;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((start, i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn strip_field_except_modules(
    contents: &str,
    field_prefix: &str,
    keep_mod_headers: &[&str],
) -> String {
    let mut spans: Vec<(usize, usize)> = keep_mod_headers
        .iter()
        .filter_map(|hdr| find_module_span(contents, hdr))
        .collect();
    if spans.is_empty() {
        return strip_field_string_literals(contents, field_prefix);
    }
    spans.sort_unstable_by_key(|&(start, _)| start);
    let mut out = String::with_capacity(contents.len());
    let mut cursor = 0_usize;
    for (keep_start, keep_end) in spans {
        if keep_start < cursor {
            continue;
        }
        out.push_str(&strip_field_string_literals(
            &contents[cursor..keep_start],
            field_prefix,
        ));
        out.push_str(&contents[keep_start..keep_end]);
        cursor = keep_end;
    }
    out.push_str(&strip_field_string_literals(
        &contents[cursor..],
        field_prefix,
    ));
    out
}

fn strip_module_points_after(contents: &str, mod_header: &str, keep_count: usize) -> String {
    let Some((mod_start, mod_end)) = find_module_span(contents, mod_header) else {
        return contents.to_string();
    };
    let slice = &contents[mod_start..mod_end];
    let marker = "PrecompiledPoint {";
    let mut split_rel = None;
    let mut seen = 0usize;
    let mut scan = 0usize;
    while let Some(rel) = slice[scan..].find(marker) {
        let pos = scan + rel;
        if seen == keep_count {
            split_rel = Some(pos);
            break;
        }
        seen += 1;
        scan = pos + marker.len();
    }
    let Some(tail_rel) = split_rel else {
        return contents.to_string();
    };
    let tail_stripped = strip_field_string_literals(
        &strip_field_string_literals(&slice[tail_rel..], "vulkan_source: \""),
        "webgpu_source: \"",
    );
    let mut out = String::with_capacity(contents.len());
    out.push_str(&contents[..mod_start + tail_rel]);
    out.push_str(&tail_stripped);
    out.push_str(&contents[mod_end..]);
    out
}

fn find_string_literal_end(src: &str, start: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn strip_field_string_literals(contents: &str, field_prefix: &str) -> String {
    let mut out = String::with_capacity(contents.len());
    let mut cursor = 0usize;
    while let Some(rel) = contents[cursor..].find(field_prefix) {
        let lit_start = cursor + rel + field_prefix.len();
        let Some(lit_end) = find_string_literal_end(contents, lit_start) else {
            break;
        };
        out.push_str(&contents[cursor..lit_start]);
        out.push('"');
        cursor = lit_end + 1;
    }
    out.push_str(&contents[cursor..]);
    out
}

/// Parses each precompiled kernel in `shaders_rs_path` with `naga` and injects
/// reflected `WORKGROUP_SIZE`, `WORKGROUP_SIZE_X`, `WORKGROUP_SIZE_Y`, and `WORKGROUP_SIZE_Z`
/// constants into its `bindings` module and kernel namespace.
fn inject_reflected_workgroup_constants(shaders_rs_path: &str) {
    use std::fmt::Write as _;

    let contents =
        std::fs::read_to_string(shaders_rs_path).expect("Failed to read generated shaders.rs");
    if contents.contains("pub const WORKGROUP_SIZE_X: u32") {
        return;
    }

    let bindings_marker = "        pub mod bindings {\n";
    let vk_prefix = "vulkan_source: \"";
    let vk_suffix = "\",\n                webgpu_source:";
    let shared_prefix = "const PRECOMPILED_SHARED_0: &str = \"";
    let shared_suffix = "\";\n";

    let mut updated = String::with_capacity(contents.len() + 4096);
    let mut cursor = 0usize;

    while let Some(rel_bindings) = contents[cursor..].find(bindings_marker) {
        let bindings_pos = cursor + rel_bindings;
        let after_bindings = bindings_pos + bindings_marker.len();
        let next_bindings = contents[after_bindings..]
            .find(bindings_marker)
            .map_or(contents.len(), |rel| after_bindings + rel);
        let kernel_slice = &contents[after_bindings..next_bindings];

        let escaped_wgsl = kernel_slice
            .find(vk_prefix)
            .and_then(|rel_vk| {
                let vk_start = rel_vk + vk_prefix.len();
                let vk_end = kernel_slice[vk_start..].find(vk_suffix)? + vk_start;
                Some(&kernel_slice[vk_start..vk_end])
            })
            .or_else(|| {
                let rel_sh = kernel_slice.find(shared_prefix)?;
                let sh_start = rel_sh + shared_prefix.len();
                let sh_end = kernel_slice[sh_start..].find(shared_suffix)? + sh_start;
                Some(&kernel_slice[sh_start..sh_end])
            });

        let workgroup_size = escaped_wgsl.and_then(|raw_escaped| {
            let unescaped = unescape_rust_debug_str(raw_escaped);
            let module = naga::front::wgsl::parse_str(&unescaped)
                .expect("Failed to parse precompiled WGSL for workgroup reflection");
            module
                .entry_points
                .iter()
                .find(|ep| ep.stage == naga::ShaderStage::Compute)
                .map(|ep| ep.workgroup_size)
        });

        if let Some([wg_x, wg_y, wg_z]) = workgroup_size {
            updated.push_str(&contents[cursor..bindings_pos]);
            updated.push_str(
                "        pub use bindings::{WORKGROUP_SIZE, WORKGROUP_SIZE_X, WORKGROUP_SIZE_Y, WORKGROUP_SIZE_Z};\n\n\
                 \x20       /// Reflected `@binding(B)` and `@workgroup_size` constants.\n",
            );
            updated.push_str(bindings_marker);
            write!(
                updated,
                "            /// Reflected `@workgroup_size({wg_x}, {wg_y}, {wg_z})` dimensions.\n\
                 \x20           pub const WORKGROUP_SIZE: [u32; 3] = [{wg_x}, {wg_y}, {wg_z}];\n\
                 \x20           /// Reflected `@workgroup_size` X dimension.\n\
                 \x20           pub const WORKGROUP_SIZE_X: u32 = {wg_x};\n\
                 \x20           /// Reflected `@workgroup_size` Y dimension.\n\
                 \x20           pub const WORKGROUP_SIZE_Y: u32 = {wg_y};\n\
                 \x20           /// Reflected `@workgroup_size` Z dimension.\n\
                 \x20           pub const WORKGROUP_SIZE_Z: u32 = {wg_z};\n"
            )
            .expect("writing to String succeeds");
        } else {
            updated.push_str(&contents[cursor..after_bindings]);
        }
        cursor = after_bindings;
    }

    updated.push_str(&contents[cursor..]);
    std::fs::write(shaders_rs_path, updated).expect("Failed to write reflected workgroup sizes");
}

/// SPIR-V version emitted for the prebaked table; matches `gpu-compute`'s runtime compiler.
const PREBAKED_SPIRV_VERSION: (u8, u8) = (1, 3);
/// Compute entry point of every Filmic kernel.
const PREBAKED_ENTRY_POINT: &str = "main";

fn reflect_binding_kind_expr(
    module: &naga::Module,
    var: &naga::GlobalVariable,
) -> Option<&'static str> {
    match var.space {
        naga::AddressSpace::Storage { access } => {
            if access.contains(naga::StorageAccess::STORE) {
                Some("::gpu_compute::layout::BindingType::Storage")
            } else {
                Some("::gpu_compute::layout::BindingType::StorageReadOnly")
            }
        }
        naga::AddressSpace::Uniform => Some("::gpu_compute::layout::BindingType::Uniform"),
        naga::AddressSpace::Handle => match &module.types[var.ty].inner {
            naga::TypeInner::Image {
                dim: naga::ImageDimension::D2,
                arrayed: false,
                class: naga::ImageClass::Storage { .. },
            } => Some("::gpu_compute::layout::BindingType::StorageImage2D"),
            naga::TypeInner::Image {
                dim: naga::ImageDimension::D2,
                arrayed: false,
                class: naga::ImageClass::Sampled { multi: false, .. },
            } => Some("::gpu_compute::layout::BindingType::SampledImage2D"),
            naga::TypeInner::Image {
                dim: naga::ImageDimension::D3,
                arrayed: false,
                class: naga::ImageClass::Sampled { multi: false, .. },
            } => Some("::gpu_compute::layout::BindingType::SampledImage3D"),
            naga::TypeInner::Sampler { .. } => Some("::gpu_compute::layout::BindingType::Sampler"),
            _ => None,
        },
        _ => None,
    }
}

/// Compiles a compute kernel with the exact Naga options of
/// `gpu_compute::reflect::compile_wgsl_to_spirv` and reflects its `KernelSource::Spirv` metadata
/// (`workgroup_size`, `push_constant_size`, contiguous `@group(0)` bindings). Returns `None` for
/// render shaders (no compute `main` entry point).
fn compile_wgsl_for_prebaked_table(source: &str) -> Option<ReflectedPrebakedKernel> {
    use naga::{
        back::spv,
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };

    let module = wgsl::parse_str(source).expect("Failed to parse WGSL for prebaked SPIR-V table");
    let ep = module
        .entry_points
        .iter()
        .find(|ep| ep.stage == naga::ShaderStage::Compute && ep.name == PREBAKED_ENTRY_POINT)?;
    let workgroup_size = ep.workgroup_size;

    let mut validator = Validator::new(
        ValidationFlags::all(),
        Capabilities::IMMEDIATES.union(Capabilities::SHADER_FLOAT16_IN_FLOAT32),
    );
    let info = validator
        .validate(&module)
        .expect("Failed to validate WGSL for prebaked SPIR-V table");

    let mut push_constant_size = 0_u32;
    let mut binding_slots: Vec<(u32, &'static str)> = Vec::new();
    for (_, var) in module.global_variables.iter() {
        if var.space == naga::AddressSpace::Immediate {
            push_constant_size = module.types[var.ty].inner.size(module.to_ctx());
            continue;
        }
        let Some(res) = &var.binding else {
            continue;
        };
        if res.group != 0 {
            continue;
        }
        if let Some(kind_expr) = reflect_binding_kind_expr(&module, var) {
            binding_slots.push((res.binding, kind_expr));
        }
    }
    binding_slots.sort_unstable_by_key(|(slot, _)| *slot);
    let bindings = binding_slots.into_iter().map(|(_, expr)| expr).collect();

    let options = spv::Options {
        lang_version: PREBAKED_SPIRV_VERSION,
        flags: spv::WriterFlags::empty(),
        zero_initialize_workgroup_memory: spv::ZeroInitializeWorkgroupMemoryMode::None,
        force_loop_bounding: false,
        ..spv::Options::default()
    };
    let pipeline_options = spv::PipelineOptions {
        shader_stage: naga::ShaderStage::Compute,
        entry_point: PREBAKED_ENTRY_POINT.to_owned(),
    };
    let mut words = spv::write_vec(&module, &info, &options, Some(&pipeline_options))
        .expect("Failed to generate SPIR-V for prebaked SPIR-V table");
    wgsl_tmpl::build_support::strip_non_explicit_spirv_array_strides(&mut words);

    Some(ReflectedPrebakedKernel {
        words,
        workgroup_size,
        push_constant_size,
        bindings,
    })
}

/// Expanded Vulkan sources of every precompiled point in a generated `wgsl-tmpl` module.
fn collect_precompiled_point_sources(shaders_rs_contents: &str) -> Vec<(String, String)> {
    let vk_prefix = "vulkan_source: \"";
    let vk_suffix = "\",\n                webgpu_source:";
    let mut sources = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel_vk) = shaders_rs_contents[cursor..].find(vk_prefix) {
        let vk_start = cursor + rel_vk + vk_prefix.len();
        let Some(rel_end) = shaders_rs_contents[vk_start..].find(vk_suffix) else {
            break;
        };
        let vk_end = vk_start + rel_end;
        let unescaped = unescape_rust_debug_str(&shaders_rs_contents[vk_start..vk_end]);
        sources.push((format!("precompiled_point_{}", sources.len()), unescaped));
        cursor = vk_end + vk_suffix.len();
    }
    collect_shared_point_sources(shaders_rs_contents, &mut sources);
    sources
}

fn collect_shared_point_sources(shaders_rs_contents: &str, sources: &mut Vec<(String, String)>) {
    let decl_prefix = "const PRECOMPILED_SHARED_";
    let literal_open = "= \"";
    let literal_close = "\";\n";
    let mut cursor = 0usize;
    while let Some(rel_decl) = shaders_rs_contents[cursor..].find(decl_prefix) {
        let decl_start = cursor + rel_decl;
        let Some(rel_open) = shaders_rs_contents[decl_start..].find(literal_open) else {
            break;
        };
        let lit_start = decl_start + rel_open + literal_open.len();
        if shaders_rs_contents[decl_start..lit_start].contains('\n') {
            cursor = decl_start + decl_prefix.len();
            continue;
        }
        let Some(rel_close) = shaders_rs_contents[lit_start..].find(literal_close) else {
            break;
        };
        let lit_end = lit_start + rel_close;
        let unescaped = unescape_rust_debug_str(&shaders_rs_contents[lit_start..lit_end]);
        sources.push((format!("precompiled_shared_{}", sources.len()), unescaped));
        cursor = lit_end + literal_close.len();
    }
}

/// Collects precompiled WGSL points from the deduplicated workspace crates (`raw-develop` and
/// `camera-metering`) into temporary `OUT_DIR` files (never compiled into Rust source) so their
/// Vulkan compute kernels are prebaked into `PREBAKED_SPIRV_INDEX` with zero source duplication.
fn collect_deduplicated_crate_sources(
    out_dir: &str,
    embed_cfg: &wgsl_tmpl::build_support::EmbedConfig,
) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let crate_shader_dirs = [
        (
            "../../../../crates/raw-develop/src/shaders",
            "_prebake_raw_develop",
        ),
        (
            "../../../../crates/camera-metering/src/shaders",
            "_prebake_camera_metering",
        ),
        (
            "../../../../crates/gainmap-iso/src/shaders",
            "_prebake_gainmap_iso",
        ),
    ];
    for (dir, temp_mod) in crate_shader_dirs {
        let path = std::path::Path::new(dir);
        if !path.is_dir() {
            continue;
        }
        let generated = wgsl_tmpl::build_support::embed_shader_dir_to_with_config(
            path,
            temp_mod,
            std::path::Path::new(out_dir),
            embed_cfg.clone(),
        )
        .unwrap_or_else(|e| panic!("Failed to expand crate shaders in {dir} for prebake: {e}"));
        let text = std::fs::read_to_string(&generated)
            .unwrap_or_else(|e| panic!("Failed to read {}: {e}", generated.display()));
        all.extend(collect_precompiled_point_sources(&text));
    }
    all
}

fn fmt_grouped_u64(value: u64) -> String {
    let digits = value.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push('_');
        }
        out.push(ch);
    }
    out
}

fn parse_all_kernels_mod_order(contents: &str) -> Vec<String> {
    let marker = "pub const ALL_KERNELS: &[KernelMatrixEntry] = &[";
    let start = contents
        .find(marker)
        .expect("Failed to locate ALL_KERNELS in filmic_shaders.rs")
        + marker.len();
    let end = contents[start..]
        .find("];")
        .expect("Failed to locate closing ]; of ALL_KERNELS")
        + start;
    let body = &contents[start..end];
    let mut mods = Vec::new();
    let mut cursor = 0usize;
    let field = "name: ";
    while let Some(rel) = body[cursor..].find(field) {
        let name_start = cursor + rel + field.len();
        let Some(rel_sep) = body[name_start..].find("::NAME") else {
            break;
        };
        let mod_name = body[name_start..name_start + rel_sep].trim();
        if !mod_name.is_empty() {
            mods.push(mod_name.to_owned());
        }
        cursor = name_start + rel_sep + "::NAME".len();
    }
    assert!(
        !mods.is_empty(),
        "ALL_KERNELS must contain at least one shader module"
    );
    mods
}

fn parse_module_shared_sources(mod_slice: &str) -> std::collections::BTreeMap<String, String> {
    let mut shared = std::collections::BTreeMap::new();
    let decl_prefix = "const PRECOMPILED_SHARED_";
    let literal_open = "= \"";
    let literal_close = "\";\n";
    let mut cursor = 0usize;
    while let Some(rel_decl) = mod_slice[cursor..].find(decl_prefix) {
        let decl_start = cursor + rel_decl;
        let ident_start = decl_start + "const ".len();
        let Some(rel_colon) = mod_slice[ident_start..].find(':') else {
            break;
        };
        let ident = mod_slice[ident_start..ident_start + rel_colon].trim();
        let Some(rel_open) = mod_slice[decl_start..].find(literal_open) else {
            break;
        };
        let lit_start = decl_start + rel_open + literal_open.len();
        if mod_slice[decl_start..lit_start].contains('\n') {
            cursor = decl_start + decl_prefix.len();
            continue;
        }
        let Some(rel_close) = mod_slice[lit_start..].find(literal_close) else {
            break;
        };
        let lit_end = lit_start + rel_close;
        shared.insert(
            ident.to_owned(),
            unescape_rust_debug_str(&mod_slice[lit_start..lit_end]),
        );
        cursor = lit_end + literal_close.len();
    }
    shared
}

/// Computes the exact combined BLAKE3 digest of every shader specialization point in `ALL_KERNELS`
/// (hashing `kernel.name` followed by every `PRECOMPILED_POINTS[i].vulkan_source` in `ALL_KERNELS`
/// order), matching the historical runtime `filmic_shader_bundle_blake3()` loop byte-for-byte in
/// `0.0 ms` at runtime.
fn compute_shader_bundle_blake3(contents: &str) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    let mut hashed_points = 0usize;
    for mod_name in parse_all_kernels_mod_order(contents) {
        let header = format!("pub mod {mod_name} {{");
        let (mod_start, mod_end) = find_module_span(contents, &header)
            .unwrap_or_else(|| panic!("Failed to locate `{header}` in filmic_shaders.rs"));
        let mod_slice = &contents[mod_start..mod_end];
        let name_prefix = "pub const NAME: &str = \"";
        let name_start = mod_slice
            .find(name_prefix)
            .unwrap_or_else(|| panic!("Missing NAME in `{mod_name}`"))
            + name_prefix.len();
        let name_end = find_string_literal_end(mod_slice, name_start)
            .unwrap_or_else(|| panic!("Unterminated NAME literal in `{mod_name}`"));
        let kernel_name = unescape_rust_debug_str(&mod_slice[name_start..name_end]);
        hasher.update(kernel_name.as_bytes());

        let shared = parse_module_shared_sources(mod_slice);
        let pts_marker = "pub const PRECOMPILED_POINTS: &[::wgsl_tmpl::PrecompiledPoint] = &[";
        let pts_start = mod_slice
            .find(pts_marker)
            .unwrap_or_else(|| panic!("Missing PRECOMPILED_POINTS in `{mod_name}`"))
            + pts_marker.len();
        let pts_end = mod_slice[pts_start..]
            .find("        ];")
            .unwrap_or_else(|| panic!("Missing closing ]; for PRECOMPILED_POINTS in `{mod_name}`"))
            + pts_start;
        let pts_slice = &mod_slice[pts_start..pts_end];

        let vk_field = "vulkan_source: ";
        let mut cursor = 0usize;
        while let Some(rel) = pts_slice[cursor..].find(vk_field) {
            let val_start = cursor + rel + vk_field.len();
            if pts_slice.as_bytes().get(val_start) == Some(&b'"') {
                let lit_start = val_start + 1;
                let lit_end = find_string_literal_end(pts_slice, lit_start)
                    .unwrap_or_else(|| panic!("Unterminated vulkan_source in `{mod_name}`"));
                let src = unescape_rust_debug_str(&pts_slice[lit_start..lit_end]);
                hasher.update(src.as_bytes());
                hashed_points += 1;
                cursor = lit_end + 1;
            } else {
                let ident_end = pts_slice[val_start..]
                    .find(',')
                    .unwrap_or_else(|| panic!("Missing comma after vulkan_source in `{mod_name}`"))
                    + val_start;
                let ident = pts_slice[val_start..ident_end].trim();
                let src = shared.get(ident).unwrap_or_else(|| {
                    panic!("Missing shared constant `{ident}` referenced in `{mod_name}`")
                });
                hasher.update(src.as_bytes());
                hashed_points += 1;
                cursor = ident_end + 1;
            }
        }
    }
    assert!(
        hashed_points > 0,
        "Shader bundle BLAKE3 must hash at least one specialization point"
    );
    *hasher.finalize().as_bytes()
}

fn render_prebaked_spirv_index_rs(
    records: &[PrebakedRecord],
    shader_bundle_blake3: [u8; 32],
) -> String {
    use std::fmt::Write as _;

    let mut index_rs = String::with_capacity(records.len() * 256 + 1280);
    writeln!(
        index_rs,
        "/// Build-time precomputed combined BLAKE3 digest of all embedded Filmic WGSL shader\n\
         /// specialization points (`ALL_KERNELS`), eliminating cold-start template expansion.\n\
         pub const PRECOMPUTED_SHADER_BUNDLE_BLAKE3: [u8; 32] = {shader_bundle_blake3:?};\n"
    )
    .expect("write PRECOMPUTED_SHADER_BUNDLE_BLAKE3");
    index_rs.push_str(
        "/// Sorted build-time prebaked SPIR-V index entry for `O(log N)` lookup and lazy zlib inflation.\n\
         #[derive(Debug, Clone, Copy)]\n\
         pub struct PrebakedSpirvEntry {\n\
         \x20   pub fingerprint: u64,\n\
         \x20   pub digest: [u8; 32],\n\
         \x20   pub byte_offset: u32,\n\
         \x20   pub compressed_len: u32,\n\
         \x20   pub word_count: u32,\n\
         \x20   pub base_index: u16,\n\
         \x20   pub workgroup_size: [u32; 3],\n\
         \x20   pub push_constant_size: u32,\n\
         \x20   pub bindings: &'static [::gpu_compute::layout::BindingType],\n\
         }\n\n\
         /// Per-kernel byte-plane-transposed & delta-compressed SPIR-V blob (`0` bytes on `wasm32`).\n\
         pub static PREBAKED_SPIRV_COMPRESSED_BYTES: &[u8] = \
         include_bytes!(concat!(env!(\"OUT_DIR\"), \"/prebaked_spirv.bin\"));\n\n\
         /// Sorted prebaked SPIR-V entries keyed by `(fingerprint, blake3_digest)`.\n\
         pub static PREBAKED_SPIRV_INDEX: &[PrebakedSpirvEntry] = &[\n",
    );
    for rec in records {
        let fp_lit = fmt_grouped_u64(rec.fingerprint);
        let off_lit = fmt_grouped_u64(u64::from(rec.byte_offset));
        let clen_lit = fmt_grouped_u64(u64::from(rec.compressed_len));
        let cnt_lit = fmt_grouped_u64(u64::from(rec.word_count));
        let base_lit = fmt_grouped_u64(u64::from(rec.base_index));
        let pc_lit = fmt_grouped_u64(u64::from(rec.push_constant_size));
        write!(
            index_rs,
            "    PrebakedSpirvEntry {{ fingerprint: {fp_lit}_u64, digest: {:?}, byte_offset: {off_lit}_u32, \
             compressed_len: {clen_lit}_u32, word_count: {cnt_lit}_u32, base_index: {base_lit}_u16, \
             workgroup_size: {:?}, push_constant_size: {pc_lit}_u32, bindings: &[",
            rec.digest,
            rec.workgroup_size,
        )
        .expect("write entry");
        for (idx, expr) in rec.bindings.iter().enumerate() {
            if idx > 0 {
                index_rs.push_str(", ");
            }
            index_rs.push_str(expr);
        }
        index_rs.push_str("] },\n");
    }
    index_rs.push_str("];\n");
    index_rs
}

struct PendingPrebaked {
    fingerprint: u64,
    digest: [u8; 32],
    reflected: ReflectedPrebakedKernel,
}

fn encode_pending_prebaked_entries(pending: &[PendingPrebaked]) -> Vec<(u16, Vec<u8>)> {
    use std::collections::BTreeMap;

    const MAX_ANCHORS_PER_GROUP: usize = 4;

    assert!(
        pending.len() < usize::from(STANDALONE_BASE_INDEX),
        "prebaked SPIR-V entry count must fit below STANDALONE_BASE_INDEX"
    );

    let mut encoded: Vec<Option<(u16, Vec<u8>)>> = vec![None; pending.len()];
    let mut groups: BTreeMap<([u32; 3], u32), Vec<usize>> = BTreeMap::new();
    for (idx, item) in pending.iter().enumerate() {
        if item.reflected.words.len() >= MIN_DELTA_WORDS {
            groups
                .entry((
                    item.reflected.workgroup_size,
                    item.reflected.push_constant_size,
                ))
                .or_default()
                .push(idx);
        }
    }

    for mut members in groups.into_values() {
        if members.len() < 2 {
            continue;
        }
        members.sort_unstable_by(|&a, &b| {
            pending[b]
                .reflected
                .words
                .len()
                .cmp(&pending[a].reflected.words.len())
                .then_with(|| a.cmp(&b))
        });
        let mut anchors: Vec<(u16, SpirvDeltaBase<'_>)> = Vec::new();
        for idx in members {
            let words = &pending[idx].reflected.words;
            let standalone = encode_standalone_spirv(words);
            let mut best: Option<(u16, Vec<u8>)> = None;
            for (anchor_u16, base) in &anchors {
                let threshold = best.as_ref().map_or(standalone.len(), |(_, b)| b.len());
                if let Some(delta_bytes) = base.try_encode_delta(words, threshold) {
                    best = Some((*anchor_u16, delta_bytes));
                }
            }
            if let Some(chosen) = best {
                encoded[idx] = Some(chosen);
            } else {
                if anchors.len() < MAX_ANCHORS_PER_GROUP
                    && let Some(base) = SpirvDeltaBase::build(words)
                {
                    let idx_u16 = u16::try_from(idx).expect("prebaked entry index fits in u16");
                    anchors.push((idx_u16, base));
                }
                encoded[idx] = Some((STANDALONE_BASE_INDEX, standalone));
            }
        }
    }

    encoded
        .into_iter()
        .enumerate()
        .map(|(idx, slot)| {
            slot.unwrap_or_else(|| {
                (
                    STANDALONE_BASE_INDEX,
                    encode_standalone_spirv(&pending[idx].reflected.words),
                )
            })
        })
        .collect()
}

/// Writes byte-plane-transposed & delta-compressed `prebaked_spirv.bin` and `prebaked_spirv.rs`
/// containing a sorted `PREBAKED_SPIRV_INDEX` for `O(log N)` lookup and lazy `KernelSource::Spirv`
/// loading. Emits empty tables on `wasm32`.
fn emit_prebaked_spirv_table(
    out_dir: &str,
    is_wasm: bool,
    embed_cfg: &wgsl_tmpl::build_support::EmbedConfig,
) {
    use std::collections::BTreeSet;

    let shaders_rs_path = format!("{out_dir}/filmic_shaders.rs");
    let contents =
        std::fs::read_to_string(&shaders_rs_path).expect("Failed to read filmic_shaders.rs");
    let shader_bundle_blake3 = compute_shader_bundle_blake3(&contents);
    let disable_embedded = is_wasm
        || std::env::var("FILMIC_DISABLE_EMBEDDED_SPIRV")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

    let mut compressed_blob: Vec<u8> = Vec::new();
    let mut records: Vec<PrebakedRecord> = Vec::new();
    if !disable_embedded {
        let mut seen = BTreeSet::new();
        let mut pending: Vec<PendingPrebaked> = Vec::new();
        let mut sources = collect_precompiled_point_sources(&contents);
        sources.extend(collect_deduplicated_crate_sources(out_dir, embed_cfg));
        for (_label, wgsl_source) in sources {
            let fingerprint = wgsl_tmpl::source_fingerprint(&wgsl_source);
            let digest = *blake3::hash(wgsl_source.as_bytes()).as_bytes();
            if !seen.insert((fingerprint, digest)) {
                continue;
            }
            let Some(reflected) = compile_wgsl_for_prebaked_table(&wgsl_source) else {
                continue;
            };
            pending.push(PendingPrebaked {
                fingerprint,
                digest,
                reflected,
            });
        }
        pending.sort_unstable_by_key(|item| (item.fingerprint, item.digest));
        let encoded_entries = encode_pending_prebaked_entries(&pending);
        for (item, (base_index, comp)) in pending.into_iter().zip(encoded_entries) {
            let byte_offset = u32::try_from(compressed_blob.len())
                .expect("prebaked SPIR-V byte offset fits in u32");
            let compressed_len =
                u32::try_from(comp.len()).expect("prebaked SPIR-V compressed len fits in u32");
            let word_count = u32::try_from(item.reflected.words.len())
                .expect("prebaked SPIR-V word count fits in u32");
            compressed_blob.extend_from_slice(&comp);
            records.push(PrebakedRecord {
                fingerprint: item.fingerprint,
                digest: item.digest,
                byte_offset,
                compressed_len,
                word_count,
                base_index,
                workgroup_size: item.reflected.workgroup_size,
                push_constant_size: item.reflected.push_constant_size,
                bindings: item.reflected.bindings,
            });
        }
    }
    let index_rs = render_prebaked_spirv_index_rs(&records, shader_bundle_blake3);

    write_if_changed(&format!("{out_dir}/prebaked_spirv.bin"), &compressed_blob);
    write_if_changed(&format!("{out_dir}/prebaked_spirv.rs"), index_rs.as_bytes());

    let include_stmt = "    include!(concat!(env!(\"OUT_DIR\"), \"/prebaked_spirv.rs\"));\n";
    if !contents.contains("prebaked_spirv.rs")
        && let Some(last_brace) = contents.rfind("}\n")
    {
        let mut updated = String::with_capacity(contents.len() + include_stmt.len() + 8);
        updated.push_str(&contents[..last_brace]);
        updated.push_str(include_stmt);
        updated.push_str(&contents[last_brace..]);
        std::fs::write(&shaders_rs_path, updated)
            .expect("Failed to inject prebaked_spirv.rs include into filmic_shaders.rs");
    }
}
