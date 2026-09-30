import CoreMotion
import Flutter

/// Streams the gravity vector on [FilmicCameraChannel.orientation].
///
/// Units of g; x → right edge, y → top edge, z → out of the screen; the
/// vector points toward the ground (upright portrait ≈ (0, -1, 0)). This is
/// CoreMotion's native convention, so samples are forwarded unfiltered; Rust
/// resolves the capture orientation.
final class FilmicGravityStreamHandler: NSObject, FlutterStreamHandler {
  private let motion = CMMotionManager()

  func onListen(withArguments arguments: Any?, eventSink events: @escaping FlutterEventSink)
    -> FlutterError?
  {
    if motion.isDeviceMotionAvailable {
      motion.deviceMotionUpdateInterval = FilmicIosCaptureConstants.gravityUpdateInterval
      motion.startDeviceMotionUpdates(to: .main) { sample, error in
        Self.emit(
          vector: sample.map { ($0.gravity.x, $0.gravity.y, $0.gravity.z) }, error: error,
          source: .gravity, events: events)
      }
      return nil
    }
    if motion.isAccelerometerAvailable {
      motion.accelerometerUpdateInterval = FilmicIosCaptureConstants.gravityUpdateInterval
      motion.startAccelerometerUpdates(to: .main) { sample, error in
        Self.emit(
          vector: sample.map { ($0.acceleration.x, $0.acceleration.y, $0.acceleration.z) },
          error: error, source: .accelerometer, events: events)
      }
      return nil
    }
    return FilmicCameraError.gravityUnavailable("Device has no device-motion or accelerometer")
      .flutterError
  }

  func onCancel(withArguments arguments: Any?) -> FlutterError? {
    motion.stopDeviceMotionUpdates()
    motion.stopAccelerometerUpdates()
    return nil
  }

  private static func emit(
    vector: (Double, Double, Double)?, error: Error?, source: GravitySourceWire,
    events: FlutterEventSink
  ) {
    if let error = error {
      events(
        FilmicCameraError.gravityUnavailable("\(source.rawValue): \(error.localizedDescription)")
          .flutterError)
      return
    }
    guard let (x, y, z) = vector else {
      events(
        FilmicCameraError.gravityUnavailable("\(source.rawValue): update carried no sample")
          .flutterError)
      return
    }
    events([
      FilmicCameraKey.gravityX: x,
      FilmicCameraKey.gravityY: y,
      FilmicCameraKey.gravityZ: z,
      FilmicCameraKey.gravitySource: source.rawValue,
    ])
  }
}
