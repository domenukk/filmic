import AVFoundation
import AVKit
import Flutter
import UIKit

/// Titles, symbols, value formats and step sizes of the Camera Control overlay controls.
enum FilmicCameraControlConstants {
  static let zoomTitle = "Zoom"
  static let zoomSymbol = "plus.magnifyingglass"
  static let zoomValueFormat = "%.1f×"
  /// Detents per doubling of the zoom ratio, so the slider travels evenly in zoom-ratio space.
  static let zoomStepsPerDoubling = 12.0
  static let minZoomSliderValueCount = 2
  static let exposureTitle = "Exposure"
  static let exposureSymbol = "plusminus.circle"
  static let exposureValueFormat = "%+.1f EV"
  static let exposureStepsPerStop: Float = 3.0
  static let filmTitle = "Film"
  static let filmSymbol = "film"
}

/// Layout and current values of the Camera Control overlay, authored by Dart
/// (`syncCameraControls`). Zoom is expressed relative to the main camera (`1.0` = main lens),
/// so it stays meaningful across physical lens switches.
struct FilmicCameraControlsConfig: Equatable {
  var zoomMin: Double
  var zoomMax: Double
  var zoomStops: [Double]
  var zoomValue: Double
  var evMin: Double
  var evMax: Double
  var evValue: Double
  var filmStockNames: [String]
  var filmStockIndex: Int

  /// Whether `other` needs the same controls (ranges, detents and film titles), differing at
  /// most in the current values.
  func hasSameLayout(as other: FilmicCameraControlsConfig) -> Bool {
    zoomMin == other.zoomMin && zoomMax == other.zoomMax && zoomStops == other.zoomStops
      && evMin == other.evMin && evMax == other.evMax
      && filmStockNames == other.filmStockNames
  }

  /// Discrete zoom slider values from `zoomMin` to `zoomMax`: evenly spaced in zoom-ratio
  /// space, always containing the ends and every lens stop exactly.
  var zoomSliderValues: [Float] {
    guard zoomMin.isFinite, zoomMax.isFinite, zoomMin > 0.0, zoomMax > zoomMin else {
      return []
    }
    let stepsPerDoubling = FilmicCameraControlConstants.zoomStepsPerDoubling
    let halfStep = 0.5 / stepsPerDoubling
    let candidates =
      ([zoomMin, zoomMax] + zoomStops.filter { $0.isFinite && $0 >= zoomMin && $0 <= zoomMax })
      .sorted()
    var anchors: [Double] = []
    for candidate in candidates {
      if let last = anchors.last, abs(log2(candidate / last)) < halfStep {
        continue
      }
      anchors.append(candidate)
    }
    var values = anchors
    let firstStep = Int((log2(zoomMin) * stepsPerDoubling).rounded(.up))
    let lastStep = Int((log2(zoomMax) * stepsPerDoubling).rounded(.down))
    if firstStep <= lastStep {
      for step in firstStep...lastStep {
        let value = pow(2.0, Double(step) / stepsPerDoubling)
        if !anchors.contains(where: { abs(log2(value / $0)) < halfStep }) {
          values.append(value)
        }
      }
    }
    return values.sorted().map { Float($0) }
  }

  /// The entry of `values` nearest `target` in zoom-ratio space.
  static func nearestZoomValue(to target: Double, in values: [Float]) -> Float? {
    guard target.isFinite, target > 0.0 else {
      return values.first
    }
    return values.min { lhs, rhs in
      abs(log2(Double(lhs) / target)) < abs(log2(Double(rhs) / target))
    }
  }

  /// `evValue` snapped to the exposure slider's step and clamped to its range.
  var snappedEvValue: Float {
    let steps = FilmicCameraControlConstants.exposureStepsPerStop
    let snapped = (Float(evValue) * steps).rounded() / steps
    return min(max(snapped, Float(evMin)), Float(evMax))
  }
}

extension FilmicCameraControlsConfig {
  /// Decodes the `syncCameraControls` argument map.
  init(args: FilmicChannelArgs) throws {
    self.init(
      zoomMin: try args.requireDouble(FilmicCameraArg.zoomMin),
      zoomMax: try args.requireDouble(FilmicCameraArg.zoomMax),
      zoomStops: try args.optionalDoubleList(FilmicCameraArg.zoomStops) ?? [],
      zoomValue: try args.requireDouble(FilmicCameraArg.zoomFactor),
      evMin: try args.requireDouble(FilmicCameraArg.evMin),
      evMax: try args.requireDouble(FilmicCameraArg.evMax),
      evValue: try args.requireDouble(FilmicCameraArg.evStops),
      filmStockNames: try args.optionalStringList(FilmicCameraArg.filmStockNames) ?? [],
      filmStockIndex: try args.optionalInt(FilmicCameraArg.filmStockIndex) ?? 0
    )
  }
}

/// Coordinates iOS 17.2+ `AVCaptureEventInteraction` (physical Volume Up/Down shutter buttons
/// and iPhone 16/17 Camera Control / Photo button) and the iOS 18.0+ Camera Control overlay
/// (zoom, exposure and film stock controls).
///
/// The overlay controls are app-defined (`AVCaptureSlider` / `AVCaptureIndexPicker`), not the
/// system device sliders: they never touch `device.videoZoomFactor` or the device's exposure
/// bias, and they are not bound to one camera. Each change is reported to Dart, which applies
/// it through the same lens routing, software crop and exposure path as the on-screen controls.
final class FilmicHardwareShutterCoordinator: NSObject {
  var controlChannel: FlutterMethodChannel?
  var onHalfPress: (() -> Void)?
  var onCancelHalfPress: (() -> Void)?

  private let controlsStateLock = NSLock()
  private var controlsActiveFlag: Bool = false
  private var isEnabledFlag: Bool = true
  private var attachedInteraction: AnyObject?
  private weak var attachedView: UIView?

  // Camera Control overlay state; read and written on the session queue only.
  private var requestedControls: FilmicCameraControlsConfig?
  private var builtControls: FilmicCameraControlsConfig?
  private var zoomSliderValues: [Float] = []
  private var zoomSlider: AnyObject?
  private var exposureSlider: AnyObject?
  private var filmPicker: AnyObject?
  private weak var controlsSession: AVCaptureSession?
  private var controlsQueue: DispatchQueue?

  var isControlsActive: Bool {
    controlsStateLock.lock()
    defer { controlsStateLock.unlock() }
    return controlsActiveFlag
  }

  private func setControlsActive(_ active: Bool) {
    controlsStateLock.lock()
    controlsActiveFlag = active
    controlsStateLock.unlock()
  }

  var isEnabled: Bool {
    get { isEnabledFlag }
    set {
      isEnabledFlag = newValue
      DispatchQueue.main.async { [weak self] in
        self?.syncInteractionStateOnMain()
      }
    }
  }

  func attachIfPossible() {
    DispatchQueue.main.async { [weak self] in
      self?.syncInteractionStateOnMain()
    }
  }

  private func syncInteractionStateOnMain() {
    guard #available(iOS 17.2, *) else { return }
    guard let rootView = Self.findActiveFlutterView() else { return }
    if attachedView !== rootView || attachedInteraction == nil {
      if let oldView = attachedView,
        let oldInteraction = attachedInteraction as? UIInteraction
      {
        oldView.removeInteraction(oldInteraction)
      }
      let interaction = AVCaptureEventInteraction(
        primary: { [weak self] event in
          self?.handleCaptureEvent(phase: event.phase)
        },
        secondary: { [weak self] event in
          self?.handleCaptureEvent(phase: event.phase)
        }
      )
      interaction.isEnabled = isEnabledFlag
      rootView.addInteraction(interaction)
      attachedView = rootView
      attachedInteraction = interaction
    } else if let interaction = attachedInteraction as? AVCaptureEventInteraction {
      interaction.isEnabled = isEnabledFlag
    }
  }

  @available(iOS 17.2, *)
  private func handleCaptureEvent(phase: AVCaptureEventPhase) {
    guard isEnabledFlag else { return }
    switch phase {
    case .began:
      onHalfPress?()
      dispatchShutterEvent(action: .halfPressFocus)
    case .ended:
      dispatchShutterEvent(action: .triggerShutter)
    case .cancelled:
      onCancelHalfPress?()
      dispatchShutterEvent(action: .cancelHalfPress)
    @unknown default:
      break
    }
  }

  /// Attaches the Camera Control overlay to `session`, building it from the most recent
  /// `syncControls` request (nothing is added until Dart has sent one). Must run on `queue`.
  func configureSessionControls(session: AVCaptureSession, queue: DispatchQueue) {
    controlsSession = session
    controlsQueue = queue
    builtControls = nil
    applyRequestedControls()
  }

  /// Stores Dart's requested overlay layout and values and applies them. Must run on the
  /// session queue (the controls' action queue).
  func syncControls(_ config: FilmicCameraControlsConfig) {
    requestedControls = config
    applyRequestedControls()
  }

  /// Rebuilds the overlay when its layout changed, else only moves the control values. While
  /// the user operates Camera Control nothing is touched; the request is applied when the
  /// overlay closes (`sessionControlsDidBecomeInactive`).
  private func applyRequestedControls() {
    guard #available(iOS 18.0, *),
      let session = controlsSession,
      let queue = controlsQueue,
      let requested = requestedControls,
      session.supportsControls,
      !isControlsActive
    else {
      return
    }
    if let built = builtControls, built.hasSameLayout(as: requested), !session.controls.isEmpty {
      updateControlValues(requested)
    } else {
      rebuildControls(requested, session: session, queue: queue)
    }
    builtControls = requested
  }

  @available(iOS 18.0, *)
  private func rebuildControls(
    _ config: FilmicCameraControlsConfig,
    session: AVCaptureSession,
    queue: DispatchQueue
  ) {
    session.beginConfiguration()
    defer { session.commitConfiguration() }
    for existing in session.controls {
      session.removeControl(existing)
    }
    zoomSlider = nil
    exposureSlider = nil
    filmPicker = nil

    let zoomValues = config.zoomSliderValues
    zoomSliderValues = zoomValues
    if zoomValues.count >= FilmicCameraControlConstants.minZoomSliderValueCount {
      let slider = AVCaptureSlider(
        FilmicCameraControlConstants.zoomTitle,
        symbolName: FilmicCameraControlConstants.zoomSymbol,
        values: zoomValues
      )
      slider.localizedValueFormat = FilmicCameraControlConstants.zoomValueFormat
      slider.prominentValues = config.zoomStops.compactMap {
        FilmicCameraControlsConfig.nearestZoomValue(to: $0, in: zoomValues)
      }
      slider.setActionQueue(queue) { [weak self] zoom in
        self?.dispatchShutterEvent(
          action: .zoomChanged,
          extra: [FilmicCameraArg.zoomFactor: Double(zoom)]
        )
      }
      if session.canAddControl(slider) {
        session.addControl(slider)
        zoomSlider = slider
      }
    }

    if config.evMax > config.evMin {
      let slider = AVCaptureSlider(
        FilmicCameraControlConstants.exposureTitle,
        symbolName: FilmicCameraControlConstants.exposureSymbol,
        in: Float(config.evMin)...Float(config.evMax),
        step: 1.0 / FilmicCameraControlConstants.exposureStepsPerStop
      )
      slider.localizedValueFormat = FilmicCameraControlConstants.exposureValueFormat
      slider.setActionQueue(queue) { [weak self] evStops in
        self?.dispatchShutterEvent(
          action: .exposureBiasChanged,
          extra: [FilmicCameraArg.evStops: Double(evStops)]
        )
      }
      if session.canAddControl(slider) {
        session.addControl(slider)
        exposureSlider = slider
      }
    }

    if !config.filmStockNames.isEmpty {
      let picker = AVCaptureIndexPicker(
        FilmicCameraControlConstants.filmTitle,
        symbolName: FilmicCameraControlConstants.filmSymbol,
        localizedIndexTitles: config.filmStockNames
      )
      picker.setActionQueue(queue) { [weak self] index in
        self?.dispatchShutterEvent(
          action: .filmStockSelected,
          extra: [FilmicCameraArg.filmStockIndex: index]
        )
      }
      if session.canAddControl(picker) {
        session.addControl(picker)
        filmPicker = picker
      }
    }

    session.setControlsDelegate(self, queue: queue)
    updateControlValues(config)
  }

  @available(iOS 18.0, *)
  private func updateControlValues(_ config: FilmicCameraControlsConfig) {
    if let slider = zoomSlider as? AVCaptureSlider,
      let zoom = FilmicCameraControlsConfig.nearestZoomValue(
        to: config.zoomValue, in: zoomSliderValues),
      slider.value != zoom
    {
      slider.value = zoom
    }
    if let slider = exposureSlider as? AVCaptureSlider {
      let evStops = config.snappedEvValue
      if slider.value != evStops {
        slider.value = evStops
      }
    }
    if let picker = filmPicker as? AVCaptureIndexPicker,
      config.filmStockIndex >= 0,
      config.filmStockIndex < picker.numberOfIndexes,
      picker.selectedIndex != config.filmStockIndex
    {
      picker.selectedIndex = config.filmStockIndex
    }
  }

  private func dispatchShutterEvent(
    action: HardwareShutterActionWire,
    extra: [String: Any] = [:]
  ) {
    var payload = extra
    payload[FilmicCameraArg.shutterAction] = action.rawValue
    DispatchQueue.main.async { [weak self] in
      self?.controlChannel?.invokeMethod(
        FilmicCameraMethod.onHardwareShutterEvent.rawValue,
        arguments: payload
      )
    }
  }

  private static func findActiveFlutterView() -> UIView? {
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    for scene in scenes {
      if let keyWindow = scene.windows.first(where: { $0.isKeyWindow }),
        let rootVC = keyWindow.rootViewController
      {
        return rootVC.view
      }
      if let firstWindow = scene.windows.first,
        let rootVC = firstWindow.rootViewController
      {
        return rootVC.view
      }
    }
    return nil
  }
}

@available(iOS 18.0, *)
extension FilmicHardwareShutterCoordinator: AVCaptureSessionControlsDelegate {
  func sessionControlsDidBecomeActive(_ session: AVCaptureSession) {
    setControlsActive(true)
  }

  func sessionControlsWillEnterFullscreenAppearance(_ session: AVCaptureSession) {}

  func sessionControlsWillExitFullscreenAppearance(_ session: AVCaptureSession) {}

  func sessionControlsDidBecomeInactive(_ session: AVCaptureSession) {
    setControlsActive(false)
    applyRequestedControls()
  }
}
