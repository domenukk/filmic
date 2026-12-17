import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/models/camera_enums.dart';
import '../rust/api/capture/metadata_edit.dart' as rust_meta;
import 'gps_location_service_io.dart'
    if (dart.library.js_interop) 'gps_location_service_web.dart';

export '../core/models/camera_enums.dart' show GpsFixStatus;
export '../rust/capture/gps.dart' show GpsCoordinates, GpsTaggingMode;

/// Snapshot of the physical GPS hardware fix state and coordinates.
class GpsLocationSnapshot {
  const GpsLocationSnapshot({
    required this.status,
    this.coordinates,
    this.errorMessage,
  });

  const GpsLocationSnapshot.off()
      : status = GpsFixStatus.off,
        coordinates = null,
        errorMessage = null;

  const GpsLocationSnapshot.acquiring()
      : status = GpsFixStatus.acquiring,
        coordinates = null,
        errorMessage = null;

  const GpsLocationSnapshot.locked(GpsCoordinates coords)
      : status = GpsFixStatus.locked,
        coordinates = coords,
        errorMessage = null;

  const GpsLocationSnapshot.denied([String? message])
      : status = GpsFixStatus.denied,
        coordinates = null,
        errorMessage = message;

  const GpsLocationSnapshot.unavailable([String? message])
      : status = GpsFixStatus.unavailable,
        coordinates = null,
        errorMessage = message;

  final GpsFixStatus status;
  final GpsCoordinates? coordinates;
  final String? errorMessage;

  bool get hasFix => status == GpsFixStatus.locked && coordinates != null;

  @override
  String toString() =>
      'GpsLocationSnapshot(status: $status, coords: $coordinates, err: $errorMessage)';

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is GpsLocationSnapshot &&
          status == other.status &&
          coordinates == other.coordinates &&
          errorMessage == other.errorMessage;

  @override
  int get hashCode => Object.hash(status, coordinates, errorMessage);
}

/// Strongly-typed outcome of requesting runtime location permission from the OS
/// or browser geolocation API.
enum GpsPermissionOutcome {
  /// Permission granted and location hardware/service can be queried.
  granted,

  /// Explicit user denial or OS restriction; callers may surface denied state.
  denied,

  /// Transient timeout, indoor lock failure, or missing hardware (e.g. desktop
  /// without GPS receiver or slow browser prompt); callers must NOT persist
  /// permanent opt-out or mislabel as [GpsFixStatus.denied].
  unavailable;

  bool get isGranted => this == GpsPermissionOutcome.granted;
}

/// Abstract cross-platform location service contract.
///
/// Implementations must adhere strictly to the zero-fake-fallback invariant:
/// if location permissions are denied or hardware is unavailable, return
/// [GpsFixStatus.denied] or [GpsFixStatus.unavailable] rather than synthetic
/// or default coordinates.
abstract interface class GpsLocationService {
  /// Requests runtime location permission if needed (`S20.7`).
  ///
  /// Distinguishes explicit [GpsPermissionOutcome.denied] from transient or
  /// hardware [GpsPermissionOutcome.unavailable].
  Future<GpsPermissionOutcome> requestLocationPermission();

  /// Queries the current position once from hardware or system geolocation.
  Future<GpsLocationSnapshot> queryCurrentLocation();

  /// Stream of location updates when active tracking is enabled.
  Stream<GpsLocationSnapshot> get locationStream;

  /// Releases platform or stream resources.
  void dispose();
}

/// Hermetic deterministic location service for widget, golden, and integration tests.
class DeterministicGpsLocationService implements GpsLocationService {
  DeterministicGpsLocationService({
    GpsLocationSnapshot initial = const GpsLocationSnapshot.off(),
    bool? permissionGrantedOverride,
    GpsPermissionOutcome? permissionOutcomeOverride,
    void Function()? onStreamListen,
    void Function()? onStreamCancel,
  })  : _current = initial,
        _permissionOutcomeOverride = permissionOutcomeOverride ??
            (permissionGrantedOverride != null
                ? (permissionGrantedOverride
                    ? GpsPermissionOutcome.granted
                    : GpsPermissionOutcome.denied)
                : null) {
    _controller = StreamController<GpsLocationSnapshot>.broadcast(
      onListen: () {
        _isListening = true;
        _streamListenCount += 1;
        onStreamListen?.call();
      },
      onCancel: () {
        _isListening = false;
        _streamCancelCount += 1;
        onStreamCancel?.call();
      },
    );
  }

  GpsLocationSnapshot _current;
  final GpsPermissionOutcome? _permissionOutcomeOverride;
  int _permissionRequestCount = 0;
  int _streamListenCount = 0;
  int _streamCancelCount = 0;
  bool _isListening = false;
  late final StreamController<GpsLocationSnapshot> _controller;

  GpsLocationSnapshot get currentSnapshot => _current;

  /// Number of times [requestLocationPermission] has been invoked.
  int get permissionRequestCount => _permissionRequestCount;

  /// Whether any subscriber is currently listening to [locationStream].
  bool get isListening => _isListening;

  /// Total number of `0 -> 1` listener activations on [locationStream].
  int get streamListenCount => _streamListenCount;

  /// Total number of `1 -> 0` listener cancellations on [locationStream].
  int get streamCancelCount => _streamCancelCount;

  void emitSnapshot(GpsLocationSnapshot snapshot) {
    _current = snapshot;
    if (!_controller.isClosed) {
      _controller.add(snapshot);
    }
  }

  @override
  Future<GpsPermissionOutcome> requestLocationPermission() async {
    _permissionRequestCount += 1;
    final override = _permissionOutcomeOverride;
    if (override != null) {
      return override;
    }
    return switch (_current.status) {
      GpsFixStatus.locked ||
      GpsFixStatus.acquiring =>
        GpsPermissionOutcome.granted,
      GpsFixStatus.denied || GpsFixStatus.off => GpsPermissionOutcome.denied,
      GpsFixStatus.unavailable => GpsPermissionOutcome.unavailable,
    };
  }

  @override
  Future<GpsLocationSnapshot> queryCurrentLocation() async => _current;

  @override
  Stream<GpsLocationSnapshot> get locationStream => _controller.stream;

  @override
  void dispose() {
    _controller.close();
  }
}

/// Riverpod provider for the platform-specific [GpsLocationService].
final gpsLocationServiceProvider = Provider<GpsLocationService>((ref) {
  final service = createPlatformGpsLocationService();
  ref.onDispose(service.dispose);
  return service;
});

/// Formats decimal degrees into a human-readable DMS string with optional altitude in Rust.
/// Example: `47°22'35"N 8°32'53"E 408m`.
String formatGpsDms(GpsCoordinates coordinates) => coordinates.altitudeM != null
    ? rust_meta.formatGpsDmsWithAltitude(
        latitude: coordinates.latitudeDeg,
        longitude: coordinates.longitudeDeg,
        altitudeM: coordinates.altitudeM,
      )
    : rust_meta.formatGpsDms(
        latitude: coordinates.latitudeDeg,
        longitude: coordinates.longitudeDeg,
      );

/// Formats decimal degrees with an explicit optional altitude into DMS notation in Rust.
String formatGpsDmsWithAltitude({
  required double latitude,
  required double longitude,
  double? altitudeM,
}) =>
    rust_meta.formatGpsDmsWithAltitude(
      latitude: latitude,
      longitude: longitude,
      altitudeM: altitudeM,
    );

/// Formats coordinates into standard 6-decimal ISO-6709 string representation in Rust.
/// Example: `+47.376900+008.541700+408.0/`.
String formatGpsIso6709(GpsCoordinates coordinates) =>
    rust_meta.formatGpsIso6709(
      latitude: coordinates.latitudeDeg,
      longitude: coordinates.longitudeDeg,
      altitudeM: coordinates.altitudeM,
    );
