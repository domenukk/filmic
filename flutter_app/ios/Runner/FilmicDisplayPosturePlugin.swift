import Flutter
import UIKit

/// Canonical hinge state reported to Flutter and `FilmicCameraDevices`.
enum FilmicDisplayHingeStatus: String, Equatable {
  case unknown = "unknown"
  case closed = "closed"
  case partiallyOpen = "partiallyOpen"
  case fullyOpen = "fullyOpen"
}

/// Immutable snapshot of display hinge state and UIKit reserved regions in logical points.
struct FilmicDisplayPostureSnapshot: Equatable {
  let hingeStatus: FilmicDisplayHingeStatus
  let hingeAngleDegrees: Double?
  let divisionRects: [CGRect]
  let occlusionRects: [CGRect]
  let isFoldableDevice: Bool

  static let neutral = FilmicDisplayPostureSnapshot(
    hingeStatus: .unknown,
    hingeAngleDegrees: nil,
    divisionRects: [],
    occlusionRects: [],
    isFoldableDevice: false
  )

  func toChannelMap() -> [String: Any] {
    var map: [String: Any] = [
      FilmicDisplayPostureContract.keyHingeStatus: hingeStatus.rawValue,
      FilmicDisplayPostureContract.keyDivisionRects: divisionRects.map(Self.encodeRect),
      FilmicDisplayPostureContract.keyOcclusionRects: occlusionRects.map(Self.encodeRect),
      FilmicDisplayPostureContract.keyIsFoldableDevice: isFoldableDevice,
    ]
    if let angle = hingeAngleDegrees, angle.isFinite {
      map[FilmicDisplayPostureContract.keyHingeAngleDegrees] = angle
    }
    return map
  }

  static func encodeRect(_ rect: CGRect) -> [String: Double] {
    [
      FilmicDisplayPostureContract.keyLeft: Double(rect.origin.x),
      FilmicDisplayPostureContract.keyTop: Double(rect.origin.y),
      FilmicDisplayPostureContract.keyWidth: Double(rect.size.width),
      FilmicDisplayPostureContract.keyHeight: Double(rect.size.height),
    ]
  }
}

/// Bridges iOS 27.1+ iPhone Duo hinge posture (`UIHingeInteraction`) and display reserved regions
/// (`UIView.reservedRegions(kind:)` for `.division` crease and `.occlusion` camera cutouts) to
/// Flutter's `display_posture_service.dart`, while providing dynamic foldable orientation gating.
final class FilmicDisplayPosturePlugin: NSObject, FlutterPlugin, FlutterSceneLifeCycleDelegate {
  static let shared = FilmicDisplayPosturePlugin()

  /// Logical shortest-side breakpoint matching `LayoutConstants.tabletViewportBreakpoint` and
  /// Android `MainActivity`: compact phones & closed iPhone Duo (`466×678 pt`) stay portrait-locked,
  /// while unfolded iPhone Duo (`626×890 pt`) and iPads rotate freely.
  static let tabletShortestSidePt: CGFloat = 600.0
  private static let radiansToDegrees = 180.0 / Double.pi
  private static let minimumRegionExtentPt: CGFloat = 0.5

  private let stateLock = NSLock()
  private var channel: FlutterMethodChannel?
  private var snapshot: FilmicDisplayPostureSnapshot = .neutral
  private weak var observedView: UIView?
  private var hingeInteractionRef: AnyObject?
  private var lastShortestSideWasTablet: Bool?

  /// Invoked when the foldable hinge crosses between folded (`.closed`) and open
  /// (`.partiallyOpen` / `.fullyOpen`) so `FilmicHardwareCameraPlugin` can seamlessly
  /// hand off between outer and inner front cameras.
  var onHingeStatusChanged: ((FilmicDisplayHingeStatus) -> Void)?

  /// Returns `true` only when transitioning between the outer display (`.closed`) and inner
  /// display (`.partiallyOpen` / `.fullyOpen`), avoiding unnecessary camera restarts when
  /// adjusting hinge angle while already on the inner display.
  static func shouldAutoSwitchFrontCamera(
    from previous: FilmicDisplayHingeStatus,
    to next: FilmicDisplayHingeStatus
  ) -> Bool {
    guard previous != next, next != .unknown else { return false }
    let wasClosed = previous == .closed
    let isClosed = next == .closed
    return previous == .unknown ? true : (wasClosed != isClosed)
  }

  var currentHingeStatus: FilmicDisplayHingeStatus {
    stateLock.lock()
    defer { stateLock.unlock() }
    return snapshot.hingeStatus
  }

  var currentSnapshot: FilmicDisplayPostureSnapshot {
    stateLock.lock()
    defer { stateLock.unlock() }
    return snapshot
  }

  static func register(with registrar: FlutterPluginRegistrar) {
    let instance = FilmicDisplayPosturePlugin.shared
    let methodChannel = FlutterMethodChannel(
      name: FilmicCameraChannel.displayPosture,
      binaryMessenger: registrar.messenger()
    )
    instance.attach(channel: methodChannel)
    registrar.addMethodCallDelegate(instance, channel: methodChannel)
    registrar.addSceneDelegate(instance)
    DispatchQueue.main.async {
      instance.attachToActiveRootViewIfAvailable()
    }
  }

  func attach(channel: FlutterMethodChannel) {
    stateLock.lock()
    self.channel = channel
    stateLock.unlock()
  }

  func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    switch call.method {
    case FilmicDisplayPostureContract.getDisplayPosture:
      DispatchQueue.main.async { [weak self] in
        guard let self = self else {
          result(FilmicDisplayPostureSnapshot.neutral.toChannelMap())
          return
        }
        self.attachToActiveRootViewIfAvailable()
        if let view = self.observedView {
          self.refreshReservedRegions(in: view, notifyIfChanged: false)
        }
        result(self.currentSnapshot.toChannelMap())
      }
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  /// Resolves supported orientations dynamically from the window's active logical size so
  /// standard iPhones & folded iPhone Duo (`466×678 pt`) remain portrait-locked while
  /// unfolded iPhone Duo (`626×890 pt`) and iPads rotate freely.
  static func supportedOrientations(
    forWindowSize size: CGSize,
    idiom: UIUserInterfaceIdiom
  ) -> UIInterfaceOrientationMask {
    if idiom == .pad {
      return .all
    }
    let shortestSide = min(size.width, size.height)
    if shortestSide >= tabletShortestSidePt {
      return .allButUpsideDown
    }
    return .portrait
  }

  static func supportedOrientations(for window: UIWindow?) -> UIInterfaceOrientationMask {
    let resolvedSize: CGSize
    if let bounds = window?.bounds.size, bounds.width > 0, bounds.height > 0 {
      resolvedSize = bounds
    } else if let sceneBounds = Self.activeWindowBounds(), sceneBounds.width > 0,
      sceneBounds.height > 0
    {
      resolvedSize = sceneBounds
    } else {
      return UIDevice.current.userInterfaceIdiom == .pad ? .all : .portrait
    }
    return supportedOrientations(
      forWindowSize: resolvedSize,
      idiom: UIDevice.current.userInterfaceIdiom
    )
  }

  private static func activeWindowBounds() -> CGSize? {
    for scene in UIApplication.shared.connectedScenes {
      guard let windowScene = scene as? UIWindowScene else { continue }
      if let key = windowScene.windows.first(where: { $0.isKeyWindow }) ?? windowScene.windows.first {
        return key.bounds.size
      }
    }
    return nil
  }

  func sceneDidBecomeActive(_ scene: UIScene) {
    DispatchQueue.main.async { [weak self] in
      self?.attachToActiveRootViewIfAvailable()
    }
  }

  /// Attaches `UIHingeInteraction` (iOS 27.1+) to the active Flutter root view and refreshes
  /// reserved regions & foldable orientation gating on live fold/unfold layout transitions.
  func attachIfNeeded(to view: UIView, in viewController: UIViewController?) {
    #if compiler(>=6.4)
      if #available(iOS 27.1, *) {
        if observedView !== view {
          if let existing = hingeInteractionRef as? UIHingeInteraction, let oldView = observedView {
            oldView.removeInteraction(existing)
          }
          let interaction = UIHingeInteraction { [weak self, weak view, weak viewController] _, update in
            guard let self = self else { return }
            self.handleHingeUpdate(
              hinge: update.hinge,
              in: view,
              viewController: viewController
            )
          }
          view.addInteraction(interaction)
          hingeInteractionRef = interaction
          observedView = view
        }
        refreshReservedRegions(in: view, notifyIfChanged: true)
      }
    #endif
    notifyOrientationChangeIfThresholdCrossed(for: view, viewController: viewController)
  }

  private func attachToActiveRootViewIfAvailable() {
    for scene in UIApplication.shared.connectedScenes {
      guard let windowScene = scene as? UIWindowScene else { continue }
      guard
        let window = windowScene.windows.first(where: { $0.isKeyWindow })
          ?? windowScene.windows.first,
        let rootVC = window.rootViewController
      else {
        continue
      }
      attachIfNeeded(to: rootVC.view, in: rootVC)
      return
    }
  }

  private func notifyOrientationChangeIfThresholdCrossed(
    for view: UIView,
    viewController: UIViewController?
  ) {
    let bounds = view.window?.bounds.size ?? view.bounds.size
    guard bounds.width > 0, bounds.height > 0 else { return }
    let isTabletSized = min(bounds.width, bounds.height) >= Self.tabletShortestSidePt
    if lastShortestSideWasTablet != isTabletSized {
      lastShortestSideWasTablet = isTabletSized
      if #available(iOS 16.0, *) {
        viewController?.setNeedsUpdateOfSupportedInterfaceOrientations()
      }
    }
  }

  #if compiler(>=6.4)
    @available(iOS 27.1, *)
    private func handleHingeUpdate(
      hinge: UIHinge?,
      in view: UIView?,
      viewController: UIViewController?
    ) {
      let status: FilmicDisplayHingeStatus
      let angleDegrees: Double?
      let isFoldable: Bool
      if let hinge = hinge {
        isFoldable = true
        switch hinge.status {
        case .closed:
          status = .closed
        case .partiallyOpen:
          status = .partiallyOpen
        case .fullyOpen:
          status = .fullyOpen
        case .unknown:
          status = .unknown
        @unknown default:
          status = .unknown
        }
        let deg = Double(hinge.angle) * Self.radiansToDegrees
        angleDegrees = deg.isFinite ? (deg * 10.0).rounded() / 10.0 : nil
      } else {
        isFoldable = false
        status = .unknown
        angleDegrees = nil
      }
      let (divisions, occlusions) = view.map(Self.queryReservedRegions(in:)) ?? ([], [])
      let next = FilmicDisplayPostureSnapshot(
        hingeStatus: status,
        hingeAngleDegrees: angleDegrees,
        divisionRects: divisions,
        occlusionRects: occlusions,
        isFoldableDevice: isFoldable
      )
      updateSnapshot(next, notifyIfChanged: true)
      if let view = view {
        notifyOrientationChangeIfThresholdCrossed(for: view, viewController: viewController)
      }
    }

    @available(iOS 27.1, *)
    private static func queryReservedRegions(in view: UIView) -> ([CGRect], [CGRect]) {
      let divisions = view.reservedRegions(kind: .division)
        .filter { $0.isActive && isValidRegionRect($0.frame) }
        .map(\.frame)
      let occlusions = view.reservedRegions(kind: .occlusion)
        .filter { $0.isActive && isValidRegionRect($0.frame) }
        .map(\.frame)
      return (divisions, occlusions)
    }
  #endif

  private static func isValidRegionRect(_ rect: CGRect) -> Bool {
    rect.origin.x.isFinite && rect.origin.y.isFinite && rect.size.width.isFinite
      && rect.size.height.isFinite
      && (rect.size.width >= minimumRegionExtentPt || rect.size.height >= minimumRegionExtentPt)
  }

  private func refreshReservedRegions(in view: UIView, notifyIfChanged: Bool) {
    #if compiler(>=6.4)
      if #available(iOS 27.1, *) {
        let (divisions, occlusions) = Self.queryReservedRegions(in: view)
        let current = currentSnapshot
        let next = FilmicDisplayPostureSnapshot(
          hingeStatus: current.hingeStatus,
          hingeAngleDegrees: current.hingeAngleDegrees,
          divisionRects: divisions,
          occlusionRects: occlusions,
          isFoldableDevice: current.isFoldableDevice || !divisions.isEmpty
        )
        updateSnapshot(next, notifyIfChanged: notifyIfChanged)
      }
    #endif
  }

  private func updateSnapshot(
    _ next: FilmicDisplayPostureSnapshot,
    notifyIfChanged: Bool
  ) {
    stateLock.lock()
    let previous = snapshot
    let changed = previous != next
    snapshot = next
    let activeChannel = channel
    let hingeHandler = onHingeStatusChanged
    stateLock.unlock()
    if Self.shouldAutoSwitchFrontCamera(from: previous.hingeStatus, to: next.hingeStatus) {
      hingeHandler?(next.hingeStatus)
    }
    guard notifyIfChanged, changed, let activeChannel = activeChannel else { return }
    let payload = next.toChannelMap()
    DispatchQueue.main.async {
      activeChannel.invokeMethod(FilmicDisplayPostureContract.onDisplayPostureChanged, arguments: payload)
    }
  }
}

/// Custom `FlutterViewController` root for Filmic on iOS.
///
/// Opts out of the iOS 27.1 vertical system bar on compact outer displays so the full-bleed
/// camera viewfinder preserves full horizontal frame width, and forwards live layout transitions
/// (such as folding/unfolding iPhone Duo) into `FilmicDisplayPosturePlugin`.
@objc(FilmicFlutterViewController)
final class FilmicFlutterViewController: FlutterViewController {
  #if compiler(>=6.4)
    @available(iOS 27.1, *)
    override var preferredVerticalBarBehavior: UIVerticalBarBehavior {
      .disabled
    }
  #endif

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    if UIApplication.shared.applicationState == .active {
      UIApplication.shared.isIdleTimerDisabled = true
    }
    FilmicDisplayPosturePlugin.shared.attachIfNeeded(to: view, in: self)
  }

  override func viewDidLayoutSubviews() {
    super.viewDidLayoutSubviews()
    FilmicDisplayPosturePlugin.shared.attachIfNeeded(to: view, in: self)
  }
}
