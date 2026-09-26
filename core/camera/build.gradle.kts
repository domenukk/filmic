/*
 * Copyright (C) 2023 The Android Open Source Project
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
    namespace = "co.dmnk.filmic.core.camera"
    compileSdk = libs.versions.compileSdk.get().toInt()
    ndkVersion = libs.versions.ndkVersion.get()

    defaultConfig {
        minSdk = libs.versions.minSdk.get().toInt()
        testOptions.targetSdk = libs.versions.targetSdk.get().toInt()
        lint.targetSdk = libs.versions.targetSdk.get().toInt()

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        
        externalNativeBuild {
            val versionScript = file("src/main/cpp/jni.lds").absolutePath
            cmake {
                cppFlags += listOf(
                    "-std=c++17",
                    "-O3",
                    "-flto",
                    "-fPIC",
                    "-fno-exceptions",
                    "-fno-rtti",
                    "-fomit-frame-pointer",
                    "-fdata-sections",
                    "-ffunction-sections"
                )
                arguments += listOf(
                    "-DCMAKE_VERBOSE_MAKEFILE=ON",
                    "-DCMAKE_SHARED_LINKER_FLAGS=-Wl,--gc-sections " +
                        "-Wl,--version-script=${versionScript}"
                )
            }
        }
    }

    externalNativeBuild {
        cmake {
            version = libs.versions.cmake.get()
            path = file("src/main/cpp/CMakeLists.txt")
        }
    }

    flavorDimensions += "flavor"
    productFlavors {
        create("stable") {
            dimension = "flavor"
            isDefault = true
        }
    }

    
    testOptions {
        unitTests.all {
            it.systemProperty("jna.library.path", file("rust/filmic_engine/target/debug/deps").absolutePath)
            it.systemProperty("java.library.path", file("rust/filmic_engine/target/debug/deps").absolutePath)
            it.reports.junitXml.required.set(true)
        }
        unitTests.isIncludeAndroidResources = true
        managedDevices {
            localDevices {
                create("pixel2Api28") {
                    device = "Pixel 2"
                    apiLevel = 28
                }
                create("pixel8Api34") {
                    device = "Pixel 8"
                    apiLevel = 34
                    systemImageSource = "aosp_atd"
                }
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
    kotlin {
        jvmToolchain(21)
        compilerOptions {
            freeCompilerArgs.add("-Xcontext-receivers")
        }
    }
}

dependencies {
    testImplementation("io.mockk:mockk:1.13.10")
    testImplementation("io.mockk:mockk-agent:1.13.10")
    // Testing
    testImplementation(libs.junit)
    testImplementation(libs.truth)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.junit)
    androidTestImplementation(libs.androidx.junit)
    androidTestImplementation(libs.androidx.espresso.core)
    androidTestImplementation(libs.androidx.rules)
    testImplementation(libs.androidx.rules)
    androidTestImplementation(libs.kotlinx.coroutines.test)
    androidTestImplementation(libs.truth)
    androidTestImplementation(project(":core:common:testing"))
    testImplementation(project(":core:common:testing"))
    testImplementation(project(":core:camera:testing"))

    // Futures
    implementation(libs.futures.ktx)

    // LiveData
    implementation(libs.androidx.lifecycle.livedata)

    // CameraX
    implementation(libs.camera.core)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.video)
    implementation(libs.mlkit.face.detection)


    // Tracing
    implementation(libs.androidx.tracing)
    implementation(libs.kotlinx.atomicfu)

    // Graphics libraries
    implementation(libs.androidx.graphics.core)
    implementation(libs.androidx.exifinterface)


    implementation("javax.inject:javax.inject:1")
    implementation(libs.androidx.core.ktx)
    
    // Hilt
    implementation(libs.dagger.hilt.android)
    kapt(libs.dagger.hilt.compiler)
    implementation(project(":data:settings"))
    implementation(project(":core:model"))
    implementation(project(":core:common"))
    implementation(project(":core:camera:low-light"))
    implementation(project(":core:camera:postprocess"))

    // UniFFI requirements
    implementation("net.java.dev.jna:jna:5.13.0@aar")
}

// Removed unresolved kapt reference

// ---------------------------------------------------------
// Rust Bridge: Cargo NDK & UniFFI Kotlin Code Generation
// ---------------------------------------------------------
val cargoBuild = tasks.register<Exec>("cargoBuild") {
    // Navigate into the Rust workspace
    workingDir = file("rust/filmic_engine")
    // Use cargo-ndk to build the native libraries dynamically into the standard jniLibs directory
    val ndkHome = run {
        val localProperties = Properties()
        val localPropertiesFile = project.rootProject.file("local.properties")
        if (localPropertiesFile.exists()) {
            localProperties.load(localPropertiesFile.inputStream())
        }
        val ndkDir = localProperties.getProperty("ndk.dir")
        if (ndkDir != null) {
            ndkDir
        } else {
            val sdkDir = localProperties.getProperty("sdk.dir")
            if (sdkDir != null) {
                // Auto-detect: find latest NDK version installed
                val ndkParent = file("$sdkDir/ndk")
                val latestNdk = ndkParent.listFiles()
                    ?.filter { it.isDirectory }
                    ?.maxByOrNull { it.name }
                latestNdk?.absolutePath
            } else {
                null
            }
        }
    }
    if (ndkHome != null) {
        println("NDK Home for Cargo: $ndkHome")
        environment("ANDROID_NDK_HOME", ndkHome)
        environment("ANDROID_NDK_ROOT", ndkHome)
    }
    commandLine(
        "cargo", "ndk",
        "-t", "arm64-v8a",
        "-P", "35",
        "-o", file("src/main/jniLibs").absolutePath, 
        "build", "--release", "--lib", "--features", "testing"
    )
}

// UniFFI proc-macro mode: bindings are generated from the compiled cdylib's
// embedded metadata (`--library`), NOT from a UDL file. This requires the native
// library to be built first, so this task depends on `cargoBuild`.
val generateUniffiBindings = tasks.register<Exec>("generateUniffiBindings") {
    dependsOn(cargoBuild)
    workingDir = file("rust/filmic_engine")
    val libraryPath = file("src/main/jniLibs/arm64-v8a/libfilmic_engine.so").absolutePath
    commandLine(listOf(
        "cargo",
        "run",
        "--bin",
        "uniffi-bindgen",
        "generate",
        "--library",
        libraryPath,
        "--language",
        "kotlin",
        "--out-dir",
        file("build/generated/source/uniffi").absolutePath
    ))
}

tasks.named("preBuild") {
    dependsOn(generateUniffiBindings)
}

android {
    sourceSets {
        getByName("main") {
            java.srcDirs("build/generated/source/uniffi")
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }
}

// Allow references to generated code
kapt {
    correctErrorTypes = true
}

tasks.withType<Test> {
    setForkEvery(1)
    maxHeapSize = "2g"
    testLogging {
        showStandardStreams = false
        exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
        showExceptions = true
        showCauses = true
        showStackTraces = true
    }
}

dependencies {
}

tasks.named<Delete>("clean") {
    delete(file("src/main/jniLibs"))
}
