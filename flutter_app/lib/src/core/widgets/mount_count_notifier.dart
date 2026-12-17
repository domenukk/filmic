import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';

/// Frame-safe mount counter that exposes live mounted panel counts via
/// [ValueListenable] without ever firing listener `setState()` calls while the
/// Flutter widget tree is locked in `initState`, `didUpdateWidget`, or `dispose`.
final class MountCountNotifier extends ChangeNotifier
    implements ValueListenable<int> {
  int _liveCount = 0;
  int _notifiedCount = 0;
  bool _flushScheduled = false;

  @override
  int get value => _liveCount;

  /// Increments the active mounted count and schedules a frame-safe notification.
  void increment() => _setCount(_liveCount + 1);

  /// Decrements the active mounted count (clamped to `0`) and notifies safely.
  void decrement() => _setCount(_liveCount > 0 ? _liveCount - 1 : 0);

  void _setCount(int next) {
    if (next == _liveCount) {
      return;
    }
    _liveCount = next;
    final phase = SchedulerBinding.instance.schedulerPhase;
    if (phase == SchedulerPhase.idle ||
        phase == SchedulerPhase.postFrameCallbacks) {
      _notifiedCount = _liveCount;
      notifyListeners();
      return;
    }
    if (_flushScheduled) {
      return;
    }
    _flushScheduled = true;
    SchedulerBinding.instance.addPostFrameCallback((_) {
      _flushScheduled = false;
      if (_liveCount != _notifiedCount) {
        _notifiedCount = _liveCount;
        notifyListeners();
      }
    });
  }
}
