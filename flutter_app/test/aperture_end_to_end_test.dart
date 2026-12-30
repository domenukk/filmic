import 'dart:convert';
import 'dart:typed_data';

import 'package:filmic/src/core/constants/app_constants.dart';
import 'package:filmic/src/core/models/camera_enums.dart';
import 'package:filmic/src/core/models/camera_state.dart';
import 'package:filmic/src/core/utils/dial_readout_format.dart';
import 'package:filmic/src/core/utils/fmc_exif_parser.dart';
import 'package:filmic/src/features/darkroom/darkroom_action_pill.dart';
import 'package:filmic/src/features/darkroom/raw_metadata_inspector.dart';
import 'package:filmic/src/features/viewfinder/top_telemetry_plate.dart';
import 'package:filmic/src/rust/capture/lens.dart';
import 'package:filmic/src/rust/presets.dart';
import 'package:filmic/src/services/cross_platform_camera_service.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:filmic/src/services/hardware_camera_channel.dart';
import 'package:filmic/src/state/filmic_controller.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _cameraChannel = MethodChannel(
  HardwareCameraChannelName.methods,
);

/// Builds a valid JPEG carrying a Little-Endian TIFF/EXIF `APP1` segment with
/// `Make`, `Model`, `FNumber`, `ISOSpeedRatings`, `ExposureTime`,
/// `FocalLengthIn35mmFilm`, `DateTimeOriginal`, and `OffsetTimeOriginal`.
Uint8List _injectExifApp1IntoJpeg({
  required Uint8List baseJpeg,
  required String make,
  required String model,
  required int fNumberNum,
  required int fNumberDen,
  required int iso,
  required int expNum,
  required int expDen,
  required int focal35mm,
  required String dateTimeOriginal,
  required String offsetTimeOriginal,
}) {
  final writer = _LittleEndianTiffBuilder();
  final makeBytes = _asciiNullTerminated(make);
  final modelBytes = _asciiNullTerminated(model);
  final dtBytes = _asciiNullTerminated(dateTimeOriginal);
  final tzBytes = _asciiNullTerminated(offsetTimeOriginal);

  // Layout:
  // 0..8: TIFF header ('II', 42, offset=8)
  // 8..8 + 2 + 3*12 + 4 = 50: IFD0 (Make, Model, ExifIFDPointer)
  // 50..50 + 2 + 6*12 + 4 = 128: ExifIFD (ExposureTime, FNumber, ISO, DateTimeOriginal, OffsetTimeOriginal, Focal35mm)
  // 128..: out-of-line data payloads
  const ifd0Offset = 8;
  const ifd0Entries = 3;
  const exifIfdOffset = ifd0Offset + 2 + ifd0Entries * 12 + 4;
  const exifEntries = 6;
  var dataCursor = exifIfdOffset + 2 + exifEntries * 12 + 4;

  final makeOff = writer.reserveOutOfLine(makeBytes, dataCursor);
  dataCursor = makeOff.$2;
  final modelOff = writer.reserveOutOfLine(modelBytes, dataCursor);
  dataCursor = modelOff.$2;
  final expOff = writer.reserveRational(expNum, expDen, dataCursor);
  dataCursor = expOff.$2;
  final fNumOff = writer.reserveRational(fNumberNum, fNumberDen, dataCursor);
  dataCursor = fNumOff.$2;
  final dtOff = writer.reserveOutOfLine(dtBytes, dataCursor);
  dataCursor = dtOff.$2;
  final tzOff = writer.reserveOutOfLine(tzBytes, dataCursor);
  dataCursor = tzOff.$2;

  final tiff = ByteData(dataCursor);
  tiff.setUint8(0, 0x49);
  tiff.setUint8(1, 0x49);
  tiff.setUint16(2, 0x002A, Endian.little);
  tiff.setUint32(4, ifd0Offset, Endian.little);

  // IFD0
  tiff.setUint16(ifd0Offset, ifd0Entries, Endian.little);
  var p = ifd0Offset + 2;
  p = _writeIfdEntry(
    tiff,
    p,
    0x010F,
    2,
    makeBytes.length,
    makeOff.$1,
    makeBytes,
  );
  p = _writeIfdEntry(
    tiff,
    p,
    0x0110,
    2,
    modelBytes.length,
    modelOff.$1,
    modelBytes,
  );
  p = _writeIfdScalar(tiff, p, 0x8769, 4, 1, exifIfdOffset);
  tiff.setUint32(p, 0, Endian.little);

  // ExifIFD
  tiff.setUint16(exifIfdOffset, exifEntries, Endian.little);
  p = exifIfdOffset + 2;
  p = _writeIfdScalar(tiff, p, 0x829A, 5, 1, expOff.$1);
  p = _writeIfdScalar(tiff, p, 0x829D, 5, 1, fNumOff.$1);
  p = _writeIfdShort(tiff, p, 0x8827, iso);
  p = _writeIfdEntry(tiff, p, 0x9003, 2, dtBytes.length, dtOff.$1, dtBytes);
  p = _writeIfdEntry(tiff, p, 0x9011, 2, tzBytes.length, tzOff.$1, tzBytes);
  p = _writeIfdShort(tiff, p, 0xA405, focal35mm);
  tiff.setUint32(p, 0, Endian.little);

  writer.writeAllPayloads(tiff);
  final tiffBytes = tiff.buffer.asUint8List();

  // Strip any existing APP1 Exif from baseJpeg and insert our APP1 right after SOI (0xFF 0xD8):
  const exifHeader = <int>[0x45, 0x78, 0x69, 0x66, 0x00, 0x00];
  final app1Len = 2 + exifHeader.length + tiffBytes.length;
  final out = BytesBuilder(copy: false)
    ..add(const <int>[0xFF, 0xD8, 0xFF, 0xE1])
    ..add(<int>[(app1Len >> 8) & 0xFF, app1Len & 0xFF])
    ..add(exifHeader)
    ..add(tiffBytes);

  var pos = 2;
  while (pos + 4 <= baseJpeg.length && baseJpeg[pos] == 0xFF) {
    final marker = baseJpeg[pos + 1];
    if (marker == 0xDA) break;
    final segLen = (baseJpeg[pos + 2] << 8) | baseJpeg[pos + 3];
    final isExifApp1 =
        marker == 0xE1 &&
        segLen >= 8 &&
        baseJpeg[pos + 4] == 0x45 &&
        baseJpeg[pos + 5] == 0x78;
    if (!isExifApp1) {
      out.add(Uint8List.sublistView(baseJpeg, pos, pos + 2 + segLen));
    }
    pos += 2 + segLen;
  }
  out.add(Uint8List.sublistView(baseJpeg, pos));
  return out.toBytes();
}

Uint8List _asciiNullTerminated(String text) =>
    Uint8List.fromList(<int>[...utf8.encode(text), 0]);

int _writeIfdEntry(
  ByteData tiff,
  int pos,
  int tag,
  int type,
  int count,
  int offset,
  Uint8List raw,
) {
  tiff.setUint16(pos, tag, Endian.little);
  tiff.setUint16(pos + 2, type, Endian.little);
  tiff.setUint32(pos + 4, count, Endian.little);
  if (count <= 4) {
    for (var i = 0; i < count; i++) {
      tiff.setUint8(pos + 8 + i, raw[i]);
    }
  } else {
    tiff.setUint32(pos + 8, offset, Endian.little);
  }
  return pos + 12;
}

int _writeIfdScalar(
  ByteData tiff,
  int pos,
  int tag,
  int type,
  int count,
  int value,
) {
  tiff.setUint16(pos, tag, Endian.little);
  tiff.setUint16(pos + 2, type, Endian.little);
  tiff.setUint32(pos + 4, count, Endian.little);
  tiff.setUint32(pos + 8, value, Endian.little);
  return pos + 12;
}

int _writeIfdShort(ByteData tiff, int pos, int tag, int value) {
  tiff.setUint16(pos, tag, Endian.little);
  tiff.setUint16(pos + 2, 3, Endian.little);
  tiff.setUint32(pos + 4, 1, Endian.little);
  tiff.setUint16(pos + 8, value, Endian.little);
  tiff.setUint16(pos + 10, 0, Endian.little);
  return pos + 12;
}

final class _LittleEndianTiffBuilder {
  final List<void Function(ByteData)> _writers = <void Function(ByteData)>[];

  (int, int) reserveOutOfLine(Uint8List bytes, int cursor) {
    if (bytes.length <= 4) {
      return (0, cursor);
    }
    final start = cursor;
    _writers.add((bd) {
      for (var i = 0; i < bytes.length; i++) {
        bd.setUint8(start + i, bytes[i]);
      }
    });
    final next = start + bytes.length + (bytes.length.isOdd ? 1 : 0);
    return (start, next);
  }

  (int, int) reserveRational(int num, int den, int cursor) {
    final start = cursor;
    _writers.add((bd) {
      bd.setUint32(start, num, Endian.little);
      bd.setUint32(start + 4, den, Endian.little);
    });
    return (start, start + 8);
  }

  void writeAllPayloads(ByteData bd) {
    for (final write in _writers) {
      write(bd);
    }
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  setUp(() {
    installDefaultMockCameraChannel();
  });

  group('Part 3: End-to-End Aperture Accuracy, Display, Import EXIF & DoF SSOT', () {
    test(
      'B10: FmcExposureFormat & DialReadoutFormat format exact hundredths without rounding 1.68 to 1.7',
      () {
        expect(FmcExposureFormat.formatAperture(1.68), equals('ƒ/1.68'));
        expect(FmcExposureFormat.formatAperture(1.05), equals('ƒ/1.05'));
        expect(FmcExposureFormat.formatAperture(2.80), equals('ƒ/2.8'));
        expect(FmcExposureFormat.formatAperture(2.00), equals('ƒ/2.0'));
        expect(FmcExposureFormat.formatAperture(1.80), equals('ƒ/1.8'));
        expect(DialReadoutFormat.aperture(1.68), equals('ƒ/1.68'));
        expect(FmcExposureFormat.tryFormatAperture(null), isNull);
        expect(FmcExposureFormat.tryFormatAperture(0.0), isNull);
        expect(FmcExposureFormat.tryFormatAperture(double.nan), isNull);
      },
    );

    testWidgets(
      'B1 & B10: Calibration Bench defaults to ƒ/1.8, and TopTelemetryPlate displays fixed lens aperture (supportsVariableAperture == false)',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final benchState = container.read(filmicStudioControllerProvider);
        expect(
          benchState.activeLensApertureF,
          closeTo(AppConstants.defaultBenchApertureFNumber, 1e-6),
        );

        // Build TopTelemetryPlate with fixed-aperture hardware lens (`supportsVariableAperture: false`, `f/1.68`):
        final fixedLensState = benchState.copyWith(
          feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
          liveCameraStatus: const LiveCameraStreaming(),
          hardwareCapabilities: const HardwareCameraCapabilities(
            hasCameraHardware: true,
            supportsRawSensor: true,
            cameraId: 'cam_main',
            deviceMake: 'Google',
            deviceModel: 'Pixel 9 Pro',
            cfaPattern: 'RGGB',
            sensorWidth: 4000,
            sensorHeight: 3000,
            lensFacing: CameraLensFacing.back,
            sensorOrientation: SensorMountOrientation.deg90,
            rawResolutionMode: RawResolutionMode.standard,
            supportsVariableAperture: false,
            apertureFNumber: 1.68,
          ),
          availablePhysicalCameras: const <PhysicalCamera>[
            PhysicalCamera(
              cameraId: 'cam_main',
              focalLengthMm: 6.9,
              sensorWidthMm: 9.8,
              sensorHeightMm: 7.35,
              pixelWidth: 4000,
              pixelHeight: 3000,
            ),
          ],
          cameraApertureFNumbers: const <String, double>{'cam_main': 1.68},
          liveApertureFNumber: 1.68,
        );

        Widget buildPlate({required bool dialsOpen}) => MaterialApp(
          home: Scaffold(
            body: TopTelemetryPlate(
              studioState: fixedLensState,
              showManualDials: dialsOpen,
              showToolsBar: false,
              showLiveScopes: false,
              onToggleManualDials: () {},
              onToggleToolsBar: () {},
              onToggleLiveScopes: () {},
              onToggleZebra: () {},
              onToggleFocusPeaking: () {},
              onCycleCaptureMode: () {},
            ),
          ),
        );

        await tester.pumpWidget(buildPlate(dialsOpen: false));
        await tester.pump();
        final plateWidget = tester.widget<TopTelemetryPlate>(
          find.byType(TopTelemetryPlate),
        );
        expect(plateWidget.hasInteractiveVariableAperture, isFalse);
        expect(find.byKey(const Key('aperture_iris_icon')), findsOneWidget);
        final closedReadout = tester
            .widget<Text>(find.byKey(const Key('top_exposure_readout_text')))
            .data!;
        expect(closedReadout, contains('ƒ/1.68'));

        await tester.pumpWidget(buildPlate(dialsOpen: true));
        await tester.pump();
        final openReadout = tester
            .widget<Text>(find.byKey(const Key('top_exposure_readout_text')))
            .data!;
        expect(openReadout, equals('AE'));
      },
    );

    testWidgets(
      'B2 & B3: DarkroomExifAndActionsBar and RawMetadataInspector format lensApertureF (ƒ/1.68, ƒ/2.8) with single Lens cell',
      (tester) async {
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.triggerShutterCapture();

        final baseState = container.read(filmicStudioControllerProvider);
        final record168 = baseState.capturedRoll.first.copyWith(
          lensFocalMm: 24.0,
          lensApertureF: 1.68,
          cameraMake: 'Google',
          cameraModel: 'Pixel 9 Pro',
        );
        final stateWith168 = baseState.copyWith(
          capturedRoll: <CapturedFrameRecord>[record168],
        );

        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: Column(
                children: <Widget>[
                  DarkroomExifAndActionsBar(
                    studioState: stateWith168,
                    controller: controller,
                    selection: PhotoRollItem(
                      photo: record168,
                      capturedAt: record168.capturedAt ?? DateTime.utc(2026),
                    ),
                    showRollControls: false,
                    showInfoSheet: true,
                    showDeepLinkBar: false,
                    compositeModeActive: false,
                    showTrashBin: false,
                    onToggleRollControls: () {},
                    onToggleInfoSheet: () {},
                    onShareSelected: () {},
                    onSaveSelected: () {},
                    onTrashSelected: () {},
                    onQuickUndo: () {},
                    onToggleTrashBin: () {},
                    onSelectExportAction: (_) {},
                    onSelectMoreAction: (_) {},
                  ),
                  RawMetadataInspector(
                    capture: record168,
                    fallbackDngMetadata: record168.rawMetadata,
                  ),
                ],
              ),
            ),
          ),
        );
        await tester.pump();

        final exifBarText = tester
            .widget<Text>(find.byKey(const Key('darkroom_exif_summary')))
            .data!;
        expect(exifBarText, contains('ƒ/1.68'));
        expect(exifBarText, contains('24mm'));

        // RawMetadataInspector displays strictly ONE `Lens` label with `24mm · ƒ/1.68`:
        expect(
          find.descendant(
            of: find.byType(RawMetadataInspector),
            matching: find.text('Lens'),
          ),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byType(RawMetadataInspector),
            matching: find.text('24mm · ƒ/1.68'),
          ),
          findsOneWidget,
        );

        // Non-RAW photo at 77mm ƒ/2.8 also shows single Lens + Camera make/model:
        final nonRaw280 = record168.copyWith(
          clearRawMetadata: true,
          lensFocalMm: 77.0,
          lensApertureF: 2.80,
          cameraMake: 'Leica',
          cameraModel: 'Q3',
        );
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: RawMetadataInspector(
                capture: nonRaw280,
                fallbackDngMetadata: null,
              ),
            ),
          ),
        );
        await tester.pump();
        expect(
          find.byKey(const Key('non_raw_photo_metadata_table')),
          findsOneWidget,
        );
        expect(find.text('77mm · ƒ/2.8'), findsOneWidget);
        expect(find.text('Leica Q3'), findsOneWidget);
      },
    );

    test(
      'B6 & B7: Channel telemetry decoding, selectPhysicalCameraDevice, and live activePhysicalCameraId transitions refresh aperture & focalLengthMm immediately',
      () async {
        final capsDecoded = decodeCapabilities(<Object?, Object?>{
          HardwareCameraKey.hasCameraHardware: true,
          HardwareCameraKey.supportsRawSensor: true,
          HardwareCameraKey.cameraId: '0',
          HardwareCameraKey.activePhysicalCameraId: '2',
          HardwareCameraKey.apertureFNumber: 1.68,
          HardwareCameraKey.supportsVariableAperture: true,
          HardwareCameraKey.deviceMake: 'Xiaomi',
          HardwareCameraKey.deviceModel: '14 Ultra',
          HardwareCameraKey.cfaPattern: 'RGGB',
          HardwareCameraKey.sensorWidth: 4096,
          HardwareCameraKey.sensorHeight: 3072,
          HardwareCameraKey.lensFacing: 'back',
          HardwareCameraKey.sensorOrientationDegrees: 90,
          HardwareCameraKey.rawResolutionMode: 'standard',
        });
        expect(capsDecoded.supportsVariableAperture, isTrue);
        expect(capsDecoded.apertureFNumber, closeTo(1.68, 1e-6));
        expect(capsDecoded.activePhysicalCameraId, equals('2'));

        final previewDecoded = decodePreviewFrame(<Object?, Object?>{
          HardwareCameraKey.width: 16,
          HardwareCameraKey.height: 12,
          HardwareCameraKey.rgbBytes: Uint8List(16 * 12 * 3),
          HardwareCameraKey.cameraId: '0',
          HardwareCameraKey.activePhysicalCameraId: '3',
          HardwareCameraKey.apertureFNumber: 2.8,
          HardwareCameraKey.afSceneChanged: true,
          HardwareCameraKey.afState: 'passiveFocused',
        });
        expect(previewDecoded.activePhysicalCameraId, equals('3'));
        expect(previewDecoded.apertureFNumber, closeTo(2.8, 1e-6));
        expect(previewDecoded.afSceneChanged, isTrue);
        expect(previewDecoded.hardwareAfState, HardwareAfState.passiveFocused);

        final payloadDecoded = decodePhotoPayload(<Object?, Object?>{
          HardwareCameraKey.tier: 'hardwareRaw16Dng',
          HardwareCameraKey.width: 4096,
          HardwareCameraKey.height: 3072,
          HardwareCameraKey.deviceMake: 'Xiaomi',
          HardwareCameraKey.deviceModel: '14 Ultra',
          HardwareCameraKey.negatives: <Object?>[
            <Object?, Object?>{
              HardwareCameraKey.path: '/tmp/shot.dng',
              HardwareCameraKey.kind: 'dng',
            },
          ],
          HardwareCameraKey.sensorOrientationDegrees: 90,
          HardwareCameraKey.lensFacing: 'back',
          HardwareCameraKey.cameraId: '0',
          HardwareCameraKey.activePhysicalCameraId: '3',
          HardwareCameraKey.apertureFNumber: 2.8,
        });
        expect(payloadDecoded.activePhysicalCameraId, equals('3'));
        expect(payloadDecoded.apertureFNumber, closeTo(2.8, 1e-6));

        // Live controller test: selectPhysicalCameraDevice & constituent activePhysicalCameraId switch:
        var selectedCam = 'main';
        final physicalSpecs = <Map<String, Object?>>[
          <String, Object?>{
            HardwareCameraKey.cameraId: 'uw',
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.focalLengthMm: 2.2,
            HardwareCameraKey.sensorWidthMm: 5.6,
            HardwareCameraKey.sensorHeightMm: 4.2,
            HardwareCameraKey.pixelWidth: 4000,
            HardwareCameraKey.pixelHeight: 3000,
            HardwareCameraKey.equivalentFocalMm: 14.0,
            HardwareCameraKey.apertureFNumber: 2.2,
          },
          <String, Object?>{
            HardwareCameraKey.cameraId: 'main',
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.focalLengthMm: 6.9,
            HardwareCameraKey.sensorWidthMm: 9.8,
            HardwareCameraKey.sensorHeightMm: 7.35,
            HardwareCameraKey.pixelWidth: 4000,
            HardwareCameraKey.pixelHeight: 3000,
            HardwareCameraKey.equivalentFocalMm: 24.0,
            HardwareCameraKey.apertureFNumber: 1.68,
          },
          <String, Object?>{
            HardwareCameraKey.cameraId: 'tele',
            HardwareCameraKey.lensFacing: 'back',
            HardwareCameraKey.focalLengthMm: 18.0,
            HardwareCameraKey.sensorWidthMm: 6.4,
            HardwareCameraKey.sensorHeightMm: 4.8,
            HardwareCameraKey.pixelWidth: 4000,
            HardwareCameraKey.pixelHeight: 3000,
            HardwareCameraKey.equivalentFocalMm: 77.0,
            HardwareCameraKey.apertureFNumber: 2.8,
          },
        ];

        double apertureForId(String id) => switch (id) {
          'uw' => 2.2,
          'tele' => 2.8,
          _ => 1.68,
        };

        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(_cameraChannel, (call) async {
              if (call.method == HardwareCameraMethod.probeCapabilities.wire ||
                  call.method ==
                      HardwareCameraMethod.selectPhysicalCamera.wire) {
                if (call.method ==
                    HardwareCameraMethod.selectPhysicalCamera.wire) {
                  final args = call.arguments as Map<Object?, Object?>;
                  selectedCam = args[HardwareCameraArg.cameraId]! as String;
                }
                return <String, Object?>{
                  HardwareCameraKey.hasCameraHardware: true,
                  HardwareCameraKey.supportsRawSensor: true,
                  HardwareCameraKey.cameraId: selectedCam,
                  HardwareCameraKey.activePhysicalCameraId: selectedCam,
                  HardwareCameraKey.apertureFNumber: apertureForId(selectedCam),
                  HardwareCameraKey.deviceMake: 'Google',
                  HardwareCameraKey.deviceModel: 'Pixel 9 Pro',
                  HardwareCameraKey.cfaPattern: 'RGGB',
                  HardwareCameraKey.sensorWidth: 4000,
                  HardwareCameraKey.sensorHeight: 3000,
                  HardwareCameraKey.lensFacing: 'back',
                  HardwareCameraKey.sensorOrientationDegrees: 90,
                  HardwareCameraKey.rawResolutionMode: 'standard',
                  HardwareCameraKey.physicalCameras: physicalSpecs,
                };
              }
              if (call.method == HardwareCameraMethod.startLiveStream.wire) {
                return <String, Object?>{
                  HardwareCameraKey.started: true,
                  HardwareCameraKey.previewRenderMode: 'engineFrameStream',
                };
              }
              return true;
            });

        final camController = PlatformWebCameraController(
          platformOverride: HostCameraPlatform.android,
        );
        addTearDown(camController.dispose);
        final container = createTestContainer(
          installCameraMock: false,
          extraOverrides: <Override>[
            crossPlatformCameraServiceProvider.overrideWithValue(
              CrossPlatformCameraService(controllerOverride: camController),
            ),
          ],
        );
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        await controller.connectLiveCamera();

        var state = container.read(filmicStudioControllerProvider);
        expect(state.activeLensApertureF, closeTo(1.68, 1e-3));
        expect(state.effectiveLensFocalMm, closeTo(24.0, 0.5));

        // 1. Explicit `selectPhysicalCameraDevice('tele')` updates aperture -> 2.8 & focal -> ~77mm immediately:
        await controller.selectPhysicalCameraDevice('tele');
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.activePhysicalCameraId, equals('tele'));
        expect(state.activeLensApertureF, closeTo(2.8, 1e-3));
        expect(state.effectiveLensFocalMm, greaterThan(70.0));

        // 2. Live logical multi-camera preview frame transitioning constituent to `'uw'` (`f/2.2`, `~14mm`):
        final rgb = Uint8List(16 * 12 * 3)..fillRange(0, 16 * 12 * 3, 120);
        camController.notifyDesktopFrameAvailable(
          CapturedRgbCameraFrame(
            width: 16,
            height: 12,
            rgbBytes: rgb,
            cameraId: '0',
            activePhysicalCameraId: 'uw',
            apertureFNumber: 2.2,
          ),
        );
        await Future<void>.delayed(Duration.zero);
        state = container.read(filmicStudioControllerProvider);
        expect(state.focusExposureHud.activePhysicalCameraId, equals('uw'));
        expect(state.activeLensApertureF, closeTo(2.2, 1e-3));
        expect(state.effectiveLensFocalMm, lessThan(18.0));
      },
    );

    test(
      'B9: Importing external JPEG preserves source EXIF (f/1.68, ISO 800, 1/500s, 28mm, Make/Model, DateTimeOriginal) instead of clobbering with active camera state',
      () async {
        const bridge = FilmicBridgeService();
        final rgb = Uint8List(32 * 24 * 3)..fillRange(0, 32 * 24 * 3, 140);
        final cleanJpeg = bridge
            .developRgbFrame(
              rgbBytes: rgb,
              width: 32,
              height: 24,
              recipe: bridge.defaultRecipe(),
              stockId: FilmStockId.standard,
            )
            .jpegBytes;

        final exifJpeg = _injectExifApp1IntoJpeg(
          baseJpeg: cleanJpeg,
          make: 'Leica',
          model: 'Q3',
          fNumberNum: 168,
          fNumberDen: 100,
          iso: 800,
          expNum: 1,
          expDen: 500,
          focal35mm: 28,
          dateTimeOriginal: '2026:07:20 19:45:12',
          offsetTimeOriginal: '+02:00',
        );

        final parsed = FmcExifParser.parse(exifJpeg);
        expect(parsed.make, equals('Leica'));
        expect(parsed.model, equals('Q3'));
        expect(parsed.apertureFNumber, closeTo(1.68, 1e-4));
        expect(parsed.iso, equals(800));
        expect(parsed.shutterSpeedS, closeTo(1.0 / 500.0, 1e-6));
        expect(parsed.effectiveFocalLengthMm, closeTo(28.0, 1e-4));
        expect(
          parsed.capturedAtUtc,
          equals(DateTime.utc(2026, 7, 20, 17, 45, 12)),
        );
        expect(parsed.utcOffsetMinutes, equals(120));

        // Active studio state has different settings (24mm, f/1.8, ISO 64, 1/125s):
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );

        expect(
          controller.importExternalPhotoBytes(
            bytes: exifJpeg,
            fileName: 'q3_street.jpg',
          ),
          isTrue,
        );
        await controller.waitForPendingCaptureFlushes();

        final imported = container
            .read(filmicStudioControllerProvider)
            .selectedCapture!;
        expect(imported.isImported, isTrue);
        expect(imported.lensApertureF, closeTo(1.68, 1e-4));
        expect(imported.recipeSnapshot.iso, equals(800));
        expect(imported.shutterSpeedS, closeTo(1.0 / 500.0, 1e-6));
        expect(imported.lensFocalMm, closeTo(28.0, 1e-4));
        expect(imported.cameraMake, equals('Leica'));
        expect(imported.cameraModel, equals('Q3'));
        expect(
          imported.capturedAt,
          equals(DateTime.utc(2026, 7, 20, 17, 45, 12)),
        );
        expect(imported.utcOffsetMinutes, equals(120));
        expect(
          imported.effectiveExportBasename,
          startsWith('FMC_20260720_194512'),
        );
      },
    );

    test(
      'B8: Physical-sensor DepthOfFieldZone SSOT differs accurately from full-frame CoC and matches FilmicStudioState.dofZone',
      () async {
        const bridge = FilmicBridgeService();
        // 1/1.3" smartphone sensor (9.8 x 7.35 mm, f = 6.8 mm, f/1.8 at 1.2 m):
        final phoneSensorZone = bridge.calculateDepthOfFieldZoneForSensor(
          focusDistanceM: 1.2,
          apertureFNumber: 1.8,
          focalLengthMm: 6.8,
          sensorWidthMm: 9.8,
          sensorHeightMm: 7.35,
        );
        // Full-frame 35mm sensor (36 x 24 mm, f = 24.0 mm, f/1.8 at 1.2 m):
        final fullFrameZone = bridge.calculateDepthOfFieldZoneForSensor(
          focusDistanceM: 1.2,
          apertureFNumber: 1.8,
          focalLengthMm: 24.0,
          sensorWidthMm: 36.0,
          sensorHeightMm: 24.0,
        );

        // Smartphone physical sensor has ~3.5x shorter hyperfocal distance and much deeper DoF at 1.2 m:
        expect(
          phoneSensorZone.hyperfocalDistanceM,
          lessThan(fullFrameZone.hyperfocalDistanceM * 0.40),
        );
        expect(
          phoneSensorZone.farLimitM - phoneSensorZone.nearLimitM,
          greaterThan(fullFrameZone.farLimitM - fullFrameZone.nearLimitM),
        );

        // FilmicStudioController uses the active physical sensor dimensions & aperture (never full-frame f/2.0):
        final container = createTestContainer();
        await selectCalibrationBench(container);
        final studioZone = container
            .read(filmicStudioControllerProvider)
            .focusExposureHud
            .dofZone;
        expect(
          studioZone.hyperfocalDistanceM,
          closeTo(phoneSensorZone.hyperfocalDistanceM, 1e-3),
        );
        expect(
          studioZone.nearLimitM,
          closeTo(phoneSensorZone.nearLimitM, 1e-3),
        );
        expect(studioZone.farLimitM, closeTo(phoneSensorZone.farLimitM, 1e-3));
      },
    );
  });
}
