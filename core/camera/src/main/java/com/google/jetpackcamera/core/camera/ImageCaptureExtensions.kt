package com.google.jetpackcamera.core.camera

import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.core.ImageProxy
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import java.util.concurrent.Executor
import java.util.concurrent.Executors

private val captureExecutor: Executor by lazy { Executors.newSingleThreadExecutor() }

suspend fun ImageCapture.takePicture(onCaptureStarted: () -> Unit = {}): ImageProxy {
    return suspendCancellableCoroutine { cont ->
        takePicture(captureExecutor, object : ImageCapture.OnImageCapturedCallback() {
            override fun onCaptureStarted() {
                onCaptureStarted()
            }
            override fun onCaptureSuccess(image: ImageProxy) {
                cont.resume(image)
            }
            override fun onError(exception: ImageCaptureException) {
                cont.resumeWithException(exception)
            }
        })
    }
}

suspend fun ImageCapture.takePicture(
    outputFileOptions: ImageCapture.OutputFileOptions,
    onCaptureStarted: () -> Unit = {}
): ImageCapture.OutputFileResults {
    return suspendCancellableCoroutine { cont ->
        takePicture(outputFileOptions, captureExecutor, object : ImageCapture.OnImageSavedCallback {
            override fun onCaptureStarted() {
                onCaptureStarted()
            }
            override fun onImageSaved(outputFileResults: ImageCapture.OutputFileResults) {
                cont.resume(outputFileResults)
            }
            override fun onError(exception: ImageCaptureException) {
                cont.resumeWithException(exception)
            }
        })
    }
}
