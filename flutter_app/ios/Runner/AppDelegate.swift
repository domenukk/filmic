import Flutter
import Photos
import UIKit

private let kFilmicCameraMethodChannel = "co.dmnk.filmic/camera"
private let kMethodShareFiles = "shareFiles"
private let kMethodShareText = "shareText"
private let kMethodSaveImageToPhotos = "saveImageToPhotos"

final class FilmicNativeSharePlugin: NSObject, FlutterPlugin {
  static func register(with registrar: FlutterPluginRegistrar) {
    let channel = FlutterMethodChannel(
      name: kFilmicCameraMethodChannel,
      binaryMessenger: registrar.messenger()
    )
    let instance = FilmicNativeSharePlugin()
    registrar.addMethodCallDelegate(instance, channel: channel)
  }

  func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    switch call.method {
    case kMethodShareFiles:
      guard let args = call.arguments as? [String: Any],
            let paths = args["paths"] as? [String] else {
        result(false)
        return
      }
      let text = args["text"] as? String
      shareFiles(paths: paths, text: text, result: result)

    case kMethodShareText:
      guard let args = call.arguments as? [String: Any],
            let text = args["text"] as? String else {
        result(false)
        return
      }
      let subject = args["subject"] as? String
      shareText(text: text, subject: subject, result: result)

    case kMethodSaveImageToPhotos:
      guard let args = call.arguments as? [String: Any],
            let path = args["path"] as? String else {
        result(false)
        return
      }
      saveImageToPhotos(path: path, result: result)

    default:
      result(FlutterMethodNotImplemented)
    }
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
    FilmicPhotoLibraryWriter.saveImageToPhotos(path: path) { success in
      DispatchQueue.main.async { result(success) }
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
}

@main
@objc class AppDelegate: FlutterAppDelegate {
  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    GeneratedPluginRegistrant.register(with: self)
    if let cameraRegistrar = registrar(forPlugin: "FilmicHardwareCameraPlugin") {
      FilmicHardwareCameraPlugin.register(with: cameraRegistrar)
    }
    if let shareRegistrar = registrar(forPlugin: "FilmicNativeSharePlugin") {
      FilmicNativeSharePlugin.register(with: shareRegistrar)
    }

    // S11.10: Dispatch camera hardware and background warmup tasks asynchronously off the
    // main RunLoop so cold starts never trigger the iOS watchdog timer (0x8badf00d).
    DispatchQueue.global(qos: .userInitiated).async {
      _ = AVCaptureDevice.default(for: .video)
    }

    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }

  override func applicationDidEnterBackground(_ application: UIApplication) {
    super.applicationDidEnterBackground(application)
    NotificationCenter.default.post(
      name: NSNotification.Name("FilmicAppDidEnterBackground"),
      object: nil
    )
  }

  override func applicationWillEnterForeground(_ application: UIApplication) {
    super.applicationWillEnterForeground(application)
    NotificationCenter.default.post(
      name: NSNotification.Name("FilmicAppWillEnterForeground"),
      object: nil
    )
  }

  override func applicationWillTerminate(_ application: UIApplication) {
    super.applicationWillTerminate(application)
    NotificationCenter.default.post(
      name: NSNotification.Name("FilmicAppWillTerminate"),
      object: nil
    )
  }
}
