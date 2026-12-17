import XCTest

@testable import Runner

/// `FilmicCaptureCache.rebasedContainerPath`: files recorded under a previous app container
/// UUID (app update/reinstall) are found in the current container, for every sandbox
/// directory and for simulator containers that live under `~/Library/Developer/…`.
final class FilmicSandboxPathTests: XCTestCase {
  private static let deviceHome =
    "/private/var/mobile/Containers/Data/Application/NEW-UUID"
  private static let simulatorHome =
    "/sim_host/Library/Developer/CoreSimulator/Devices/DEV/data/Containers/Data/Application/NEW"

  func testDeviceLibraryPathMovesToTheCurrentContainer() {
    let old = "/private/var/mobile/Containers/Data/Application/OLD-UUID/Library/Caches/captures/a.mp4"
    XCTAssertEqual(
      FilmicCaptureCache.rebasedContainerPath(old, onto: Self.deviceHome),
      Self.deviceHome + "/Library/Caches/captures/a.mp4")
  }

  func testTmpAndDocumentsPathsAreKept() {
    for dir in ["/tmp/x.mp4", "/Documents/roll/VID-0001.mp4"] {
      let old = "/private/var/mobile/Containers/Data/Application/OLD" + dir
      XCTAssertEqual(
        FilmicCaptureCache.rebasedContainerPath(old, onto: Self.deviceHome),
        Self.deviceHome + dir)
    }
  }

  func testSimulatorContainerUnderUserLibraryIsNotCutAtTheFirstLibrary() {
    let old =
      "/sim_host/Library/Developer/CoreSimulator/Devices/DEV/data/Containers/Data/Application/OLD/tmp/out.mp4"
    XCTAssertEqual(
      FilmicCaptureCache.rebasedContainerPath(old, onto: Self.simulatorHome),
      Self.simulatorHome + "/tmp/out.mp4")
  }

  func testPathsOutsideAContainerAreLeftAlone() {
    XCTAssertNil(FilmicCaptureCache.rebasedContainerPath("/var/tmp/out.mp4", onto: Self.deviceHome))
    XCTAssertNil(
      FilmicCaptureCache.rebasedContainerPath(
        "/private/var/mobile/Containers/Data/Application/NO-TRAILING-PATH", onto: Self.deviceHome))
  }
}
