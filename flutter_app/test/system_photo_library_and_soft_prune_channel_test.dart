import 'dart:io';

import 'package:filmic/src/core/constants/storage_constants.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/capture_roll_blobs.dart';
import 'package:filmic/src/services/capture_roll_store.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/services/hardware_camera_linux_v4l2.dart';
import 'package:filmic/src/services/system_photo_library_io.dart';
import 'package:filmic/src/services/web_camera/web_bounded_auto_exposure_tracker.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _controlChannel = MethodChannel(
  HardwareCameraChannelName.control,
);

const double _shutterSpeedS = 1 / 60;
const int _minIsoGuardrail = 100;
const int _maxIsoGuardrail = 800;
const int _zeroLimit = 0;
const double _focal50Mm = 50.0;
const double _defaultSafetyFactor = 1.0;
const double _safetyFactor1_5 = 1.5;
const double _zeroShutterS = 0.0;
const double _fastestShutter1_4000 = 1.0 / 4000.0;
const double _slowestShutter1_30 = 1.0 / 30.0;
const String _linuxDevicePath = '/dev/video0';
const int _exitSuccess = 0;
const int _mockPid = 42;
const int _lowLightV4l2Exp100Us = 667;
const int _lowLightV4l2Iso = 3200;
const int _nanosPer100Us = 100000;
const int _clampedV4l2Exp100Us = 133;
const int _brightSafeV4l2Exp100Us = 40;
const int _brightSafeV4l2Iso = 200;
const int _overManualExpNs = 50000000;
const int _overManualIso = 6400;
const int _raisedMaxIsoGuardrail = 1600;
const double _slowestShutter1_60 = 1.0 / 60.0;
const int _webSensorMinExpNs = 100000;
const int _webSensorMaxExpNs = 500000000;
const int _webSensorMinIso = 50;
const int _webSensorMaxIso = 6400;
const int _webDarkMeteredExpNs = 33333333;
const int _webDarkMeteredIso = 3200;
const int _webClamped1_60ExpNs = 16666667;
const double _webReferenceLumaY = 112.0;
const double _webDarkClampedLumaY = 14.0;
const double _webBorderlineHysteresisLumaY = 120.0;
const double _webBrightDaylightLumaY = 224.0;
const String _webModeContinuous = 'continuous';
const String _webModeManual = 'manual';

const String _phUriA = 'ph://B84E8479-475C-4727-A4A4-B77AA9980897/L0/001';
const String _barePhotoKitIdA = 'B84E8479-475C-4727-A4A4-B77AA9980897/L0/001';
const String _barePhotoKitIdB = 'C12F9910-1234-4321-9999-A00BB11CC22D/L0/002';
const String _phReplacedUri =
    'ph://E9900112-3344-5566-7788-99AABBCCDDEE/L0/003';
const String _exportStem = 'FMC_20261111_181500_001';
const String _frame1Id = 'FRM-0001';
const String _frame2Id = 'FRM-0002';
const String _frame3Id = 'FRM-0003';
const double _croppedFactor = 1.6;
const double _testFocusDistM = 1.2;
const int _synthDngSide = 16;
const int _expectedDeletedPair = 2;
const String _externalDngUri = 'content://media/external/images/media/888';
const List<int> _stubJpegBytes = <int>[0xFF, 0xD8, 0xFF, 0xD9];

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(() {
    LinuxV4l2Camera.resetGuardrailsForTesting();
    messenger.setMockMethodCallHandler(_controlChannel, null);
  });

  _registerPhotoKitDeleteReplaceAndSoftPruneTests(messenger);
  _registerLinuxV4l2GuardrailTests();
  _registerWebBoundedSelfPoisoningTests();
  _registerWebBoundedLumaRecoveryTests();
}

void _registerLinuxV4l2GuardrailTests() {
  group('LinuxV4l2Camera bounded auto-exposure guardrails', () {
    test(
      'handles setAutoExposureLimits with reciprocal shutter keys, clamps V4L2 exposure/ISO, and releases on bright scene',
      () async {
        final v4l2Commands = <String>[];
        var driverExp100Us = _lowLightV4l2Exp100Us;
        var driverIso = _lowLightV4l2Iso;

        final camera = LinuxV4l2Camera(
          _linuxDevicePath,
          processRunner: (executable, arguments, {required timeout}) async {
            final cmd = '$executable ${arguments.join(" ")}';
            v4l2Commands.add(cmd);
            if (arguments.any((a) => a.startsWith('--get-ctrl='))) {
              return ProcessResult(
                _mockPid,
                _exitSuccess,
                'exposure_time_absolute: $driverExp100Us\niso_sensitivity: $driverIso\n',
                '',
              );
            }
            return ProcessResult(_mockPid, _exitSuccess, '', '');
          },
        );

        // 1. Dispatch setAutoExposureLimits directly with typed reciprocal-shutter guardrail keys:
        // 1 / (50mm * 1.5) = 1/75s = 13_333_333 ns (133 in 100µs units), Max ISO 800.
        final applied = await camera.setAutoExposureLimits(
          minExposureTimeNs: _zeroLimit,
          maxExposureTimeNs: _zeroLimit,
          minIso: _minIsoGuardrail,
          maxIso: _maxIsoGuardrail,
          slowestShutterSeconds: _slowestShutter1_30,
          fastestShutterSeconds: _fastestShutter1_4000,
          enforceReciprocalShutter: true,
          reciprocalSafetyFactor: _safetyFactor1_5,
          effectiveFocalLengthMm: _focal50Mm,
        );
        expect(applied, isTrue);
        expect(camera.activeAutoExposureBounds.isActive, isTrue);
        expect(
          camera.activeAutoExposureBounds.effectiveMaxExposure100Us,
          _clampedV4l2Exp100Us,
        );
        expect(
          v4l2Commands.last,
          contains(
            '--set-ctrl=auto_exposure=1,exposure_time_absolute=$_clampedV4l2Exp100Us,iso_sensitivity=$_maxIsoGuardrail',
          ),
        );

        // 2. Bounded guardrail enforcement and manual exposure clamp to active V4L2 guardrails.
        final status = camera.activeAutoExposureBounds.enforceBoundedExposure(
          meteredExposureTimeNs: driverExp100Us * _nanosPer100Us,
          meteredIso: driverIso,
        );
        expect(status.exposure100Us, _clampedV4l2Exp100Us);
        expect(status.iso, _maxIsoGuardrail);
        expect(status.isClamped, isTrue);

        final manualClamped = await camera.setManualExposure(
          exposureTimeNs: _overManualExpNs,
          iso: _overManualIso,
        );
        expect(manualClamped, isTrue);
        expect(
          v4l2Commands.last,
          contains(
            'exposure_time_absolute=$_clampedV4l2Exp100Us,iso_sensitivity=$_maxIsoGuardrail',
          ),
        );

        // 3. Scene brightens inside safe guardrail bounds -> evaluateClampedAeRelease restores auto_exposure=3!
        driverExp100Us = _brightSafeV4l2Exp100Us;
        driverIso = _brightSafeV4l2Iso;
        final released = await camera.setAutoExposureBounds(
          camera.activeAutoExposureBounds,
        );
        expect(released, isTrue);
        expect(v4l2Commands.last, contains('--set-ctrl=auto_exposure=3'));
      },
    );
  });
}

final class _StatefulWebTrackHarness {
  String exposureMode = _webModeContinuous;
  int settingsExposureNs = _webDarkMeteredExpNs;
  int settingsIso = _webDarkMeteredIso;
  int manualApplyCount = 0;
  int restoreContinuousCount = 0;

  static const ExposureTimeRange expRange = ExposureTimeRange(
    minNs: _webSensorMinExpNs,
    maxNs: _webSensorMaxExpNs,
  );
  static const IsoRange isoRange = IsoRange(
    minIso: _webSensorMinIso,
    maxIso: _webSensorMaxIso,
  );

  (int, int) readSettings() => (settingsExposureNs, settingsIso);

  Future<bool> applyManual(int expNs, int iso) async {
    exposureMode = _webModeManual;
    settingsExposureNs = expNs;
    settingsIso = iso;
    manualApplyCount += 1;
    return true;
  }

  Future<bool> restoreContinuous() async {
    exposureMode = _webModeContinuous;
    settingsExposureNs = _webDarkMeteredExpNs;
    settingsIso = _webDarkMeteredIso;
    restoreContinuousCount += 1;
    return true;
  }

  void configureStandardLimits(
    WebBoundedAutoExposureTracker tracker, {
    int maxIso = _maxIsoGuardrail,
  }) => tracker.configureLimits(
    minExposureTimeNs: _zeroLimit,
    maxExposureTimeNs: _zeroLimit,
    minIso: _minIsoGuardrail,
    maxIso: maxIso,
    slowestShutterSeconds: _slowestShutter1_60,
    fastestShutterSeconds: _fastestShutter1_4000,
  );

  Future<bool> reconcile(WebBoundedAutoExposureTracker tracker) =>
      tracker.reconcileTrackLimits(
        expRange: expRange,
        isoRange: isoRange,
        readMeteredTrackExposure: readSettings,
        applyManualExposure: applyManual,
        restoreContinuousExposure: restoreContinuous,
      );

  Future<bool> sampleLuma(
    WebBoundedAutoExposureTracker tracker,
    double lumaY,
  ) => tracker.onPreviewLumaSampled(
    meanLumaY: lumaY,
    expRange: expRange,
    isoRange: isoRange,
    readMeteredTrackExposure: readSettings,
    applyManualExposure: applyManual,
    restoreContinuousExposure: restoreContinuous,
  );
}

void _registerWebBoundedSelfPoisoningTests() {
  group('WebBoundedAutoExposureTracker self-poisoning prevention', () {
    test(
      're-applying setAutoExposureLimits on landscape flip or Max ISO change does not self-poison from manual track settings',
      () async {
        final track = _StatefulWebTrackHarness();
        final tracker = WebBoundedAutoExposureTracker();
        track.configureStandardLimits(tracker);
        expect(await track.reconcile(tracker), isTrue);
        expect(tracker.isBoundedActive, isTrue);
        expect(track.exposureMode, _webModeManual);
        expect(track.settingsExposureNs, _webClamped1_60ExpNs);
        expect(track.settingsIso, _maxIsoGuardrail);
        expect(track.restoreContinuousCount, _zeroLimit);

        // Re-invoking setAutoExposureLimits with identical limits (sideways orientation sync)
        // must NOT read the clamped manual settings (1/60s, ISO 800) and release to continuous!
        track.configureStandardLimits(tracker);
        expect(await track.reconcile(tracker), isTrue);
        expect(tracker.isBoundedActive, isTrue);
        expect(track.exposureMode, _webModeManual);
        expect(track.settingsIso, _maxIsoGuardrail);
        expect(track.restoreContinuousCount, _zeroLimit);

        // Raising Max ISO from 800 -> 1600 while scene requires ISO 3200 must re-clamp to ISO 1600!
        track.configureStandardLimits(tracker, maxIso: _raisedMaxIsoGuardrail);
        expect(await track.reconcile(tracker), isTrue);
        expect(tracker.isBoundedActive, isTrue);
        expect(track.exposureMode, _webModeManual);
        expect(track.settingsExposureNs, _webClamped1_60ExpNs);
        expect(track.settingsIso, _raisedMaxIsoGuardrail);
        expect(track.restoreContinuousCount, _zeroLimit);
      },
    );
  });
}

void _registerWebBoundedLumaRecoveryTests() {
  group('WebBoundedAutoExposureTracker continuous luma recovery', () {
    test(
      'preview luma re-metering keeps dark and 12%-hysteresis scenes clamped and releases to continuous on bright scene',
      () async {
        final track = _StatefulWebTrackHarness();
        final tracker = WebBoundedAutoExposureTracker(
          initialReferenceLumaY: _webReferenceLumaY,
        );
        track.configureStandardLimits(tracker);
        expect(await track.reconcile(tracker), isTrue);
        expect(tracker.isBoundedActive, isTrue);

        expect(await track.sampleLuma(tracker, _webDarkClampedLumaY), isFalse);
        expect(tracker.isBoundedActive, isTrue);
        expect(track.exposureMode, _webModeManual);
        expect(track.restoreContinuousCount, _zeroLimit);

        expect(
          await track.sampleLuma(tracker, _webBorderlineHysteresisLumaY),
          isTrue,
        );
        expect(tracker.isBoundedActive, isTrue);
        expect(track.exposureMode, _webModeManual);
        expect(track.restoreContinuousCount, _zeroLimit);

        expect(
          await track.sampleLuma(tracker, _webBrightDaylightLumaY),
          isTrue,
        );
        expect(tracker.isBoundedActive, isFalse);
        expect(track.exposureMode, _webModeContinuous);
        expect(track.restoreContinuousCount, 1);
      },
    );
  });
}

final class _ZeroRamTrackingBlobs implements CaptureRollBlobs {
  _ZeroRamTrackingBlobs(this._inner);
  final CaptureRollBlobs _inner;
  final List<String> readKeys = <String>[];
  final List<String> writtenKeys = <String>[];

  void reset() {
    readKeys.clear();
    writtenKeys.clear();
  }

  @override
  Future<Uint8List?> read(String key) {
    readKeys.add(key);
    return _inner.read(key);
  }

  @override
  Future<bool> exists(String key) => _inner.exists(key);
  @override
  Future<void> write(String key, Uint8List b) {
    writtenKeys.add(key);
    return _inner.write(key, b);
  }

  @override
  Future<void> move(String f, String t) => _inner.move(f, t);
  @override
  Future<void> delete(String key) => _inner.delete(key);
  @override
  String describe(String key) => _inner.describe(key);
  @override
  Future<Set<String>> topLevelNames() => _inner.topLevelNames();
}

void _registerPhotoKitDeleteReplaceAndSoftPruneTests(
  TestDefaultBinaryMessenger messenger,
) {
  group('S38.2 PhotoKit deletion, replaceJpegUri, protectedDir & soft-prune', () {
    test(
      'routes ph:// and bare PhotoKit IDs on iOS/macOS, flags declined delete, sends replaceJpegUri, and guards protectedDirectoryPrefix',
      () async {
        final calls = <MethodCall>[];
        var mockDeleted = _expectedDeletedPair;
        messenger.setMockMethodCallHandler(_controlChannel, (call) async {
          calls.add(call);
          return call.method == HardwareCameraMethod.saveToSystemLibrary.wire
              ? <String, Object?>{
                  HardwareCameraKey.saved: true,
                  HardwareCameraKey.savedJpegUri: _phReplacedUri,
                  HardwareCameraKey.savedPhotosUri: _phReplacedUri,
                }
              : <String, Object?>{HardwareCameraKey.deletedCount: mockDeleted};
        });

        final tempRoot = Directory.systemTemp.createTempSync('filmic_s38_2_');
        addTearDown(() => tempRoot.deleteSync(recursive: true));
        final rollDir = Directory('${tempRoot.path}/roll')..createSync();
        final exportDir = Directory('${tempRoot.path}/exports')..createSync();
        final rollFile = File('${rollDir.path}/$_frame1Id/developed.jpg')
          ..parent.createSync(recursive: true)
          ..writeAsBytesSync(_stubJpegBytes);
        final exportFile = File('${exportDir.path}/$_exportStem.jpg')
          ..writeAsBytesSync(_stubJpegBytes);

        for (final platform in const <HostCameraPlatform>[
          HostCameraPlatform.ios,
          HostCameraPlatform.macos,
        ]) {
          calls.clear();
          final lib = SystemPhotoLibraryService(
            platformOverride: platform,
            controlChannelOverride: _controlChannel,
          );
          final saved = await lib.saveCapture(
            basename: _exportStem,
            jpegBytes: Uint8List.fromList(_stubJpegBytes),
            replaceJpegUri: _phUriA,
          );
          expect(saved.savedPhotosLocation, _phReplacedUri);
          final saveArgs = calls.single.arguments as Map<Object?, Object?>;
          expect(saveArgs[HardwareCameraArg.replaceJpegUri], _phUriA);

          calls.clear();
          mockDeleted = _expectedDeletedPair;
          final ok = await lib.deleteExportedCaptureDetailed(
            basename: _zeroShutterS.toString(),
            savedUris: <String>[
              _phUriA,
              _barePhotoKitIdA,
              _barePhotoKitIdB,
              rollFile.path,
              Uri.file(rollFile.path).toString(),
              if (platform == HostCameraPlatform.ios) exportFile.path,
            ],
            protectedDirectoryPrefix: rollDir.path,
          );
          expect(rollFile.existsSync(), isTrue);
          expect(exportFile.existsSync(), isFalse);
          expect(ok.hadUnresolvedNativeUris, isFalse);
          expect(
            (calls.single.arguments
                as Map<Object?, Object?>)[HardwareCameraArg.uris],
            equals(<String>[_phUriA, _barePhotoKitIdB]),
          );

          mockDeleted = _zeroLimit;
          final declined = await lib.deleteExportedCaptureDetailed(
            basename: _zeroShutterS.toString(),
            savedUris: const <String>[_phUriA],
          );
          expect(declined.deletedCount, _zeroLimit);
          expect(declined.hadUnresolvedNativeUris, isTrue);
        }
      },
    );

    test(
      'softPruneFrameNegatives, restore, purge, savedDngLibraryUri retention & cold-boot sweep run zero-RAM',
      () async {
        final tracker = _ZeroRamTrackingBlobs(
          openCaptureRollBlobs(createTestStorageLocations()),
        );
        const bridge = FilmicBridgeService();
        final store = CaptureRollStore(blobs: tracker, bridge: bridge);
        final preset = bridge.presetForStock(FilmStockId.chrome64);
        final dev = bridge.developBayerRaw(
          rawBytes: Uint8List(_synthDngSide * _synthDngSide * 2),
          width: _synthDngSide,
          height: _synthDngSide,
          recipe: preset.recipe,
          stockId: preset.id,
          includeDng: true,
        );
        final meta = bridge.inspectDngMetadata(dev.dngBytes!);
        CapturedFrameRecord makeRec(String id) => CapturedFrameRecord(
          id: id,
          timestampIso: id,
          captureMode: CaptureMode.singleRawDng,
          stockPreset: preset,
          recipeSnapshot: preset.recipe,
          developed: DevelopedFrameSummary.of(dev),
          shutterSpeedS: _shutterSpeedS,
          focusDistanceM: _testFocusDistM,
          lensFocalMm: _focal50Mm,
          cropFactor: _croppedFactor,
          showFullNegative: true,
          rawMetadata: meta,
          savedDngLibraryUri: _externalDngUri,
        );
        final frames = <CapturedFrameRecord>[
          makeRec(_frame1Id),
          makeRec(_frame2Id),
          makeRec(_frame3Id),
        ];
        for (final r in frames) {
          await store.persist(r, dev);
        }

        tracker.reset();
        final pruned = await store.softPruneFrameNegatives(frames);
        expect(pruned.reclaimedBytes, dev.dngBytes!.length * frames.length);
        expect(
          pruned.prunedRecords.every(
            (r) =>
                !r.developed.hasNegative &&
                r.savedDngLibraryUri == _externalDngUri &&
                r.cropFactor == _defaultSafetyFactor &&
                !r.showFullNegative,
          ),
          isTrue,
        );
        expect(
          tracker.readKeys.any(
            (k) => k.endsWith(StorageConstants.rollNegativeFileName),
          ),
          isFalse,
        );
        expect(
          tracker.writtenKeys.where(
            (k) => k == StorageConstants.rollIndexFileName,
          ),
          hasLength(1),
        );

        tracker.reset();
        final restored = await store.restorePrunedFrameNegatives(
          <CapturedFrameRecord>[frames.first],
        );
        expect(restored.single.developed.hasNegative, isTrue);
        expect(restored.single.cropFactor, _croppedFactor);
        expect(restored.single.showFullNegative, isTrue);
        expect(restored.single.rawMetadata, isNotNull);
        expect(
          tracker.readKeys.any(
            (k) => k.endsWith(StorageConstants.rollPrunedNegativeFileName),
          ),
          isFalse,
        );

        await store.purgePrunedFrameNegatives(<String>[_frame3Id]);
        const p2Key =
            '$_frame2Id/${StorageConstants.rollPrunedNegativeFileName}';
        const p3Key =
            '$_frame3Id/${StorageConstants.rollPrunedNegativeFileName}';
        expect(await tracker.exists(p3Key), isFalse);
        expect(await tracker.exists(p2Key), isTrue);

        final cold = await CaptureRollStore(
          blobs: tracker,
          bridge: bridge,
        ).load();
        expect(
          cold.frames.firstWhere((f) => f.id == _frame2Id).savedDngLibraryUri,
          _externalDngUri,
        );
        expect(await tracker.exists(p2Key), isFalse);
        expect(
          await tracker.exists(
            '$_frame1Id/${StorageConstants.rollNegativeFileName}',
          ),
          isTrue,
        );
      },
    );
  });
}
