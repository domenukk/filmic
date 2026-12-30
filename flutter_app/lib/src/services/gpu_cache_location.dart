import 'gpu_cache_location_io.dart'
    if (dart.library.js_interop) 'gpu_cache_location_web.dart'
    as platform;

/// Points the engine's persistent GPU caches (compiled shaders and Vulkan
/// pipeline caches) at the app's cache directory.
///
/// Sandboxed Android and iOS apps cannot write the engine's default cache
/// location, so without this every launch recompiles every GPU kernel. Call
/// once after the Rust bridge is initialized and before the first frame
/// reaches the GPU. A failure only costs warm caches, so it is logged instead
/// of blocking startup.
Future<void> configurePersistentGpuCache() =>
    platform.configurePlatformGpuCache();
