import AVFoundation

/// iOS-only capture constants.
enum FilmicIosCaptureConstants {
  static let backSensorOrientationDegrees = 90
  static let frontSensorOrientationDegrees = 270
  static let evBase = 2.0
  /// AVFoundation does not expose the CFA layout before capture; the DNG's
  /// `CFAPattern` tag is authoritative.
  static let cfaPatternFromDng = "DNG_TAG"
  static let exposureTimescale: CMTimeScale = 1_000_000_000
  static let gravityUpdateInterval: TimeInterval = 1.0 / 30.0
  static let fullFrameSensorWidthMm = 36.0
  static let defaultSensorWidthMm = 7.6
  static let defaultSensorHeightMm = 5.7
  static let defaultFocalLengthMm = 5.1
  static let defaultEquivalentFocalMm = 24.0
  static let defaultEvStep = 0.1
  static let defaultMaxDiopters = 10.0
  static let nanosPerSecond = 1_000_000_000.0
}

extension LensFacingWire {
  /// Clockwise rotation that makes the sensor-native buffer upright in
  /// portrait (Android `SENSOR_ORIENTATION` convention). iOS buffers are
  /// landscape-native; the front sensor is viewed from the opposite side.
  var sensorOrientationDegrees: Int {
    switch self {
    case .back, .external: return FilmicIosCaptureConstants.backSensorOrientationDegrees
    case .front: return FilmicIosCaptureConstants.frontSensorOrientationDegrees
    }
  }
}

/// Physical and virtual camera discovery + S3 physical lens enumeration.
enum FilmicCameraDevices {
  static func find(_ facing: LensFacingWire, preferredCameraId: String? = nil) throws
    -> AVCaptureDevice
  {
    let allDevices = discoverAll(for: facing)
    if let preferredId = preferredCameraId {
      if let direct = allDevices.first(where: { $0.uniqueID == preferredId }) {
        return direct
      }
      for virtualDevice in allDevices {
        if let constituent = virtualDevice.constituentDevices.first(where: {
          $0.uniqueID == preferredId
        }) {
          return constituent
        }
      }
    }
    if let wide = allDevices.first(where: { $0.deviceType == .builtInWideAngleCamera }) {
      return wide
    }
    guard let first = allDevices.first else {
      throw FilmicCameraError.noCamera("No \(facing.rawValue) camera on this device")
    }
    return first
  }

  static func findById(_ cameraId: String) throws -> (AVCaptureDevice, LensFacingWire) {
    for facing in [LensFacingWire.back, LensFacingWire.front, LensFacingWire.external] {
      let devices = discoverAll(for: facing)
      if let direct = devices.first(where: { $0.uniqueID == cameraId }) {
        return (direct, facing)
      }
      for virtualDevice in devices {
        if let constituent = virtualDevice.constituentDevices.first(where: {
          $0.uniqueID == cameraId
        }) {
          return (constituent, facing)
        }
      }
    }
    throw FilmicCameraError.noCamera("Unknown physical cameraId '\(cameraId)'")
  }

  static func discoverAll(for facing: LensFacingWire) -> [AVCaptureDevice] {
    switch facing {
    case .back:
      let types: [AVCaptureDevice.DeviceType] = [
        .builtInTripleCamera,
        .builtInDualWideCamera,
        .builtInDualCamera,
        .builtInUltraWideCamera,
        .builtInWideAngleCamera,
        .builtInTelephotoCamera,
      ]
      return AVCaptureDevice.DiscoverySession(
        deviceTypes: types, mediaType: .video, position: .back
      ).devices
    case .front:
      let types: [AVCaptureDevice.DeviceType] = [
        .builtInWideAngleCamera,
        .builtInTrueDepthCamera,
      ]
      return AVCaptureDevice.DiscoverySession(
        deviceTypes: types, mediaType: .video, position: .front
      ).devices
    case .external:
      guard #available(iOS 17.0, *) else {
        return []
      }
      return AVCaptureDevice.DiscoverySession(
        deviceTypes: [.external], mediaType: .video, position: .unspecified
      ).devices
    }
  }

  /// Enumerates physical cameras via `constituentDevices`, `virtualDeviceSwitchOverVideoZoomFactors`,
  /// and `activeFormat.videoFieldOfView` -> 35mm equivalent focal length (`S3`).
  static func enumeratePhysicalSpecs(
    facing: LensFacingWire, fallbackDimensions: CMVideoDimensions
  ) -> [PhysicalCameraSpecWire] {
    let discovered = discoverAll(for: facing)
    var seenIds = Set<String>()
    var physicalDevices: [AVCaptureDevice] = []
    for dev in discovered {
      let constituents = dev.constituentDevices
      if !constituents.isEmpty {
        for constituent in constituents where seenIds.insert(constituent.uniqueID).inserted {
          physicalDevices.append(constituent)
        }
      } else if seenIds.insert(dev.uniqueID).inserted {
        physicalDevices.append(dev)
      }
    }
    return physicalDevices.map { phys in
      let dims = ConfiguredPhotoSession.bestDimensions(
        for: phys.activeFormat, fallback: fallbackDimensions)
      let equivFocal = equivalentFocalMm(for: phys)
      let sensorW = FilmicIosCaptureConstants.defaultSensorWidthMm
      let sensorH = FilmicIosCaptureConstants.defaultSensorHeightMm
      let focalMm =
        equivFocal * (sensorW / FilmicIosCaptureConstants.fullFrameSensorWidthMm)
      return PhysicalCameraSpecWire(
        cameraId: phys.uniqueID,
        lensFacing: facing,
        focalLengthMm: focalMm,
        sensorWidthMm: sensorW,
        sensorHeightMm: sensorH,
        pixelWidth: max(1, Int(dims.width)),
        pixelHeight: max(1, Int(dims.height)),
        equivalentFocalMm: equivFocal
      )
    }.sorted { $0.equivalentFocalMm < $1.equivalentFocalMm }
  }

  private static func equivalentFocalMm(for device: AVCaptureDevice) -> Double {
    let fovDeg = Double(device.activeFormat.videoFieldOfView)
    if fovDeg > 1.0 && fovDeg < 175.0 {
      let fovRad = fovDeg * .pi / 180.0
      let computed =
        FilmicIosCaptureConstants.fullFrameSensorWidthMm / (2.0 * tan(fovRad / 2.0))
      if computed.isFinite && computed > 1.0 {
        return (computed * 10.0).rounded() / 10.0
      }
    }
    switch device.deviceType {
    case .builtInUltraWideCamera:
      return 13.0
    case .builtInWideAngleCamera:
      return 24.0
    case .builtInTelephotoCamera:
      if device.localizedName.contains("5x") || device.localizedName.contains("120") {
        return 120.0
      }
      return 77.0
    case .builtInTrueDepthCamera:
      return 23.0
    default:
      return FilmicIosCaptureConstants.defaultEquivalentFocalMm
    }
  }

  /// Hardware identifier (e.g. `iPhone15,2`) plus the camera's name.
  static func model(of device: AVCaptureDevice) throws -> String {
    var systemInfo = utsname()
    guard uname(&systemInfo) == 0 else {
      throw FilmicCameraError.openFailed("uname failed with errno \(errno)")
    }
    let machine = withUnsafeBytes(of: &systemInfo.machine) { bytes in
      String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
    }
    return "\(machine) (\(device.localizedName))"
  }
}

/// A session with the camera input and a full-resolution photo output.
final class ConfiguredPhotoSession {
  let session: AVCaptureSession
  var device: AVCaptureDevice
  var input: AVCaptureDeviceInput
  let photoOutput: AVCapturePhotoOutput

  init(
    session: AVCaptureSession,
    device: AVCaptureDevice,
    input: AVCaptureDeviceInput,
    photoOutput: AVCapturePhotoOutput
  ) {
    self.session = session
    self.device = device
    self.input = input
    self.photoOutput = photoOutput
  }

  /// Leaves the session inside `beginConfiguration`; callers add outputs and
  /// then call `commitConfiguration`.
  static func make(
    facing: LensFacingWire,
    preferredCameraId: String? = nil,
    existingSession: AVCaptureSession? = nil,
    existingPhotoOutput: AVCapturePhotoOutput? = nil,
    existingInput: AVCaptureDeviceInput? = nil
  ) throws -> ConfiguredPhotoSession {
    try FilmicCameraPermission.ensureGranted()
    let device = try FilmicCameraDevices.find(facing, preferredCameraId: preferredCameraId)
    let input: AVCaptureDeviceInput
    do {
      input = try AVCaptureDeviceInput(device: device)
    } catch {
      throw FilmicCameraError.openFailed("\(device.localizedName): \(error.localizedDescription)")
    }

    if let session = existingSession, let photoOutput = existingPhotoOutput {
      session.beginConfiguration()
      if let oldInput = existingInput {
        session.removeInput(oldInput)
      }
      guard session.canAddInput(input) else {
        if let oldInput = existingInput {
          session.addInput(oldInput)
        }
        session.commitConfiguration()
        throw FilmicCameraError.sessionConfigureFailed("Session rejected \(device.localizedName)")
      }
      session.addInput(input)
      configureFullResolution(photoOutput, device: device)
      if let connection = photoOutput.connection(with: .video), connection.isVideoMirroringSupported {
        connection.automaticallyAdjustsVideoMirroring = false
        connection.isVideoMirrored = false
      }
      return ConfiguredPhotoSession(session: session, device: device, input: input, photoOutput: photoOutput)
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
    configureFullResolution(photoOutput, device: device)
    if let connection = photoOutput.connection(with: .video), connection.isVideoMirroringSupported {
      // Negatives stay sensor-native; mirroring is resolved in Rust.
      connection.automaticallyAdjustsVideoMirroring = false
      connection.isVideoMirrored = false
    }
    return ConfiguredPhotoSession(session: session, device: device, input: input, photoOutput: photoOutput)
  }

  fileprivate static func configureFullResolution(
    _ output: AVCapturePhotoOutput, device: AVCaptureDevice
  ) {
    if #available(iOS 16.0, *) {
      if let largest = largestPhotoDimensions(device.activeFormat) {
        output.maxPhotoDimensions = largest
      }
    } else {
      output.isHighResolutionCaptureEnabled = true
    }
    if #available(iOS 14.3, *), output.isAppleProRAWSupported {
      output.isAppleProRAWEnabled = true
    }
  }

  static func bestDimensions(
    for format: AVCaptureDevice.Format, fallback: CMVideoDimensions
  ) -> CMVideoDimensions {
    if #available(iOS 16.0, *), let largest = largestPhotoDimensions(format) {
      return largest
    }
    let hiRes = format.highResolutionStillImageDimensions
    return area(hiRes) > 0 ? hiRes : fallback
  }

  @available(iOS 16.0, *)
  static func largestPhotoDimensions(_ format: AVCaptureDevice.Format) -> CMVideoDimensions? {
    format.supportedMaxPhotoDimensions.max { area($0) < area($1) }
  }

  @available(iOS 16.0, *)
  static func smallestPhotoDimensions(_ format: AVCaptureDevice.Format) -> CMVideoDimensions? {
    format.supportedMaxPhotoDimensions.min { area($0) < area($1) }
  }

  static func area(_ dimensions: CMVideoDimensions) -> Int {
    Int(dimensions.width) * Int(dimensions.height)
  }

  /// Largest still size of the configured output.
  var stillDimensions: CMVideoDimensions {
    if #available(iOS 16.0, *) {
      return photoOutput.maxPhotoDimensions
    }
    return device.activeFormat.highResolutionStillImageDimensions
  }

  /// `maximumResolution` when ProRAW reads the sensor above its binned size.
  var rawResolutionMode: RawResolutionMode {
    guard FilmicRawFormats.preferredSingle(in: photoOutput) != nil else {
      return .none
    }
    if #available(iOS 16.0, *), photoOutput.isAppleProRAWEnabled,
      let smallest = Self.smallestPhotoDimensions(device.activeFormat),
      Self.area(photoOutput.maxPhotoDimensions) > Self.area(smallest)
    {
      return .maximumResolution
    }
    return .standard
  }

  private var logSourceAndHdrSupport: (LogSourceWire, Bool) {
    if #available(iOS 17.0, *),
      device.activeFormat.supportedColorSpaces.contains(.appleLog)
    {
      return (.appleLog, true)
    }
    return (.none, false)
  }

  private var minFocusDistanceDiopters: Double {
    if #available(iOS 15.0, *), device.minimumFocusDistance > 0 {
      return 1000.0 / Double(device.minimumFocusDistance)
    }
    return device.isLockingFocusWithCustomLensPositionSupported
      ? FilmicIosCaptureConstants.defaultMaxDiopters : 0.0
  }

  func capabilities(facing: LensFacingWire) throws -> [String: Any] {
    let rawFormat = FilmicRawFormats.preferredSingle(in: photoOutput)
    let bayer = FilmicRawFormats.bayer(in: photoOutput)
    let dimensions = stillDimensions
    let physicalSpecs = FilmicCameraDevices.enumeratePhysicalSpecs(
      facing: facing, fallbackDimensions: dimensions)
    let supportsManualFocus = device.isLockingFocusWithCustomLensPositionSupported
    let focusCalibration: FocusCalibrationWire =
      supportsManualFocus ? .approximate : .uncalibrated
    let minNs = max(
      0,
      Int64(
        CMTimeGetSeconds(device.activeFormat.minExposureDuration)
          * FilmicIosCaptureConstants.nanosPerSecond))
    let maxNs = max(
      minNs,
      Int64(
        CMTimeGetSeconds(device.activeFormat.maxExposureDuration)
          * FilmicIosCaptureConstants.nanosPerSecond))
    let (logSource, supports10BitHdr) = logSourceAndHdrSupport

    var map: [String: Any] = [
      FilmicCameraKey.hasCameraHardware: true,
      FilmicCameraKey.supportsRawSensor: rawFormat != nil,
      FilmicCameraKey.deviceMake: FilmicCaptureConstants.deviceMake,
      FilmicCameraKey.deviceModel: try FilmicCameraDevices.model(of: device),
      FilmicCameraKey.cfaPattern: rawFormat != nil && rawFormat == bayer
        ? FilmicIosCaptureConstants.cfaPatternFromDng : FilmicCaptureConstants.noCfaPattern,
      FilmicCameraKey.sensorWidth: Int(dimensions.width),
      FilmicCameraKey.sensorHeight: Int(dimensions.height),
      FilmicCameraKey.lensFacing: facing.rawValue,
      FilmicCameraKey.sensorOrientationDegrees: facing.sensorOrientationDegrees,
      FilmicCameraKey.rawResolutionMode: rawResolutionMode.rawValue,
      FilmicCameraKey.cameraId: device.uniqueID,
      FilmicCameraKey.physicalCameras: physicalSpecs.map { $0.channelMap },
      FilmicCameraKey.supportsFocusRegions: device.isFocusPointOfInterestSupported,
      FilmicCameraKey.supportsExposureRegions: device.isExposurePointOfInterestSupported,
      FilmicCameraKey.supportsAeLock: device.isExposureModeSupported(.locked),
      FilmicCameraKey.supportsAfLock: device.isFocusModeSupported(.locked),
      FilmicCameraKey.supportsManualFocus: supportsManualFocus,
      FilmicCameraKey.focusDistanceCalibration: focusCalibration.rawValue,
      FilmicCameraKey.minFocusDistanceDiopters: minFocusDistanceDiopters,
      FilmicCameraKey.exposureCompensationRangeStops: [
        FilmicCameraKey.minEv: Double(device.minExposureTargetBias),
        FilmicCameraKey.maxEv: Double(device.maxExposureTargetBias),
        FilmicCameraKey.stepEv: FilmicIosCaptureConstants.defaultEvStep,
      ],
      FilmicCameraKey.exposureTimeRangeNs: [
        FilmicCameraKey.minNs: minNs,
        FilmicCameraKey.maxNs: maxNs,
      ],
      FilmicCameraKey.isoRange: [
        FilmicCameraKey.minIso: Int(device.activeFormat.minISO),
        FilmicCameraKey.maxIso: Int(device.activeFormat.maxISO),
      ],
      FilmicCameraKey.supportedLogSource: logSource.rawValue,
      FilmicCameraKey.supports10BitHdrEncode: supports10BitHdr,
    ]
    if rawFormat == nil {
      map[FilmicCameraKey.fallbackReason] =
        "\(device.localizedName) exposes no RAW photo format; hardware JPEG tier"
    }
    return map
  }
}

/// The running camera session used by preview polling, focus/exposure HAL, and still capture.
final class ActiveCameraSession {
  private static var sharedSession: AVCaptureSession?
  private static var sharedPhotoOutput: AVCapturePhotoOutput?
  private static var sharedVideoOutput: AVCaptureVideoDataOutput?
  private static var sharedInput: AVCaptureDeviceInput?
  private static var pendingStopItem: DispatchWorkItem?

  let configured: ConfiguredPhotoSession
  let facing: LensFacingWire
  let deviceModel: String

  var device: AVCaptureDevice { configured.device }
  var photoOutput: AVCapturePhotoOutput { configured.photoOutput }

  init(
    facing: LensFacingWire,
    preferredCameraId: String? = nil,
    sampleDelegate: AVCaptureVideoDataOutputSampleBufferDelegate,
    sampleQueue: DispatchQueue
  ) throws {
    Self.pendingStopItem?.cancel()
    Self.pendingStopItem = nil

    let configured: ConfiguredPhotoSession
    if let existing = Self.sharedSession, let existingPhoto = Self.sharedPhotoOutput {
      configured = try ConfiguredPhotoSession.make(
        facing: facing,
        preferredCameraId: preferredCameraId,
        existingSession: existing,
        existingPhotoOutput: existingPhoto,
        existingInput: Self.sharedInput
      )
    } else {
      configured = try ConfiguredPhotoSession.make(
        facing: facing, preferredCameraId: preferredCameraId)
    }

    deviceModel = try FilmicCameraDevices.model(of: configured.device)

    let video: AVCaptureVideoDataOutput
    if let existingVideo = Self.sharedVideoOutput, configured.session.outputs.contains(existingVideo) {
      video = existingVideo
      video.setSampleBufferDelegate(sampleDelegate, queue: sampleQueue)
    } else {
      video = AVCaptureVideoDataOutput()
      video.videoSettings = [
        kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA)
      ]
      video.alwaysDiscardsLateVideoFrames = true
      video.setSampleBufferDelegate(sampleDelegate, queue: sampleQueue)
      guard configured.session.canAddOutput(video) else {
        configured.session.commitConfiguration()
        throw FilmicCameraError.sessionConfigureFailed("Session rejected the preview output")
      }
      configured.session.addOutput(video)
    }

    configured.session.commitConfiguration()

    if !configured.session.isRunning {
      configured.session.startRunning()
      guard configured.session.isRunning else {
        throw FilmicCameraError.sessionConfigureFailed("Capture session did not start")
      }
    }

    Self.sharedSession = configured.session
    Self.sharedPhotoOutput = configured.photoOutput
    Self.sharedVideoOutput = video
    Self.sharedInput = configured.input

    self.configured = configured
    self.facing = facing
  }

  func setFocusMeteringPoint(normX: Double, normY: Double) throws -> Bool {
    let point = CGPoint(x: min(max(normX, 0.0), 1.0), y: min(max(normY, 0.0), 1.0))
    try withLockedDevice { dev in
      if dev.isFocusPointOfInterestSupported {
        dev.focusPointOfInterest = point
        if dev.isFocusModeSupported(.autoFocus) {
          dev.focusMode = .autoFocus
        }
      }
      if dev.isExposurePointOfInterestSupported {
        dev.exposurePointOfInterest = point
        if dev.isExposureModeSupported(.autoExpose) {
          dev.exposureMode = .autoExpose
        }
      }
    }
    return true
  }

  func setExposureBias(evStops: Double) throws -> Bool {
    try withLockedDevice { dev in
      let clamped = min(max(Float(evStops), dev.minExposureTargetBias), dev.maxExposureTargetBias)
      dev.setExposureTargetBias(clamped, completionHandler: nil)
    }
    return true
  }

  func setAeAfLock(locked: Bool) throws -> Bool {
    try withLockedDevice { dev in
      let targetFocus: AVCaptureDevice.FocusMode = locked ? .locked : .continuousAutoFocus
      if dev.isFocusModeSupported(targetFocus) {
        dev.focusMode = targetFocus
      }
      let targetExposure: AVCaptureDevice.ExposureMode = locked ? .locked : .continuousAutoExposure
      if dev.isExposureModeSupported(targetExposure) {
        dev.exposureMode = targetExposure
      }
    }
    return true
  }

  func setManualFocus(focusDioptersOrNorm: Double) throws -> Bool {
    try withLockedDevice { dev in
      guard dev.isLockingFocusWithCustomLensPositionSupported else { return }
      let norm: Double
      if focusDioptersOrNorm <= 1.0 {
        norm = min(max(focusDioptersOrNorm, 0.0), 1.0)
      } else {
        let maxD = FilmicIosCaptureConstants.defaultMaxDiopters
        norm = 1.0 - min(max(focusDioptersOrNorm / maxD, 0.0), 1.0)
      }
      dev.setFocusModeLocked(lensPosition: Float(norm), completionHandler: nil)
    }
    return true
  }

  func setManualExposure(exposureTimeNs: Int64, iso: Int) throws -> Bool {
    try withLockedDevice { dev in
      guard dev.isExposureModeSupported(.custom) else { return }
      let format = dev.activeFormat
      let requestedDuration = CMTimeMake(
        value: max(1, exposureTimeNs),
        timescale: FilmicIosCaptureConstants.exposureTimescale)
      let clampedDuration = CMTimeClampToRange(
        requestedDuration,
        range: CMTimeRangeFromTimeToTime(
          start: format.minExposureDuration, end: format.maxExposureDuration))
      let clampedIso = min(max(Float(iso), format.minISO), format.maxISO)
      dev.setExposureModeCustom(duration: clampedDuration, iso: clampedIso, completionHandler: nil)
    }
    return true
  }

  func prepareShutterHalfPress() throws -> Bool {
    try withLockedDevice { dev in
      if dev.isFocusModeSupported(.autoFocus) {
        dev.focusMode = .autoFocus
      } else if dev.isFocusModeSupported(.locked) {
        dev.focusMode = .locked
      }
      if dev.isExposureModeSupported(.locked) {
        dev.exposureMode = .locked
      }
    }
    return true
  }

  private func withLockedDevice(_ body: (AVCaptureDevice) -> Void) throws {
    do {
      try device.lockForConfiguration()
    } catch {
      throw FilmicCameraError.captureFailed(
        "lockForConfiguration failed: \(error.localizedDescription)")
    }
    defer { device.unlockForConfiguration() }
    body(device)
  }

  /// In-place physical camera switch without reconstructing the session wrapper.
  func switchCamera(cameraId: String) throws -> Bool {
    let (newDevice, newFacing) = try FilmicCameraDevices.findById(cameraId)
    guard newDevice.uniqueID != device.uniqueID else {
      return true
    }
    let newInput = try AVCaptureDeviceInput(device: newDevice)
    let session = configured.session
    session.beginConfiguration()
    session.removeInput(configured.input)
    guard session.canAddInput(newInput) else {
      session.addInput(configured.input)
      session.commitConfiguration()
      throw FilmicCameraError.sessionConfigureFailed(
        "Session rejected input for \(newDevice.localizedName)"
      )
    }
    session.addInput(newInput)
    configured.device = newDevice
    configured.input = newInput
    Self.sharedInput = newInput
    ConfiguredPhotoSession.configureFullResolution(configured.photoOutput, device: newDevice)
    session.commitConfiguration()
    return true
  }

  func stop() {
    Self.pendingStopItem?.cancel()
    let session = configured.session
    let item = DispatchWorkItem { [weak session] in
      session?.stopRunning()
      if Self.sharedSession === session {
        Self.sharedSession = nil
        Self.sharedPhotoOutput = nil
        Self.sharedVideoOutput = nil
        Self.sharedInput = nil
      }
    }
    Self.pendingStopItem = item
    DispatchQueue.global(qos: .userInitiated).asyncAfter(
      deadline: .now() + .milliseconds(150),
      execute: item
    )
  }
}

/// Thread-safe `CVPixelBuffer` pool backing `FlutterTexture` on iOS (`S1`).
final class FilmicPixelBufferPool {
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
