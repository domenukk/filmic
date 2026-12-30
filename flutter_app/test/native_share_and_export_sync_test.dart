import 'dart:convert';
import 'dart:io';

import 'package:filmic/main.dart';
import 'package:filmic/src/services/native_share_service.dart';
import 'package:filmic/src/services/filmic_recipe_io_service.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'test_support.dart';

const MethodChannel _cameraChannel = MethodChannel(
  AppConstants.cameraMethodChannel,
);

const String _testSampleJpegContent = 'test_jpeg_data';
const String _testSampleDngContent = 'test_dng_data';
const String _testSampleSidecarContent = 'test_sidecar_data';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  final messenger =
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  tearDown(() {
    NativeShareService.debugForceEnableChannel = false;
    messenger.setMockMethodCallHandler(_cameraChannel, null);
  });

  group('NativeShareService platform channel calls', () {
    setUp(() {
      NativeShareService.debugForceEnableChannel = true;
    });

    test('saveImageToPhotos invokes platform channel across hosts', () async {
      final recordedCalls = <MethodCall>[];
      messenger.setMockMethodCallHandler(_cameraChannel, (call) async {
        recordedCalls.add(call);
        if (call.method == AppConstants.methodSaveImageToPhotos) {
          return true;
        }
        return null;
      });

      const service = NativeShareService();
      const testPath = '/var/mobile/Containers/Data/filmic_shot.jpg';

      final result = await service.saveImageToPhotos(testPath);
      expect(result, isTrue);
      expect(recordedCalls, hasLength(1));
      expect(
        recordedCalls.first.method,
        equals(AppConstants.methodSaveImageToPhotos),
      );
      final args = recordedCalls.first.arguments as Map<dynamic, dynamic>;
      expect(args[AppConstants.argShareSavePath], equals(testPath));
    });

    test(
      'shareFiles and shareText invoke platform channel with correct keys',
      () async {
        final recordedCalls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_cameraChannel, (call) async {
          recordedCalls.add(call);
          if (call.method == AppConstants.methodShareFiles ||
              call.method == AppConstants.methodShareText) {
            return true;
          }
          return null;
        });

        const service = NativeShareService();
        final paths = <String>[
          '/path/to/shot.jpg',
          '/path/to/shot.dng',
          '/path/to/shot.filmic',
        ];

        final shareFilesResult = await service.shareFiles(
          paths: paths,
          text: 'Filmic Photo',
        );
        expect(shareFilesResult, isTrue);

        final shareTextResult = await service.shareText(
          text: 'filmic://recipe/test',
          subject: 'Filmic Recipe',
        );
        expect(shareTextResult, isTrue);

        expect(recordedCalls, hasLength(2));
        final filesCall = recordedCalls[0];
        expect(filesCall.method, equals(AppConstants.methodShareFiles));
        final filesArgs = filesCall.arguments as Map<dynamic, dynamic>;
        expect(filesArgs[AppConstants.argSharePaths], equals(paths));
        expect(filesArgs[AppConstants.argShareText], equals('Filmic Photo'));

        final textCall = recordedCalls[1];
        expect(textCall.method, equals(AppConstants.methodShareText));
        final textArgs = textCall.arguments as Map<dynamic, dynamic>;
        expect(
          textArgs[AppConstants.argShareText],
          equals('filmic://recipe/test'),
        );
        expect(textArgs[AppConstants.argShareSubject], equals('Filmic Recipe'));
      },
    );

    test(
      'exportAndSharePhotoBundle saves to photos and shares all bundle files',
      () async {
        final recordedCalls = <MethodCall>[];
        messenger.setMockMethodCallHandler(_cameraChannel, (call) async {
          recordedCalls.add(call);
          return true;
        });

        final tempDir = Directory.systemTemp.createTempSync(
          'share_bundle_test_',
        );
        addTearDown(() => tempDir.deleteSync(recursive: true));

        final jpgFile = File('${tempDir.path}/photo.jpg')
          ..writeAsBytesSync(utf8.encode(_testSampleJpegContent));
        final dngFile = File('${tempDir.path}/photo.dng')
          ..writeAsBytesSync(utf8.encode(_testSampleDngContent));
        final sidecarFile = File('${tempDir.path}/photo.filmic')
          ..writeAsStringSync(_testSampleSidecarContent);

        final bundle = ExportedPhotoBundle(
          jpgPath: jpgFile.path,
          filmicSidecarPath: sidecarFile.path,
          dngPath: dngFile.path,
        );

        const service = NativeShareService();
        final result = await service.exportAndSharePhotoBundle(bundle);
        expect(result, isTrue);

        if (Platform.isIOS) {
          expect(
            recordedCalls.any(
              (call) => call.method == AppConstants.methodSaveImageToPhotos,
            ),
            isTrue,
          );
        }
        expect(
          recordedCalls.any(
            (call) => call.method == AppConstants.methodShareFiles,
          ),
          isTrue,
        );
      },
    );
  });

  group('Capture Roll Export & Persistence Synchronization', () {
    test(
      'exportSelectedCaptureBundle succeeds and finds files after bench capture',
      () async {
        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectCaptureMode(CaptureMode.singleRawDng);
        await controller.triggerShutterCapture();

        final state = container.read(filmicStudioControllerProvider);
        expect(state.capturedRoll, isNotEmpty);
        expect(state.selectedCapture, isNotNull);

        final bundle = await controller.exportSelectedCaptureBundle();
        expect(bundle, isNotNull);
        expect(File(bundle!.jpgPath).existsSync(), isTrue);
        expect(File(bundle.filmicSidecarPath).existsSync(), isTrue);
        if (bundle.dngPath != null) {
          expect(File(bundle.dngPath!).existsSync(), isTrue);
        }
      },
    );

    test('exportBatchCaptures exports multiple frames seamlessly', () async {
      final locations = createTestStorageLocations();
      final container = createTestContainer(locations: locations);
      await selectCalibrationBench(container);

      final controller = container.read(
        filmicStudioControllerProvider.notifier,
      );
      controller.selectCaptureMode(CaptureMode.singleFilmJpeg);
      await controller.triggerShutterCapture();
      await controller.triggerShutterCapture();

      final state = container.read(filmicStudioControllerProvider);
      expect(state.capturedRoll.length, greaterThanOrEqualTo(2));

      final frameIds = state.capturedRoll.take(2).map((r) => r.id).toList();
      final bundles = await controller.exportBatchCaptures(frameIds);
      expect(bundles, hasLength(2));
      for (final bundle in bundles) {
        expect(File(bundle.jpgPath).existsSync(), isTrue);
        expect(File(bundle.filmicSidecarPath).existsSync(), isTrue);
      }
    });

    test(
      'shareSelectedCapture awaits pending flushes and returns clean status',
      () async {
        messenger.setMockMethodCallHandler(
          _cameraChannel,
          (call) async => true,
        );

        final locations = createTestStorageLocations();
        final container = createTestContainer(locations: locations);
        await selectCalibrationBench(container);

        final controller = container.read(
          filmicStudioControllerProvider.notifier,
        );
        controller.selectCaptureMode(CaptureMode.singleFilmJpeg);
        await controller.triggerShutterCapture();

        // Immediately share capture without delay to verify synchronization.
        final shareSuccess = await controller.shareSelectedCapture();
        if (Platform.isIOS || Platform.isAndroid) {
          expect(shareSuccess, isTrue);
        } else {
          expect(shareSuccess, isFalse);
        }
      },
    );
  });
}
