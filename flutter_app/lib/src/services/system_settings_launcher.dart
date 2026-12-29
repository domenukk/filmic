import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:url_launcher/url_launcher.dart';

import 'hardware_camera_channel.dart';

/// Opens the system settings page where the user can grant Filmic a denied
/// permission (via URL on iOS/macOS, or via the native `openAppSettings`
/// platform method on Android).
abstract final class SystemSettingsLauncher {
  static const MethodChannel _androidSettingsChannel =
      MethodChannel(HardwareCameraChannelName.methods);
  /// `UIApplication.openSettingsURLString`: Filmic's own page in iOS Settings.
  static const String _iosAppSettingsUrl = 'app-settings:';

  /// System Settings > Privacy & Security > Camera on macOS.
  static const String _macosCameraPrivacyUrl =
      'x-apple.systempreferences:com.apple.preference.security?Privacy_Camera';

  /// System Settings > Privacy & Security > Location Services on macOS.
  static const String _macosLocationPrivacyUrl =
      'x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices';

  /// Settings page URI for camera access on [platform], or `null` where the OS
  /// has no URI deep link (Android uses the `openAppSettings` platform channel).
  static Uri? cameraPermissionSettingsUri({
    required TargetPlatform platform,
    required bool isWeb,
  }) =>
      _privacySettingsUri(
        platform: platform,
        isWeb: isWeb,
        macosPrivacyUrl: _macosCameraPrivacyUrl,
      );

  /// Settings page for location access on [platform], or `null` where the OS
  /// has no deep link.
  static Uri? locationPermissionSettingsUri({
    required TargetPlatform platform,
    required bool isWeb,
  }) =>
      _privacySettingsUri(
        platform: platform,
        isWeb: isWeb,
        macosPrivacyUrl: _macosLocationPrivacyUrl,
      );

  static Uri? _privacySettingsUri({
    required TargetPlatform platform,
    required bool isWeb,
    required String macosPrivacyUrl,
  }) {
    if (isWeb) {
      return null;
    }
    return switch (platform) {
      TargetPlatform.iOS => Uri.parse(_iosAppSettingsUrl),
      TargetPlatform.macOS => Uri.parse(macosPrivacyUrl),
      TargetPlatform.android ||
      TargetPlatform.fuchsia ||
      TargetPlatform.linux ||
      TargetPlatform.windows =>
        null,
    };
  }

  static bool get _isAndroidNative =>
      !kIsWeb && defaultTargetPlatform == TargetPlatform.android;

  static Uri? get _currentCameraUri => cameraPermissionSettingsUri(
        platform: defaultTargetPlatform,
        isWeb: kIsWeb,
      );

  static Uri? get _currentLocationUri => locationPermissionSettingsUri(
        platform: defaultTargetPlatform,
        isWeb: kIsWeb,
      );

  /// Whether [openCameraPermissionSettings] can open anything on this platform.
  static bool get canOpenCameraPermissionSettings =>
      _isAndroidNative || _currentCameraUri != null;

  /// Whether [openLocationPermissionSettings] can open anything on this platform.
  static bool get canOpenLocationPermissionSettings =>
      _isAndroidNative || _currentLocationUri != null;

  /// Opens the camera permission page; returns `false` (never throws) when the
  /// OS refuses or the plugin is unavailable.
  static Future<bool> openCameraPermissionSettings() =>
      _openSettings(_currentCameraUri);

  /// Opens the location permission page; returns `false` (never throws) when
  /// the OS refuses or the plugin is unavailable.
  static Future<bool> openLocationPermissionSettings() =>
      _openSettings(_currentLocationUri);

  static Future<bool> _openSettings(Uri? uri) async {
    if (_isAndroidNative) {
      try {
        final opened = await _androidSettingsChannel.invokeMethod<bool>(
          HardwareCameraMethod.openAppSettings.wire,
        );
        return opened ?? false;
      } on MissingPluginException catch (err, st) {
        debugPrint(
          'SystemSettingsLauncher: openAppSettings missing plugin: $err\n$st',
        );
        return false;
      } on PlatformException catch (err, st) {
        debugPrint(
          'SystemSettingsLauncher: openAppSettings failed: $err\n$st',
        );
        return false;
      }
    }
    return _openSettingsUri(uri);
  }

  static Future<bool> _openSettingsUri(Uri? uri) async {
    if (uri == null) {
      return false;
    }
    try {
      final opened = await launchUrl(uri);
      if (!opened) {
        debugPrint('SystemSettingsLauncher: the OS declined to open $uri');
      }
      return opened;
    } on MissingPluginException catch (err, st) {
      debugPrint(
        'SystemSettingsLauncher: opening $uri missing plugin: $err\n$st',
      );
      return false;
    } on PlatformException catch (err, st) {
      debugPrint('SystemSettingsLauncher: opening $uri failed: $err\n$st');
      return false;
    }
  }
}
