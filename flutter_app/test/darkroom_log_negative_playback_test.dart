import 'dart:typed_data';

import 'package:filmic/main.dart';
import 'package:filmic/src/features/darkroom/darkroom_video_preview.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    await FilmicBridgeService.ensureInitialized();
  });

  test(
    'undeveloped 10-bit Log negatives never use the native player (purple cast); '
    'developed positives and SDR clips do',
    () {
      const bridge = FilmicBridgeService();
      final logNegative = VideoRollItem(
        id: 'VID-0001',
        capturedAt: DateTime.utc(2026, 10, 29),
        videoFilePath: '/tmp/VID-0001.mp4',
        fileStatus: VideoClipFileStatus.recorded,
        posterBmpBytes: Uint8List(0),
        width: 1920,
        height: 1080,
        fps: 30,
        duration: const Duration(seconds: 4),
        droppedFrames: 0,
        is10BitLog: true,
        logSourceLabel: 'HLG10',
        logSource: HardwareLogSource.hlg10,
        stockId: FilmStockId.chrome64,
        recipeSnapshot: bridge.presetForStock(FilmStockId.chrome64).recipe,
        developProgress: 0.3,
      );
      expect(DarkroomVideoPreview.usesNativePlayback(logNegative), isFalse);

      final developed = logNegative.copyWith(
        developedVideoPath: '/tmp/VID-0001_graded.mp4',
      );
      expect(DarkroomVideoPreview.usesNativePlayback(developed), isTrue);

      final sdr = logNegative.copyWith(is10BitLog: false);
      expect(DarkroomVideoPreview.usesNativePlayback(sdr), isTrue);
    },
  );
}
