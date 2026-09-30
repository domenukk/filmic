import AVFoundation
import Accelerate
import Flutter
import Photos
import UIKit

private let kFilmicCameraMethodChannel = "co.dmnk.filmic/camera"
private let kFilmicCameraFramesChannel = "co.dmnk.filmic/camera_frames"
private let kMethodStartCamera = "startCamera"
private let kMethodStopCamera = "stopCamera"
private let kMethodSwitchCamera = "switchCamera"
private let kMethodIsCameraAvailable = "isAvailable"
private let kMethodSetFocusDistance = "setFocusDistance"
private let kMethodSetAutoFocus = "setAutoFocus"
private let kMethodSetFocusPoint = "setFocusPoint"
private let kMethodSetZoomFactor = "setZoomFactor"
private let kMethodCaptureStillPhoto = "captureStillPhoto"
private let kMethodShareFiles = "shareFiles"
private let kMethodShareText = "shareText"
private let kMethodSaveImageToPhotos = "saveImageToPhotos"

/// High-performance AVFoundation hardware camera capture service.
///
/// Streams real-time 24-bit RGB frames converted via Apple Accelerate's SIMD `vImage`
/// to Flutter over a binary message channel with automatic backpressure control.
final class FilmicCameraCapture: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate, AVCapturePhotoCaptureDelegate {
  private let session = AVCaptureSession()
  private let videoOutput = AVCaptureVideoDataOutput()
  private let photoOutput = AVCapturePhotoOutput()
  private let cameraQueue = DispatchQueue(
    label: "co.dmnk.filmic.camera_queue",
    qos: .userInteractive
  )
  private let deliveryLock = NSLock()

  private var frameChannel: FlutterBasicMessageChannel?
  private var isConfigured = false
  private var isRunning = false
  private var isDeliveringFrame = false
  private var currentPosition: AVCaptureDevice.Position = .back
  private var activeDevice: AVCaptureDevice?
  private var pendingPhotoResult: FlutterResult?

  private let previewTargetWidth = 640
  private let previewTargetHeight = 480
  private var scaledBgraBuffer: UnsafeMutableRawPointer?

  override init() {
    scaledBgraBuffer = malloc(640 * 480 * 4)
    super.init()
  }

  deinit {
    if let buf = scaledBgraBuffer {
      free(buf)
    }
  }

  func setup(messenger: FlutterBinaryMessenger) {
    guard !isConfigured else { return }
    isConfigured = true

    frameChannel = FlutterBasicMessageChannel(
      name: kFilmicCameraFramesChannel,
      binaryMessenger: messenger,
      codec: FlutterBinaryCodec.sharedInstance()
    )

    let methodChannel = FlutterMethodChannel(
      name: kFilmicCameraMethodChannel,
      binaryMessenger: messenger
    )
    methodChannel.setMethodCallHandler { [weak self] (call, result) in
      guard let self = self else {
        result(false)
        return
      }
      switch call.method {
      case kMethodIsCameraAvailable:
        result(self.findCameraDevice(position: .back) != nil)
      case kMethodStartCamera:
        self.startCapture(result: result)
      case kMethodStopCamera:
        self.stopCapture()
        result(true)
      case kMethodSwitchCamera:
        self.switchCamera(result: result)
      case kMethodSetFocusDistance:
        let lensPosition: Float
        if let args = call.arguments as? [String: Any],
           let pos = args["lensPosition"] as? NSNumber {
          lensPosition = pos.floatValue
        } else {
          lensPosition = 0.5
        }
        self.setManualFocus(lensPosition: lensPosition, result: result)
      case kMethodSetAutoFocus:
        self.setAutoFocus(result: result)
      case kMethodSetFocusPoint:
        let x: CGFloat
        let y: CGFloat
        if let args = call.arguments as? [String: Any] {
          x = (args["x"] as? NSNumber).map { CGFloat(truncating: $0) } ?? 0.5
          y = (args["y"] as? NSNumber).map { CGFloat(truncating: $0) } ?? 0.5
        } else {
          x = 0.5
          y = 0.5
        }
        self.setFocusPoint(x: x, y: y, result: result)
      case kMethodSetZoomFactor:
        let factor: CGFloat
        if let args = call.arguments as? [String: Any],
           let f = args["zoomFactor"] as? NSNumber {
          factor = CGFloat(truncating: f)
        } else {
          factor = 1.0
        }
        self.setZoomFactor(factor: factor, result: result)
      case kMethodCaptureStillPhoto:
        let isRaw: Bool
        if let args = call.arguments as? [String: Any],
           let r = args["isRaw"] as? Bool {
          isRaw = r
        } else {
          isRaw = false
        }
        self.captureStillPhoto(isRaw: isRaw, result: result)
      case kMethodShareFiles:
        guard let args = call.arguments as? [String: Any],
              let paths = args["paths"] as? [String] else {
          result(false)
          return
        }
        let text = args["text"] as? String
        self.shareFiles(paths: paths, text: text, result: result)
      case kMethodShareText:
        guard let args = call.arguments as? [String: Any],
              let text = args["text"] as? String else {
          result(false)
          return
        }
        let subject = args["subject"] as? String
        self.shareText(text: text, subject: subject, result: result)
      case kMethodSaveImageToPhotos:
        guard let args = call.arguments as? [String: Any],
              let path = args["path"] as? String else {
          result(false)
          return
        }
        self.saveImageToPhotos(path: path, result: result)
      default:
        result(FlutterMethodNotImplemented)
      }
    }
  }

  private func startCapture(result: @escaping FlutterResult) {
    let authStatus = AVCaptureDevice.authorizationStatus(for: .video)
    switch authStatus {
    case .authorized:
      cameraQueue.async { [weak self] in
        guard let self = self else { return }
        let ok = self.configureAndStartSession()
        DispatchQueue.main.async {
          result(ok)
        }
      }
    case .notDetermined:
      AVCaptureDevice.requestAccess(for: .video) { [weak self] granted in
        guard let self = self else { return }
        if granted {
          self.cameraQueue.async {
            let ok = self.configureAndStartSession()
            DispatchQueue.main.async {
              result(ok)
            }
          }
        } else {
          DispatchQueue.main.async {
            result(false)
          }
        }
      }
    case .denied, .restricted:
      result(false)
    @unknown default:
      result(false)
    }
  }

  private func configureAndStartSession() -> Bool {
    if isRunning && session.isRunning {
      return true
    }

    session.beginConfiguration()
    if session.canSetSessionPreset(.photo) {
      session.sessionPreset = .photo
    } else if session.canSetSessionPreset(.vga640x480) {
      session.sessionPreset = .vga640x480
    }

    for input in session.inputs {
      session.removeInput(input)
    }
    for output in session.outputs {
      session.removeOutput(output)
    }

    guard
      let device = findCameraDevice(position: currentPosition),
      let input = try? AVCaptureDeviceInput(device: device)
    else {
      session.commitConfiguration()
      return false
    }
    self.activeDevice = device

    do {
      try device.lockForConfiguration()
      if device.isFocusModeSupported(.continuousAutoFocus) {
        device.focusMode = .continuousAutoFocus
      }
      if device.isAutoFocusRangeRestrictionSupported {
        device.autoFocusRangeRestriction = .none
      }
      if device.isExposureModeSupported(.continuousAutoExposure) {
        device.exposureMode = .continuousAutoExposure
      }
      device.unlockForConfiguration()
    } catch {
      NSLog("Filmic: device configuration error: \(error)")
    }

    if session.canAddInput(input) {
      session.addInput(input)
    } else {
      session.commitConfiguration()
      return false
    }

    videoOutput.videoSettings = [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA)
    ]
    videoOutput.alwaysDiscardsLateVideoFrames = true
    videoOutput.setSampleBufferDelegate(self, queue: cameraQueue)

    if session.canAddOutput(videoOutput) {
      session.addOutput(videoOutput)
    } else {
      session.commitConfiguration()
      return false
    }

    if session.canAddOutput(photoOutput) {
      session.addOutput(photoOutput)
      if photoOutput.isHighResolutionCaptureEnabled {
        photoOutput.isHighResolutionCaptureEnabled = true
      }
      photoOutput.maxPhotoQualityPrioritization = .quality
    }

    if let connection = videoOutput.connection(with: .video) {
      if connection.isVideoOrientationSupported {
        connection.videoOrientation = .portrait
      }
      if currentPosition == .front && connection.isVideoMirroringSupported {
        connection.isVideoMirrored = true
      }
    }

    session.commitConfiguration()
    session.startRunning()
    isRunning = true
    return true
  }

  private func stopCapture() {
    cameraQueue.async { [weak self] in
      guard let self = self else { return }
      if self.session.isRunning {
        self.session.stopRunning()
      }
      self.isRunning = false
    }
  }

  private func switchCamera(result: @escaping FlutterResult) {
    cameraQueue.async { [weak self] in
      guard let self = self else { return }
      self.currentPosition = (self.currentPosition == .back) ? .front : .back
      let ok = self.configureAndStartSession()
      DispatchQueue.main.async {
        result(ok)
      }
    }
  }

  func captureOutput(
    _ output: AVCaptureOutput,
    didOutput sampleBuffer: CMSampleBuffer,
    from connection: AVCaptureConnection
  ) {
    deliveryLock.lock()
    if isDeliveringFrame {
      deliveryLock.unlock()
      return
    }
    isDeliveringFrame = true
    deliveryLock.unlock()

    guard let pixelBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) else {
      resetDeliveryFlag()
      return
    }

    CVPixelBufferLockBaseAddress(pixelBuffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(pixelBuffer, .readOnly) }

    let width = CVPixelBufferGetWidth(pixelBuffer)
    let height = CVPixelBufferGetHeight(pixelBuffer)
    let bytesPerRow = CVPixelBufferGetBytesPerRow(pixelBuffer)
    guard let baseAddress = CVPixelBufferGetBaseAddress(pixelBuffer) else {
      resetDeliveryFlag()
      return
    }

    let outWidth = previewTargetWidth
    let outHeight = previewTargetHeight
    let headerSize = 8
    let rgbByteCount = outWidth * outHeight * 3
    var payload = Data(count: headerSize + rgbByteCount)

    let convertedOk = payload.withUnsafeMutableBytes { (rawBuffer: UnsafeMutableRawBufferPointer) -> Bool in
      guard let dstPtr = rawBuffer.baseAddress else { return false }
      var w = UInt32(outWidth).littleEndian
      var h = UInt32(outHeight).littleEndian
      memcpy(dstPtr, &w, 4)
      memcpy(dstPtr.advanced(by: 4), &h, 4)

      var src = vImage_Buffer(
        data: baseAddress,
        height: vImagePixelCount(height),
        width: vImagePixelCount(width),
        rowBytes: bytesPerRow
      )
      var dst = vImage_Buffer(
        data: dstPtr.advanced(by: headerSize),
        height: vImagePixelCount(outHeight),
        width: vImagePixelCount(outWidth),
        rowBytes: outWidth * 3
      )

      if width == outWidth && height == outHeight {
        let err = vImageConvert_BGRA8888toRGB888(&src, &dst, vImage_Flags(kvImageNoFlags))
        return err == kvImageNoError
      } else if let scaledBgra = self.scaledBgraBuffer {
        var scaled = vImage_Buffer(
          data: scaledBgra,
          height: vImagePixelCount(outHeight),
          width: vImagePixelCount(outWidth),
          rowBytes: outWidth * 4
        )
        let scaleErr = vImageScale_ARGB8888(&src, &scaled, nil, vImage_Flags(kvImageNoFlags))
        guard scaleErr == kvImageNoError else { return false }
        let convErr = vImageConvert_BGRA8888toRGB888(&scaled, &dst, vImage_Flags(kvImageNoFlags))
        return convErr == kvImageNoError
      }
      return false
    }

    guard convertedOk else {
      resetDeliveryFlag()
      return
    }

    DispatchQueue.main.async { [weak self] in
      guard let self = self else { return }
      guard let channel = self.frameChannel else {
        self.resetDeliveryFlag()
        return
      }
      channel.sendMessage(payload) { [weak self] _ in
        self?.resetDeliveryFlag()
      }
    }
  }

  private func findCameraDevice(position: AVCaptureDevice.Position) -> AVCaptureDevice? {
    if position == .back {
      let multiTypes: [AVCaptureDevice.DeviceType] = [
        .builtInTripleCamera,
        .builtInDualWideCamera,
        .builtInDualCamera,
        .builtInWideAngleCamera,
      ]
      let discovery = AVCaptureDevice.DiscoverySession(
        deviceTypes: multiTypes,
        mediaType: .video,
        position: .back
      )
      if let device = discovery.devices.first {
        return device
      }
    }
    return AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: position)
  }

  private func setZoomFactor(factor: CGFloat, result: @escaping FlutterResult) {
    cameraQueue.async { [weak self] in
      guard let self = self, let device = self.activeDevice else {
        DispatchQueue.main.async { result(false) }
        return
      }
      do {
        try device.lockForConfiguration()
        let minZoom = device.minAvailableVideoZoomFactor
        let maxZoom = min(device.maxAvailableVideoZoomFactor, 15.0)
        let clamped = max(minZoom, min(factor, maxZoom))
        device.videoZoomFactor = clamped
        device.unlockForConfiguration()
        DispatchQueue.main.async { result(true) }
      } catch {
        DispatchQueue.main.async { result(false) }
      }
    }
  }

  private func setManualFocus(lensPosition: Float, result: @escaping FlutterResult) {
    cameraQueue.async { [weak self] in
      guard let self = self, let device = self.activeDevice else {
        DispatchQueue.main.async { result(false) }
        return
      }
      do {
        try device.lockForConfiguration()
        let clampedPos = min(max(lensPosition, 0.0), 1.0)
        if device.isLockingFocusWithCustomLensPositionSupported {
          device.setFocusModeLocked(lensPosition: clampedPos, completionHandler: nil)
        } else if device.isFocusModeSupported(.locked) {
          device.focusMode = .locked
        }
        device.unlockForConfiguration()
        DispatchQueue.main.async { result(true) }
      } catch {
        DispatchQueue.main.async { result(false) }
      }
    }
  }

  private func setAutoFocus(result: @escaping FlutterResult) {
    cameraQueue.async { [weak self] in
      guard let self = self, let device = self.activeDevice else {
        DispatchQueue.main.async { result(false) }
        return
      }
      do {
        try device.lockForConfiguration()
        if device.isFocusPointOfInterestSupported {
          device.focusPointOfInterest = CGPoint(x: 0.5, y: 0.5)
        }
        if device.isFocusModeSupported(.continuousAutoFocus) {
          device.focusMode = .continuousAutoFocus
        }
        if device.isExposurePointOfInterestSupported {
          device.exposurePointOfInterest = CGPoint(x: 0.5, y: 0.5)
        }
        if device.isExposureModeSupported(.continuousAutoExposure) {
          device.exposureMode = .continuousAutoExposure
        }
        device.unlockForConfiguration()
        DispatchQueue.main.async { result(true) }
      } catch {
        DispatchQueue.main.async { result(false) }
      }
    }
  }

  private func setFocusPoint(x: CGFloat, y: CGFloat, result: @escaping FlutterResult) {
    cameraQueue.async { [weak self] in
      guard let self = self, let device = self.activeDevice else {
        DispatchQueue.main.async { result(false) }
        return
      }
      do {
        try device.lockForConfiguration()
        let clampedX = min(max(x, 0.0), 1.0)
        let clampedY = min(max(y, 0.0), 1.0)
        let point = (self.currentPosition == .back)
          ? CGPoint(x: clampedY, y: 1.0 - clampedX)
          : CGPoint(x: clampedY, y: clampedX)

        if device.isFocusPointOfInterestSupported {
          device.focusPointOfInterest = point
        }
        if device.isFocusModeSupported(.autoFocus) {
          device.focusMode = .autoFocus
        } else if device.isFocusModeSupported(.continuousAutoFocus) {
          device.focusMode = .continuousAutoFocus
        }
        if device.isExposurePointOfInterestSupported {
          device.exposurePointOfInterest = point
        }
        if device.isExposureModeSupported(.autoExpose) {
          device.exposureMode = .autoExpose
        } else if device.isExposureModeSupported(.continuousAutoExposure) {
          device.exposureMode = .continuousAutoExposure
        }
        device.unlockForConfiguration()
        DispatchQueue.main.async { result(true) }
      } catch {
        DispatchQueue.main.async { result(false) }
      }
    }
  }

  private func captureStillPhoto(isRaw: Bool, result: @escaping FlutterResult) {
    cameraQueue.async { [weak self] in
      guard let self = self else {
        DispatchQueue.main.async { result(FlutterError(code: "DEALLOCATED", message: nil, details: nil)) }
        return
      }
      guard self.session.isRunning else {
        DispatchQueue.main.async { result(FlutterError(code: "SESSION_STOPPED", message: "Camera is not running", details: nil)) }
        return
      }
      guard self.pendingPhotoResult == nil else {
        DispatchQueue.main.async { result(FlutterError(code: "BUSY", message: "Photo capture already in progress", details: nil)) }
        return
      }
      self.pendingPhotoResult = result

      let photoSettings: AVCapturePhotoSettings
      if isRaw, let rawFormat = self.photoOutput.availableRawPhotoPixelFormatTypes.first {
        photoSettings = AVCapturePhotoSettings(rawPixelFormatType: rawFormat)
      } else {
        photoSettings = AVCapturePhotoSettings(format: [AVVideoCodecKey: AVVideoCodecType.jpeg])
      }
      if self.photoOutput.isHighResolutionCaptureEnabled {
        photoSettings.isHighResolutionPhotoEnabled = true
      }
      photoSettings.photoQualityPrioritization = .quality

      if let connection = self.photoOutput.connection(with: .video) {
        if connection.isVideoOrientationSupported {
          connection.videoOrientation = .portrait
        }
        if self.currentPosition == .front && connection.isVideoMirroringSupported {
          connection.isVideoMirrored = true
        }
      }

      self.photoOutput.capturePhoto(with: photoSettings, delegate: self)
    }
  }

  func photoOutput(
    _ output: AVCapturePhotoOutput,
    didFinishProcessingPhoto photo: AVCapturePhoto,
    error: Error?
  ) {
    let finish = { [weak self] (res: Any?) in
      DispatchQueue.main.async {
        self?.pendingPhotoResult?(res)
        self?.pendingPhotoResult = nil
      }
    }

    if let error = error {
      finish(FlutterError(code: "CAPTURE_FAILED", message: error.localizedDescription, details: nil))
      return
    }

    guard let fileData = photo.fileDataRepresentation() else {
      finish(FlutterError(code: "NO_DATA", message: "Failed to extract photo data representation", details: nil))
      return
    }

    let isRaw = photo.isRawPhoto
    let dims = photo.resolvedSettings.photoDimensions
    finish([
      "data": FlutterStandardTypedData(bytes: fileData),
      "isRaw": isRaw,
      "width": Int(dims.width),
      "height": Int(dims.height)
    ])
  }

  private func shareFiles(paths: [String], text: String?, result: @escaping FlutterResult) {
    DispatchQueue.main.async { [weak self] in
      guard let self = self else {
        result(false)
        return
      }
      var items: [Any] = paths.compactMap { path -> URL? in
        let url = URL(fileURLWithPath: path)
        return FileManager.default.fileExists(atPath: path) ? url : nil
      }
      if let text = text, !text.isEmpty {
        items.append(text)
      }
      guard !items.isEmpty else {
        result(false)
        return
      }
      let activityVC = UIActivityViewController(activityItems: items, applicationActivities: nil)
      guard let presenter = self.topViewController() else {
        result(false)
        return
      }
      if let popover = activityVC.popoverPresentationController {
        popover.sourceView = presenter.view
        popover.sourceRect = CGRect(x: presenter.view.bounds.midX, y: presenter.view.bounds.midY, width: 0, height: 0)
        popover.permittedArrowDirections = []
      }
      presenter.present(activityVC, animated: true) {
        result(true)
      }
    }
  }

  private func shareText(text: String, subject: String?, result: @escaping FlutterResult) {
    DispatchQueue.main.async { [weak self] in
      guard let self = self else {
        result(false)
        return
      }
      let activityVC = UIActivityViewController(activityItems: [text], applicationActivities: nil)
      if let subject = subject, !subject.isEmpty {
        activityVC.setValue(subject, forKey: "subject")
      }
      guard let presenter = self.topViewController() else {
        result(false)
        return
      }
      if let popover = activityVC.popoverPresentationController {
        popover.sourceView = presenter.view
        popover.sourceRect = CGRect(x: presenter.view.bounds.midX, y: presenter.view.bounds.midY, width: 0, height: 0)
        popover.permittedArrowDirections = []
      }
      presenter.present(activityVC, animated: true) {
        result(true)
      }
    }
  }

  private func saveImageToPhotos(path: String, result: @escaping FlutterResult) {
    DispatchQueue.global(qos: .userInitiated).async {
      guard let image = UIImage(contentsOfFile: path) else {
        DispatchQueue.main.async { result(false) }
        return
      }
      PHPhotoLibrary.requestAuthorization { status in
        guard status == .authorized || status == .limited else {
          DispatchQueue.main.async { result(false) }
          return
        }
        PHPhotoLibrary.shared().performChanges({
          PHAssetChangeRequest.creationRequestForAsset(from: image)
        }) { success, _ in
          DispatchQueue.main.async { result(success) }
        }
      }
    }
  }

  private func topViewController() -> UIViewController? {
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    for scene in scenes {
      if let window = scene.windows.first(where: { $0.isKeyWindow }) ?? scene.windows.first {
        var top = window.rootViewController
        while let presented = top?.presentedViewController {
          top = presented
        }
        if let top = top {
          return top
        }
      }
    }
    return nil
  }

  private func resetDeliveryFlag() {
    deliveryLock.lock()
    isDeliveringFrame = false
    deliveryLock.unlock()
  }
}

@main
@objc class AppDelegate: FlutterAppDelegate {
  private let cameraCapture = FilmicCameraCapture()

  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    GeneratedPluginRegistrant.register(with: self)
    if let registrar = self.registrar(forPlugin: "FilmicCameraCapture") {
      cameraCapture.setup(messenger: registrar.messenger())
    }
    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }
}
