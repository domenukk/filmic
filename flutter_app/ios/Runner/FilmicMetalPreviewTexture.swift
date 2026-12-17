import CoreGraphics
import CoreImage
import CoreVideo
import Foundation
import ImageIO
import Metal

#if os(iOS)
  import Flutter
#elseif os(macOS)
  import FlutterMacOS
#endif

// Shared by the iOS and macOS Runner targets.

/// Zero-copy `CVMetalTextureCache` / `IOSurface` `FlutterTexture` preview sink shared by iOS and
/// macOS, awaiting live Metal compute `FilmRecipe` grading integration.
///
/// Allocates a double-buffered ring of `IOSurface`-backed `kCVPixelFormatType_32BGRA`
/// `CVPixelBuffer`s wrapped via `CVMetalTextureCache` (`MTLTexture`). Once Metal compute
/// `FilmRecipe` grading is wired into `writeFrame(...)`, incoming camera frames will grade and
/// blit GPU-to-GPU onto the inactive ring slot before atomically publishing it to
/// `FlutterTextureRegistry`, avoiding CPU pixel copies and never stalling `AVCaptureVideoDataOutput`'s
/// camera buffer pool. Falls back cleanly to a software `CIContext` renderer on non-Metal
/// environments (headless simulators / VMs), preserving exact orientation, crop, and color space.
///
/// Until live Metal compute `FilmRecipe` grading is implemented, `supportsGradedFilmSimOutput`
/// remains `false` so iOS and macOS never display ungraded raw camera frames in `flutterTexture`
/// mode and always route live preview through the Rust-graded `engineFrameStream` pipeline.
@available(macOS 10.15, *)
final class FilmicMetalPreviewTexture: NSObject, FlutterTexture {
  /// Explicit capability gate: `false` until live Metal compute `FilmRecipe` grading is wired
  /// into `FilmicMetalPreviewTexture`. Keeping this `false` ensures iOS and macOS never expose
  /// ungraded camera frames via `flutterTexture` and always use the graded `engineFrameStream`
  /// pipeline.
  static var supportsGradedFilmSimOutput: Bool { false }

  /// Diagnostic reason logged when `flutterTexture` registration is declined because live Metal
  /// `FilmRecipe` compute grading is not yet wired into `FilmicMetalPreviewTexture`.
  static let ungradedPreviewDeclineReason =
    "Apple Metal FilmRecipe compute grading is not yet wired into FilmicMetalPreviewTexture; using graded engineFrameStream"

  private struct RingSlot {
    let pixelBuffer: CVPixelBuffer
    let cvMetalTexture: CVMetalTexture?
    let metalTexture: MTLTexture?
  }

  private static let ringBufferCount = 2
  private static let bgraBytesPerPixel = 4
  private static let neutralCropThreshold = 1.0001
  private static let minValidTextureId: Int64 = 0
  #if os(iOS)
    private static let logTag = "FilmicMetalPreviewTexture(iOS)"
    private static let unmanagedContextName = "FilmicMetalPreviewTexture.iOS.Unmanaged"
    private static let managedContextName = "FilmicMetalPreviewTexture.iOS.Srgb"
    private static let cpuUnmanagedContextName = "FilmicMetalPreviewTexture.iOS.CpuUnmanaged"
    private static let cpuManagedContextName = "FilmicMetalPreviewTexture.iOS.CpuSrgb"
    static let defaultOrientation: CGImagePropertyOrientation = .right
  #elseif os(macOS)
    private static let logTag = "FilmicMetalPreviewTexture(macOS)"
    private static let unmanagedContextName = "FilmicMetalPreviewTexture.macOS.Unmanaged"
    private static let managedContextName = "FilmicMetalPreviewTexture.macOS.Srgb"
    private static let cpuUnmanagedContextName = "FilmicMetalPreviewTexture.macOS.CpuUnmanaged"
    private static let cpuManagedContextName = "FilmicMetalPreviewTexture.macOS.CpuSrgb"
    static let defaultOrientation: CGImagePropertyOrientation = .up
  #endif
  private static let srgbColorSpace =
    CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
  private static let linearSrgbWorkingSpace =
    CGColorSpace(name: CGColorSpace.extendedLinearSRGB)
    ?? CGColorSpace(name: CGColorSpace.linearSRGB)

  private let lock = NSLock()
  private let metalDevice: MTLDevice?
  private let commandQueue: MTLCommandQueue?
  private var textureCache: CVMetalTextureCache?
  private let unmanagedCiContext: CIContext?
  private let managedCiContext: CIContext?
  private var cpuUnmanagedCiContext: CIContext?
  private var cpuManagedCiContext: CIContext?

  private weak var textureRegistry: FlutterTextureRegistry?
  private var registeredTextureId: Int64?
  private var ringSlots: [RingSlot] = []
  private var ringWidth = 0
  private var ringHeight = 0
  private var activeSlotIndex = 0
  private var hasPublishedFrame = false

  override init() {
    let device = MTLCreateSystemDefaultDevice()
    metalDevice = device
    commandQueue = device?.makeCommandQueue()
    if let mtlDevice = device {
      var cache: CVMetalTextureCache?
      let status = CVMetalTextureCacheCreate(kCFAllocatorDefault, nil, mtlDevice, nil, &cache)
      if status == kCVReturnSuccess {
        textureCache = cache
      } else {
        NSLog("%@: CVMetalTextureCacheCreate failed (CVReturn %d)", Self.logTag, status)
      }
      unmanagedCiContext = CIContext(
        mtlDevice: mtlDevice,
        options: [
          .workingColorSpace: NSNull(),
          .outputColorSpace: NSNull(),
          .cacheIntermediates: false,
          .priorityRequestLow: false,
          .name: Self.unmanagedContextName,
        ]
      )
      var managedOptions: [CIContextOption: Any] = [
        .cacheIntermediates: false,
        .priorityRequestLow: false,
        .outputColorSpace: Self.srgbColorSpace,
        .name: Self.managedContextName,
      ]
      if let working = Self.linearSrgbWorkingSpace {
        managedOptions[.workingColorSpace] = working
      }
      managedCiContext = CIContext(mtlDevice: mtlDevice, options: managedOptions)
    } else {
      unmanagedCiContext = nil
      managedCiContext = nil
    }
    super.init()
  }

  deinit {
    unregister()
  }

  /// Current `FlutterTextureRegistry` texture ID when registered, else `nil`.
  var textureId: Int64? {
    lock.lock()
    defer { lock.unlock() }
    return registeredTextureId
  }

  var isRegistered: Bool {
    textureId != nil
  }

  /// Registers this texture with `registry` on the platform main thread (idempotent).
  ///
  /// Returns `nil` while `supportsGradedFilmSimOutput` is `false` so ungraded camera buffers can
  /// never be bound to a live Flutter texture.
  @discardableResult
  func register(with registry: FlutterTextureRegistry?) -> Int64? {
    guard Self.supportsGradedFilmSimOutput else {
      NSLog(
        "%@: declining FlutterTexture registration — %@",
        Self.logTag,
        Self.ungradedPreviewDeclineReason
      )
      return nil
    }
    lock.lock()
    if let existing = registeredTextureId {
      lock.unlock()
      return existing
    }
    lock.unlock()
    guard let registry = registry else { return nil }

    let registerOnMain: () -> Int64 = {
      registry.register(self)
    }
    let tid: Int64 =
      Thread.isMainThread ? registerOnMain() : DispatchQueue.main.sync(execute: registerOnMain)
    guard tid >= Self.minValidTextureId else {
      NSLog("%@: FlutterTextureRegistry.register returned invalid id %lld", Self.logTag, tid)
      return nil
    }

    lock.lock()
    if let existing = registeredTextureId {
      lock.unlock()
      DispatchQueue.main.async {
        registry.unregisterTexture(tid)
      }
      return existing
    }
    textureRegistry = registry
    registeredTextureId = tid
    lock.unlock()
    return tid
  }

  /// Unregisters the texture from `FlutterTextureRegistry` and releases the double-buffered ring
  /// + `CVMetalTextureCache` entries cleanly.
  func unregister() {
    lock.lock()
    let registry = textureRegistry
    let tid = registeredTextureId
    textureRegistry = nil
    registeredTextureId = nil
    resetRingLocked()
    lock.unlock()

    guard let registry = registry, let tid = tid else { return }
    if Thread.isMainThread {
      registry.unregisterTexture(tid)
    } else {
      DispatchQueue.main.async {
        registry.unregisterTexture(tid)
      }
    }
  }

  /// Presents `sourceBuffer` into the inactive double-buffered `IOSurface` ring slot via Metal
  /// (`MTLBlitCommandEncoder` or Metal-backed `CIContext` / `CIRenderDestination`) and publishes it.
  ///
  /// Refuses presentation and returns `false` while `supportsGradedFilmSimOutput` is `false`.
  @discardableResult
  func present(
    _ sourceBuffer: CVImageBuffer?,
    cropFactor: Double = FilmicCaptureConstants.minCropFactor,
    orientation: CGImagePropertyOrientation = FilmicMetalPreviewTexture.defaultOrientation
  ) -> Bool {
    guard Self.supportsGradedFilmSimOutput else { return false }
    guard let source = sourceBuffer else { return false }
    let srcWidth = CVPixelBufferGetWidth(source)
    let srcHeight = CVPixelBufferGetHeight(source)
    guard srcWidth > 0, srcHeight > 0 else { return false }

    let swapsAxes = Self.orientationSwapsAxes(orientation)
    let dstWidth = swapsAxes ? srcHeight : srcWidth
    let dstHeight = swapsAxes ? srcWidth : srcHeight

    lock.lock()
    guard registeredTextureId != nil, ensureRingLocked(width: dstWidth, height: dstHeight) else {
      lock.unlock()
      return false
    }
    let writeIndex = hasPublishedFrame ? ((activeSlotIndex + 1) % Self.ringBufferCount) : 0
    let targetSlot = ringSlots[writeIndex]
    let cache = textureCache
    lock.unlock()

    let safeCrop =
      cropFactor.isFinite
      ? min(max(cropFactor, FilmicCaptureConstants.minCropFactor), FilmicCaptureConstants.maxCropFactor)
      : FilmicCaptureConstants.minCropFactor

    let rendered = writeFrame(
      from: source,
      into: targetSlot,
      textureCache: cache,
      cropFactor: safeCrop,
      orientation: orientation
    )
    guard rendered else { return false }

    lock.lock()
    guard registeredTextureId != nil, ringSlots.count == Self.ringBufferCount,
      ringWidth == dstWidth, ringHeight == dstHeight
    else {
      lock.unlock()
      return false
    }
    activeSlotIndex = writeIndex
    hasPublishedFrame = true
    lock.unlock()
    return true
  }

  /// Notifies Flutter's raster thread that the newly presented `IOSurface` frame is ready.
  func notifyFrameAvailable() {
    lock.lock()
    let registry = textureRegistry
    let tid = registeredTextureId
    lock.unlock()
    guard let registry = registry, let tid = tid else { return }
    DispatchQueue.main.async {
      registry.textureFrameAvailable(tid)
    }
  }

  // MARK: - FlutterTexture

  func copyPixelBuffer() -> Unmanaged<CVPixelBuffer>? {
    lock.lock()
    defer { lock.unlock() }
    guard hasPublishedFrame, activeSlotIndex < ringSlots.count else {
      return nil
    }
    return Unmanaged.passRetained(ringSlots[activeSlotIndex].pixelBuffer)
  }

  // MARK: - GPU / Ring Internals

  private func writeFrame(
    from source: CVPixelBuffer,
    into targetSlot: RingSlot,
    textureCache: CVMetalTextureCache?,
    cropFactor: Double,
    orientation: CGImagePropertyOrientation
  ) -> Bool {
    let pixelFormat = CVPixelBufferGetPixelFormatType(source)
    let isAppleLog = FilmicLogDisplayCube.isAppleLog(source)
    let wideSourceSpace = FilmicPreviewResampler.wideGamutSourceColorSpace(for: source)

    if orientation == .up,
      cropFactor <= Self.neutralCropThreshold,
      pixelFormat == kCVPixelFormatType_32BGRA,
      !isAppleLog,
      wideSourceSpace == nil,
      CVPixelBufferGetIOSurface(source) != nil,
      let cache = textureCache,
      let dstTexture = targetSlot.metalTexture,
      let queue = commandQueue,
      blitZeroCopy(from: source, to: dstTexture, textureCache: cache, commandQueue: queue)
    {
      return true
    }

    if let dstTexture = targetSlot.metalTexture,
      let queue = commandQueue,
      let context = (wideSourceSpace != nil ? managedCiContext : unmanagedCiContext),
      renderWithMetalCoreImage(
        from: source,
        wideSourceSpace: wideSourceSpace,
        to: dstTexture,
        commandQueue: queue,
        context: context,
        cropFactor: cropFactor,
        orientation: orientation
      )
    {
      return true
    }

    return copyCpuFallback(
      from: source,
      into: targetSlot.pixelBuffer,
      wideSourceSpace: wideSourceSpace,
      cropFactor: cropFactor,
      orientation: orientation
    )
  }

  private func blitZeroCopy(
    from source: CVPixelBuffer,
    to dstTexture: MTLTexture,
    textureCache: CVMetalTextureCache,
    commandQueue: MTLCommandQueue
  ) -> Bool {
    let width = CVPixelBufferGetWidth(source)
    let height = CVPixelBufferGetHeight(source)
    guard width == dstTexture.width, height == dstTexture.height else { return false }

    let readAttrs: [CFString: Any] = [
      kCVMetalTextureUsage: NSNumber(value: MTLTextureUsage.shaderRead.rawValue)
    ]
    var srcCvTexture: CVMetalTexture?
    let status = CVMetalTextureCacheCreateTextureFromImage(
      kCFAllocatorDefault,
      textureCache,
      source,
      readAttrs as CFDictionary,
      .bgra8Unorm,
      width,
      height,
      0,
      &srcCvTexture
    )
    guard status == kCVReturnSuccess,
      let wrappedSrc = srcCvTexture,
      let srcTexture = CVMetalTextureGetTexture(wrappedSrc),
      let commandBuffer = commandQueue.makeCommandBuffer(),
      let blit = commandBuffer.makeBlitCommandEncoder()
    else {
      return false
    }
    return withExtendedLifetime(wrappedSrc) {
      blit.copy(
        from: srcTexture,
        sourceSlice: 0,
        sourceLevel: 0,
        sourceOrigin: MTLOrigin(x: 0, y: 0, z: 0),
        sourceSize: MTLSize(width: width, height: height, depth: 1),
        to: dstTexture,
        destinationSlice: 0,
        destinationLevel: 0,
        destinationOrigin: MTLOrigin(x: 0, y: 0, z: 0)
      )
      blit.endEncoding()
      commandBuffer.commit()
      commandBuffer.waitUntilCompleted()
      return commandBuffer.status == .completed
    }
  }

  private static func buildPlacedImage(
    from source: CVPixelBuffer,
    wideSourceSpace: CGColorSpace?,
    dstWidth: Int,
    dstHeight: Int,
    cropFactor: Double,
    orientation: CGImagePropertyOrientation
  ) -> CIImage {
    var image: CIImage
    if let wideSpace = wideSourceSpace {
      image = CIImage(cvPixelBuffer: source, options: [.colorSpace: wideSpace])
    } else {
      image = CIImage(cvPixelBuffer: source)
    }
    if let cube = FilmicLogDisplayCube.cube(for: source) {
      image = FilmicLogDisplayCube.apply(cube, to: image)
    }
    let oriented = orientation == .up ? image : image.oriented(orientation)
    let crop = FilmicPreviewResampler.cropRect(
      extent: oriented.extent,
      width: dstWidth,
      height: dstHeight,
      cropFactor: cropFactor
    )
    let scaleX = CGFloat(dstWidth) / max(crop.width, CGFloat.leastNonzeroMagnitude)
    let scaleY = CGFloat(dstHeight) / max(crop.height, CGFloat.leastNonzeroMagnitude)
    return oriented
      .cropped(to: crop)
      .clampedToExtent()
      .transformed(by: CGAffineTransform(translationX: -crop.origin.x, y: -crop.origin.y))
      .transformed(by: CGAffineTransform(scaleX: scaleX, y: scaleY))
  }

  private func renderWithMetalCoreImage(
    from source: CVPixelBuffer,
    wideSourceSpace: CGColorSpace?,
    to dstTexture: MTLTexture,
    commandQueue: MTLCommandQueue,
    context: CIContext,
    cropFactor: Double,
    orientation: CGImagePropertyOrientation
  ) -> Bool {
    let dstWidth = dstTexture.width
    let dstHeight = dstTexture.height
    let placed = Self.buildPlacedImage(
      from: source,
      wideSourceSpace: wideSourceSpace,
      dstWidth: dstWidth,
      dstHeight: dstHeight,
      cropFactor: cropFactor,
      orientation: orientation
    )
    let outputBounds = CGRect(x: 0, y: 0, width: dstWidth, height: dstHeight)

    guard let commandBuffer = commandQueue.makeCommandBuffer() else { return false }
    let destination = CIRenderDestination(mtlTexture: dstTexture, commandBuffer: commandBuffer)
    destination.isFlipped = true
    destination.colorSpace = wideSourceSpace != nil ? Self.srgbColorSpace : nil
    do {
      let renderTask = try context.startTask(
        toRender: placed,
        from: outputBounds,
        to: destination,
        at: .zero
      )
      commandBuffer.commit()
      commandBuffer.waitUntilCompleted()
      return withExtendedLifetime(renderTask) {
        commandBuffer.status == .completed
      }
    } catch {
      NSLog(
        "%@: Metal CIContext render failed: %@",
        Self.logTag,
        error.localizedDescription
      )
      return false
    }
  }

  private func softwareCiContext(colorManaged: Bool) -> CIContext {
    lock.lock()
    defer { lock.unlock() }
    if colorManaged {
      if let existing = cpuManagedCiContext {
        return existing
      }
      var options: [CIContextOption: Any] = [
        .useSoftwareRenderer: true,
        .cacheIntermediates: false,
        .priorityRequestLow: false,
        .outputColorSpace: Self.srgbColorSpace,
        .name: Self.cpuManagedContextName,
      ]
      if let working = Self.linearSrgbWorkingSpace {
        options[.workingColorSpace] = working
      }
      let created = CIContext(options: options)
      cpuManagedCiContext = created
      return created
    }
    if let existing = cpuUnmanagedCiContext {
      return existing
    }
    let created = CIContext(
      options: [
        .useSoftwareRenderer: true,
        .workingColorSpace: NSNull(),
        .outputColorSpace: NSNull(),
        .cacheIntermediates: false,
        .priorityRequestLow: false,
        .name: Self.cpuUnmanagedContextName,
      ]
    )
    cpuUnmanagedCiContext = created
    return created
  }

  private func copyCpuFallback(
    from source: CVPixelBuffer,
    into dest: CVPixelBuffer,
    wideSourceSpace: CGColorSpace?,
    cropFactor: Double,
    orientation: CGImagePropertyOrientation
  ) -> Bool {
    let dstWidth = CVPixelBufferGetWidth(dest)
    let dstHeight = CVPixelBufferGetHeight(dest)
    guard dstWidth > 0, dstHeight > 0 else { return false }

    let pixelFormat = CVPixelBufferGetPixelFormatType(source)
    let isAppleLog = FilmicLogDisplayCube.isAppleLog(source)
    if orientation == .up,
      !isAppleLog,
      wideSourceSpace == nil,
      pixelFormat == kCVPixelFormatType_32BGRA,
      CVPixelBufferGetWidth(source) == dstWidth,
      CVPixelBufferGetHeight(source) == dstHeight
    {
      if cropFactor > Self.neutralCropThreshold,
        FilmicRustBridge.cropScaleBgra(sourceBuffer: source, destBuffer: dest, cropFactor: cropFactor)
      {
        return true
      }
      if cropFactor <= Self.neutralCropThreshold,
        Self.copyBgraUpright(from: source, into: dest, width: dstWidth, height: dstHeight)
      {
        return true
      }
    }

    let placed = Self.buildPlacedImage(
      from: source,
      wideSourceSpace: wideSourceSpace,
      dstWidth: dstWidth,
      dstHeight: dstHeight,
      cropFactor: cropFactor,
      orientation: orientation
    )
    let outputBounds = CGRect(x: 0, y: 0, width: dstWidth, height: dstHeight)
    let context = softwareCiContext(colorManaged: wideSourceSpace != nil)
    if wideSourceSpace != nil {
      context.render(placed, to: dest, bounds: outputBounds, colorSpace: Self.srgbColorSpace)
      CVBufferSetAttachment(
        dest, kCVImageBufferCGColorSpaceKey, Self.srgbColorSpace, .shouldPropagate)
    } else {
      context.render(placed, to: dest, bounds: outputBounds, colorSpace: nil)
    }
    return true
  }

  private static func copyBgraUpright(
    from source: CVPixelBuffer,
    into dest: CVPixelBuffer,
    width: Int,
    height: Int
  ) -> Bool {
    CVPixelBufferLockBaseAddress(source, .readOnly)
    CVPixelBufferLockBaseAddress(dest, [])
    defer {
      CVPixelBufferUnlockBaseAddress(dest, [])
      CVPixelBufferUnlockBaseAddress(source, .readOnly)
    }
    guard let srcBase = CVPixelBufferGetBaseAddress(source),
      let dstBase = CVPixelBufferGetBaseAddress(dest)
    else {
      return false
    }
    let srcBytesPerRow = CVPixelBufferGetBytesPerRow(source)
    let dstBytesPerRow = CVPixelBufferGetBytesPerRow(dest)
    let rowBytes = min(width * Self.bgraBytesPerPixel, min(srcBytesPerRow, dstBytesPerRow))
    guard rowBytes > 0 else { return false }
    for row in 0..<height {
      memcpy(
        dstBase.advanced(by: row * dstBytesPerRow),
        srcBase.advanced(by: row * srcBytesPerRow),
        rowBytes
      )
    }
    return true
  }

  private func ensureRingLocked(width: Int, height: Int) -> Bool {
    if ringSlots.count == Self.ringBufferCount && ringWidth == width && ringHeight == height {
      return true
    }
    resetRingLocked()
    let pixelAttrs: [String: Any] = [
      kCVPixelBufferPixelFormatTypeKey as String: Int(kCVPixelFormatType_32BGRA),
      kCVPixelBufferWidthKey as String: width,
      kCVPixelBufferHeightKey as String: height,
      kCVPixelBufferIOSurfacePropertiesKey as String: [:] as [String: Any],
      kCVPixelBufferMetalCompatibilityKey as String: true,
    ]
    let writableTextureAttrs: [CFString: Any] = [
      kCVMetalTextureUsage: NSNumber(
        value: MTLTextureUsage.shaderRead.rawValue
          | MTLTextureUsage.shaderWrite.rawValue
          | MTLTextureUsage.renderTarget.rawValue
      )
    ]

    var allocated: [RingSlot] = []
    allocated.reserveCapacity(Self.ringBufferCount)
    for _ in 0..<Self.ringBufferCount {
      var buffer: CVPixelBuffer?
      let status = CVPixelBufferCreate(
        kCFAllocatorDefault,
        width,
        height,
        kCVPixelFormatType_32BGRA,
        pixelAttrs as CFDictionary,
        &buffer
      )
      guard status == kCVReturnSuccess, let pixelBuffer = buffer else {
        NSLog(
          "%@: CVPixelBufferCreate failed for %dx%d (CVReturn %d)",
          Self.logTag, width, height, status
        )
        return false
      }
      var cvTexture: CVMetalTexture?
      var mtlTexture: MTLTexture?
      if let cache = textureCache {
        let texStatus = CVMetalTextureCacheCreateTextureFromImage(
          kCFAllocatorDefault,
          cache,
          pixelBuffer,
          writableTextureAttrs as CFDictionary,
          .bgra8Unorm,
          width,
          height,
          0,
          &cvTexture
        )
        if texStatus == kCVReturnSuccess, let created = cvTexture {
          mtlTexture = CVMetalTextureGetTexture(created)
        } else {
          NSLog(
            "%@: CVMetalTextureCacheCreateTextureFromImage failed (CVReturn %d)",
            Self.logTag, texStatus
          )
        }
      }
      allocated.append(
        RingSlot(pixelBuffer: pixelBuffer, cvMetalTexture: cvTexture, metalTexture: mtlTexture)
      )
    }
    ringSlots = allocated
    ringWidth = width
    ringHeight = height
    activeSlotIndex = 0
    hasPublishedFrame = false
    return true
  }

  private func resetRingLocked() {
    ringSlots.removeAll()
    ringWidth = 0
    ringHeight = 0
    activeSlotIndex = 0
    hasPublishedFrame = false
    if let cache = textureCache {
      CVMetalTextureCacheFlush(cache, 0)
    }
  }

  private static func orientationSwapsAxes(_ orientation: CGImagePropertyOrientation) -> Bool {
    switch orientation {
    case .left, .right, .leftMirrored, .rightMirrored:
      return true
    case .up, .down, .upMirrored, .downMirrored:
      return false
    @unknown default:
      return false
    }
  }
}
