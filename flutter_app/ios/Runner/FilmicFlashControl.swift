import AVFoundation
import Foundation

// Shared by the iOS and macOS Runner targets.

/// Probed hardware flash and continuous variable-strength LED torch support.
struct FilmicProbedFlashCapabilities: Equatable {
  let supportsFlash: Bool
  let supportsTorch: Bool
  let supportsVariableTorchStrength: Bool
}

/// Pure + AVFoundation helpers for hardware flash (`off`, `auto`, `on`, `torch`)
/// and the optional 20% AF-assist helping light (`low20Percent`).
enum FilmicFlashControl {
  /// Safety timeout (seconds) after which a momentary 20% AF-assist pulse is always disarmed
  /// even if `AVCaptureDevice.isAdjustingFocus` does not transition cleanly.
  static let afAssistSafetyTimeoutSeconds: TimeInterval = 1.4

  static func probeCapabilities(
    device: AVCaptureDevice,
    photoOutput: AVCapturePhotoOutput?
  ) -> FilmicProbedFlashCapabilities {
    let hasPhotoFlash: Bool
    #if os(iOS)
      if let output = photoOutput {
        hasPhotoFlash = output.supportedFlashModes.contains { $0 != .off }
      } else {
        hasPhotoFlash = device.isFlashAvailable
      }
    #else
      hasPhotoFlash = device.hasFlash && device.isFlashAvailable
    #endif
    let supportsFlash = device.hasFlash && hasPhotoFlash
    let supportsTorch = device.hasTorch && device.isTorchModeSupported(.on)
    return FilmicProbedFlashCapabilities(
      supportsFlash: supportsFlash,
      supportsTorch: supportsTorch,
      supportsVariableTorchStrength: supportsTorch
    )
  }

  /// True only during discrete autofocus scans (`!continuousTracking`) when the 20% AF-assist
  /// helping light is enabled, torch hardware exists, manual focus is inactive, video is not
  /// recording, and continuous `torch` mode is not already illuminating the scene.
  static func shouldPulseAfAssist(
    supportsTorch: Bool,
    config: FilmicFlashConfiguration,
    continuousTracking: Bool,
    isManualFocusActive: Bool,
    videoRecordingActive: Bool
  ) -> Bool {
    supportsTorch
      && config.afAssistLight.isEnabled
      && !config.flashMode.isContinuousTorch
      && !continuousTracking
      && !isManualFocusActive
      && !videoRecordingActive
  }

  /// Desired `AVCaptureDevice.setTorchModeOn(level:)` brightness, or `nil` when the LED torch
  /// should be `.off`.
  static func desiredTorchLevel(
    supportsTorch: Bool,
    config: FilmicFlashConfiguration,
    afAssistPulseActive: Bool
  ) -> Float? {
    guard supportsTorch else { return nil }
    if config.flashMode.isContinuousTorch {
      return AVCaptureDevice.maxAvailableTorchLevel
    }
    if afAssistPulseActive && config.afAssistLight.isEnabled {
      return config.clampedAfAssistTorchLevel
    }
    return nil
  }

  /// Applies the resolved continuous torch or 20% AF-assist brightness to a locked `AVCaptureDevice`.
  static func applyTorchLocked(
    to device: AVCaptureDevice,
    config: FilmicFlashConfiguration,
    afAssistPulseActive: Bool
  ) {
    let supportsTorch = device.hasTorch && device.isTorchModeSupported(.on)
    guard supportsTorch else { return }
    if let level = desiredTorchLevel(
      supportsTorch: supportsTorch,
      config: config,
      afAssistPulseActive: afAssistPulseActive
    ) {
      do {
        try device.setTorchModeOn(level: level)
      } catch {
        NSLog(
          "FilmicFlashControl: setTorchModeOn(level: %.2f) failed: %@",
          level,
          String(describing: error)
        )
      }
    } else if device.torchMode != .off {
      if device.isTorchModeSupported(.off) {
        device.torchMode = .off
      }
    }
  }

  #if os(iOS)
    /// Resolves `AVCapturePhotoSettings.flashMode` for a still capture.
    ///
    /// - Never returns non-`.off` for `AVCapturePhotoBracketSettings` (which throws an
    ///   `NSInvalidArgumentException` in AVFoundation if `flashMode != .off`).
    /// - Keeps `settings.flashMode == .off` when `effective == .torch` so the continuous LED torch
    ///   remains lit without strobe interruption.
    static func resolvePhotoSettingsFlashMode(
      requested: FlashModeWire,
      sessionConfig: FilmicFlashConfiguration,
      supportedFlashModes: [AVCaptureDevice.FlashMode],
      isBracket: Bool,
      duringVideoRecording: Bool
    ) -> AVCaptureDevice.FlashMode {
      guard !isBracket, !duringVideoRecording else {
        return .off
      }
      let effective = requested != .off ? requested : sessionConfig.flashMode
      switch effective {
      case .off, .torch:
        return .off
      case .on:
        if supportedFlashModes.contains(.on) {
          return .on
        }
        if supportedFlashModes.contains(.auto) {
          return .auto
        }
        return .off
      case .auto:
        if supportedFlashModes.contains(.auto) {
          return .auto
        }
        if supportedFlashModes.contains(.on) {
          return .on
        }
        return .off
      }
    }
  #endif
}
