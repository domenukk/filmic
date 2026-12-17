import 'package:flutter/foundation.dart';

/// Immutable model representing an individual keyboard shortcut entry
/// with key bindings and human-readable action description.
@immutable
class ShortcutItem {
  const ShortcutItem({
    required this.keys,
    required this.label,
  });

  /// Key badge sequences (e.g. `['Ctrl+R', '⌘R']` or `['[']`).
  final List<String> keys;

  /// Human-readable description of the shortcut action.
  final String label;

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is ShortcutItem &&
          runtimeType == other.runtimeType &&
          listEquals(keys, other.keys) &&
          label == other.label;

  @override
  int get hashCode => Object.hash(Object.hashAll(keys), label);
}
