import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:url_launcher/url_launcher.dart';

/// Opens the system settings page where the user can grant Filmic a denied
/// permission (iOS only re-prompts from Settings once access was refused).
abstract final class SystemSettingsLauncher {
  /// `UIApplication.openSettingsURLString`: Filmic's own page in iOS Settings.
  static const String _iosAppSettingsUrl = 'app-settings:';

  /// System Settings > Privacy & Security > Camera on macOS.
  static const String _macosCameraPrivacyUrl =
      'x-apple.systempreferences:com.apple.preference.security?Privacy_Camera';

  /// System Settings > Privacy & Security > Location Services on macOS.
  static const String _macosLocationPrivacyUrl =
      'x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices';

  /// Settings page for camera access on [platform], or `null` where the OS has
  /// no deep link (Android re-requests the permission on Retry instead).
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

  static Uri? get _currentCameraUri => cameraPermissionSettingsUri(
        platform: defaultTargetPlatform,
        isWeb: kIsWeb,
      );

  static Uri? get _currentLocationUri => locationPermissionSettingsUri(
        platform: defaultTargetPlatform,
        isWeb: kIsWeb,
      );

  /// Whether [openCameraPermissionSettings] can open anything on this platform.
  static bool get canOpenCameraPermissionSettings => _currentCameraUri != null;

  /// Whether [openLocationPermissionSettings] can open anything on this platform.
  static bool get canOpenLocationPermissionSettings =>
      _currentLocationUri != null;

  /// Opens the camera permission page; logs (never throws) when the OS refuses.
  static Future<void> openCameraPermissionSettings() =>
      _openSettingsUri(_currentCameraUri);

  /// Opens the location permission page; logs (never throws) when the OS refuses.
  static Future<void> openLocationPermissionSettings() =>
      _openSettingsUri(_currentLocationUri);

  static Future<void> _openSettingsUri(Uri? uri) async {
    if (uri == null) {
      return;
    }
    try {
      final opened = await launchUrl(uri);
      if (!opened) {
        debugPrint('SystemSettingsLauncher: the OS declined to open $uri');
      }
    } on PlatformException catch (err, st) {
      debugPrint('SystemSettingsLauncher: opening $uri failed: $err\n$st');
    }
  }
}
