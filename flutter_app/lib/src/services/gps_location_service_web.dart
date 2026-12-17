import 'dart:async';
import 'dart:js_interop';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import 'gps_location_service.dart';

/// Instantiates the web browser W3C location service.
GpsLocationService createPlatformGpsLocationService() =>
    WebGpsLocationService();

/// Cross-platform browser GPS location service leveraging the W3C Geolocation API.
class WebGpsLocationService implements GpsLocationService {
  WebGpsLocationService() {
    _controller = StreamController<GpsLocationSnapshot>.broadcast(
      onListen: _startWatching,
      onCancel: _stopWatching,
    );
  }

  static const int _w3cErrorPermissionDenied = 1;
  static const int _w3cErrorPositionUnavailable = 2;
  static const int _w3cErrorTimeout = 3;
  static const bool _webGeolocationHighAccuracy = true;
  static const int _watchTimeoutMs = 10000;
  static const int _watchMaxAgeMs = 3000;
  static const int _queryTimeoutMs = 10000;
  static const int _queryMaxAgeMs = 5000;
  static const int _queryFutureTimeoutMs = 11000;

  late final StreamController<GpsLocationSnapshot> _controller;
  int? _watchId;
  GpsLocationSnapshot? _lastSnapshot;

  @override
  Stream<GpsLocationSnapshot> get locationStream => _controller.stream;

  @override
  Future<GpsPermissionOutcome> requestLocationPermission() async {
    final snapshot = await queryCurrentLocation();
    return switch (snapshot.status) {
      GpsFixStatus.locked ||
      GpsFixStatus.acquiring =>
        GpsPermissionOutcome.granted,
      GpsFixStatus.denied => GpsPermissionOutcome.denied,
      GpsFixStatus.unavailable ||
      GpsFixStatus.off =>
        GpsPermissionOutcome.unavailable,
    };
  }

  void _startWatching() {
    if (_watchId != null) {
      return;
    }
    _lastSnapshot = null;
    final geo = _getGeolocation();
    if (geo == null) {
      const snapshot = GpsLocationSnapshot.unavailable(
        'W3C Geolocation API is not supported in this browser context',
      );
      _emitIfChanged(snapshot);
      return;
    }

    try {
      _watchId = geo.watchPosition(
        (web.GeolocationPosition position) {
          _emitIfChanged(_parsePosition(position));
        }.toJS,
        (web.GeolocationPositionError error) {
          _emitIfChanged(_mapGeolocationError(error));
        }.toJS,
        web.PositionOptions(
          enableHighAccuracy: _webGeolocationHighAccuracy,
          timeout: _watchTimeoutMs,
          maximumAge: _watchMaxAgeMs,
        ),
      );
    } on Object catch (err, stackTrace) {
      debugPrint(
        'WebGpsLocationService: watchPosition threw synchronously: $err\n$stackTrace',
      );
      _emitIfChanged(GpsLocationSnapshot.unavailable(err.toString()));
    }
  }

  void _stopWatching() {
    _lastSnapshot = null;
    final watchId = _watchId;
    if (watchId != null) {
      try {
        _getGeolocation()?.clearWatch(watchId);
      } on Object catch (err, stackTrace) {
        debugPrint(
          'WebGpsLocationService: clearWatch threw: $err\n$stackTrace',
        );
      }
      _watchId = null;
    }
  }

  @override
  Future<GpsLocationSnapshot> queryCurrentLocation() {
    final completer = Completer<GpsLocationSnapshot>();

    final geo = _getGeolocation();
    if (geo == null) {
      const snapshot = GpsLocationSnapshot.unavailable(
        'W3C Geolocation API is not supported in this browser context',
      );
      _emitIfChanged(snapshot);
      return Future<GpsLocationSnapshot>.value(snapshot);
    }

    try {
      geo.getCurrentPosition(
        (web.GeolocationPosition position) {
          final snapshot = _parsePosition(position);
          _emitIfChanged(snapshot);
          if (!completer.isCompleted) {
            completer.complete(snapshot);
          }
        }.toJS,
        (web.GeolocationPositionError error) {
          final snapshot = _mapGeolocationError(error);
          _emitIfChanged(snapshot);
          if (!completer.isCompleted) {
            completer.complete(snapshot);
          }
        }.toJS,
        web.PositionOptions(
          enableHighAccuracy: _webGeolocationHighAccuracy,
          timeout: _queryTimeoutMs,
          maximumAge: _queryMaxAgeMs,
        ),
      );
    } on Object catch (err, stackTrace) {
      debugPrint(
        'WebGpsLocationService: getCurrentPosition threw synchronously: $err\n$stackTrace',
      );
      final snapshot = GpsLocationSnapshot.unavailable(err.toString());
      _emitIfChanged(snapshot);
      if (!completer.isCompleted) {
        completer.complete(snapshot);
      }
    }

    return completer.future.timeout(
      const Duration(milliseconds: _queryFutureTimeoutMs),
      onTimeout: () {
        const timeoutSnapshot = GpsLocationSnapshot.unavailable(
          'Geolocation query timed out waiting for browser callback',
        );
        _emitIfChanged(timeoutSnapshot);
        return timeoutSnapshot;
      },
    );
  }

  static GpsLocationSnapshot _parsePosition(web.GeolocationPosition position) {
    final coords = position.coords;
    final lat = coords.latitude.toDouble();
    final lon = coords.longitude.toDouble();
    if (!lat.isFinite || !lon.isFinite) {
      return const GpsLocationSnapshot.unavailable(
        'Invalid non-finite GPS coordinates',
      );
    }
    final alt = coords.altitude?.toDouble();
    final rawTimestampMs = position.timestamp;
    final timestampS = BigInt.from(
      rawTimestampMs > 0
          ? rawTimestampMs ~/ Duration.millisecondsPerSecond
          : DateTime.now().millisecondsSinceEpoch ~/
              Duration.millisecondsPerSecond,
    );

    final gpsCoords = GpsCoordinates(
      latitudeDeg: lat,
      longitudeDeg: lon,
      altitudeM: (alt != null && alt.isFinite) ? alt : null,
      timestampUtcUnixS: timestampS,
    );
    return GpsLocationSnapshot.locked(gpsCoords);
  }

  static GpsLocationSnapshot _mapGeolocationError(
    web.GeolocationPositionError error,
  ) {
    final code = error.code;
    return switch (code) {
      _w3cErrorPermissionDenied => GpsLocationSnapshot.denied(error.message),
      _w3cErrorPositionUnavailable => GpsLocationSnapshot.unavailable(
          error.message.isNotEmpty ? error.message : 'Position unavailable',
        ),
      _w3cErrorTimeout => GpsLocationSnapshot.unavailable(
          error.message.isNotEmpty ? error.message : 'Geolocation timeout',
        ),
      _ => GpsLocationSnapshot.unavailable(error.message),
    };
  }

  web.Geolocation? _getGeolocation() {
    try {
      return web.window.navigator.geolocation;
    } on Object catch (err, stackTrace) {
      debugPrint(
        'WebGpsLocationService: failed to access window.navigator.geolocation: $err\n$stackTrace',
      );
      return null;
    }
  }

  void _emitIfChanged(GpsLocationSnapshot snapshot) {
    if (_lastSnapshot == snapshot) {
      return;
    }
    _lastSnapshot = snapshot;
    if (!_controller.isClosed) {
      _controller.add(snapshot);
    }
  }

  @override
  void dispose() {
    _stopWatching();
    if (!_controller.isClosed) {
      _controller.close();
    }
  }
}
