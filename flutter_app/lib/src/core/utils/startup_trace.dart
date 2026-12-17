import 'package:flutter/foundation.dart';

/// One-shot cold-start milestones (`FilmicStartup: <event> +<ms> ms since main`), written with
/// `debugPrint` so they also reach logcat / the console in release builds.
abstract final class StartupTrace {
  static final Stopwatch _sinceMain = Stopwatch();
  static final Set<String> _logged = <String>{};

  /// Starts the clock; call first thing in `main`.
  static void begin() {
    if (!_sinceMain.isRunning) {
      _sinceMain.start();
    }
  }

  /// Logs [event] the first time it happens in this process.
  static void markOnce(String event) {
    if (!_sinceMain.isRunning || !_logged.add(event)) {
      return;
    }
    debugPrint(
      'FilmicStartup: $event +${_sinceMain.elapsedMilliseconds} ms since main',
    );
  }
}
