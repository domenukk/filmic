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
package co.dmnk.filmic.ui

import android.net.Uri
import android.os.Build
import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.core.EaseIn
import androidx.compose.animation.core.EaseOut
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import co.dmnk.filmic.BuildConfig
import co.dmnk.filmic.feature.postcapture.PostCaptureScreen
import co.dmnk.filmic.feature.preview.navigation.navigateToPreview
import co.dmnk.filmic.feature.preview.navigation.popUpToPreview
import co.dmnk.filmic.feature.preview.navigation.previewScreen
import co.dmnk.filmic.model.CaptureEvent
import co.dmnk.filmic.model.DebugSettings
import co.dmnk.filmic.model.ExternalCaptureMode
import co.dmnk.filmic.permissions.navigation.PermissionsRoute
import co.dmnk.filmic.permissions.navigation.navigateToPermissions
import co.dmnk.filmic.permissions.navigation.permissionsScreen
import co.dmnk.filmic.permissions.navigation.popUpToPermissions
import co.dmnk.filmic.settings.SettingsScreen
import co.dmnk.filmic.settings.VersionInfoHolder
import co.dmnk.filmic.ui.Routes.POST_CAPTURE_ROUTE
import co.dmnk.filmic.ui.Routes.SETTINGS_ROUTE
import com.google.accompanist.permissions.ExperimentalPermissionsApi

@Composable
fun JcaApp(
    externalCaptureMode: ExternalCaptureMode,
    shouldReviewAfterCapture: Boolean,
    captureUris: List<Uri>,
    debugSettings: DebugSettings,
    onRequestWindowColorMode: (Int) -> Unit,
    onFirstFrameCaptureCompleted: () -> Unit,
    openAppSettings: () -> Unit,
    onCaptureEvent: (CaptureEvent) -> Unit,
    recipePresetJson: String = "",
    modifier: Modifier = Modifier
) {
    JetpackCameraNavHost(
        modifier = modifier,
        externalCaptureMode = externalCaptureMode,
        shouldReviewAfterCapture = shouldReviewAfterCapture,
        captureUris = captureUris,
        debugSettings = debugSettings,
        onOpenAppSettings = openAppSettings,
        onRequestWindowColorMode = onRequestWindowColorMode,
        onFirstFrameCaptureCompleted = onFirstFrameCaptureCompleted,
        onCaptureEvent = onCaptureEvent,
        recipePresetJson = recipePresetJson
    )
}

@OptIn(ExperimentalPermissionsApi::class)
@Composable
private fun JetpackCameraNavHost(
    modifier: Modifier = Modifier,
    externalCaptureMode: ExternalCaptureMode,
    shouldReviewAfterCapture: Boolean,
    captureUris: List<Uri>,
    debugSettings: DebugSettings,
    onOpenAppSettings: () -> Unit,
    onRequestWindowColorMode: (Int) -> Unit,
    onFirstFrameCaptureCompleted: () -> Unit,
    onCaptureEvent: (CaptureEvent) -> Unit,
    recipePresetJson: String,
    navController: NavHostController = rememberNavController()
) {
    NavHost(
        navController = navController,
        startDestination = PermissionsRoute.toString(),
        modifier = modifier
    ) {
        val requestablePermissions = buildList {
            add(android.Manifest.permission.CAMERA)
            if (externalCaptureMode == ExternalCaptureMode.Standard) {
                add(android.Manifest.permission.RECORD_AUDIO)
                if (Build.VERSION.SDK_INT <= Build.VERSION_CODES.P) {
                    add(android.Manifest.permission.WRITE_EXTERNAL_STORAGE)
                }
            }
        }
        permissionsScreen(
            requestablePermissions = requestablePermissions,
            onAllPermissionsGranted = {
                navController.navigateToPreview {
                    popUpToPermissions()
                }
            },
            onOpenAppSettings = onOpenAppSettings
        )

        previewScreen(
            externalCaptureMode = externalCaptureMode,
            shouldCacheReview = shouldReviewAfterCapture,
            captureUris = captureUris,
            debugSettings = debugSettings,
            recipePresetJson = recipePresetJson,
            onRequestWindowColorMode = onRequestWindowColorMode,
            onFirstFrameCaptureCompleted = onFirstFrameCaptureCompleted,
            onNavigateToSettings = { navController.navigate(SETTINGS_ROUTE) },
            onNavigateToPostCapture = { navController.navigate(POST_CAPTURE_ROUTE) },
            onNavigateToPermissions = {
                navController.navigateToPermissions {
                    popUpToPreview()
                }
            },
            onCaptureEvent = onCaptureEvent
        )

        composable(
            route = SETTINGS_ROUTE,
            enterTransition = {
                fadeIn(
                    animationSpec = tween(easing = LinearEasing)
                ) + slideIntoContainer(
                    animationSpec = tween(easing = EaseIn),
                    towards = AnimatedContentTransitionScope.SlideDirection.Start
                )
            },
            exitTransition = {
                slideOutOfContainer(
                    animationSpec = tween(easing = EaseOut),
                    towards = AnimatedContentTransitionScope.SlideDirection.End
                )
            }
        ) {
            SettingsScreen(
                versionInfo = VersionInfoHolder(
                    versionName = BuildConfig.VERSION_NAME,
                    buildType = BuildConfig.BUILD_TYPE
                ),
                onNavigateBack = { navController.popBackStack() }
            )
        }

        composable(
            route = POST_CAPTURE_ROUTE,
            enterTransition = {
                fadeIn(
                    animationSpec = tween(easing = LinearEasing)
                ) + slideIntoContainer(
                    animationSpec = tween(easing = EaseIn),
                    towards = AnimatedContentTransitionScope.SlideDirection.Start
                )
            },
            exitTransition = {
                slideOutOfContainer(
                    animationSpec = tween(easing = EaseOut),
                    towards = AnimatedContentTransitionScope.SlideDirection.End
                )
            }
        ) {
            PostCaptureScreen(onNavigateBack = { navController.popBackStack() })
        }
    }
}
