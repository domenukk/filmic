import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'gps_location_service.dart';
import 'hardware_camera_channel.dart';

/// Instantiates the native platform location service.
GpsLocationService createPlatformGpsLocationService() =>
    NativeGpsLocationService();

/// Native Android / iOS / Desktop GPS location service communicating over MethodChannel.
class NativeGpsLocationService implements GpsLocationService {
  NativeGpsLocationService({
    MethodChannel? channelOverride,
    bool? isMobileOverride,
  })  : _channel = channelOverride ??
            const MethodChannel(HardwareCameraChannelName.control),
        _isMobile = isMobileOverride ??
            (channelOverride != null ||
                Platform.isAndroid ||
                Platform.isIOS ||
                Platform.isMacOS) {
    _controller = StreamController<GpsLocationSnapshot>.broadcast(
      onListen: _onListen,
      onCancel: _onCancel,
    );
  }

  final MethodChannel _channel;
  final bool _isMobile;
  late final StreamController<GpsLocationSnapshot> _controller;
  Timer? _periodicPollTimer;
  GpsLocationSnapshot? _lastSnapshot;

  static const Duration _pollInterval = Duration(seconds: 2);

  @override
  Stream<GpsLocationSnapshot> get locationStream => _controller.stream;

  @override
  Future<GpsPermissionOutcome> requestLocationPermission() async {
    if (!_isMobile) {
      const snapshot = GpsLocationSnapshot.unavailable(
        'Physical GPS receiver not available on desktop host',
      );
      _emitIfChanged(snapshot);
      return GpsPermissionOutcome.unavailable;
    }
    try {
      final raw = await _channel.invokeMethod<Object?>(
        HardwareCameraMethod.requestLocationPermission.wire,
      );
      final outcome = switch (raw) {
        final bool flag =>
          flag ? GpsPermissionOutcome.granted : GpsPermissionOutcome.denied,
        final Map<Object?, Object?> map => switch (HardwareGpsStatus.fromWire(
            map[HardwareCameraKey.status] as String?,
          )) {
            HardwareGpsStatus.locked => GpsPermissionOutcome.granted,
            HardwareGpsStatus.denied => GpsPermissionOutcome.denied,
            HardwareGpsStatus.unavailable => GpsPermissionOutcome.unavailable,
          },
        _ => GpsPermissionOutcome.unavailable,
      };
      if (outcome == GpsPermissionOutcome.denied) {
        const snapshot = GpsLocationSnapshot.denied(
          'Location permission declined',
        );
        _emitIfChanged(snapshot);
      } else if (outcome == GpsPermissionOutcome.unavailable) {
        const snapshot = GpsLocationSnapshot.unavailable(
          'Location services unavailable',
        );
        _emitIfChanged(snapshot);
      }
      return outcome;
    } on PlatformException catch (err, st) {
      debugPrint(
        'NativeGpsLocationService: requestLocationPermission platform exception: $err\n$st',
      );
      return GpsPermissionOutcome.unavailable;
    } on MissingPluginException catch (err, st) {
      debugPrint(
        'NativeGpsLocationService: requestLocationPermission missing plugin: $err\n$st',
      );
      return GpsPermissionOutcome.unavailable;
    }
  }

  void _invokeMobileLocationControl(HardwareCameraMethod method) {
    if (!_isMobile) {
      return;
    }
    unawaited(
      _channel.invokeMethod<void>(method.wire).catchError(
        (Object err, StackTrace st) {
          debugPrint(
            'NativeGpsLocationService: ${method.wire} error: $err\n$st',
          );
        },
      ),
    );
  }

  void _onListen() {
    _lastSnapshot = null;
    _periodicPollTimer?.cancel();
    if (!_isMobile) {
      unawaited(queryCurrentLocation());
      return;
    }
    _invokeMobileLocationControl(HardwareCameraMethod.startLocationUpdates);
    unawaited(queryCurrentLocation());
    _periodicPollTimer = Timer.periodic(
      _pollInterval,
      (_) => unawaited(queryCurrentLocation()),
    );
  }

  void _onCancel() {
    _periodicPollTimer?.cancel();
    _periodicPollTimer = null;
    _lastSnapshot = null;
    _invokeMobileLocationControl(HardwareCameraMethod.stopLocationUpdates);
  }

  @override
  Future<GpsLocationSnapshot> queryCurrentLocation() async {
    if (!_isMobile) {
      // Desktop Linux/macOS/Windows without hardware GPS module: honestly report unavailable
      return _emitAndReturn(
        const GpsLocationSnapshot.unavailable(
          'Physical GPS receiver not available on desktop host',
        ),
      );
    }

    try {
      final rawResult = await _channel.invokeMethod<Map<Object?, Object?>>(
        HardwareCameraMethod.queryGpsLocation.wire,
      );
      if (rawResult == null) {
        return _emitAndReturn(
          const GpsLocationSnapshot.unavailable(
            'No response from location hardware',
          ),
        );
      }

      final gpsStatus = HardwareGpsStatus.fromWire(
        rawResult[HardwareCameraKey.status] as String?,
      );
      switch (gpsStatus) {
        case HardwareGpsStatus.denied:
          return _emitAndReturn(
            const GpsLocationSnapshot.denied('Location permission declined'),
          );
        case HardwareGpsStatus.unavailable:
          return _emitAndReturn(
            const GpsLocationSnapshot.unavailable(
              'No valid satellite/network fix',
            ),
          );
        case HardwareGpsStatus.locked:
          break;
      }

      final lat = (rawResult[HardwareCameraKey.latitude] as num?)?.toDouble();
      final lon = (rawResult[HardwareCameraKey.longitude] as num?)?.toDouble();
      if (lat == null || lon == null || !lat.isFinite || !lon.isFinite) {
        return _emitAndReturn(
          const GpsLocationSnapshot.unavailable(
            'Malformed coordinates from GPS driver',
          ),
        );
      }

      final alt = (rawResult[HardwareCameraKey.altitude] as num?)?.toDouble();
      final timeNum = rawResult[HardwareCameraKey.timestampUtcS] as num?;
      final timeUnixS = timeNum != null ? BigInt.from(timeNum.toInt()) : null;

      final coords = GpsCoordinates(
        latitudeDeg: lat,
        longitudeDeg: lon,
        altitudeM: (alt != null && alt.isFinite) ? alt : null,
        timestampUtcUnixS: timeUnixS,
      );

      return _emitAndReturn(GpsLocationSnapshot.locked(coords));
    } on PlatformException catch (err, st) {
      debugPrint(
        'NativeGpsLocationService: queryCurrentLocation platform exception: $err\n$st',
      );
      return _emitAndReturn(
        GpsLocationSnapshot.unavailable(err.message ?? err.code),
      );
    } on MissingPluginException catch (err, st) {
      debugPrint(
        'NativeGpsLocationService: queryCurrentLocation missing plugin: $err\n$st',
      );
      return _emitAndReturn(
        const GpsLocationSnapshot.unavailable('Hardware camera plugin missing'),
      );
    }
  }

  GpsLocationSnapshot _emitAndReturn(GpsLocationSnapshot snapshot) {
    _emitIfChanged(snapshot);
    return snapshot;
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
    _onCancel();
    _controller.close();
  }
}
