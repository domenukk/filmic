package com.example.filmic_flutter_ui

import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine

class MainActivity : FlutterActivity() {
    private var hardwareCameraPlugin: FilmicHardwareCameraPlugin? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        hardwareCameraPlugin = FilmicHardwareCameraPlugin(
            activity = this,
            messenger = flutterEngine.dartExecutor.binaryMessenger,
        )
    }

    override fun onDestroy() {
        hardwareCameraPlugin?.dispose()
        hardwareCameraPlugin = null
        super.onDestroy()
    }
}
