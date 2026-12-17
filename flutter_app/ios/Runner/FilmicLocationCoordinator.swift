import CoreLocation
import Foundation

// Shared by the iOS and macOS Runner targets.

/// GPS fix status returned to `NativeGpsLocationService` (`HardwareGpsStatus` in Dart).
enum FilmicGpsStatusWire: String {
  case locked
  case denied
  case unavailable
}

/// CoreLocation coordinator shared by the iOS and macOS plugins (`S15.4`, `S20.7`).
///
/// `startUpdates()` and `stopUpdates()` are the sole owners of `wantsLocationUpdates`.
/// Permission checks and one-shot queries never arm continuous CoreLocation tracking.
final class FilmicLocationCoordinator: NSObject, CLLocationManagerDelegate {
  private static let promptedOnceDefaultsKey = "co.dmnk.filmic.location_permission_prompted_once"
  private static let maxLocationAgeSeconds: TimeInterval = 120.0
  private static let maxHorizontalAccuracyMeters: CLLocationAccuracy = 250.0
  private static let significantlyNewerThresholdSeconds: TimeInterval = 30.0

  private let lock = NSLock()
  private var manager: CLLocationManager?
  private var latestLocation: CLLocation?
  private var wantsLocationUpdates = false
  private var isUpdatingLocation = false
  private var trackingGeneration: UInt64 = 0
  private var hasRequestedPermissionOnce = false
  private var pendingPermissionCallbacks: [(Bool) -> Void] = []

  private func scheduleStartUpdatingOnMain(expectedGeneration: UInt64) {
    DispatchQueue.main.async { [weak self] in
      guard let self = self else { return }
      self.lock.lock()
      guard self.wantsLocationUpdates, self.trackingGeneration == expectedGeneration else {
        self.lock.unlock()
        return
      }
      let mgr = self.ensureManagerLocked()
      self.lock.unlock()

      let status = Self.currentAuthorizationStatus(for: mgr)
      guard Self.isAuthorized(status) else { return }

      self.lock.lock()
      let shouldStart = self.wantsLocationUpdates && self.trackingGeneration == expectedGeneration
      if shouldStart {
        self.isUpdatingLocation = true
      }
      self.lock.unlock()
      guard shouldStart else { return }

      mgr.startUpdatingLocation()

      self.lock.lock()
      let superseded = !self.wantsLocationUpdates || self.trackingGeneration != expectedGeneration
      if superseded {
        self.isUpdatingLocation = false
      }
      self.lock.unlock()
      if superseded {
        mgr.stopUpdatingLocation()
      }
    }
  }

  private func acquireManagerAndClaimPromptIfNotDetermined(
    for status: CLAuthorizationStatus
  ) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    let alreadyPrompted =
      hasRequestedPermissionOnce
      || UserDefaults.standard.bool(forKey: Self.promptedOnceDefaultsKey)
    guard status == .notDetermined && !alreadyPrompted else {
      return false
    }
    hasRequestedPermissionOnce = true
    UserDefaults.standard.set(true, forKey: Self.promptedOnceDefaultsKey)
    return true
  }

  func requestLocationPermission(completion: @escaping (Bool) -> Void) {
    lock.lock()
    let mgr = ensureManagerLocked()
    let shouldTrack = wantsLocationUpdates
    let gen = trackingGeneration
    lock.unlock()

    let status = Self.currentAuthorizationStatus(for: mgr)
    if Self.isAuthorized(status) {
      if shouldTrack {
        scheduleStartUpdatingOnMain(expectedGeneration: gen)
      }
      completion(true)
      return
    }
    if status == .notDetermined {
      let claimedPrompt = acquireManagerAndClaimPromptIfNotDetermined(for: status)
      if !claimedPrompt {
        NSLog("FilmicCamera: location authorization prompt already claimed while notDetermined")
      }
      lock.lock()
      pendingPermissionCallbacks.append(completion)
      lock.unlock()
      #if targetEnvironment(simulator)
        drainPendingPermissionCallbacks(authorized: false)
      #else
        DispatchQueue.main.async {
          mgr.requestWhenInUseAuthorization()
        }
      #endif
      return
    }
    completion(false)
  }

  func startUpdates() {
    lock.lock()
    wantsLocationUpdates = true
    trackingGeneration &+= 1
    let gen = trackingGeneration
    lock.unlock()
    DispatchQueue.main.async { [weak self] in
      guard let self = self else { return }
      self.lock.lock()
      guard self.wantsLocationUpdates, self.trackingGeneration == gen else {
        self.lock.unlock()
        return
      }
      let mgr = self.ensureManagerLocked()
      self.lock.unlock()

      let status = Self.currentAuthorizationStatus(for: mgr)
      if self.acquireManagerAndClaimPromptIfNotDetermined(for: status) {
        #if !targetEnvironment(simulator)
          mgr.requestWhenInUseAuthorization()
        #endif
      }
      if Self.isAuthorized(status) {
        self.lock.lock()
        let stillValid = self.wantsLocationUpdates && self.trackingGeneration == gen
        if stillValid {
          self.isUpdatingLocation = true
        }
        self.lock.unlock()
        if stillValid {
          mgr.startUpdatingLocation()
          self.lock.lock()
          let superseded = !self.wantsLocationUpdates || self.trackingGeneration != gen
          if superseded {
            self.isUpdatingLocation = false
          }
          self.lock.unlock()
          if superseded {
            mgr.stopUpdatingLocation()
          }
        }
      }
    }
  }

  private func ensureManagerLocked() -> CLLocationManager {
    if let existing = manager {
      return existing
    }
    let created = CLLocationManager()
    created.delegate = self
    created.desiredAccuracy = kCLLocationAccuracyBest
    manager = created
    return created
  }

  func stopUpdates() {
    lock.lock()
    wantsLocationUpdates = false
    isUpdatingLocation = false
    trackingGeneration &+= 1
    let stopGen = trackingGeneration
    latestLocation = nil
    let mgr = manager
    lock.unlock()
    DispatchQueue.main.async { [weak self] in
      guard let self = self else {
        mgr?.stopUpdatingLocation()
        return
      }
      self.lock.lock()
      let shouldStop = self.trackingGeneration == stopGen || !self.isUpdatingLocation
      self.lock.unlock()
      if shouldStop {
        mgr?.stopUpdatingLocation()
      }
    }
  }

  func queryLocation() -> [String: Any] {
    lock.lock()
    let mgr = ensureManagerLocked()
    let cached = latestLocation
    lock.unlock()

    let status = Self.currentAuthorizationStatus(for: mgr)
    if status == .denied || status == .restricted {
      return [FilmicCameraKey.status: FilmicGpsStatusWire.denied.rawValue]
    }
    guard Self.isAuthorized(status) else {
      return [FilmicCameraKey.status: FilmicGpsStatusWire.unavailable.rawValue]
    }
    let now = Date()
    var bestLocation: CLLocation?
    if let cached = cached,
      Self.isBetterFreshLocation(cached, than: bestLocation, now: now)
    {
      bestLocation = cached
    }
    if let systemLocation = mgr.location,
      Self.isBetterFreshLocation(systemLocation, than: bestLocation, now: now)
    {
      bestLocation = systemLocation
    }
    guard let loc = bestLocation else {
      return [FilmicCameraKey.status: FilmicGpsStatusWire.unavailable.rawValue]
    }
    var payload: [String: Any] = [
      FilmicCameraKey.status: FilmicGpsStatusWire.locked.rawValue,
      FilmicCameraKey.latitude: loc.coordinate.latitude,
      FilmicCameraKey.longitude: loc.coordinate.longitude,
      FilmicCameraKey.timestampUtcS: Int64(loc.timestamp.timeIntervalSince1970),
    ]
    if loc.verticalAccuracy >= 0 {
      payload[FilmicCameraKey.altitude] = loc.altitude
    }
    return payload
  }

  func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
    guard !locations.isEmpty else { return }
    let now = Date()
    lock.lock()
    guard wantsLocationUpdates else {
      lock.unlock()
      return
    }
    for candidate in locations {
      if Self.isBetterFreshLocation(candidate, than: latestLocation, now: now) {
        latestLocation = candidate
      }
    }
    lock.unlock()
  }

  func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
    let status = Self.currentAuthorizationStatus(for: manager)
    let authorized = Self.isAuthorized(status)
    lock.lock()
    let shouldTrack = wantsLocationUpdates
    let gen = trackingGeneration
    lock.unlock()
    if authorized && shouldTrack {
      scheduleStartUpdatingOnMain(expectedGeneration: gen)
    }
    guard status != .notDetermined else { return }
    drainPendingPermissionCallbacks(authorized: authorized)
  }

  private func drainPendingPermissionCallbacks(authorized: Bool) {
    lock.lock()
    let callbacks = pendingPermissionCallbacks
    pendingPermissionCallbacks.removeAll()
    lock.unlock()
    guard !callbacks.isEmpty else { return }
    DispatchQueue.main.async {
      for callback in callbacks {
        callback(authorized)
      }
    }
  }

  private static func isValidFreshLocation(_ location: CLLocation, now: Date) -> Bool {
    guard location.horizontalAccuracy >= 0,
      location.horizontalAccuracy.isFinite,
      location.horizontalAccuracy <= maxHorizontalAccuracyMeters
    else {
      return false
    }
    let ageSeconds = now.timeIntervalSince(location.timestamp)
    return ageSeconds <= maxLocationAgeSeconds
  }

  private static func isBetterFreshLocation(
    _ candidate: CLLocation,
    than current: CLLocation?,
    now: Date
  ) -> Bool {
    guard isValidFreshLocation(candidate, now: now) else {
      return false
    }
    guard let current = current, isValidFreshLocation(current, now: now) else {
      return true
    }
    let timeDeltaSeconds = candidate.timestamp.timeIntervalSince(current.timestamp)
    if timeDeltaSeconds > significantlyNewerThresholdSeconds {
      return true
    }
    if timeDeltaSeconds < -significantlyNewerThresholdSeconds {
      return false
    }
    if candidate.horizontalAccuracy < current.horizontalAccuracy {
      return true
    }
    return candidate.horizontalAccuracy == current.horizontalAccuracy && timeDeltaSeconds > 0
  }

  private static func currentAuthorizationStatus(for manager: CLLocationManager)
    -> CLAuthorizationStatus
  {
    return manager.authorizationStatus
  }

  private static func isAuthorized(_ status: CLAuthorizationStatus) -> Bool {
    #if os(iOS)
      return status == .authorizedWhenInUse || status == .authorizedAlways
    #else
      if #available(macOS 10.12, *) {
        return status == .authorizedAlways || status == .authorized
      }
      return status == .authorized
    #endif
  }
}
