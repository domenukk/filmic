//! Compiles and embeds `src/shaders/gainmap_iso.tmpl.wgsl` via `wgsl-tmpl` when the `gpu`
//! feature is enabled, stripping dead target dialect strings on `wasm32`, `linux`, and `android`.

fn main() {
    #[cfg(feature = "gpu")]
    if let Err(err) = wgsl_tmpl::build_support::embed_shader_dir("src/shaders", "gainmap_shaders") {
        panic!("Failed to embed and validate gainmap-iso WGSL shaders: {err}");
    }
    #[cfg(feature = "gpu")]
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        strip_dead_dialects(&format!("{out_dir}/gainmap_shaders.rs"));
    }
}

#[cfg(feature = "gpu")]
fn strip_dead_dialects(path: &str) {
    let Ok(mut contents) = std::fs::read_to_string(path) else {
        return;
    };
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| String::new());
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| String::new());
    if target_arch == "wasm32" {
        contents = strip_field_string_literals(&contents, "vulkan_source: \"");
    } else if matches!(target_os.as_str(), "linux" | "android") {
        contents = strip_field_string_literals(&contents, "vulkan_source: \"");
        contents = strip_field_string_literals(&contents, "webgpu_source: \"");
        contents = strip_shared_point_literals(&contents);
    }
    if let Err(err) = std::fs::write(path, contents) {
        panic!("gainmap-iso failed to write {path}: {err}");
    }
}

#[cfg(feature = "gpu")]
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

#[cfg(feature = "gpu")]
fn strip_field_string_literals(contents: &str, field_prefix: &str) -> String {
    let mut out = String::with_capacity(contents.len());
    let mut cursor = 0_usize;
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

#[cfg(feature = "gpu")]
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
