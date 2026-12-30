import 'package:filmic/src/services/photo_import_service.dart';
import 'package:filmic/src/services/web_video_mime.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  test('videoExtensions includes webm alongside mp4, mov, and m4v', () {
    expect(PhotoImportService.isVideoFileName('clip.mp4'), isTrue);
    expect(PhotoImportService.isVideoFileName('clip.MOV'), isTrue);
    expect(PhotoImportService.isVideoFileName('clip.m4v'), isTrue);
    expect(PhotoImportService.isVideoFileName('recording.webm'), isTrue);
    expect(PhotoImportService.isVideoFileName('photo.dng'), isFalse);
  });

  test('extensionForWebVideoMime preserves mov, m4v, mp4, and webm', () {
    expect(extensionForWebVideoMime('video/quicktime'), 'mov');
    expect(extensionForWebVideoMime('video/mov'), 'mov');
    expect(extensionForWebVideoMime('video/mov; codecs=avc1'), 'mov');
    expect(extensionForWebVideoMime('video/x-m4v'), 'm4v');
    expect(extensionForWebVideoMime('video/m4v; codecs=avc1'), 'm4v');
    expect(extensionForWebVideoMime('video/mp4'), 'mp4');
    expect(extensionForWebVideoMime('video/mp4;codecs=avc1'), 'mp4');
    expect(extensionForWebVideoMime('video/webm;codecs=vp9,opus'), 'webm');
    expect(extensionForWebVideoMime('video/webm; codecs=mp4a.40.2'), 'webm');
    expect(extensionForWebVideoMime('video/webm'), 'webm');
  });

  test(
    'mimeTypeForVideoFileName resolves canonical MIME ignoring fragments',
    () {
      expect(
        mimeTypeForVideoFileName('a/b/clip.mov#graded'),
        'video/quicktime',
      );
      expect(mimeTypeForVideoFileName('clip.m4v?v=1'), 'video/x-m4v');
      expect(mimeTypeForVideoFileName('clip.webm'), 'video/webm');
      expect(mimeTypeForVideoFileName('clip.mp4'), 'video/mp4');
    },
  );

  test(
    'normalizeWebVideoShareFileName aligns extension to actual MIME type',
    () {
      expect(
        normalizeWebVideoShareFileName('FILMIC_0001.mp4', 'video/quicktime'),
        'FILMIC_0001.mov',
      );
      expect(
        normalizeWebVideoShareFileName(
          'FILMIC_0001.mp4',
          'video/webm;codecs=vp9,opus',
        ),
        'FILMIC_0001.webm',
      );
      expect(
        normalizeWebVideoShareFileName('FILMIC_0001.webm', 'video/mp4'),
        'FILMIC_0001.mp4',
      );
      expect(
        normalizeWebVideoShareFileName('FILMIC_0001', 'video/quicktime'),
        'FILMIC_0001.mov',
      );
      expect(
        normalizeWebVideoShareFileName('FILMIC_0001.mov', 'video/quicktime'),
        'FILMIC_0001.mov',
      );
    },
  );

  test('webVideoStorageKeyForPath isolates developed clip key from source', () {
    expect(
      webVideoStorageKeyForPath(
        clipId: 'VID-0001',
        sourcePath: 'blob:https://example.test/raw',
        developedVideoPath: 'blob:https://example.test/dev',
      ),
      'VID-0001',
    );
    expect(
      webVideoStorageKeyForPath(
        clipId: 'VID-0001',
        sourcePath: 'blob:https://example.test/dev',
        developedVideoPath: 'blob:https://example.test/dev',
      ),
      'VID-0001__developed',
    );
  });
}
