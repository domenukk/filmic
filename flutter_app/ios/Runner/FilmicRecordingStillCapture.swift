import CoreImage
import CoreVideo
import Foundation
import ImageIO

/// One-shot taps on the live video stream (no `AVCaptureSession` dependency).
///
/// `offer(_:)` is called for every captured frame; when nobody waits it costs one lock.
/// Each waiter receives exactly one callback: the next frame, or `nil` on timeout.
final class FilmicVideoFrameTap {
  typealias Handler = (CVPixelBuffer?) -> Void

  private let lock = NSLock()
  private var nextToken: UInt64 = 0
  private var waiters: [UInt64: Handler] = [:]

  deinit {
    cancelAll()
  }

  /// Delivers the next offered frame to `handler`, or `nil` after `timeoutSeconds` or teardown.
  /// The handler runs on the thread that calls `offer(_:)`, `cancelAll()`, or on `timeoutQueue`.
  func requestNextFrame(
    timeoutSeconds: TimeInterval,
    timeoutQueue: DispatchQueue,
    handler: @escaping Handler
  ) {
    lock.lock()
    nextToken &+= 1
    let token = nextToken
    waiters[token] = handler
    lock.unlock()
    timeoutQueue.asyncAfter(deadline: .now() + timeoutSeconds) { [weak self] in
      self?.expire(token)
    }
  }

  /// Hands `buffer` to every waiting handler.
  func offer(_ buffer: CVPixelBuffer?) {
    guard let buffer = buffer else { return }
    lock.lock()
    guard !waiters.isEmpty else {
      lock.unlock()
      return
    }
    let handlers = Array(waiters.values)
    waiters.removeAll()
    lock.unlock()
    for handler in handlers {
      handler(buffer)
    }
  }

  /// Cancels all pending waiters cleanly, invoking each handler exactly once with `nil`.
  func cancelAll() {
    lock.lock()
    guard !waiters.isEmpty else {
      lock.unlock()
      return
    }
    let handlers = Array(waiters.values)
    waiters.removeAll()
    lock.unlock()
    for handler in handlers {
      handler(nil)
    }
  }

  var pendingCount: Int {
    lock.lock()
    defer { lock.unlock() }
    return waiters.count
  }

  private func expire(_ token: UInt64) {
    lock.lock()
    let handler = waiters.removeValue(forKey: token)
    lock.unlock()
    handler?(nil)
  }
}

/// Still capture while a recording is active or Apple Log is selected.
///
/// `AVCapturePhotoOutput` captures issued during a recording were reported to come back black,
/// and Apple Log disables photo capture altogether; there the shutter instead encodes the next
/// live video frame as a JPEG.
/// The frame is the unmirrored, sensor-native buffer — exactly the layout of the hardware JPEG
/// tier (`.up`, rotation and selfie mirroring resolved by the engine from
/// `sensorOrientationDegrees` / `lensFacing`), so Dart processes it like any other JPEG still.
final class FilmicRecordingStillCapture {
  static let frameTimeoutSeconds: TimeInterval = 0.5
  static let jpegQuality = 0.92
  static let rawUnavailableReason =
    "RAW is unavailable while recording or in Apple Log video; captured the live video frame as JPEG"

  let tap = FilmicVideoFrameTap()
  /// Created on first use and then reused; only touched on the capture queue.
  private lazy var context = CIContext(options: [.cacheIntermediates: false])

  deinit {
    tap.cancelAll()
  }

  /// Completes every pending still capture request immediately with a cancellation failure so
  /// teardown never leaks a `FlutterResult`.
  func cancelPending() {
    tap.cancelAll()
  }

  /// Encodes the next frame and writes it to `cache`. `completion` runs on `queue` exactly once
  /// across frame arrival, timeout, cancellation, and teardown/deallocation.
  func capture(
    request: StillRequest,
    lensFacing: LensFacingWire,
    deviceModel: String,
    cache: FilmicCaptureCache,
    queue: DispatchQueue,
    cameraId: String? = nil,
    activePhysicalCameraId: String? = nil,
    apertureFNumber: Double? = nil,
    completion: @escaping (Result<CapturePayload, FilmicCameraError>) -> Void
  ) {
    let completionLock = NSLock()
    var didComplete = false
    let completeOnce: (Result<CapturePayload, FilmicCameraError>) -> Void = { outcome in
      completionLock.lock()
      let alreadyCompleted = didComplete
      didComplete = true
      completionLock.unlock()
      guard !alreadyCompleted else { return }
      completion(outcome)
    }

    tap.requestNextFrame(timeoutSeconds: Self.frameTimeoutSeconds, timeoutQueue: queue) {
      [weak self] buffer in
      guard let self = self else {
        queue.async {
          completeOnce(.failure(.notActive))
        }
        return
      }
      queue.async {
        completeOnce(
          self.encode(
            buffer, request: request, lensFacing: lensFacing, deviceModel: deviceModel,
            cache: cache, cameraId: cameraId, activePhysicalCameraId: activePhysicalCameraId,
            apertureFNumber: apertureFNumber))
      }
    }
  }

  private func encode(
    _ buffer: CVPixelBuffer?,
    request: StillRequest,
    lensFacing: LensFacingWire,
    deviceModel: String,
    cache: FilmicCaptureCache,
    cameraId: String?,
    activePhysicalCameraId: String?,
    apertureFNumber: Double?
  ) -> Result<CapturePayload, FilmicCameraError> {
    guard let buffer = buffer else {
      return .failure(.captureFailed("No video frame arrived while recording"))
    }
    guard let jpeg = Self.jpegData(from: buffer, context: context, quality: Self.jpegQuality)
    else {
      return .failure(.captureFailed("Cannot encode the video frame as JPEG"))
    }
    let negative: CachedNegative
    do {
      negative = try cache.write(
        jpeg, kind: .jpeg, captureId: UUID().uuidString, frameIndex: 0)
    } catch {
      return .failure(FilmicCameraError.wrap(error, as: FilmicCameraError.cacheWriteFailed))
    }
    return .success(
      CapturePayload(
        tier: .hardwareJpegFallback,
        width: CVPixelBufferGetWidth(buffer),
        height: CVPixelBufferGetHeight(buffer),
        deviceMake: FilmicCaptureConstants.deviceMake,
        deviceModel: deviceModel,
        negatives: [negative],
        lensFacing: lensFacing,
        sensorOrientationDegrees: lensFacing.sensorOrientationDegrees,
        fallbackReason: request.mode.wantsRaw ? Self.rawUnavailableReason : nil,
        cameraId: cameraId,
        activePhysicalCameraId: activePhysicalCameraId,
        apertureFNumber: apertureFNumber))
  }

  /// JPEG of `buffer` as stored (no rotation, no EXIF orientation ⇒ `.up`). Apple Log frames
  /// are first mapped to the display-referred negative (`FilmicLogDisplayCube`), so the still
  /// develops like any hardware JPEG instead of looking flat.
  static func jpegData(from buffer: CVPixelBuffer, context: CIContext, quality: Double) -> Data? {
    guard CVPixelBufferGetWidth(buffer) > 0, CVPixelBufferGetHeight(buffer) > 0,
      let srgb = CGColorSpace(name: CGColorSpace.sRGB)
    else { return nil }
    let image = CIImage(cvPixelBuffer: buffer)
    let options: [CIImageRepresentationOption: Any] = [
      CIImageRepresentationOption(
        rawValue: kCGImageDestinationLossyCompressionQuality as String): quality
    ]
    if let cube = FilmicLogDisplayCube.cube(for: buffer) {
      return FilmicLogDisplayCube.unmanagedContext.jpegRepresentation(
        of: FilmicLogDisplayCube.apply(cube, to: image), colorSpace: srgb, options: options)
    }
    return context.jpegRepresentation(of: image, colorSpace: srgb, options: options)
  }
}
