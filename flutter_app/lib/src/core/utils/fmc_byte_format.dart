/// Human-readable byte-size formatting for RAW negative pruning, roll diagnostics,
/// and storage telemetry (`S38.3`).
abstract final class FmcByteFormat {
  static const int bytesPerKilobyte = 1024;
  static const int bytesPerMegabyte = bytesPerKilobyte * bytesPerKilobyte;
  static const int bytesPerGigabyte = bytesPerMegabyte * bytesPerKilobyte;

  static const int _fractionalDecimalPlaces = 1;
  static const int _tenthScale = 10;
  static const String _unitBytes = 'B';
  static const String _unitKilobytes = 'KB';
  static const String _unitMegabytes = 'MB';
  static const String _unitGigabytes = 'GB';

  /// Formats [bytes] into a concise human-readable readout (`0 B`, `820 KB`,
  /// `24.6 MB`, `1.2 GB`), using integer values for `B`/`KB` and 1 decimal
  /// place for `MB`/`GB`.
  static String formatBytes(int bytes) {
    if (bytes <= 0) {
      return '0 $_unitBytes';
    }
    if (bytes < bytesPerKilobyte) {
      return '$bytes $_unitBytes';
    }
    if (bytes < bytesPerMegabyte) {
      final roundedKb = (bytes / bytesPerKilobyte).round();
      if (roundedKb < bytesPerKilobyte) {
        return '$roundedKb $_unitKilobytes';
      }
    }
    if (bytes < bytesPerGigabyte) {
      final roundedMbTenths = (bytes * _tenthScale / bytesPerMegabyte).round();
      if (roundedMbTenths < bytesPerKilobyte * _tenthScale) {
        final formattedMb = (roundedMbTenths / _tenthScale).toStringAsFixed(
          _fractionalDecimalPlaces,
        );
        return '$formattedMb $_unitMegabytes';
      }
    }
    final gb = bytes / bytesPerGigabyte;
    return '${gb.toStringAsFixed(_fractionalDecimalPlaces)} $_unitGigabytes';
  }
}
