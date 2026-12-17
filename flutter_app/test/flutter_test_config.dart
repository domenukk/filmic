import 'dart:async';
import 'dart:io';

import 'package:filmic/src/services/filmic_bridge_service.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

/// Global Flutter test harness configuration that loads real shipping Roboto
/// and MaterialIcons font metrics from the local Flutter SDK cache and
/// initializes the Rust FFI bridge before running tests.
Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  TestWidgetsFlutterBinding.ensureInitialized();
  if (!kIsWeb) {
    await _loadRealMaterialTestFonts();
    await FilmicBridgeService.ensureInitialized();
  }
  await testMain();
}

Future<void> _loadRealMaterialTestFonts() async {
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  final home =
      Platform.environment['HOME'] ?? Platform.environment['USERPROFILE'] ?? '';
  final candidateDirs = <String>[
    if (flutterRoot.isNotEmpty)
      '$flutterRoot/bin/cache/artifacts/material_fonts',
    if (home.isNotEmpty)
      '$home/.local/share/flutter/bin/cache/artifacts/material_fonts',
    if (home.isNotEmpty) '$home/flutter/bin/cache/artifacts/material_fonts',
    if (home.isNotEmpty)
      '$home/toolchains/flutter/bin/cache/artifacts/material_fonts',
  ];

  Directory? fontsDir;
  for (final path in candidateDirs) {
    final dir = Directory(path);
    if (dir.existsSync()) {
      fontsDir = dir;
      break;
    }
  }
  if (fontsDir == null) {
    return;
  }

  final robotoFiles = <String>[
    'Roboto-Regular.ttf',
    'Roboto-Medium.ttf',
    'Roboto-Bold.ttf',
    'Roboto-Light.ttf',
  ];
  final robotoLoader = FontLoader('Roboto');
  var loadedAnyRoboto = false;
  for (final fileName in robotoFiles) {
    final file = File('${fontsDir.path}/$fileName');
    if (file.existsSync()) {
      final bytes = file.readAsBytesSync();
      robotoLoader.addFont(
        Future<ByteData>.value(ByteData.sublistView(bytes)),
      );
      loadedAnyRoboto = true;
    }
  }
  if (loadedAnyRoboto) {
    await robotoLoader.load();
  }

  final iconsFile = File('${fontsDir.path}/MaterialIcons-Regular.otf');
  if (iconsFile.existsSync()) {
    final bytes = iconsFile.readAsBytesSync();
    final iconLoader = FontLoader('MaterialIcons')
      ..addFont(Future<ByteData>.value(ByteData.sublistView(bytes)));
    await iconLoader.load();
  }
}
