import AVFoundation
import XCTest

@testable import Runner

final class FilmicFlashControlTests: XCTestCase {

  func testDefaultsAreStrictlyOffAndUnknownWireValuesFallBackToOff() {
    let defaults = FilmicFlashConfiguration()
    XCTAssertEqual(defaults.flashMode, .off)
    XCTAssertEqual(defaults.afAssistLight, .off)
    XCTAssertEqual(defaults.clampedAfAssistTorchLevel, 0.20, accuracy: 1e-6)

    XCTAssertEqual(FlashModeWire(wireOrOff: nil), .off)
    XCTAssertEqual(FlashModeWire(wireOrOff: "unexpected"), .off)
    XCTAssertEqual(FlashModeWire(wireOrOff: "auto"), .auto)
    XCTAssertEqual(FlashModeWire(wireOrOff: "on"), .on)
    XCTAssertEqual(FlashModeWire(wireOrOff: "torch"), .torch)

    XCTAssertEqual(AfAssistLightWire(wireOrOff: nil), .off)
    XCTAssertEqual(AfAssistLightWire(wireOrOff: "invalid"), .off)
    XCTAssertEqual(AfAssistLightWire(wireOrOff: "low20Percent"), .low20Percent)
  }

  func testDesiredTorchLevelUses20PercentForAfAssistAndMaxForTorch() {
    let afAssistOnly = FilmicFlashConfiguration(
      flashMode: .off,
      afAssistLight: .low20Percent,
      afAssistTorchFraction: 0.20
    )
    XCTAssertNil(
      FilmicFlashControl.desiredTorchLevel(
        supportsTorch: true,
        config: afAssistOnly,
        afAssistPulseActive: false
      )
    )
    let pulseLevel = FilmicFlashControl.desiredTorchLevel(
      supportsTorch: true,
      config: afAssistOnly,
      afAssistPulseActive: true
    )
    XCTAssertNotNil(pulseLevel)
    XCTAssertEqual(pulseLevel ?? 0.0, 0.20, accuracy: 1e-6)

    let torchConfig = FilmicFlashConfiguration(
      flashMode: .torch,
      afAssistLight: .low20Percent,
      afAssistTorchFraction: 0.20
    )
    XCTAssertEqual(
      FilmicFlashControl.desiredTorchLevel(
        supportsTorch: true,
        config: torchConfig,
        afAssistPulseActive: true
      ),
      AVCaptureDevice.maxAvailableTorchLevel
    )
    XCTAssertNil(
      FilmicFlashControl.desiredTorchLevel(
        supportsTorch: false,
        config: torchConfig,
        afAssistPulseActive: true
      )
    )
  }

  func testAfAssistPulsesOnlyOnDiscreteAutofocusOutsideTorchManualFocusAndVideo() {
    let config = FilmicFlashConfiguration(flashMode: .off, afAssistLight: .low20Percent)
    XCTAssertTrue(
      FilmicFlashControl.shouldPulseAfAssist(
        supportsTorch: true,
        config: config,
        continuousTracking: false,
        isManualFocusActive: false,
        videoRecordingActive: false
      )
    )
    XCTAssertFalse(
      FilmicFlashControl.shouldPulseAfAssist(
        supportsTorch: true,
        config: FilmicFlashConfiguration(),
        continuousTracking: false,
        isManualFocusActive: false,
        videoRecordingActive: false
      )
    )
    XCTAssertFalse(
      FilmicFlashControl.shouldPulseAfAssist(
        supportsTorch: true,
        config: config,
        continuousTracking: true,
        isManualFocusActive: false,
        videoRecordingActive: false
      )
    )
    XCTAssertFalse(
      FilmicFlashControl.shouldPulseAfAssist(
        supportsTorch: true,
        config: FilmicFlashConfiguration(flashMode: .torch, afAssistLight: .low20Percent),
        continuousTracking: false,
        isManualFocusActive: false,
        videoRecordingActive: false
      )
    )
    XCTAssertFalse(
      FilmicFlashControl.shouldPulseAfAssist(
        supportsTorch: true,
        config: config,
        continuousTracking: false,
        isManualFocusActive: true,
        videoRecordingActive: false
      )
    )
    XCTAssertFalse(
      FilmicFlashControl.shouldPulseAfAssist(
        supportsTorch: true,
        config: config,
        continuousTracking: false,
        isManualFocusActive: false,
        videoRecordingActive: true
      )
    )
  }

  func testPhotoSettingsFlashModeGuardsBracketsVideoAndContinuousTorch() {
    let supported: [AVCaptureDevice.FlashMode] = [.off, .auto, .on]
    let offConfig = FilmicFlashConfiguration()
    XCTAssertEqual(
      FilmicFlashControl.resolvePhotoSettingsFlashMode(
        requested: .off,
        sessionConfig: offConfig,
        supportedFlashModes: supported,
        isBracket: false,
        duringVideoRecording: false
      ),
      .off
    )
    XCTAssertEqual(
      FilmicFlashControl.resolvePhotoSettingsFlashMode(
        requested: .on,
        sessionConfig: offConfig,
        supportedFlashModes: supported,
        isBracket: false,
        duringVideoRecording: false
      ),
      .on
    )
    XCTAssertEqual(
      FilmicFlashControl.resolvePhotoSettingsFlashMode(
        requested: .auto,
        sessionConfig: offConfig,
        supportedFlashModes: supported,
        isBracket: false,
        duringVideoRecording: false
      ),
      .auto
    )
    // Bracket settings MUST stay `.off` in AVFoundation or an NSInvalidArgumentException is raised.
    XCTAssertEqual(
      FilmicFlashControl.resolvePhotoSettingsFlashMode(
        requested: .on,
        sessionConfig: FilmicFlashConfiguration(flashMode: .on),
        supportedFlashModes: supported,
        isBracket: true,
        duringVideoRecording: false
      ),
      .off
    )
    // Continuous torch keeps photoSettings.flashMode == .off so the torch LED stays lit uninterrupted.
    XCTAssertEqual(
      FilmicFlashControl.resolvePhotoSettingsFlashMode(
        requested: .torch,
        sessionConfig: FilmicFlashConfiguration(flashMode: .torch),
        supportedFlashModes: supported,
        isBracket: false,
        duringVideoRecording: false
      ),
      .off
    )
  }
}
