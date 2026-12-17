import 'package:flutter/foundation.dart';

bool? debugForceIsolateForTesting;

bool get isNativeRustOffloadSync => true;

Future<T> runNativeRustOffloadImpl<T>(
  T Function() task, {
  bool interactive = true,
}) {
  try {
    return SynchronousFuture<T>(task());
  } on Object catch (err, st) {
    return Future<T>.error(err, st);
  }
}
