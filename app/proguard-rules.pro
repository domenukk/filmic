# Filmic Camera App — ProGuard Rules
# Keep JNI native methods
-keepclasseswithmembernames class * {
    native <methods>;
}

# Keep UniFFI generated bindings
-keep class uniffi.filmic_engine.** { *; }

# Keep FilmicEngine JNI bridge
-keep class co.dmnk.filmic.core.camera.FilmicEngine { *; }

# Keep JNA classes used by UniFFI
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.Callback { *; }
-dontwarn com.sun.jna.**

# Keep Hilt generated classes
-keep class dagger.hilt.** { *; }
-keep class * extends dagger.hilt.android.internal.managers.ViewComponentManager$FragmentContextWrapper { *; }
