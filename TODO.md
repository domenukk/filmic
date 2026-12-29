# Roadmap

Open engineering items tracked for releases after `v1.0.0`:

- [ ] **Store Release Signing**: Configure production Android signing (`flutter_app/android/key.properties` for signed `.aab` builds via `just release-artifacts --aab`) and iOS App Store / TestFlight signing (`flutter_app/ios/Flutter/Signing.local.xcconfig`).
- [ ] **Zero-Copy Metal `FlutterTexture` Viewfinder (iOS & macOS)**: Render the live GPU viewfinder pipeline straight into a shared `CVPixelBuffer` / `MTLTexture` to match the Android `AHardwareBuffer` path.
- [ ] **Upstream Major Dependency Alignments**:
  - Upgrade `wgpu` and `naga` from `30.x` to `31.x` once `gpu-compute` publishes a `31.x` release.
  - Add an upstream `gpu-compute` runtime-`naga`-free Vulkan feature to further reduce `libfilmic_engine.so` binary size.
  - Upgrade `moxcms` from `0.8.x` to `0.9.x` once `image` updates its `moxcms` requirement so only a single version ships in WASM and mobile builds.
  - Re-enable `jixel::encode_fast_lossless` for embedded-ICC multi-group images once upstream fixes the ICC `BitWriter` headroom allocation.
- [ ] **Android App Links Verification**: Host `https://dmnk.co/.well-known/assetlinks.json` (HTTP 200, no redirects) with the Play App Signing SHA-256 certificate fingerprint and re-enable `android:autoVerify="true"` on the `https://dmnk.co/filmic/app` intent filter in `flutter_app/android/app/src/main/AndroidManifest.xml`.
- [ ] **Google Play Console Submission**: Complete the store listing, Data Safety declaration (referencing `https://dmnk.co/filmic/privacy.html`), and foreground service (`mediaProcessing`) demonstration video for review.
