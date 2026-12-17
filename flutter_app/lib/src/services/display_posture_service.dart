import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/models/display_posture.dart';

const String _displayPostureChannelName = 'co.dmnk.filmic/display_posture';
const String _methodGetDisplayPosture = 'getDisplayPosture';
const String _methodOnDisplayPostureChanged = 'onDisplayPostureChanged';

const MethodChannel _displayPostureChannel =
    MethodChannel(_displayPostureChannelName);

/// Publishes native iOS 27.1+ dual-screen foldable hinge state & reserved regions
/// (`UIHingeInteraction` / `UIView.reservedRegions`).
///
/// On Android foldables, Flutter's `MediaQueryData.displayFeatures` already
/// streams Jetpack WindowManager `FoldingFeature` geometry directly, so this
/// provider stays cleanly at [DisplayPosture.neutral] and is merged with
/// `MediaQuery` in [watchEffectiveDisplayPosture].
final NotifierProvider<DisplayPostureNotifier, DisplayPosture>
    displayPostureProvider =
    NotifierProvider<DisplayPostureNotifier, DisplayPosture>(
  DisplayPostureNotifier.new,
);

/// Bridges `co.dmnk.filmic/display_posture` on iOS while remaining a zero-cost
/// no-op on Android, Web, Desktop, and widget tests unless overridden.
class DisplayPostureNotifier extends Notifier<DisplayPosture> {
  static bool _isWidgetTestEnvironment() =>
      WidgetsBinding.instance.runtimeType.toString().contains('Test');

  @override
  DisplayPosture build() {
    final shouldAttachNative = !kIsWeb &&
        defaultTargetPlatform == TargetPlatform.iOS &&
        !_isWidgetTestEnvironment();
    if (!shouldAttachNative) {
      return DisplayPosture.neutral;
    }
    var disposed = false;
    _displayPostureChannel.setMethodCallHandler((call) async {
      if (disposed ||
          !ref.mounted ||
          call.method != _methodOnDisplayPostureChanged) {
        return null;
      }
      final args = call.arguments;
      if (args is Map<Object?, Object?>) {
        state = DisplayPosture.fromChannelMap(args);
      }
      return null;
    });
    ref.onDispose(() {
      disposed = true;
      _displayPostureChannel.setMethodCallHandler(null);
    });
    unawaited(_refreshInitialSnapshot(() => disposed));
    return DisplayPosture.neutral;
  }

  Future<void> _refreshInitialSnapshot(bool Function() isDisposed) async {
    try {
      final raw = await _displayPostureChannel
          .invokeMethod<Map<Object?, Object?>>(_methodGetDisplayPosture);
      if (!isDisposed() && ref.mounted && raw != null) {
        state = DisplayPosture.fromChannelMap(raw);
      }
    } on MissingPluginException {
      // Older iOS build or non-iOS harness without the posture plugin.
    } on PlatformException catch (err) {
      debugPrint('display_posture_service: getDisplayPosture failed: $err');
    }
  }
}

/// Watches the merged foldable posture from both native iOS 27.1+ Duo events
/// and Android / Flutter `MediaQuery.displayFeatures`.
DisplayPosture watchEffectiveDisplayPosture(
  BuildContext context,
  WidgetRef ref,
) {
  final nativeOverlay = ref.watch(displayPostureProvider);
  final media = MediaQuery.maybeOf(context);
  return DisplayPosture.fromMediaQuery(
    media,
    nativeOverlay: nativeOverlay,
  );
}

/// Returns `true` when [context] reports a horizontal foldable crease or hinge
/// (`DisplayFeatureType.fold` or `DisplayFeatureType.hinge` with wider-than-tall
/// bounds), explicitly ignoring wide top camera cutouts on flat phones.
bool hasHorizontalFoldHinge(BuildContext context) {
  final features =
      MediaQuery.maybeDisplayFeaturesOf(context) ?? const <ui.DisplayFeature>[];
  return features.any(
    (feature) =>
        (feature.type == ui.DisplayFeatureType.fold ||
            feature.type == ui.DisplayFeatureType.hinge) &&
        feature.bounds.width > feature.bounds.height,
  );
}
