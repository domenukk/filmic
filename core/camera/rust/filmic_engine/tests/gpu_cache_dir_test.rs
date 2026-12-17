//! `S25.1`: one call points every persistent GPU cache at the app's cache directory.
//!
//! The override is process-global, so exactly one test in this binary installs it; the
//! rejection tests fail before anything is installed.

use std::path::Path;

use filmic_engine::{
    api::gpu_cache::configure_gpu_cache_dir, shaders::compile_wgsl_to_spirv,
    vulkan::pipeline::resolve_pipeline_cache_path,
};
use gpu_compute::vulkan::{
    Context,
    pipeline_cache::{PipelineCacheKey, default_pipeline_cache_path},
    spirv_cache,
};
use tempfile::TempDir;

/// Nested below the temp root so the call has to create every missing level.
const GPU_CACHE_RELATIVE_DIR: &str = "app-cache/gpu-compute";
const SPIRV_SUBDIR: &str = "spirv";
const VK_PIPELINE_CACHE_PREFIX: &str = "vk_pipeline_cache_";
const CACHE_ENTRY_EXTENSION: &str = "bin";
const RELATIVE_DIR: &str = "relative-gpu-cache/gpu-compute";
const WHITESPACE_ONLY_DIR: &str = "   ";
const BLOCKING_FILE: &str = "not-a-directory";
const PROBE_DEVICE_ID: u32 = 0x5251;
/// Neither pre-baked nor compiled by any other test, so its SPIR-V entry can only come from
/// this binary's compile.
const PROBE_WGSL: &str = r"
@group(0) @binding(0) var<storage, read_write> values: array<u32>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    values[id.x] = values[id.x] * 2u + 25u;
}
";

fn utf8(path: &Path) -> String {
    path.to_str().expect("temp paths are UTF-8").to_owned()
}

fn cache_entry_count(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("{} must exist: {err}", dir.display()))
        .map(|entry| entry.expect("readable cache entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == CACHE_ENTRY_EXTENSION)
        })
        .count()
}

#[test]
fn configured_dir_holds_every_gpu_cache() {
    let root = TempDir::new().expect("temp dir");
    let dir = root.path().join(GPU_CACHE_RELATIVE_DIR);

    configure_gpu_cache_dir(utf8(&dir)).expect("an absolute, creatable directory is accepted");
    assert!(dir.is_dir(), "the cache directory is created up front");

    let expected_probe_cache = format!(
        "{VK_PIPELINE_CACHE_PREFIX}{PROBE_DEVICE_ID:04x}_{PROBE_DEVICE_ID:04x}.{CACHE_ENTRY_EXTENSION}"
    );
    assert_eq!(
        default_pipeline_cache_path(PROBE_DEVICE_ID, PROBE_DEVICE_ID),
        dir.join(&expected_probe_cache),
        "gpu-compute's Vulkan pipeline cache"
    );
    assert_eq!(
        spirv_cache::cache_dir(),
        dir.join(SPIRV_SUBDIR),
        "gpu-compute's SPIR-V cache"
    );
    let key = PipelineCacheKey::new(
        PROBE_DEVICE_ID,
        PROBE_DEVICE_ID,
        PROBE_DEVICE_ID,
        [0; 16],
        [0; 32],
    );
    assert_eq!(
        resolve_pipeline_cache_path(&key).parent(),
        Some(dir.as_path()),
        "Filmic's raw-Vulkan preview pipeline cache"
    );

    compile_wgsl_to_spirv(PROBE_WGSL).expect("probe kernel compiles");
    assert!(
        cache_entry_count(&dir.join(SPIRV_SUBDIR)) > 0,
        "a runtime WGSL compile persists its SPIR-V under the configured directory"
    );

    match Context::new() {
        Ok(ctx) => {
            drop(ctx);
            assert!(
                cache_entry_count(&dir) > 0,
                "dropping a Vulkan context saves its per-GPU pipeline cache under the configured directory"
            );
        }
        Err(err) => eprintln!("skipping the Vulkan pipeline cache save: no Vulkan device ({err})"),
    }
}

#[test]
fn empty_dir_is_rejected() {
    let empty_err =
        configure_gpu_cache_dir(String::new()).expect_err("empty GPU cache path must be rejected");
    assert!(empty_err.contains("empty"), "{empty_err}");

    let whitespace_err = configure_gpu_cache_dir(WHITESPACE_ONLY_DIR.to_owned())
        .expect_err("whitespace-only GPU cache path must be rejected");
    assert!(whitespace_err.contains("empty"), "{whitespace_err}");
}

#[test]
fn relative_dir_is_rejected() {
    let err = configure_gpu_cache_dir(RELATIVE_DIR.to_owned())
        .expect_err("relative paths would land in the working directory");
    assert!(err.contains(RELATIVE_DIR), "{err}");
    assert!(
        !Path::new(RELATIVE_DIR).exists(),
        "nothing is created for a rejected path"
    );
}

#[test]
fn uncreatable_dir_is_rejected() {
    let root = TempDir::new().expect("temp dir");
    let blocker = root.path().join(BLOCKING_FILE);
    std::fs::write(&blocker, []).expect("blocking file");
    let below_file = blocker.join(SPIRV_SUBDIR);

    let err = configure_gpu_cache_dir(utf8(&below_file))
        .expect_err("a directory below a regular file cannot be created");
    assert!(err.contains(&utf8(&below_file)), "{err}");
}
