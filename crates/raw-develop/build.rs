//! Embeds compiled WGSL RAW development compute shader templates into `OUT_DIR` when the `gpu`
//! feature is enabled, injecting reflected `WORKGROUP_SIZE*` constants and stripping dead target
//! dialect strings (`vulkan_source` on `wasm32`, `webgpu_source` on `android`).

fn main() {
    #[cfg(feature = "gpu")]
    if let Err(err) = wgsl_tmpl::build_support::embed_shader_dir_with_config(
        "src/shaders",
        "raw_develop_shaders",
        wgsl_tmpl::build_support::EmbedConfig::with_precompiled_points(
            wgsl_tmpl::build_support::PrecompiledPointsMode::Always,
        ),
    ) {
        panic!("failed to embed raw-develop WGSL shaders: {err}");
    }
    #[cfg(feature = "gpu")]
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        postprocess_generated_shaders(&format!("{out_dir}/raw_develop_shaders.rs"));
    }
}

#[cfg(feature = "gpu")]
fn postprocess_generated_shaders(path: &str) {
    let Ok(mut contents) = std::fs::read_to_string(path) else {
        return;
    };
    contents = inject_workgroup_constants(&contents);
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_arch == "wasm32" {
        contents = strip_field_string_literals(&contents, "vulkan_source: \"");
    } else if matches!(target_os.as_str(), "linux" | "android") {
        contents = strip_field_string_literals(&contents, "vulkan_source: \"");
        contents = strip_field_string_literals(&contents, "webgpu_source: \"");
        contents = strip_shared_point_literals(&contents);
    }
    if let Err(err) = std::fs::write(path, contents) {
        panic!("raw-develop failed to write {path}: {err}");
    }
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

#[cfg(feature = "gpu")]
fn inject_workgroup_constants(contents: &str) -> String {
    use std::fmt::Write as _;

    if contents.contains("pub const WORKGROUP_SIZE_X: u32") {
        return contents.to_owned();
    }
    let bindings_marker = "        pub mod bindings {\n";
    let mut updated = String::with_capacity(contents.len() + 2048);
    let mut cursor = 0usize;
    while let Some(rel) = contents[cursor..].find(bindings_marker) {
        let bindings_pos = cursor + rel;
        let after_bindings = bindings_pos + bindings_marker.len();
        let next_bindings = contents[after_bindings..]
            .find(bindings_marker)
            .map_or(contents.len(), |r| after_bindings + r);
        let kernel_slice = &contents[after_bindings..next_bindings];
        if let Some([wg_x, wg_y, wg_z]) = extract_workgroup_size_from_slice(kernel_slice) {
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
            .unwrap_or_else(|err| panic!("raw-develop format failed: {err}"));
        } else {
            updated.push_str(&contents[cursor..after_bindings]);
        }
        cursor = after_bindings;
    }
    updated.push_str(&contents[cursor..]);
    updated
}

#[cfg(feature = "gpu")]
fn extract_workgroup_size_from_slice(kernel_slice: &str) -> Option<[u32; 3]> {
    let raw = extract_first_wgsl_literal(kernel_slice)?;
    let wgsl = unescape_basic(&raw);
    let mut consts = std::collections::BTreeMap::<String, u32>::new();
    for line in wgsl.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("const ")
            && let Some((lhs, rhs)) = rest.split_once('=')
        {
            let name = lhs.split(':').next().unwrap_or("").trim();
            let val_str = rhs
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';')
                .trim()
                .trim_end_matches('u');
            if let Ok(val) = val_str.parse::<u32>() {
                consts.insert(name.to_owned(), val);
            }
        }
    }
    let wg_pos = wgsl.find("@workgroup_size(")?;
    let args_start = wg_pos + "@workgroup_size(".len();
    let args_end = wgsl[args_start..].find(')')? + args_start;
    let parts: Vec<u32> = wgsl[args_start..args_end]
        .split(',')
        .filter_map(|tok| {
            let t = tok.trim().trim_end_matches('u');
            t.parse::<u32>().ok().or_else(|| consts.get(t).copied())
        })
        .collect();
    match parts.as_slice() {
        [x] => Some([*x, 1, 1]),
        [x, y] => Some([*x, *y, 1]),
        [x, y, z, ..] => Some([*x, *y, *z]),
        [] => None,
    }
}

#[cfg(feature = "gpu")]
fn extract_first_wgsl_literal(slice: &str) -> Option<String> {
    for prefix in ["vulkan_source: \"", "const PRECOMPILED_SHARED_0: &str = \""] {
        if let Some(pos) = slice.find(prefix) {
            let start = pos + prefix.len();
            if let Some(end) = find_string_literal_end(slice, start) {
                return Some(slice[start..end].to_owned());
            }
        }
    }
    None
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

#[cfg(feature = "gpu")]
fn unescape_basic(escaped: &str) -> String {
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
            Some('"') => out.push('"'),
            Some('\\') | None => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}
