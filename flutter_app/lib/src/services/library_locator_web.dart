import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

/// Web/WASM external library resolver for `flutter_rust_bridge`.
///
/// Returns `null` on Web so `RustLib.init()` loads the compiled WASM module from
/// the standard web asset bundle.
ExternalLibrary? resolveNativeExternalLibrary() => null;
