import AVFoundation
import Flutter
import Foundation

/// Immutable snapshot of iOS system thermal state and camera system pressure telemetry.
struct FilmicThermalPressureSnapshot: Equatable {
  /// Full bitmap preview scale (`720×960`) when thermals are nominal.
  static let nominalPreviewScale = 1.0
  /// Gentle step-down (`0.8×` linear -> `576×768`, `0.64×` pixels) when device warms to `fair`.
  static let fairPreviewScale = 0.8
  /// Stronger step-down (`2/3×` linear -> `480×640`, `0.44×` pixels) under `serious`/`critical`.
  static let elevatedPreviewScale = 2.0 / 3.0

  private static let nominalWire = "nominal"
  private static let fairWire = "fair"

  let thermalState: String
  let systemPressureLevel: String
  let systemPressureFactors: [String]

  /// Combined thermal severity rank (`0` nominal, `1` fair, `2` serious/critical/shutdown).
  private var severityRank: Int {
    max(Self.rank(of: thermalState), Self.rank(of: systemPressureLevel))
  }

  private static func rank(of wire: String) -> Int {
    switch wire {
    case nominalWire: return 0
    case fairWire: return 1
    default: return 2
    }
  }

  /// Target linear scale applied to live bitmap preview dimensions (never alters photo/video capture).
  var effectivePreviewScale: Double {
    switch severityRank {
    case 0: return Self.nominalPreviewScale
    case 1: return Self.fairPreviewScale
    default: return Self.elevatedPreviewScale
    }
  }

  /// Whether live viewfinder grading should drop modest secondary blur/clarity passes to hold 30 FPS.
  var shouldThrottlePreviewPasses: Bool {
    severityRank >= 1
  }

  var channelMap: [String: Any] {
    [
      FilmicCameraKey.thermalState: thermalState,
      FilmicCameraKey.systemPressureLevel: systemPressureLevel,
      FilmicCameraKey.systemPressureFactors: systemPressureFactors,
    ]
  }
}

/// Observes `ProcessInfo.thermalStateDidChangeNotification` and `AVCaptureDevice.systemPressureState`
/// on iOS, exposing a lock-protected snapshot for `pollPreviewFrame` / `capabilities()` and
/// emitting live change notifications over the Flutter telemetry `EventChannel` and control channel.
final class FilmicThermalTelemetryMonitor: NSObject, FlutterStreamHandler {
  private enum ThermalStateWire: String {
    case nominal
    case fair
    case serious
    case critical
  }

  private enum PressureLevelWire: String {
    case nominal
    case fair
    case serious
    case critical
    case shutdown
  }

  private enum PressureFactorWire: String {
    case systemTemperature
    case peakPower
    case depthModuleTemperature
    case cameraTemperature
  }

  private let lock = NSLock()
  private var thermalObserver: NSObjectProtocol?
  private var pressureObservation: NSKeyValueObservation?
  private var observationGeneration: UInt64 = 0
  private var eventSink: FlutterEventSink?
  private var latestSnapshot: FilmicThermalPressureSnapshot
  weak var controlChannel: FlutterMethodChannel?
  /// Optional native observer invoked on thermal or camera system pressure transitions.
  var onSnapshotChanged: ((FilmicThermalPressureSnapshot) -> Void)?

  override init() {
    // Reading ProcessInfo.thermalState at init is required by Apple before observing
    // thermalStateDidChangeNotification so initial notifications fire reliably.
    let initialThermal = Self.wireThermalState(ProcessInfo.processInfo.thermalState)
    latestSnapshot = FilmicThermalPressureSnapshot(
      thermalState: initialThermal,
      systemPressureLevel: PressureLevelWire.nominal.rawValue,
      systemPressureFactors: []
    )
    super.init()
    thermalObserver = NotificationCenter.default.addObserver(
      forName: ProcessInfo.thermalStateDidChangeNotification,
      object: nil,
      queue: nil
    ) { [weak self] _ in
      self?.handleThermalStateChanged()
    }
  }

  deinit {
    if let observer = thermalObserver {
      NotificationCenter.default.removeObserver(observer)
      thermalObserver = nil
    }
    lock.lock()
    observationGeneration &+= 1
    let oldObservation = pressureObservation
    pressureObservation = nil
    lock.unlock()
    oldObservation?.invalidate()
  }

  /// Current thermal and camera system pressure snapshot (safe to call from any thread).
  func currentSnapshot() -> FilmicThermalPressureSnapshot {
    lock.lock()
    defer { lock.unlock() }
    return latestSnapshot
  }

  /// Attaches KVO on `device.systemPressureState` (replacing any prior device observation).
  /// Passing `nil` clears device pressure observation back to nominal on session teardown.
  func observe(device: AVCaptureDevice?) {
    lock.lock()
    observationGeneration &+= 1
    let myGeneration = observationGeneration
    let oldObservation = pressureObservation
    pressureObservation = nil
    lock.unlock()
    oldObservation?.invalidate()

    guard let targetDevice = device else {
      updateSnapshot(
        thermalState: Self.wireThermalState(ProcessInfo.processInfo.thermalState),
        pressureLevel: PressureLevelWire.nominal.rawValue,
        pressureFactors: []
      )
      return
    }

    let observation = targetDevice.observe(\.systemPressureState, options: [.initial, .new]) {
      [weak self] observedDevice, change in
      guard let self = self else { return }
      self.lock.lock()
      let isCurrent = (self.observationGeneration == myGeneration)
      self.lock.unlock()
      guard isCurrent else { return }
      let state = change.newValue ?? observedDevice.systemPressureState
      self.updateSnapshot(
        thermalState: Self.wireThermalState(ProcessInfo.processInfo.thermalState),
        pressureLevel: Self.wirePressureLevel(state.level),
        pressureFactors: Self.wirePressureFactors(state.factors)
      )
    }

    let displacedObservation: NSKeyValueObservation?
    lock.lock()
    if observationGeneration == myGeneration {
      displacedObservation = pressureObservation
      pressureObservation = observation
    } else {
      displacedObservation = observation
    }
    lock.unlock()
    displacedObservation?.invalidate()
  }

  // MARK: - FlutterStreamHandler

  func onListen(withArguments arguments: Any?, eventSink events: @escaping FlutterEventSink)
    -> FlutterError?
  {
    lock.lock()
    eventSink = events
    let snapshot = latestSnapshot
    lock.unlock()
    DispatchQueue.main.async {
      events(snapshot.channelMap)
    }
    return nil
  }

  func onCancel(withArguments arguments: Any?) -> FlutterError? {
    lock.lock()
    eventSink = nil
    lock.unlock()
    return nil
  }

  // MARK: - Helpers

  private func handleThermalStateChanged() {
    let thermal = Self.wireThermalState(ProcessInfo.processInfo.thermalState)
    lock.lock()
    let currentLevel = latestSnapshot.systemPressureLevel
    let currentFactors = latestSnapshot.systemPressureFactors
    lock.unlock()
    updateSnapshot(
      thermalState: thermal,
      pressureLevel: currentLevel,
      pressureFactors: currentFactors
    )
  }

  private func updateSnapshot(
    thermalState: String,
    pressureLevel: String,
    pressureFactors: [String]
  ) {
    let updated = FilmicThermalPressureSnapshot(
      thermalState: thermalState,
      systemPressureLevel: pressureLevel,
      systemPressureFactors: pressureFactors
    )
    lock.lock()
    let changed = updated != latestSnapshot
    latestSnapshot = updated
    let sink = eventSink
    let channel = controlChannel
    let listener = onSnapshotChanged
    lock.unlock()

    guard changed else { return }
    listener?(updated)
    let payload = updated.channelMap
    DispatchQueue.main.async {
      sink?(payload)
      channel?.invokeMethod(
        FilmicCameraMethod.onThermalPressureChanged.rawValue,
        arguments: payload
      )
    }
  }

  static func wireThermalState(_ state: ProcessInfo.ThermalState) -> String {
    switch state {
    case .nominal:
      return ThermalStateWire.nominal.rawValue
    case .fair:
      return ThermalStateWire.fair.rawValue
    case .serious:
      return ThermalStateWire.serious.rawValue
    case .critical:
      return ThermalStateWire.critical.rawValue
    @unknown default:
      return ThermalStateWire.nominal.rawValue
    }
  }

  static func wirePressureLevel(_ level: AVCaptureDevice.SystemPressureState.Level) -> String {
    switch level {
    case .nominal:
      return PressureLevelWire.nominal.rawValue
    case .fair:
      return PressureLevelWire.fair.rawValue
    case .serious:
      return PressureLevelWire.serious.rawValue
    case .critical:
      return PressureLevelWire.critical.rawValue
    case .shutdown:
      return PressureLevelWire.shutdown.rawValue
    default:
      return PressureLevelWire.nominal.rawValue
    }
  }

  static func wirePressureFactors(
    _ factors: AVCaptureDevice.SystemPressureState.Factors
  ) -> [String] {
    var result: [String] = []
    if factors.contains(.systemTemperature) {
      result.append(PressureFactorWire.systemTemperature.rawValue)
    }
    if factors.contains(.peakPower) {
      result.append(PressureFactorWire.peakPower.rawValue)
    }
    if factors.contains(.depthModuleTemperature) {
      result.append(PressureFactorWire.depthModuleTemperature.rawValue)
    }
    if #available(iOS 17.0, *), factors.contains(.cameraTemperature) {
      result.append(PressureFactorWire.cameraTemperature.rawValue)
    }
    return result
  }
}
