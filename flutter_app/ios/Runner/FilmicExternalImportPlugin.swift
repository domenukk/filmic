import Foundation

#if os(iOS)
  import Flutter
  import UIKit
#elseif os(macOS)
  import Cocoa
  import FlutterMacOS
#endif

// Shared by the iOS and macOS Runner targets.

/// Bridges OS `filmic://` recipe deep links and external file launches / drags into Dart's
/// `file_drop_service_io.dart` (`co.dmnk.filmic/external_import`), matching Android's
/// `ExternalMediaImportChannel.kt`.
///
/// Payloads are staged inside `<caches>/incoming_imports/` so Dart reads and automatically deletes
/// them after ingest (`rawPath.contains('/incoming_imports/')`).
final class FilmicExternalImportPlugin: NSObject, FlutterPlugin {
  static let shared = FilmicExternalImportPlugin()

  static let maxImportFileBytes: Int64 = 128 * 1024 * 1024
  static let maxDeepLinkBytes: Int = 256 * 1024
  static let maxQueuedPayloads: Int = 32
  static let staleStagingAgeSeconds: TimeInterval = 3600
  private static let recipeScheme = "filmic"
  private static let maxSanitizedFilenameLength = 120

  static let supportedFileExtensions: Set<String> = [
    "dng", "arw", "cr2", "cr3", "crw", "nef", "orf", "rw2", "raf", "pef", "srw", "raw",
    "jpg", "jpeg", "png", "webp", "heic", "heif", "tif", "tiff", "jxl", "avif",
    "filmic", "json", "cube",
  ]

  private static let shareStagingSubdirectory = "filmic_share_staging"

  private let stateLock = NSLock()
  private var channel: FlutterMethodChannel?
  private var dartConsumedInitial = false
  private var pendingPayloads: [[String: String]] = []
  private let stagingDirectoryOverride: URL?
  private let ioQueue = DispatchQueue(
    label: "co.dmnk.filmic.external_import.io",
    qos: .userInitiated
  )

  init(stagingDirectoryOverride: URL? = nil) {
    self.stagingDirectoryOverride = stagingDirectoryOverride
    super.init()
  }

  static func register(with registrar: FlutterPluginRegistrar) {
    let instance = FilmicExternalImportPlugin.shared
    #if os(iOS)
      let messenger = registrar.messenger()
    #elseif os(macOS)
      let messenger = registrar.messenger
    #endif
    let methodChannel = FlutterMethodChannel(
      name: FilmicCameraChannel.externalImport,
      binaryMessenger: messenger
    )
    instance.attach(channel: methodChannel)
    registrar.addMethodCallDelegate(instance, channel: methodChannel)
    #if os(iOS)
      registrar.addApplicationDelegate(instance)
      registrar.addSceneDelegate(instance)
    #endif
    instance.sweepStaleStagingFilesAsync()
  }

  func attach(channel: FlutterMethodChannel) {
    stateLock.lock()
    self.channel = channel
    dartConsumedInitial = false
    stateLock.unlock()
  }

  func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    switch call.method {
    case FilmicExternalImportContract.consumePendingImports:
      let drained = drainPendingPayloads(markDartReady: true)
      result(drained)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  /// Stages an array of OS-supplied URLs (`filmic://` deep links or `file://` documents) and
  /// delivers them to Dart (queued until `consumePendingImports` completes on cold start).
  @discardableResult
  func enqueue(urls: [URL]) -> Int {
    guard !urls.isEmpty else { return 0 }
    var stagedPayloads: [[String: String]] = []
    for url in urls {
      if let payload = stageIncomingUrl(url) {
        stagedPayloads.append(payload)
      }
    }
    guard !stagedPayloads.isEmpty else { return 0 }
    deliverOrQueue(stagedPayloads)
    return stagedPayloads.count
  }

  /// Drains queued payloads atomically. Exposed internally for tests.
  func drainPendingPayloads(markDartReady: Bool) -> [[String: String]] {
    stateLock.lock()
    let drained = pendingPayloads
    pendingPayloads.removeAll(keepingCapacity: false)
    if markDartReady {
      dartConsumedInitial = true
    }
    stateLock.unlock()
    return drained
  }

  /// Returns `true` when `url` is an `http(s)://...?recipe=...` or `?json=...` share URL.
  static func isRecipeWebUrl(_ url: URL) -> Bool {
    guard let scheme = url.scheme?.lowercased(),
      scheme == "https" || scheme == "http",
      let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems
    else {
      return false
    }
    return items.contains { item in
      let key = item.name.lowercased()
      return (key == "recipe" || key == "json") && !(item.value?.isEmpty ?? true)
    }
  }

  /// Returns `true` when `url` matches `filmic://...`, a clickable `https://.../?recipe=...`
  /// share link, or a supported local `file://` URL.
  static func isSupportedIncomingUrl(_ url: URL) -> Bool {
    if let scheme = url.scheme?.lowercased(), scheme == recipeScheme {
      return !url.absoluteString.isEmpty
    }
    if isRecipeWebUrl(url) {
      return true
    }
    guard url.isFileURL else { return false }
    let ext = url.pathExtension.lowercased()
    return supportedFileExtensions.contains(ext)
  }

  /// Produces a safe single-segment basename free of path separators, `..`, or control bytes.
  static func sanitizeFilename(_ raw: String, fallback: String = "imported.bin") -> String {
    let base = (raw as NSString).lastPathComponent
    var scalars = String.UnicodeScalarView()
    scalars.reserveCapacity(min(base.count, maxSanitizedFilenameLength))
    for scalar in base.unicodeScalars {
      if scalar.value < 0x20 || scalar == "/" || scalar == "\\" || scalar == ":" {
        scalars.append("_")
      } else {
        scalars.append(scalar)
      }
      if scalars.count >= maxSanitizedFilenameLength {
        break
      }
    }
    var cleaned = String(scalars).trimmingCharacters(in: .whitespacesAndNewlines)
    while cleaned.hasPrefix(".") {
      cleaned.removeFirst()
    }
    cleaned = cleaned.replacingOccurrences(of: "..", with: "_")
    if cleaned.isEmpty {
      return fallback
    }
    return cleaned
  }

  /// Stages an outgoing share URL under `<temporaryDirectory>/filmic_share_staging/<displayName>`
  /// when `explicitDisplayName` is non-empty and differs from `sourceUrl.lastPathComponent`, so
  /// `UIActivityViewController` (iOS) and `NSSharingServicePicker` (macOS) present clean filenames.
  static func stageNamedShareUrl(sourceUrl: URL, explicitDisplayName: String?) -> URL {
    guard let rawDisplay = explicitDisplayName?.trimmingCharacters(in: .whitespacesAndNewlines),
      !rawDisplay.isEmpty
    else {
      return sourceUrl
    }
    let safeName = sanitizeFilename(rawDisplay, fallback: sourceUrl.lastPathComponent)
    if safeName == sourceUrl.lastPathComponent {
      return sourceUrl
    }
    let fm = FileManager.default
    let stagingDir = fm.temporaryDirectory.appendingPathComponent(
      shareStagingSubdirectory,
      isDirectory: true
    )
    do {
      try fm.createDirectory(at: stagingDir, withIntermediateDirectories: true)
      let dest = stagingDir.appendingPathComponent(safeName, isDirectory: false)
      if fm.fileExists(atPath: dest.path) {
        try? fm.removeItem(at: dest)
      }
      if (try? fm.linkItem(at: sourceUrl, to: dest)) == nil {
        try fm.copyItem(at: sourceUrl, to: dest)
      }
      return dest
    } catch {
      NSLog(
        "FilmicExternalImport: share display-name staging fell back for %@: %@",
        safeName,
        String(describing: error)
      )
      return sourceUrl
    }
  }

  /// Stages one `filmic://` deep link or local `file://` document inside `<caches>/incoming_imports/`.
  func stageIncomingUrl(_ url: URL) -> [String: String]? {
    guard Self.isSupportedIncomingUrl(url) else { return nil }
    guard let stagingDir = ensureStagingDirectory() else { return nil }

    if url.scheme?.lowercased() == Self.recipeScheme || Self.isRecipeWebUrl(url) {
      let rawText = url.absoluteString
      guard let data = rawText.data(using: .utf8),
        !data.isEmpty,
        data.count <= Self.maxDeepLinkBytes
      else {
        return nil
      }
      let fileName = "deep_link_\(UUID().uuidString.prefix(8)).filmic"
      let dest = stagingDir.appendingPathComponent(fileName, isDirectory: false)
      do {
        try data.write(to: dest, options: .atomic)
        return [
          FilmicExternalImportContract.keyPath: dest.path,
          FilmicExternalImportContract.keyFileName: fileName,
        ]
      } catch {
        NSLog("FilmicExternalImport: failed writing deep link payload: %@", String(describing: error))
        return nil
      }
    }

    let didStartScoped = url.startAccessingSecurityScopedResource()
    defer {
      if didStartScoped {
        url.stopAccessingSecurityScopedResource()
      }
    }

    let resolved = url.resolvingSymlinksInPath()
    let resourceValues = try? resolved.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey])
    guard resourceValues?.isRegularFile == true else { return nil }
    if let size = resourceValues?.fileSize, Int64(size) > Self.maxImportFileBytes || size <= 0 {
      NSLog("FilmicExternalImport: rejecting oversized or empty file (%d bytes)", size)
      return nil
    }

    let safeName = Self.sanitizeFilename(url.lastPathComponent)
    let stagedName = "\(UUID().uuidString.prefix(8))_\(safeName)"
    // Resolve the (existing) staging directory once and build the destination under it.
    // Resolving the not-yet-existing destination separately is unreliable on iOS, where
    // `/var` and `/private/var` only collapse for paths that exist.
    let canonicalDirUrl = stagingDir.resolvingSymlinksInPath().standardizedFileURL
    let dest = canonicalDirUrl.appendingPathComponent(stagedName, isDirectory: false)
    guard dest.standardizedFileURL.path.hasPrefix(canonicalDirUrl.path + "/") else { return nil }

    do {
      try FileManager.default.copyItem(at: resolved, to: dest)
      return [
        FilmicExternalImportContract.keyPath: dest.path,
        FilmicExternalImportContract.keyFileName: safeName,
      ]
    } catch {
      NSLog(
        "FilmicExternalImport: copy failed for %@: %@",
        safeName,
        String(describing: error)
      )
      return nil
    }
  }

  /// Removes abandoned files older than `maxAge` in `<caches>/incoming_imports/`.
  func sweepStaleStagingFiles(olderThan maxAge: TimeInterval = staleStagingAgeSeconds) {
    guard let dir = resolvedStagingDirectoryUrl() else { return }
    let fm = FileManager.default
    guard let entries = try? fm.contentsOfDirectory(
      at: dir,
      includingPropertiesForKeys: [.contentModificationDateKey],
      options: [.skipsSubdirectoryDescendants]
    ) else { return }
    let cutoff = Date().addingTimeInterval(-maxAge)
    for entry in entries {
      if let mtime = (try? entry.resourceValues(forKeys: [.contentModificationDateKey]))?
        .contentModificationDate,
        mtime < cutoff
      {
        try? fm.removeItem(at: entry)
      }
    }
  }

  private func sweepStaleStagingFilesAsync() {
    ioQueue.async { [weak self] in
      self?.sweepStaleStagingFiles()
    }
  }

  private func resolvedStagingDirectoryUrl() -> URL? {
    if let override = stagingDirectoryOverride {
      return override
    }
    guard let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
    else { return nil }
    return caches.appendingPathComponent(FilmicExternalImportContract.stagingDirName, isDirectory: true)
  }

  private func ensureStagingDirectory() -> URL? {
    guard let dir = resolvedStagingDirectoryUrl() else { return nil }
    do {
      try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
      return dir
    } catch {
      NSLog("FilmicExternalImport: failed creating staging dir: %@", String(describing: error))
      return nil
    }
  }

  private func deliverOrQueue(_ payloads: [[String: String]]) {
    stateLock.lock()
    let activeChannel = channel
    let canPushLive = dartConsumedInitial && activeChannel != nil
    if !canPushLive {
      let remaining = max(0, Self.maxQueuedPayloads - pendingPayloads.count)
      if remaining > 0 {
        pendingPayloads.append(contentsOf: payloads.prefix(remaining))
      }
    }
    stateLock.unlock()

    guard canPushLive, let targetChannel = activeChannel else { return }
    DispatchQueue.main.async {
      targetChannel.invokeMethod(FilmicExternalImportContract.onExternalFilesOpened, arguments: payloads)
    }
  }
}

#if os(iOS)
  extension FilmicExternalImportPlugin: FlutterSceneLifeCycleDelegate {
    func scene(
      _ scene: UIScene,
      willConnectTo session: UISceneSession,
      options connectionOptions: UIScene.ConnectionOptions?
    ) -> Bool {
      var urls: [URL] = []
      if let urlContexts = connectionOptions?.urlContexts {
        urls.append(contentsOf: urlContexts.map(\.url))
      }
      if let activities = connectionOptions?.userActivities {
        for activity in activities where activity.activityType == NSUserActivityTypeBrowsingWeb {
          if let webUrl = activity.webpageURL {
            urls.append(webUrl)
          }
        }
      }
      guard !urls.isEmpty else { return false }
      return enqueue(urls: urls) > 0
    }

    func scene(_ scene: UIScene, continue userActivity: NSUserActivity) -> Bool {
      guard userActivity.activityType == NSUserActivityTypeBrowsingWeb,
        let webUrl = userActivity.webpageURL
      else {
        return false
      }
      return enqueue(urls: [webUrl]) > 0
    }

    func scene(_ scene: UIScene, openURLContexts URLContexts: Set<UIOpenURLContext>) -> Bool {
      let urls = URLContexts.map(\.url)
      return enqueue(urls: urls) > 0
    }

    func sceneDidBecomeActive(_ scene: UIScene) {
      DispatchQueue.main.async {
        UIApplication.shared.isIdleTimerDisabled = true
      }
    }

    func sceneWillResignActive(_ scene: UIScene) {
      DispatchQueue.main.async {
        UIApplication.shared.isIdleTimerDisabled = false
      }
    }

    func sceneWillEnterForeground(_ scene: UIScene) {
      NotificationCenter.default.post(
        name: NSNotification.Name("FilmicAppWillEnterForeground"),
        object: nil
      )
    }

    func sceneDidEnterBackground(_ scene: UIScene) {
      DispatchQueue.main.async {
        UIApplication.shared.isIdleTimerDisabled = false
      }
      NotificationCenter.default.post(
        name: NSNotification.Name("FilmicAppDidEnterBackground"),
        object: nil
      )
    }

    func application(
      _ application: UIApplication,
      open url: URL,
      options: [UIApplication.OpenURLOptionsKey: Any] = [:]
    ) -> Bool {
      return enqueue(urls: [url]) > 0
    }

    func application(
      _ application: UIApplication,
      continue userActivity: NSUserActivity,
      restorationHandler: @escaping ([UIUserActivityRestoring]?) -> Void
    ) -> Bool {
      guard userActivity.activityType == NSUserActivityTypeBrowsingWeb,
        let webUrl = userActivity.webpageURL
      else {
        return false
      }
      return enqueue(urls: [webUrl]) > 0
    }
  }
#endif
