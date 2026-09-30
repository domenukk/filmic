import Cocoa
import FlutterMacOS

@main
class AppDelegate: FlutterAppDelegate {
  override func applicationDidFinishLaunching(_ notification: Notification) {
    if let window = mainFlutterWindow,
       let controller = window.contentViewController as? FlutterViewController {
      let registrar = controller.registrar(forPlugin: "FilmicHardwareCameraPlugin")
      if #available(macOS 10.15, *) {
        FilmicHardwareCameraPlugin.register(with: registrar)
      } else {
        FilmicCameraUnavailablePlugin.register(with: registrar)
      }
    }
  }

  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
    return true
  }

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool {
    return true
  }
}
