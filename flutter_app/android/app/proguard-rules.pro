# Keep AndroidManifest.xml components instantiated reflectively by the Android framework
-keep class co.dmnk.filmic.MainActivity {
    *;
}
-keep class co.dmnk.filmic.FilmicVideoDevelopService {
    *;
}
-keep class co.dmnk.filmic.FilmicShareContentProvider {
    *;
}

# Keep Filmic JNI bridge class & all native method signatures bound by libfilmic_engine.so
-keep class co.dmnk.filmic.FilmicNativePreviewBridge {
    *;
}
-keepclasseswithmembernames,includedescriptorclasses class * {
    native <methods>;
}

# Keep reflective GeneratedPluginRegistrant entrypoint
-keep class io.flutter.plugins.GeneratedPluginRegistrant {
    *;
}

# Keep Dart JNI (`libdartjni.so` / `path_provider_android`) reflective & native bridge classes
-keep class com.github.dart_lang.jni.** {
    *;
}
-keep class com.github.dart_lang.jni_flutter.** {
    *;
}
