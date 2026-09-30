import AVFoundation

/// Camera selection on a Mac. `front` is the built-in FaceTime camera,
/// `back` an iPhone used as Continuity Camera (its rear camera), and
/// `external` any other USB / UVC camera.
@available(macOS 10.15, *)
enum FilmicMacCameraDevices {
  static func find(_ facing: LensFacingWire) throws -> AVCaptureDevice {
    let device: AVCaptureDevice?
    switch facing {
    case .front:
      device = AVCaptureDevice.DiscoverySession(
        deviceTypes: [.builtInWideAngleCamera], mediaType: .video, position: .unspecified
      ).devices.first { !isSuspended($0) } ?? fallbackDevice()
    case .back:
      device = externalDevices().first { isContinuity($0) && !isSuspended($0) } ?? fallbackDevice()
    case .external:
      device = externalDevices().first { !isContinuity($0) && !isSuspended($0) } ?? fallbackDevice()
    }
    guard let found = device else {
      throw FilmicCameraError.noCamera("No camera attached to this Mac")
    }
    return found
  }

  private static func fallbackDevice() -> AVCaptureDevice? {
    if let defaultDevice = AVCaptureDevice.default(for: .video), !isSuspended(defaultDevice) {
      return defaultDevice
    }
    let types: [AVCaptureDevice.DeviceType]
    if #available(macOS 14.0, *) {
      types = [.builtInWideAngleCamera, .external, .continuityCamera]
    } else {
      types = [.builtInWideAngleCamera, .externalUnknown]
    }
    return AVCaptureDevice.DiscoverySession(
      deviceTypes: types, mediaType: .video, position: .unspecified
    ).devices.first { !isSuspended($0) }
  }

  private static func externalDevices() -> [AVCaptureDevice] {
    let types: [AVCaptureDevice.DeviceType]
    if #available(macOS 14.0, *) {
      types = [.external, .continuityCamera]
    } else {
      types = [.externalUnknown]
    }
    return AVCaptureDevice.DiscoverySession(
      deviceTypes: types, mediaType: .video, position: .unspecified
    ).devices
  }

  private static func isContinuity(_ device: AVCaptureDevice) -> Bool {
    guard #available(macOS 13.0, *) else {
      return false
    }
    return device.isContinuityCamera
  }

  private static func isSuspended(_ device: AVCaptureDevice) -> Bool {
    if #available(macOS 14.0, *) {
      return device.isSuspended
    }
    return false
  }
}

/// A Mac camera session with a JPEG photo output at the largest size.
@available(macOS 10.15, *)
final class MacCameraSession {
  static let sensorOrientationDegrees = 0
  static let noRawReason = "macOS AVFoundation has no RAW photo capture; hardware JPEG tier"

  let session: AVCaptureSession
  let device: AVCaptureDevice
  let photoOutput: AVCapturePhotoOutput
  let facing: LensFacingWire

  /// Leaves the session inside `beginConfiguration`; call `commit` after
  /// adding any preview output.
  init(facing: LensFacingWire) throws {
    try FilmicCameraPermission.ensureGranted()
    let device = try FilmicMacCameraDevices.find(facing)
    let input: AVCaptureDeviceInput
    do {
      input = try AVCaptureDeviceInput(device: device)
    } catch {
      throw FilmicCameraError.openFailed("\(device.localizedName): \(error.localizedDescription)")
    }
    let session = AVCaptureSession()
    session.beginConfiguration()
    session.sessionPreset = .photo
    guard session.canAddInput(input) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected \(device.localizedName)")
    }
    session.addInput(input)
    let photoOutput = AVCapturePhotoOutput()
    guard session.canAddOutput(photoOutput) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected the photo output")
    }
    session.addOutput(photoOutput)
    if #available(macOS 13.0, *),
      let largest = device.activeFormat.supportedMaxPhotoDimensions.max(by: {
        Int($0.width) * Int($0.height) < Int($1.width) * Int($1.height)
      })
    {
      photoOutput.maxPhotoDimensions = largest
    }
    self.session = session
    self.device = device
    self.photoOutput = photoOutput
    self.facing = facing
  }

  func addPreview(
    delegate: AVCaptureVideoDataOutputSampleBufferDelegate, queue: DispatchQueue
  ) throws {
    let video = AVCaptureVideoDataOutput()
    video.videoSettings = [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA)
    ]
    video.alwaysDiscardsLateVideoFrames = true
    video.setSampleBufferDelegate(delegate, queue: queue)
    guard session.canAddOutput(video) else {
      throw FilmicCameraError.sessionConfigureFailed("Session rejected the preview output")
    }
    session.addOutput(video)
  }

  func commit() {
    session.commitConfiguration()
  }

  func startRunning() throws {
    session.startRunning()
    guard session.isRunning else {
      throw FilmicCameraError.sessionConfigureFailed("Capture session did not start")
    }
  }

  var deviceMake: String { device.manufacturer }

  var deviceModel: String { "\(device.localizedName) (\(device.modelID))" }

  /// Largest still size of the configured output.
  var stillDimensions: CMVideoDimensions {
    if #available(macOS 13.0, *) {
      return photoOutput.maxPhotoDimensions
    }
    return CMVideoFormatDescriptionGetDimensions(device.activeFormat.formatDescription)
  }

  var capabilities: [String: Any] {
    let dimensions = stillDimensions
    return [
      FilmicCameraKey.hasCameraHardware: true,
      FilmicCameraKey.supportsRawSensor: false,
      FilmicCameraKey.deviceMake: deviceMake,
      FilmicCameraKey.deviceModel: deviceModel,
      FilmicCameraKey.cfaPattern: FilmicCaptureConstants.noCfaPattern,
      FilmicCameraKey.sensorWidth: Int(dimensions.width),
      FilmicCameraKey.sensorHeight: Int(dimensions.height),
      FilmicCameraKey.lensFacing: facing.rawValue,
      FilmicCameraKey.sensorOrientationDegrees: Self.sensorOrientationDegrees,
      FilmicCameraKey.rawResolutionMode: RawResolutionMode.none.rawValue,
      FilmicCameraKey.cameraId: device.uniqueID,
      FilmicCameraKey.fallbackReason: Self.noRawReason,
    ]
  }

  /// JPEG settings at the configured maximum size.
  func jpegSettings() throws -> AVCapturePhotoSettings {
    guard photoOutput.availablePhotoCodecTypes.contains(.jpeg) else {
      throw FilmicCameraError.captureFailed("Photo output has no JPEG codec")
    }
    let settings = AVCapturePhotoSettings(format: [AVVideoCodecKey: AVVideoCodecType.jpeg])
    if #available(macOS 13.0, *) {
      settings.maxPhotoDimensions = photoOutput.maxPhotoDimensions
    }
    return settings
  }

  func prepareShutterHalfPress() -> Bool {
    if device.isFocusModeSupported(.autoFocus), (try? device.lockForConfiguration()) != nil {
      device.focusMode = .autoFocus
      device.unlockForConfiguration()
    }
    return true
  }
}

/// Thread-safe `CVPixelBuffer` pool backing `FlutterTexture` on macOS (`S1`).
final class FilmicMacPixelBufferPool {
  private static let minimumBufferCount = 3

  private let lock = NSLock()
  private var pool: CVPixelBufferPool?
  private var poolWidth = 0
  private var poolHeight = 0
  private var latestBuffer: CVPixelBuffer?

  func ingest(_ sourceBuffer: CVImageBuffer?) {
    guard let source = sourceBuffer else { return }
    let width = CVPixelBufferGetWidth(source)
    let height = CVPixelBufferGetHeight(source)
    guard width > 0, height > 0 else { return }

    lock.lock()
    defer { lock.unlock() }
    if pool == nil || poolWidth != width || poolHeight != height {
      pool = Self.makePool(width: width, height: height)
      poolWidth = width
      poolHeight = height
    }
    guard let activePool = pool else {
      latestBuffer = source
      return
    }
    var dstBuffer: CVPixelBuffer?
    let status = CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, activePool, &dstBuffer)
    guard status == kCVReturnSuccess, let dst = dstBuffer else {
      latestBuffer = source
      return
    }
    CVPixelBufferLockBaseAddress(source, .readOnly)
    CVPixelBufferLockBaseAddress(dst, [])
    defer {
      CVPixelBufferUnlockBaseAddress(dst, [])
      CVPixelBufferUnlockBaseAddress(source, .readOnly)
    }
    if let srcBase = CVPixelBufferGetBaseAddress(source),
      let dstBase = CVPixelBufferGetBaseAddress(dst)
    {
      let srcBytesPerRow = CVPixelBufferGetBytesPerRow(source)
      let dstBytesPerRow = CVPixelBufferGetBytesPerRow(dst)
      let rowBytes = min(srcBytesPerRow, dstBytesPerRow)
      for row in 0..<height {
        let srcRow = srcBase.advanced(by: row * srcBytesPerRow)
        let dstRow = dstBase.advanced(by: row * dstBytesPerRow)
        memcpy(dstRow, srcRow, rowBytes)
      }
    }
    latestBuffer = dst
  }

  func copyPixelBuffer() -> Unmanaged<CVPixelBuffer>? {
    lock.lock()
    defer { lock.unlock() }
    guard let buffer = latestBuffer else { return nil }
    return Unmanaged.passRetained(buffer)
  }

  func reset() {
    lock.lock()
    latestBuffer = nil
    pool = nil
    poolWidth = 0
    poolHeight = 0
    lock.unlock()
  }

  private static func makePool(width: Int, height: Int) -> CVPixelBufferPool? {
    let poolAttrs: [String: Any] = [
      kCVPixelBufferPoolMinimumBufferCountKey as String: minimumBufferCount
    ]
    let pixelAttrs: [String: Any] = [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
      kCVPixelBufferWidthKey as String: width,
      kCVPixelBufferHeightKey as String: height,
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
    var created: CVPixelBufferPool?
    let status = CVPixelBufferPoolCreate(
      kCFAllocatorDefault,
      poolAttrs as CFDictionary,
      pixelAttrs as CFDictionary,
      &created
    )
    return status == kCVReturnSuccess ? created : nil
  }
}
