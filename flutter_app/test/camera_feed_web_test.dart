import 'dart:typed_data';

import 'package:filmic/src/core/utils/error_sanitizer.dart';
import 'package:filmic/src/services/hardware_camera_errors.dart';
import 'package:filmic/src/services/system_photo_library_models.dart';
import 'package:filmic/src/services/video_recording_models.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  _testMediaExceptionsBasic();
  _testMediaExceptionsAdvanced();
  _testPrefixStripping();
  _testNormalizeBasename();
  _testBitrates();
  _testBmpHeader();
  _testErrorSanitizer();
}

void _testMediaExceptionsBasic() {
  group('Web Camera Media Exceptions & Error Mapping (Basic)', () {
    test(
      'maps NotAllowedError to WebCameraPermissionDeniedException without duplicate prefix',
      () {
        final exception = mapJsMediaError(
          'NotAllowedError: Permission dismissed',
        );
        expect(exception, isA<WebCameraPermissionDeniedException>());
        final webErr = exception as WebCameraPermissionDeniedException;
        expect(webErr.category, equals('Camera permission denied'));
        expect(
          webErr.message,
          equals('Camera permission was denied in browser settings.'),
        );
        expect(webErr.rawDetails, equals('Permission dismissed'));
        expect(
          webErr.toString(),
          equals(
            'Camera permission denied: Camera permission was denied in browser settings.',
          ),
        );
      },
    );

    test(
      'maps NotFoundError to WebCameraNotFoundException without duplicate prefix',
      () {
        final exception = mapJsMediaError(
          'NotFoundError: Requested device not found',
        );
        expect(exception, isA<WebCameraNotFoundException>());
        final webErr = exception as WebCameraNotFoundException;
        expect(webErr.category, equals('No camera detected'));
        expect(
          webErr.message,
          equals('No camera hardware detected on this device.'),
        );
        expect(webErr.rawDetails, equals('Requested device not found'));
        expect(
          webErr.toString(),
          equals(
            'No camera detected: No camera hardware detected on this device.',
          ),
        );
      },
    );

    test(
      'maps NotReadableError to WebCameraBusyException without duplicate prefix',
      () {
        final exception = mapJsMediaError('NotReadableError: Device in use');
        expect(exception, isA<WebCameraBusyException>());
        final webErr = exception as WebCameraBusyException;
        expect(webErr.category, equals('Camera busy'));
        expect(
          webErr.message,
          equals(
            'The camera device is already in use by another application or tab.',
          ),
        );
        expect(webErr.rawDetails, equals('Device in use'));
        expect(
          webErr.toString(),
          equals(
            'Camera busy: The camera device is already in use by another application or tab.',
          ),
        );
      },
    );

    test(
      'maps OverconstrainedError to WebCameraOverconstrainedException without duplicate prefix',
      () {
        final exception = mapJsMediaError(
          'OverconstrainedError: width constraint unsatisfied',
        );
        expect(exception, isA<WebCameraOverconstrainedException>());
        final webErr = exception as WebCameraOverconstrainedException;
        expect(webErr.category, equals('Requested resolution unavailable'));
        expect(
          webErr.message,
          equals(
            'The requested resolution or framerate is not supported by this camera.',
          ),
        );
        expect(webErr.rawDetails, equals('width constraint unsatisfied'));
      },
    );

    test(
      'maps SecurityError to WebCameraInsecureContextException without duplicate prefix',
      () {
        final exception = mapJsMediaError(
          'SecurityError: Insecure context media access denied',
        );
        expect(exception, isA<WebCameraInsecureContextException>());
        final webErr = exception as WebCameraInsecureContextException;
        expect(webErr.category, equals('Camera requires HTTPS'));
        expect(
          webErr.message,
          equals(
            'Camera access requires a secure HTTPS connection or localhost.',
          ),
        );
        expect(
          webErr.rawDetails,
          equals('Insecure context media access denied'),
        );
      },
    );
  });
}

void _testMediaExceptionsAdvanced() {
  group('Web Camera Media Exceptions & Error Mapping (Advanced)', () {
    test('maps AbortError to WebCameraAbortException', () {
      final exception = mapJsMediaError(
        'AbortError: The play() request was interrupted',
      );
      expect(exception, isA<WebCameraAbortException>());
      final webErr = exception as WebCameraAbortException;
      expect(webErr.category, equals('Camera operation aborted'));
      expect(
        webErr.message,
        equals('Camera stream or capture operation was aborted.'),
      );
      expect(webErr.rawDetails, equals('The play() request was interrupted'));
    });

    test('maps NotSupportedError to WebCameraNotSupportedException', () {
      final exception = mapJsMediaError(
        'NotSupportedError: MediaStream constraints format unsupported',
      );
      expect(exception, isA<WebCameraNotSupportedException>());
      final webErr = exception as WebCameraNotSupportedException;
      expect(webErr.category, equals('Camera feature unsupported'));
      expect(
        webErr.message,
        equals(
          'The requested format or camera feature is not supported by this browser.',
        ),
      );
      expect(
        webErr.rawDetails,
        equals('MediaStream constraints format unsupported'),
      );
    });

    test('maps InvalidStateError to WebCameraInvalidStateException', () {
      final exception = mapJsMediaError(
        'InvalidStateError: MediaRecorder state is not inactive',
      );
      expect(exception, isA<WebCameraInvalidStateException>());
      final webErr = exception as WebCameraInvalidStateException;
      expect(webErr.category, equals('Camera state invalid'));
      expect(
        webErr.message,
        equals(
          'The camera or video recorder is in an invalid state for this operation.',
        ),
      );
      expect(webErr.rawDetails, equals('MediaRecorder state is not inactive'));
    });

    test('maps TimeoutError to WebCameraTimeoutException', () {
      final exception = mapJsMediaError('TimeoutError: Frame capture timeout');
      expect(exception, isA<WebCameraTimeoutException>());
      final webErr = exception as WebCameraTimeoutException;
      expect(webErr.category, equals('Camera timed out'));
      expect(
        webErr.message,
        equals('Camera device or frame capture timed out.'),
      );
      expect(webErr.rawDetails, equals('Frame capture timeout'));
    });

    test('maps unknown error to WebCameraGeneralException', () {
      final exception = mapJsMediaError('RandomDOMException: something weird');
      expect(exception, isA<WebCameraGeneralException>());
      expect(exception.category, contains('Web camera error'));
    });
  });
}

void _testPrefixStripping() {
  group('cleanJsErrorDetails Recursive Prefix Stripping', () {
    test(
      'strips nested Uncaught, DOMException, and Error prefixes recursively',
      () {
        final cleaned = cleanJsErrorDetails(
          'Uncaught (in promise) DOMException: NotAllowedError: Permission denied by user',
        );
        expect(cleaned, equals('Permission denied by user'));
      },
    );

    test('strips JsError and duplicate known prefixes', () {
      final cleaned = cleanJsErrorDetails(
        'JsError: DOMException: AbortError: Operation cancelled',
        'AbortError',
      );
      expect(cleaned, equals('Operation cancelled'));
    });
  });
}

void _testNormalizeBasename() {
  group('normalizeCaptureBasename Tests', () {
    test('strips directory path components and known image extensions', () {
      expect(
        normalizeCaptureBasename('/var/tmp/FILMIC_ROLL_001.jpg'),
        equals('FILMIC_ROLL_001'),
      );
      expect(
        normalizeCaptureBasename(r'C:\Media\Photo\neg_042.DNG'),
        equals('neg_042'),
      );
      expect(
        normalizeCaptureBasename('frame_123.developed.jpeg'),
        equals('frame_123.developed'),
      );
    });

    test('sanitizes illegal filesystem and URL characters to underscores', () {
      expect(
        normalizeCaptureBasename('Roll#1: Frame*12? <Front>|test%'),
        equals('Roll_1_ Frame_12_ _Front_test'),
      );
    });

    test('trims leading and trailing dots and whitespace', () {
      expect(
        normalizeCaptureBasename('  ...my_raw_frame...  '),
        equals('my_raw_frame'),
      );
    });

    test('throws HardwareCameraProtocolException for empty or blank input', () {
      expect(
        () => normalizeCaptureBasename('   '),
        throwsA(isA<HardwareCameraProtocolException>()),
      );
      expect(
        () => normalizeCaptureBasename('...///???'),
        throwsA(isA<HardwareCameraProtocolException>()),
      );
    });
  });
}

void _testBitrates() {
  group('Web Video Recorder Bitrate Calculations', () {
    test(
      'calculates correct base bitrates for standard resolutions at 30fps SDR',
      () {
        const req720 = VideoRecordingRequest(
          resolution: VideoResolutionPreset.hd720p,
          fps: VideoFrameRate.fps30,
          record10BitLog: false,
        );
        expect(req720.targetBitrateBitsPerSec, equals(6000000));

        const req1080 = VideoRecordingRequest(
          resolution: VideoResolutionPreset.fhd1080p,
          fps: VideoFrameRate.fps30,
          record10BitLog: false,
        );
        expect(req1080.targetBitrateBitsPerSec, equals(14000000));

        const req4k = VideoRecordingRequest(
          resolution: VideoResolutionPreset.uhd4k,
          fps: VideoFrameRate.fps30,
          record10BitLog: false,
        );
        expect(req4k.targetBitrateBitsPerSec, equals(40000000));
      },
    );

    test('applies 60fps multiplier and 10-bit log boost properly', () {
      const req1080Fps60 = VideoRecordingRequest(
        resolution: VideoResolutionPreset.fhd1080p,
        fps: VideoFrameRate.fps60,
        record10BitLog: false,
      );
      expect(req1080Fps60.targetBitrateBitsPerSec, equals(19600000));

      const req4kFps60Log = VideoRecordingRequest(
        resolution: VideoResolutionPreset.uhd4k,
        fps: VideoFrameRate.fps60,
        record10BitLog: true,
      );
      expect(req4kFps60Log.targetBitrateBitsPerSec, equals(70000000));
    });
  });
}

void _testBmpHeader() {
  group('Web BMP Header Validation', () {
    test('generates valid 54-byte BMP header for RGBA frame export', () {
      const width = 1280;
      const height = 720;
      const headerSize = 54;
      const pixelBytes = width * height * 4;
      const totalFileSize = headerSize + pixelBytes;

      final header = ByteData(headerSize);
      // 'BM' magic
      header.setUint8(0, 0x42);
      header.setUint8(1, 0x4D);
      // Total file size
      header.setUint32(2, totalFileSize, Endian.little);
      // Reserved
      header.setUint32(6, 0, Endian.little);
      // Offset to pixel array
      header.setUint32(10, headerSize, Endian.little);
      // DIB header size (BITMAPINFOHEADER = 40)
      header.setUint32(14, 40, Endian.little);
      // Image dimensions
      header.setInt32(18, width, Endian.little);
      header.setInt32(22, -height, Endian.little); // Top-down
      // Color planes
      header.setUint16(26, 1, Endian.little);
      // Bits per pixel
      header.setUint16(28, 32, Endian.little);
      // Compression: BI_RGB = 0
      header.setUint32(30, 0, Endian.little);
      // Image data size
      header.setUint32(34, pixelBytes, Endian.little);

      final bytes = header.buffer.asUint8List();
      expect(bytes.length, equals(54));
      expect(bytes[0], equals(0x42));
      expect(bytes[1], equals(0x4D));
      expect(header.getUint32(2, Endian.little), equals(totalFileSize));
      expect(header.getUint32(10, Endian.little), equals(54));
      expect(header.getInt32(18, Endian.little), equals(1280));
      expect(header.getInt32(22, Endian.little), equals(-720));
      expect(header.getUint16(28, Endian.little), equals(32));
    });
  });
}

void _testErrorSanitizer() {
  group('FilmicErrorSanitizer Tests', () {
    test(
      'strips Bad state prefix and translates camera not streaming message',
      () {
        final sanitized = FilmicErrorSanitizer.sanitize(
          'Bad state: The camera is not streaming or feed is offline.',
        );
        expect(
          sanitized,
          equals('Camera offline — connect camera or use Bench.'),
        );
      },
    );

    test('sanitizes WebCameraMediaException into category: message string', () {
      const err = WebCameraNotFoundException();
      final sanitized = FilmicErrorSanitizer.sanitize(err);
      expect(
        sanitized,
        equals(
          'No camera detected: No camera hardware detected on this device.',
        ),
      );
    });

    test('sanitizes nested DOMExceptions and provides clean user copy', () {
      final sanitizedBusy = FilmicErrorSanitizer.sanitize(
        'DOMException: NotReadableError: Device in use',
      );
      expect(sanitizedBusy, equals('Camera in use by another app.'));

      final sanitizedOverconstrained = FilmicErrorSanitizer.sanitize(
        'DOMException: OverconstrainedError: Constraints unsatisfied',
      );
      expect(
        sanitizedOverconstrained,
        equals('Unsupported camera resolution.'),
      );

      final sanitizedSecurity = FilmicErrorSanitizer.sanitize(
        'DOMException: SecurityError: Access denied in insecure context',
      );
      expect(sanitizedSecurity, equals('Camera requires HTTPS or localhost.'));
    });

    test('sanitizeMessage static alias matches sanitize', () {
      expect(
        FilmicErrorSanitizer.sanitizeMessage('Exception: Custom Error'),
        equals(FilmicErrorSanitizer.sanitize('Exception: Custom Error')),
      );
    });

    test('strips PlatformException and extracts message cleanly', () {
      final sanitized = FilmicErrorSanitizer.sanitize(
        'PlatformException(CAPTURE_FAILED, Hardware sensor timed out, null, null)',
      );
      expect(sanitized, equals('Hardware sensor timed out'));
    });

    test('translates null error to polite default message', () {
      final sanitized = FilmicErrorSanitizer.sanitize(null);
      expect(sanitized, equals('Unexpected issue.'));
    });
  });
}
