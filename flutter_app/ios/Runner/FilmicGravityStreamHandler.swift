import CoreMotion
import Flutter
import UIKit

/// Streams the gravity vector and live OS display rotation
/// (`displayRotationDegrees`: `0`, `90`, `180`, `270` CCW matching Android
/// `Surface.ROTATION_* * 90`) on [FilmicCameraChannel.orientation].
///
/// Units of g; x → right edge, y → top edge, z → out of the screen; the
/// vector points toward the ground (upright portrait ≈ (0, -1, 0)). A minimal
/// `0.002 g` (`~0.11°`) per-axis deadband (matching Android
/// `GravityStreamHandler.kt`) suppresses stationary jitter from waking the
/// EventChannel while preserving cumulative tilt and immediate interface
/// rotation changes; Rust resolves capture orientation hysteresis.
final class FilmicGravityStreamHandler: NSObject, FlutterStreamHandler {
  private static let minGravityDeltaG: Double = 0.002
  private static let rotation0Degrees: Int = 0
  private static let rotation90Degrees: Int = 90
  private static let rotation180Degrees: Int = 180
  private static let rotation270Degrees: Int = 270

  private let motion = CMMotionManager()
  private var lastSample: (Double, Double, Double)?
  private var lastDisplayRotationDegrees: Int = 0
  private var activeSink: FlutterEventSink?
  private var activeSource: GravitySourceWire?
  private var orientationObserver: NSObjectProtocol?

  deinit {
    stopOrientationObserver()
  }

  /// Maps UIKit [UIInterfaceOrientation] to CCW display rotation degrees
  /// matching Android `Surface.ROTATION_* * 90`:
  /// - `.portrait` -> `0`
  /// - `.landscapeRight` (device rotated 90° CCW, top points left) -> `90`
  /// - `.portraitUpsideDown` -> `180`
  /// - `.landscapeLeft` (device rotated 90° CW, top points right) -> `270`
  static func displayRotationDegrees(for orientation: UIInterfaceOrientation) -> Int {
    switch orientation {
    case .landscapeRight:
      return rotation90Degrees
    case .portraitUpsideDown:
      return rotation180Degrees
    case .landscapeLeft:
      return rotation270Degrees
    case .portrait, .unknown:
      return rotation0Degrees
    @unknown default:
      return rotation0Degrees
    }
  }

  private func currentDisplayRotationDegrees() -> Int {
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    let activeScene =
      scenes.first(where: { $0.activationState == .foregroundActive }) ?? scenes.first
    guard let scene = activeScene else {
      return Self.rotation0Degrees
    }
    return Self.displayRotationDegrees(for: scene.interfaceOrientation)
  }

  func onListen(withArguments arguments: Any?, eventSink events: @escaping FlutterEventSink)
    -> FlutterError?
  {
    lastSample = nil
    lastDisplayRotationDegrees = currentDisplayRotationDegrees()
    activeSink = events
    stopOrientationObserver()
    if motion.isDeviceMotionAvailable {
      activeSource = .gravity
      startOrientationObserver()
      motion.deviceMotionUpdateInterval = FilmicIosCaptureConstants.gravityUpdateInterval
      motion.startDeviceMotionUpdates(to: .main) { [weak self] sample, error in
        self?.emit(
          vector: sample.map { ($0.gravity.x, $0.gravity.y, $0.gravity.z) }, error: error,
          source: .gravity, events: events)
      }
      return nil
    }
    if motion.isAccelerometerAvailable {
      activeSource = .accelerometer
      startOrientationObserver()
      motion.accelerometerUpdateInterval = FilmicIosCaptureConstants.gravityUpdateInterval
      motion.startAccelerometerUpdates(to: .main) { [weak self] sample, error in
        self?.emit(
          vector: sample.map { ($0.acceleration.x, $0.acceleration.y, $0.acceleration.z) },
          error: error, source: .accelerometer, events: events)
      }
      return nil
    }
    activeSink = nil
    activeSource = nil
    // Emit through the event sink (matching Android `GravityStreamHandler.kt`) rather than
    // returning a `FlutterError` from `onListen`, so Flutter's `EventChannel` delivers it to the
    // Dart stream's `onError` callback instead of reporting an uncaught activation exception.
    events(
      FilmicCameraError.gravityUnavailable("Device has no device-motion or accelerometer")
        .flutterError)
    return nil
  }

  func onCancel(withArguments arguments: Any?) -> FlutterError? {
    stopOrientationObserver()
    motion.stopDeviceMotionUpdates()
    motion.stopAccelerometerUpdates()
    lastSample = nil
    lastDisplayRotationDegrees = Self.rotation0Degrees
    activeSink = nil
    activeSource = nil
    return nil
  }

  private func startOrientationObserver() {
    orientationObserver = NotificationCenter.default.addObserver(
      forName: UIDevice.orientationDidChangeNotification,
      object: nil,
      queue: .main
    ) { [weak self] _ in
      self?.emitIfDisplayRotationChanged()
    }
  }

  private func stopOrientationObserver() {
    if let observer = orientationObserver {
      NotificationCenter.default.removeObserver(observer)
      orientationObserver = nil
    }
  }

  private func emitIfDisplayRotationChanged() {
    guard let events = activeSink, let source = activeSource else {
      return
    }
    let displayRot = currentDisplayRotationDegrees()
    guard displayRot != lastDisplayRotationDegrees else {
      return
    }
    lastDisplayRotationDegrees = displayRot
    let (x, y, z) = lastSample ?? (0.0, -1.0, 0.0)
    events([
      FilmicCameraKey.gravityX: x,
      FilmicCameraKey.gravityY: y,
      FilmicCameraKey.gravityZ: z,
      FilmicCameraKey.gravitySource: source.rawValue,
      FilmicCameraKey.displayRotationDegrees: displayRot,
    ])
  }

  private func emit(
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
    guard x.isFinite && y.isFinite && z.isFinite else {
      return
    }
    let displayRot = currentDisplayRotationDegrees()
    if let (lx, ly, lz) = lastSample,
      displayRot == lastDisplayRotationDegrees,
      abs(x - lx) < Self.minGravityDeltaG,
      abs(y - ly) < Self.minGravityDeltaG,
      abs(z - lz) < Self.minGravityDeltaG
    {
      return
    }
    lastSample = (x, y, z)
    lastDisplayRotationDegrees = displayRot
    events([
      FilmicCameraKey.gravityX: x,
      FilmicCameraKey.gravityY: y,
      FilmicCameraKey.gravityZ: z,
      FilmicCameraKey.gravitySource: source.rawValue,
      FilmicCameraKey.displayRotationDegrees: displayRot,
    ])
  }
}
