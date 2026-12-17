import XCTest

@testable import Runner

final class FilmicPosterQualityTests: XCTestCase {
  private static let width = 10
  private static let height = 10
  private static let rgbChannels = 3

  private func image(blackPixels: Int, other: (UInt8, UInt8, UInt8) = (255, 255, 255)) -> [UInt8] {
    let total = Self.width * Self.height
    var rgb = [UInt8](repeating: 0, count: total * Self.rgbChannels)
    for index in blackPixels..<total {
      rgb[index * Self.rgbChannels] = other.0
      rgb[index * Self.rgbChannels + 1] = other.1
      rgb[index * Self.rgbChannels + 2] = other.2
    }
    return rgb
  }

  func testFullyBlackFrameIsMostlyBlack() {
    XCTAssertTrue(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: Self.width * Self.height), width: Self.width, height: Self.height))
  }

  func testNormalFrameIsNotBlack() {
    XCTAssertFalse(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: 0, other: (120, 90, 60)), width: Self.width, height: Self.height))
  }

  func testFractionThreshold() {
    // 99 % black → black; 97 % black (a few highlights in a dark scene) → usable.
    XCTAssertTrue(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: 99), width: Self.width, height: Self.height))
    XCTAssertTrue(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: 98), width: Self.width, height: Self.height))
    XCTAssertFalse(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: 97), width: Self.width, height: Self.height))
  }

  func testLumaThresholdBoundary() {
    let threshold = UInt8(FilmicPosterQuality.blackLumaThreshold)
    XCTAssertTrue(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: 0, other: (threshold, threshold, threshold)),
        width: Self.width, height: Self.height))
    XCTAssertFalse(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: 0, other: (threshold + 1, threshold + 1, threshold + 1)),
        width: Self.width, height: Self.height))
    // Saturated pure blue is dark in luma but clearly not black.
    XCTAssertFalse(
      FilmicPosterQuality.isMostlyBlack(
        rgb: image(blackPixels: 0, other: (0, 0, 255)), width: Self.width, height: Self.height))
  }

  func testTruncatedOrEmptyBufferCountsAsBlack() {
    XCTAssertTrue(FilmicPosterQuality.isMostlyBlack(rgb: [], width: Self.width, height: Self.height))
    XCTAssertTrue(FilmicPosterQuality.isMostlyBlack(rgb: [255, 255], width: 1, height: 1))
    XCTAssertTrue(FilmicPosterQuality.isMostlyBlack(rgb: [255, 255, 255], width: 0, height: 1))
  }

  func testCandidateTimes() {
    XCTAssertEqual(FilmicPosterQuality.candidateTimes(durationSeconds: 10), [0, 0.5, 5])
    XCTAssertEqual(FilmicPosterQuality.candidateTimes(durationSeconds: 1), [0, 0.5])
    XCTAssertEqual(FilmicPosterQuality.candidateTimes(durationSeconds: 0.6), [0, 0.3])
    XCTAssertEqual(FilmicPosterQuality.candidateTimes(durationSeconds: 0), [0])
    XCTAssertEqual(FilmicPosterQuality.candidateTimes(durationSeconds: .nan), [0])
    XCTAssertEqual(FilmicPosterQuality.candidateTimes(durationSeconds: -1), [0])
  }

  func testPickPrefersFirstNonBlackAndStopsEarly() {
    var produced: [Int] = []
    let candidates: [() -> Int?] = [0, 1, 2, 3].map { value in
      {
        produced.append(value)
        return value == 1 ? nil : value
      }
    }
    // 0 is "black", 1 fails to decode, 2 is good → 2; 3 is never decoded.
    let chosen: Int? = FilmicPosterQuality.pick(candidates, isMostlyBlack: { $0 == 0 })
    XCTAssertEqual(chosen, 2)
    XCTAssertEqual(produced, [0, 1, 2])
  }

  func testPickFallsBackToFirstAvailableWhenEverythingIsBlack() {
    let candidates: [() -> Int?] = [{ nil }, { 7 }, { 8 }]
    let pickedBlack: Int? = FilmicPosterQuality.pick(candidates, isMostlyBlack: { _ in true })
    XCTAssertEqual(pickedBlack, 7)
    let none: [() -> Int?] = [{ nil }]
    let pickedNone: Int? = FilmicPosterQuality.pick(none, isMostlyBlack: { _ in false })
    XCTAssertNil(pickedNone)
  }
}
