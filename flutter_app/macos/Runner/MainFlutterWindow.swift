import Cocoa
import FlutterMacOS

private let kFilmicWindowTitle = "Filmic"
private let kDefaultWindowWidth: CGFloat = 1200.0
private let kDefaultWindowHeight: CGFloat = 820.0
private let kMinWindowWidth: CGFloat = 480.0
private let kMinWindowHeight: CGFloat = 540.0

class MainFlutterWindow: NSWindow {
  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    self.contentViewController = flutterViewController
    self.title = kFilmicWindowTitle
    self.appearance = NSAppearance(named: .darkAqua)
    self.minSize = NSSize(width: kMinWindowWidth, height: kMinWindowHeight)
    self.setContentSize(NSSize(width: kDefaultWindowWidth, height: kDefaultWindowHeight))
    self.center()

    super.awakeFromNib()

    RegisterGeneratedPlugins(registry: flutterViewController)
    let cameraRegistrar = flutterViewController.registrar(
      forPlugin: "FilmicHardwareCameraPlugin"
    )
    if #available(macOS 10.15, *) {
      FilmicHardwareCameraPlugin.register(with: cameraRegistrar)
    } else {
      FilmicCameraUnavailablePlugin.register(with: cameraRegistrar)
    }
    let shareRegistrar = flutterViewController.registrar(
      forPlugin: "FilmicNativeSharePlugin"
    )
    FilmicNativeSharePlugin.register(with: shareRegistrar)
    let importRegistrar = flutterViewController.registrar(
      forPlugin: "FilmicExternalImportPlugin"
    )
    FilmicExternalImportPlugin.register(with: importRegistrar)
    registerForDraggedTypes([.fileURL])
  }

  func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    return extractSupportedFileUrls(from: sender.draggingPasteboard).isEmpty ? [] : .copy
  }

  func prepareForDragOperation(_ sender: NSDraggingInfo) -> Bool {
    return !extractSupportedFileUrls(from: sender.draggingPasteboard).isEmpty
  }

  func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    let urls = extractSupportedFileUrls(from: sender.draggingPasteboard)
    guard !urls.isEmpty else { return false }
    return FilmicExternalImportPlugin.shared.enqueue(urls: urls) > 0
  }

  private func extractSupportedFileUrls(from pasteboard: NSPasteboard) -> [URL] {
    let options: [NSPasteboard.ReadingOptionKey: Any] = [
      .urlReadingFileURLsOnly: true
    ]
    guard let urls = pasteboard.readObjects(forClasses: [NSURL.self], options: options) as? [URL]
    else {
      return []
    }
    return urls.filter { FilmicExternalImportPlugin.isSupportedIncomingUrl($0) }
  }
}
