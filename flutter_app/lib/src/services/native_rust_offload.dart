import 'package:flutter/foundation.dart';

import 'native_rust_offload_web.dart'
    if (dart.library.io) 'native_rust_offload_io.dart' as impl;

/// Executes a synchronous Rust FRB or file-system computation [task] on a
/// persistent, lazily initialized background Dart [Isolate] on native IO
/// platforms.
///
/// Interactive calls (`interactive: true`, the default — eyedropper sampling,
/// spot-heal source lookup, `.cube` LUT mix scrubbing, spot-metering, AWB, and
/// live AF tracking) run on the low-latency `FilmicAuxRustOffload` lane so they
/// never queue behind multi-second Log video develops, 33³ `.cube` file exports,
/// or 40+ MB DNG share scrubs dispatched with `interactive: false`.
///
/// Always pass a closure constructed by a top-level or `static` helper (never
/// an inline lambda inside an instance or extension method whose Dart VM
/// lexical `Context` is shared with sibling closures capturing `this`).
///
/// Runs synchronously under `FLUTTER_TEST` and on Web (where single-threaded
/// WASM lacks shared-memory Rust `Isolate` access).
Future<T> runNativeRustOffload<T>(
  T Function() task, {
  bool interactive = true,
}) =>
    impl.runNativeRustOffloadImpl<T>(task, interactive: interactive);

/// Returns `true` when [runNativeRustOffload] runs synchronously in-place
/// (during widget/unit tests or on Web).
bool get isNativeRustOffloadSynchronous => impl.isNativeRustOffloadSync;

/// Overrides synchronous test execution so cross-isolate sendability tests can
/// exercise the real background offload isolate lanes under `FLUTTER_TEST=true`.
/// Pass `null` in `addTearDown` to restore default behavior.
@visibleForTesting
set debugForceNativeRustOffloadIsolateForTesting(bool? force) {
  impl.debugForceIsolateForTesting = force;
}
