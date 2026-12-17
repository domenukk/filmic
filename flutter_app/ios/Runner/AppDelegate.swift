import Flutter
import Photos
import UIKit

final class FilmicNativeSharePlugin: NSObject, FlutterPlugin {
  static func register(with registrar: FlutterPluginRegistrar) {
    let channel = FlutterMethodChannel(
      name: FilmicCameraChannel.share,
      binaryMessenger: registrar.messenger()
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
            let text = args[FilmicShareArg.text] as? String else {
        result(false)
        return
      }
      let subject = args[FilmicShareArg.subject] as? String
      shareText(text: text, subject: subject, result: result)

    case .saveImageToPhotos:
      guard let args = call.arguments as? [String: Any],
            let path = args[FilmicShareArg.path] as? String else {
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
    DispatchQueue.main.async { [weak self] in
      guard let self = self else {
        result(false)
        return
      }
      var items: [Any] = paths.enumerated().compactMap { idx, path -> URL? in
        let url = FilmicCaptureCache.resolveSandboxUrl(URL(fileURLWithPath: path))
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        let explicitName = (displayNames != nil && idx < (displayNames?.count ?? 0))
          ? displayNames?[idx] : nil
        return FilmicExternalImportPlugin.stageNamedShareUrl(
          sourceUrl: url,
          explicitDisplayName: explicitName
        )
      }
      if let text = text, !text.isEmpty {
        items.append(text)
      }
      guard !items.isEmpty else {
        result(false)
        return
      }
      self.presentShareActivity(items: items, subject: nil, result: result)
    }
  }

  private func shareText(text: String, subject: String?, result: @escaping FlutterResult) {
    DispatchQueue.main.async { [weak self] in
      guard let self = self else {
        result(false)
        return
      }
      self.presentShareActivity(items: [text], subject: subject, result: result)
    }
  }

  private func presentShareActivity(
    items: [Any],
    subject: String?,
    result: @escaping FlutterResult
  ) {
    let activityVC = UIActivityViewController(activityItems: items, applicationActivities: nil)
    if let subject = subject, !subject.isEmpty {
      activityVC.setValue(subject, forKey: "subject")
    }
    guard let presenter = topViewController() else {
      result(false)
      return
    }
    if let popover = activityVC.popoverPresentationController {
      popover.sourceView = presenter.view
      popover.sourceRect = CGRect(
        x: presenter.view.bounds.midX,
        y: presenter.view.bounds.midY,
        width: 0,
        height: 0
      )
      popover.permittedArrowDirections = []
    }
    presenter.present(activityVC, animated: true) {
      result(true)
    }
  }

  private func saveImageToPhotos(path: String, result: @escaping FlutterResult) {
    let resolvedPath = FilmicCaptureCache.resolveSandboxUrl(URL(fileURLWithPath: path)).path
    FilmicPhotoLibraryWriter.saveImageToPhotos(path: resolvedPath) { success in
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
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    // Plugins are registered in `didInitializeImplicitFlutterEngine`: with the UIScene lifecycle
    // (FlutterSceneDelegate) no engine exists yet here, so `registrar(forPlugin:)` would vend nil
    // registrars and Swift plugins (e.g. file_picker_darwin) segfault on `registrar.messenger()`.

    // Keep the viewfinder and video recorder awake while Filmic is in the foreground.
    application.isIdleTimerDisabled = true

    // S11.10: Dispatch camera hardware and background warmup tasks asynchronously off the
    // main RunLoop so cold starts never trigger the iOS watchdog timer (0x8badf00d).
    DispatchQueue.global(qos: .userInitiated).async {
      _ = AVCaptureDevice.default(for: .video)
    }

    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    let registry = engineBridge.pluginRegistry
    GeneratedPluginRegistrant.register(with: registry)
    if let cameraRegistrar = registry.registrar(forPlugin: "FilmicHardwareCameraPlugin") {
      FilmicHardwareCameraPlugin.register(with: cameraRegistrar)
    }
    if let shareRegistrar = registry.registrar(forPlugin: "FilmicNativeSharePlugin") {
      FilmicNativeSharePlugin.register(with: shareRegistrar)
    }
    if let importRegistrar = registry.registrar(forPlugin: "FilmicExternalImportPlugin") {
      FilmicExternalImportPlugin.register(with: importRegistrar)
    }
    if let postureRegistrar = registry.registrar(forPlugin: "FilmicDisplayPosturePlugin") {
      FilmicDisplayPosturePlugin.register(with: postureRegistrar)
    }
  }

  override func application(
    _ application: UIApplication,
    supportedInterfaceOrientationsFor window: UIWindow?
  ) -> UIInterfaceOrientationMask {
    FilmicDisplayPosturePlugin.supportedOrientations(for: window)
  }

  override func applicationDidBecomeActive(_ application: UIApplication) {
    super.applicationDidBecomeActive(application)
    application.isIdleTimerDisabled = true
  }

  override func applicationWillResignActive(_ application: UIApplication) {
    application.isIdleTimerDisabled = false
    super.applicationWillResignActive(application)
  }

  override func applicationDidEnterBackground(_ application: UIApplication) {
    application.isIdleTimerDisabled = false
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
