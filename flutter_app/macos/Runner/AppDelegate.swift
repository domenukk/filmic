import Cocoa
import FlutterMacOS

final class FilmicNativeSharePlugin: NSObject, FlutterPlugin {
  private static let photoSaveQueueLabel = "co.dmnk.filmic.macos.share_photo_save"
  private let photoSaveQueue = DispatchQueue(label: photoSaveQueueLabel, qos: .userInitiated)

  static func register(with registrar: FlutterPluginRegistrar) {
    let channel = FlutterMethodChannel(
      name: FilmicCameraChannel.share,
      binaryMessenger: registrar.messenger
    )
    let instance = FilmicNativeSharePlugin()
    registrar.addMethodCallDelegate(instance, channel: channel)
  }

  func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    switch FilmicShareMethod(rawValue: call.method) {
    case .shareFiles:
      guard let args = call.arguments as? [String: Any],
            let paths = args[FilmicShareArg.paths] as? [String] else {
        result(false)
        return
      }
      let displayNames = args[FilmicShareArg.displayNames] as? [String]
      let text = args[FilmicShareArg.text] as? String
      shareFiles(paths: paths, displayNames: displayNames, text: text, result: result)

    case .shareText:
      guard let args = call.arguments as? [String: Any],
            let text = args[FilmicShareArg.text] as? String,
            !text.isEmpty else {
        result(false)
        return
      }
      let subject = args[FilmicShareArg.subject] as? String
      shareText(text: text, subject: subject, result: result)

    case .saveImageToPhotos:
      guard let args = call.arguments as? [String: Any],
            let path = args[FilmicShareArg.path] as? String,
            !path.isEmpty else {
        result(false)
        return
      }
      saveImageToPhotos(path: path, result: result)

    case .none:
      result(FlutterMethodNotImplemented)
    }
  }

  private func shareFiles(
    paths: [String],
    displayNames: [String]?,
    text: String?,
    result: @escaping FlutterResult
  ) {
    DispatchQueue.main.async {
      var originalFileUrls: [URL] = []
      var sharedFileUrls: [URL] = []
      for (idx, path) in paths.enumerated() {
        guard FileManager.default.fileExists(atPath: path) else { continue }
        let originalUrl = URL(fileURLWithPath: path)
        originalFileUrls.append(originalUrl)
        let explicitName = (displayNames != nil && idx < (displayNames?.count ?? 0))
          ? displayNames?[idx] : nil
        sharedFileUrls.append(
          FilmicExternalImportPlugin.stageNamedShareUrl(
            sourceUrl: originalUrl,
            explicitDisplayName: explicitName
          )
        )
      }
      var items: [Any] = sharedFileUrls
      if let text = text, !text.isEmpty {
        items.append(text)
      }
      guard !items.isEmpty else {
        result(false)
        return
      }
      if !Self.showSharingPicker(items: items), !originalFileUrls.isEmpty {
        NSWorkspace.shared.activateFileViewerSelecting(originalFileUrls)
      }
      result(true)
    }
  }

  private func shareText(text: String, subject: String?, result: @escaping FlutterResult) {
    DispatchQueue.main.async {
      guard !text.isEmpty else {
        result(false)
        return
      }
      let combined: String
      if let subject = subject, !subject.isEmpty {
        combined = "\(subject)\n\(text)"
      } else {
        combined = text
      }
      NSPasteboard.general.clearContents()
      NSPasteboard.general.setString(combined, forType: .string)
      _ = Self.showSharingPicker(items: [combined])
      result(true)
    }
  }

  @discardableResult
  private static func showSharingPicker(items: [Any]) -> Bool {
    guard let contentView = activeContentView() else {
      return false
    }
    let picker = NSSharingServicePicker(items: items)
    let anchorRect = NSRect(
      x: contentView.bounds.midX,
      y: contentView.bounds.midY,
      width: 1,
      height: 1
    )
    picker.show(relativeTo: anchorRect, of: contentView, preferredEdge: .minY)
    return true
  }

  private func saveImageToPhotos(path: String, result: @escaping FlutterResult) {
    guard #available(macOS 10.15, *) else {
      result(false)
      return
    }
    let basename = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    photoSaveQueue.async {
      do {
        _ = try FilmicMacPhotoLibrary.saveToPicturesAndStartImport(
          jpegPath: path,
          basename: basename,
          dngPath: nil
        )
        DispatchQueue.main.async { result(true) }
      } catch let err {
        NSLog("Filmic macOS saveImageToPhotos failed for %@: %@", path, String(describing: err))
        DispatchQueue.main.async { result(false) }
      }
    }
  }

  private static func activeContentView() -> NSView? {
    let window =
      NSApplication.shared.keyWindow
      ?? NSApplication.shared.mainWindow
      ?? NSApplication.shared.windows.first
    guard let visibleWindow = window, visibleWindow.isVisible else {
      return nil
    }
    return visibleWindow.contentView
  }
}

@main
class AppDelegate: FlutterAppDelegate {
  override func application(_ application: NSApplication, open urls: [URL]) {
    _ = FilmicExternalImportPlugin.shared.enqueue(urls: urls)
  }

  override func application(_ sender: NSApplication, openFile filename: String) -> Bool {
    return FilmicExternalImportPlugin.shared.enqueue(urls: [URL(fileURLWithPath: filename)]) > 0
  }

  override func application(_ sender: NSApplication, openFiles filenames: [String]) {
    let urls = filenames.map { URL(fileURLWithPath: $0) }
    let accepted = FilmicExternalImportPlugin.shared.enqueue(urls: urls)
    sender.reply(toOpenOrPrint: accepted > 0 ? .success : .failure)
  }

  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
    return true
  }

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool {
    return true
  }
}
