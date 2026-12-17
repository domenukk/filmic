import XCTest

@testable import Runner

final class FilmicExternalImportTests: XCTestCase {
  private var stagingDir: URL!
  private var sourceDir: URL!

  override func setUpWithError() throws {
    try super.setUpWithError()
    let base = FileManager.default.temporaryDirectory.appendingPathComponent(
      "filmic_ext_import_tests_\(UUID().uuidString)",
      isDirectory: true
    )
    stagingDir = base.appendingPathComponent("incoming_imports", isDirectory: true)
    sourceDir = base.appendingPathComponent("source", isDirectory: true)
    try FileManager.default.createDirectory(at: sourceDir, withIntermediateDirectories: true)
  }

  override func tearDownWithError() throws {
    if let root = stagingDir?.deletingLastPathComponent() {
      try? FileManager.default.removeItem(at: root)
    }
    try super.tearDownWithError()
  }

  func testChannelNameMatchesDartContract() {
    XCTAssertEqual(FilmicCameraChannel.externalImport, "co.dmnk.filmic/external_import")
    XCTAssertEqual(FilmicExternalImportContract.consumePendingImports, "consumePendingImports")
    XCTAssertEqual(FilmicExternalImportContract.onExternalFilesOpened, "onExternalFilesOpened")
    XCTAssertEqual(FilmicExternalImportContract.stagingDirName, "incoming_imports")
  }

  func testRecipeDeepLinkStagesUtf8FilmicFileAndDrainsOnce() throws {
    let plugin = FilmicExternalImportPlugin(stagingDirectoryOverride: stagingDir)
    let rawLink = "filmic://recipe?json=%7B%22filmStock%22%3A%22Golden200%22%7D"
    let url = try XCTUnwrap(URL(string: rawLink))

    XCTAssertTrue(FilmicExternalImportPlugin.isSupportedIncomingUrl(url))
    XCTAssertEqual(plugin.enqueue(urls: [url]), 1)

    let firstDrain = plugin.drainPendingPayloads(markDartReady: false)
    XCTAssertEqual(firstDrain.count, 1)
    let stagedPath = try XCTUnwrap(firstDrain[0][FilmicExternalImportContract.keyPath])
    let stagedName = try XCTUnwrap(firstDrain[0][FilmicExternalImportContract.keyFileName])
    XCTAssertTrue(stagedPath.contains("/incoming_imports/"))
    XCTAssertTrue(stagedName.hasSuffix(".filmic"))
    XCTAssertEqual(try String(contentsOfFile: stagedPath, encoding: .utf8), rawLink)

    // Draining a second time yields empty array (exactly-once delivery).
    XCTAssertTrue(plugin.drainPendingPayloads(markDartReady: false).isEmpty)

    // Clickable https:// share URLs with ?recipe= stage identically.
    let httpsLink = "https://domenukk.github.io/filmic/app/?recipe=%7B%22film_stock%22%3A%22Golden200%22%7D"
    let httpsUrl = try XCTUnwrap(URL(string: httpsLink))
    XCTAssertTrue(FilmicExternalImportPlugin.isSupportedIncomingUrl(httpsUrl))
    XCTAssertEqual(plugin.enqueue(urls: [httpsUrl]), 1)
    let httpsDrain = plugin.drainPendingPayloads(markDartReady: false)
    XCTAssertEqual(httpsDrain.count, 1)
    let httpsPath = try XCTUnwrap(httpsDrain[0][FilmicExternalImportContract.keyPath])
    XCTAssertEqual(try String(contentsOfFile: httpsPath, encoding: .utf8), httpsLink)
  }

  func testFileUrlCopiesSupportedRawAndRejectsUnsupportedExtensions() throws {
    let plugin = FilmicExternalImportPlugin(stagingDirectoryOverride: stagingDir)
    let dngUrl = sourceDir.appendingPathComponent("portrait.dng")
    let dngBytes = Data([0x49, 0x49, 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00])
    try dngBytes.write(to: dngUrl)

    let exeUrl = sourceDir.appendingPathComponent("script.sh")
    try Data("#!/bin/sh\n".utf8).write(to: exeUrl)

    let emptyUrl = sourceDir.appendingPathComponent("empty.dng")
    try Data().write(to: emptyUrl)

    let httpUrl = try XCTUnwrap(URL(string: "https://example.com/recipe.filmic"))
    XCTAssertFalse(FilmicExternalImportPlugin.isSupportedIncomingUrl(httpUrl))
    XCTAssertFalse(FilmicExternalImportPlugin.isSupportedIncomingUrl(exeUrl))
    XCTAssertFalse(FilmicExternalImportPlugin.isSupportedIncomingUrl(sourceDir))

    let accepted = plugin.enqueue(urls: [dngUrl, exeUrl, emptyUrl, httpUrl, sourceDir])
    XCTAssertEqual(accepted, 1)

    let payloads = plugin.drainPendingPayloads(markDartReady: false)
    XCTAssertEqual(payloads.count, 1)
    XCTAssertEqual(payloads[0][FilmicExternalImportContract.keyFileName], "portrait.dng")
    let stagedPath = try XCTUnwrap(payloads[0][FilmicExternalImportContract.keyPath])
    XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: stagedPath)), dngBytes)
  }

  func testSanitizeFilenameStripsTraversalAndLeadingDots() {
    XCTAssertEqual(
      FilmicExternalImportPlugin.sanitizeFilename("../../etc/passwd.dng"),
      "passwd.dng"
    )
    XCTAssertEqual(
      FilmicExternalImportPlugin.sanitizeFilename("..hidden..file.cube"),
      "hidden_file.cube"
    )
    XCTAssertEqual(
      FilmicExternalImportPlugin.sanitizeFilename("a:b\\c.cr2"),
      "a_b_c.cr2"
    )
    XCTAssertEqual(
      FilmicExternalImportPlugin.sanitizeFilename("...", fallback: "fallback.dng"),
      "fallback.dng"
    )
  }

  func testSweepRemovesOnlyStaleStagedFiles() throws {
    try FileManager.default.createDirectory(at: stagingDir, withIntermediateDirectories: true)
    let staleUrl = stagingDir.appendingPathComponent("old.dng")
    let freshUrl = stagingDir.appendingPathComponent("fresh.dng")
    try Data([1, 2, 3]).write(to: staleUrl)
    try Data([4, 5, 6]).write(to: freshUrl)
    try FileManager.default.setAttributes(
      [.modificationDate: Date().addingTimeInterval(-7200)],
      ofItemAtPath: staleUrl.path
    )

    let plugin = FilmicExternalImportPlugin(stagingDirectoryOverride: stagingDir)
    plugin.sweepStaleStagingFiles(olderThan: 3600)

    XCTAssertFalse(FileManager.default.fileExists(atPath: staleUrl.path))
    XCTAssertTrue(FileManager.default.fileExists(atPath: freshUrl.path))
  }

  func testSupportedExtensionsAndShareDisplayNameStagingAndInfoPlistDocumentTypes() throws {
    for ext in [
      "dng", "cr2", "cr3", "crw", "nef", "arw", "orf", "rw2",
      "jpg", "png", "heic", "tiff", "webp", "filmic", "cube",
    ] {
      let url = sourceDir.appendingPathComponent("sample.\(ext)")
      XCTAssertTrue(
        FilmicExternalImportPlugin.isSupportedIncomingUrl(url),
        "Expected .\(ext) to be accepted"
      )
    }

    let src = sourceDir.appendingPathComponent("internal_v2.mp4")
    try Data([0x00, 0x00, 0x00, 0x18]).write(to: src)
    let staged = FilmicExternalImportPlugin.stageNamedShareUrl(
      sourceUrl: src,
      explicitDisplayName: "Filmic_20261126_180000.mp4"
    )
    XCTAssertEqual(staged.lastPathComponent, "Filmic_20261126_180000.mp4")
    XCTAssertTrue(FileManager.default.fileExists(atPath: staged.path))

    if let docTypes = Bundle.main.object(forInfoDictionaryKey: "CFBundleDocumentTypes")
      as? [[String: Any]]
    {
      XCTAssertFalse(docTypes.isEmpty)
      var contentTypes = Set<String>()
      for entry in docTypes {
        XCTAssertEqual(entry["LSHandlerRank"] as? String, "Alternate")
        if let items = entry["LSItemContentTypes"] as? [String] {
          contentTypes.formUnion(items)
        }
      }
      for requiredUti in [
        "public.camera-raw-image",
        "com.adobe.raw-image",
        "com.canon.cr2-raw-image",
        "com.nikon.raw-image",
        "com.sony.arw-raw-image",
        "com.olympus.raw-image",
        "com.panasonic.rw2-raw-image",
        "public.jpeg",
        "public.png",
        "public.heic",
        "public.tiff",
        "org.webmproject.webp",
        "co.dmnk.filmic.recipe-document",
        "co.dmnk.filmic.cube-lut",
      ] {
        XCTAssertTrue(contentTypes.contains(requiredUti), "Missing UTI \(requiredUti)")
      }
    }
  }

  func testDisplayPostureChannelAndSupportedOrientationsForIphoneDuoAndIpad() {
    XCTAssertEqual(FilmicCameraChannel.displayPosture, "co.dmnk.filmic/display_posture")
    // Standard iPhone (393x852) and folded iPhone Duo outer display (466x678) lock to portrait.
    XCTAssertEqual(
      FilmicDisplayPosturePlugin.supportedOrientations(
        forWindowSize: CGSize(width: 393, height: 852),
        idiom: .phone
      ),
      .portrait
    )
    XCTAssertEqual(
      FilmicDisplayPosturePlugin.supportedOrientations(
        forWindowSize: CGSize(width: 466, height: 678),
        idiom: .phone
      ),
      .portrait
    )
    // Unfolded iPhone Duo inner display (626x890 portrait / 890x626 landscape) rotates freely.
    XCTAssertEqual(
      FilmicDisplayPosturePlugin.supportedOrientations(
        forWindowSize: CGSize(width: 626, height: 890),
        idiom: .phone
      ),
      .allButUpsideDown
    )
    XCTAssertEqual(
      FilmicDisplayPosturePlugin.supportedOrientations(
        forWindowSize: CGSize(width: 890, height: 626),
        idiom: .phone
      ),
      .allButUpsideDown
    )
    // iPad always supports all 4 orientations.
    XCTAssertEqual(
      FilmicDisplayPosturePlugin.supportedOrientations(
        forWindowSize: CGSize(width: 1032, height: 1376),
        idiom: .pad
      ),
      .all
    )
  }

  func testDisplayPostureSnapshotEncodesDivisionAndOcclusionRects() throws {
    let snapshot = FilmicDisplayPostureSnapshot(
      hingeStatus: .partiallyOpen,
      hingeAngleDegrees: 112.5,
      divisionRects: [CGRect(x: 0, y: 300, width: 890, height: 26)],
      occlusionRects: [CGRect(x: 410, y: 0, width: 32, height: 32)],
      isFoldableDevice: true
    )
    let map = snapshot.toChannelMap()
    XCTAssertEqual(map[FilmicDisplayPostureContract.keyHingeStatus] as? String, "partiallyOpen")
    XCTAssertEqual(map[FilmicDisplayPostureContract.keyHingeAngleDegrees] as? Double, 112.5)
    XCTAssertEqual(map[FilmicDisplayPostureContract.keyIsFoldableDevice] as? Bool, true)
    let divisions = try XCTUnwrap(
      map[FilmicDisplayPostureContract.keyDivisionRects] as? [[String: Double]]
    )
    XCTAssertEqual(divisions.count, 1)
    XCTAssertEqual(divisions[0][FilmicDisplayPostureContract.keyTop], 300.0)
    XCTAssertEqual(divisions[0][FilmicDisplayPostureContract.keyWidth], 890.0)
  }

  func testFrontCameraAutoSwitchTriggersOnlyAcrossClosedAndOpenBoundary() {
    XCTAssertTrue(
      FilmicDisplayPosturePlugin.shouldAutoSwitchFrontCamera(from: .closed, to: .fullyOpen)
    )
    XCTAssertTrue(
      FilmicDisplayPosturePlugin.shouldAutoSwitchFrontCamera(from: .closed, to: .partiallyOpen)
    )
    XCTAssertTrue(
      FilmicDisplayPosturePlugin.shouldAutoSwitchFrontCamera(from: .fullyOpen, to: .closed)
    )
    XCTAssertTrue(
      FilmicDisplayPosturePlugin.shouldAutoSwitchFrontCamera(from: .partiallyOpen, to: .closed)
    )
    // Adjusting hinge angle while staying on the inner screen should NOT restart the camera.
    XCTAssertFalse(
      FilmicDisplayPosturePlugin.shouldAutoSwitchFrontCamera(from: .partiallyOpen, to: .fullyOpen)
    )
    XCTAssertFalse(
      FilmicDisplayPosturePlugin.shouldAutoSwitchFrontCamera(from: .fullyOpen, to: .partiallyOpen)
    )
    XCTAssertFalse(
      FilmicDisplayPosturePlugin.shouldAutoSwitchFrontCamera(from: .closed, to: .unknown)
    )
  }
}
