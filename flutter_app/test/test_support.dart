import 'dart:async';
import 'dart:io';

import 'package:filmic_flutter/main.dart';
import 'package:filmic_flutter/src/services/filmic_recipe_io_service.dart';
import 'package:filmic_flutter/src/services/hardware_camera_channel.dart';
import 'package:filmic_flutter/src/services/storage_locations_io.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

/// Prefix of the per-test temporary storage root.
const String testStorageRootPrefix = 'filmic_test_storage_';

/// Installs a default mock method call handler for `com.filmic.camera/hardware_camera`
/// so tests on macOS/desktop run hermetically without native camera plugins.
void installDefaultMockCameraChannel() {
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const channel = MethodChannel(HardwareCameraChannelName.methods);
  messenger.setMockMethodCallHandler(channel, (call) async {
    if (call.method == HardwareCameraMethod.probeCapabilities.wire) {
      return <Object?, Object?>{
        HardwareCameraKey.hasCameraHardware: false,
        HardwareCameraKey.fallbackReason:
            'No physical camera hardware connected to device',
      };
    }
    if (call.method == HardwareCameraMethod.startLiveStream.wire) {
      return false;
    }
    if (call.method == HardwareCameraMethod.pollPreviewFrame.wire) {
      return null;
    }
    return true;
  });
  addTearDown(() {
    messenger.setMockMethodCallHandler(channel, null);
  });
}

/// Creates Filmic's real storage layout under a fresh temporary directory
/// that is deleted when the current test ends.
StorageLocations createTestStorageLocations() {
  final root = Directory.systemTemp.createTempSync(testStorageRootPrefix);
  addTearDown(() => root.deleteSync(recursive: true));
  return createStorageLocationsUnder(
    supportDir: joinStoragePath(root.path, 'support'),
    documentsDir: joinStoragePath(root.path, 'documents'),
  );
}

/// Provider override pointing Filmic's storage at [locations].
Override storageOverride(StorageLocations locations) =>
    storageLocationsProvider.overrideWithValue(locations);

/// A container backed by temporary storage (or [locations] when given, e.g.
/// to simulate an app restart on the same storage). Disposed at test end.
ProviderContainer createTestContainer({
  StorageLocations? locations,
  List<Override> extraOverrides = const <Override>[],
  bool installCameraMock = true,
}) {
  if (installCameraMock) {
    installDefaultMockCameraChannel();
  }
  final container = ProviderContainer(
    overrides: <Override>[
      storageOverride(locations ?? createTestStorageLocations()),
      ...extraOverrides,
    ],
  );
  addTearDown(container.dispose);
  return container;
}

/// Explicitly switches the controller to the Calibration Bench, the only
/// source of rendered frames in tests without camera hardware.
Future<void> selectCalibrationBench(ProviderContainer container) => container
    .read(filmicStudioControllerProvider.notifier)
    .selectFeedSourceMode(CameraFeedSourceMode.calibrationBench);

/// Test-only compatibility shim for screenshot precaching and bundle assertions.
extension TestCapturedFrameRecordSummaryX on CapturedFrameRecord {
  DevelopedFrameSummary get developedResult => summary;
}

/// Test-only ungraded preview accessor for screenshot precaching.
extension TestDevelopedFrameSummaryPreviewX on DevelopedFrameSummary {
  Uint8List get ungradedBmpBytes => previewBmpBytes;
}

/// Test-only synchronous bundle field access when backed by native storage.
extension TestFutureOrExportedPhotoBundleX on FutureOr<ExportedPhotoBundle?> {
  ExportedPhotoBundle get _resolved => switch (this) {
        final ExportedPhotoBundle bundle => bundle,
        null => throw StateError('ExportedPhotoBundle was null'),
        final Future<ExportedPhotoBundle?> _ => throw StateError(
            'ExportedPhotoBundle is asynchronous; await exportSelectedCaptureBundle()',
          ),
      };

  String get jpgPath => _resolved.jpgPath;
  String get filmicSidecarPath => _resolved.filmicSidecarPath;
  String? get dngPath => _resolved.dngPath;
}
