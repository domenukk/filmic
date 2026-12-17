import 'dart:typed_data';

import 'package:filmic/src/core/widgets/gapless_bmp_image.dart';
import 'package:filmic/src/rust/api/video.dart';
import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

const int _testImageDim = 8;
const int _colorRed = 255;
const int _colorGreen = 200;
const int _colorBlue = 100;
const Duration _asyncDecodeSettle = Duration(milliseconds: 50);

Future<void> _pumpUntilDecoded(WidgetTester tester) async {
  await tester.runAsync(() async {
    await Future<void>.delayed(_asyncDecodeSettle);
  });
  await tester.pump();
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  setUpAll(() async {
    await FilmicBridgeService.ensureInitialized();
  });

  group('GaplessBmpImage Widget Tests', () {
    testWidgets('renders empty placeholder without crashing on empty bytes',
        (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: GaplessBmpImage(
              bmpBytes: Uint8List(0),
            ),
          ),
        ),
      );
      await _pumpUntilDecoded(tester);

      expect(find.byType(GaplessBmpImage), findsOneWidget);
      expect(find.byType(RawImage), findsNothing);
    });

    testWidgets('decodes and renders valid BMP image bytes', (tester) async {
      final bmpBytes = encodeSolidPosterBmpBytes(
        width: _testImageDim,
        height: _testImageDim,
        r: _colorRed,
        g: _colorGreen,
        b: _colorBlue,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SizedBox(
              width: 100,
              height: 100,
              child: GaplessBmpImage(
                bmpBytes: bmpBytes,
              ),
            ),
          ),
        ),
      );
      await _pumpUntilDecoded(tester);

      expect(find.byType(GaplessBmpImage), findsOneWidget);
      expect(find.byType(RawImage), findsOneWidget);
      final rawImage = tester.widget<RawImage>(find.byType(RawImage));
      expect(rawImage.image, isNotNull);
      expect(rawImage.image!.width, equals(_testImageDim));
      expect(rawImage.image!.height, equals(_testImageDim));
    });

    testWidgets('updates image when different frame bytes arrive',
        (tester) async {
      final frame1 = encodeSolidPosterBmpBytes(
        width: _testImageDim,
        height: _testImageDim,
        r: _colorRed,
        g: 0,
        b: 0,
      );
      final frame2 = encodeSolidPosterBmpBytes(
        width: _testImageDim,
        height: _testImageDim,
        r: 0,
        g: _colorGreen,
        b: 0,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: GaplessBmpImage(
              bmpBytes: frame1,
            ),
          ),
        ),
      );
      await _pumpUntilDecoded(tester);

      expect(find.byType(RawImage), findsOneWidget);

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: GaplessBmpImage(
              bmpBytes: frame2,
            ),
          ),
        ),
      );
      await _pumpUntilDecoded(tester);

      expect(find.byType(RawImage), findsOneWidget);
    });

    testWidgets('respects filterQuality and checkImageCache options',
        (tester) async {
      final bmpBytes = encodeSolidPosterBmpBytes(
        width: _testImageDim,
        height: _testImageDim,
        r: _colorRed,
        g: _colorGreen,
        b: _colorBlue,
      );

      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: GaplessBmpImage(
              bmpBytes: bmpBytes,
              filterQuality: FilterQuality.high,
              checkImageCache: true,
            ),
          ),
        ),
      );
      await _pumpUntilDecoded(tester);

      expect(find.byType(RawImage), findsOneWidget);
      final rawImage = tester.widget<RawImage>(find.byType(RawImage));
      expect(rawImage.filterQuality, equals(FilterQuality.high));
    });
  });
}
