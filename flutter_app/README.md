# `flutter_app`

Flutter UI and thin platform shells for Filmic (Android, iOS, macOS, Linux, Windows, and Web). All RAW, color, codec, metadata-scrubbing, and audio time-stretching logic lives in [`filmic_engine`](../core/camera/rust/filmic_engine/README.md).

## Layout

- `lib/src/rust/` — Generated `flutter_rust_bridge` bindings (`python3 ../scripts/generate_frb.py`).
- `lib/src/{services,state,ui}/` — Platform camera/media interop (incl. `web_camera/` WebGPU/WASM), controllers, and views.
- `android/`, `ios/`, `macos/`, `linux/`, `windows/`, `web/` — Host shells and `web/pkg/` WASM bundle.

## Commands

```bash
flutter analyze --no-pub && flutter test --no-pub --concurrency=2
./android/gradlew -p android --no-daemon :app:testDebugUnitTest   # requires JDK 21 in JAVA_HOME
flutter build web --release --no-pub --no-wasm-dry-run            # after building web/pkg/
```
