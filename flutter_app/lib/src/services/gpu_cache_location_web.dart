/// The web build keeps no persistent GPU cache of its own: the browser owns
/// WebGPU shader caching, so there is nothing to configure.
Future<void> configurePlatformGpuCache() async {}
