/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
import java.util.Properties

plugins {
    alias(libs.plugins.android.library)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.kapt)
    alias(libs.plugins.dagger.hilt.android)
}

android {
    namespace = "com.google.jetpackcamera.core.audio"
    compileSdk = libs.versions.compileSdk.get().toInt()

    defaultConfig {
        minSdk = libs.versions.minSdk.get().toInt()
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
    kotlin {
        jvmToolchain(21)
    }

    testOptions {
        unitTests.all {
            val debugDir = file("rust/audio_to_midi/target/debug").absolutePath
            println("Setting jna.library.path to $debugDir")
            it.systemProperty("jna.library.path", debugDir)
            it.systemProperty("java.library.path", debugDir)
            it.systemProperty("uniffi.component.audio_to_midi.libraryOverride", "audio_to_midi")
        }
    }


}


dependencies {
    // Testing
    testImplementation(libs.junit)
    testImplementation(libs.truth)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation("net.java.dev.jna:jna:5.13.0") // For host tests

    // UniFFI requirements
    implementation("net.java.dev.jna:jna:5.13.0@aar")

    // Hilt
    implementation(libs.dagger.hilt.android)
    kapt(libs.dagger.hilt.compiler)
}


// Rust Bridge: Cargo NDK & UniFFI Kotlin Code Generation
val cargoBuild = tasks.register<Exec>("cargoBuild") {
    workingDir = file("rust/audio_to_midi")
    val ndkHome = run {
        val envHome = System.getenv("ANDROID_NDK_HOME")
        if (envHome != null && file(envHome).exists()) {
            envHome
        } else {
            val localProperties = Properties()
            val localPropertiesFile = project.rootProject.file("local.properties")
            if (localPropertiesFile.exists()) {
                localProperties.load(localPropertiesFile.inputStream())
            }
            localProperties.getProperty("ndk.dir")
        }
    }
    if (ndkHome != null) {
        println("NDK Home for Cargo: $ndkHome")
        environment("ANDROID_NDK_HOME", ndkHome)
        environment("ANDROID_NDK_ROOT", ndkHome)
    }
    commandLine(
        "/Users/dmnk/.cargo/bin/cargo", "ndk",
        "-t", "arm64-v8a",
        "-P", "35",
        "-o", file("src/main/jniLibs").absolutePath,
        "build", "--release"
    )
}

val generateUniffiBindings = tasks.register<Exec>("generateUniffiBindings") {
    workingDir = file("rust/audio_to_midi")
    commandLine(
        "/Users/dmnk/.cargo/bin/cargo", "run", "--bin", "uniffi-bindgen", "generate", "src/audio_to_midi.udl",
        "--language", "kotlin", "--out-dir", file("build/generated/source/uniffi").absolutePath
    )
}

val cargoBuildHost = tasks.register<Exec>("cargoBuildHost") {
    workingDir = file("rust/audio_to_midi")
    commandLine("cargo", "build")
}

tasks.named("preBuild") {
    dependsOn(cargoBuild)
    dependsOn(generateUniffiBindings)
}

// Make unit tests depend on host build
tasks.withType<org.gradle.api.tasks.testing.Test>().configureEach {
    dependsOn(cargoBuildHost)
}


android {
    sourceSets {
        getByName("main") {
            java.srcDirs("build/generated/source/uniffi")
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }
}
