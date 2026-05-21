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
package co.dmnk.filmic.core.camera.service

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.IBinder
import android.provider.MediaStore
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.exifinterface.media.ExifInterface
import co.dmnk.filmic.core.camera.FilmicEngine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/**
 * Ensures uninterrupted background pipeline execution for Raw photo processing.
 * Keeps the camera viewfinder frame rate entirely free of post-processing calculations.
 */
class RawProcessingService : Service() {

    private val serviceJob = Job()
    private val serviceScope = CoroutineScope(Dispatchers.Default + serviceJob)

    override fun onCreate() {
        super.onCreate()
        createNotificationChannel()
        val notification = NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("Filmic Engine Processing")
            .setContentText("Generating Final Image...")
            .setSmallIcon(android.R.drawable.ic_menu_camera)
            .build()

        startForeground(NOTIFICATION_ID, notification)

        // Consume items from the permanent RAM queue directly
        serviceScope.launch {
            while (true) {
                // block until a photo enters the RAM queue
                val frame = memoryQueue.receive()
                launch(Dispatchers.Default) {
                    processRawMemoryBuffer(frame)
                }
            }
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // Intent is just a heartbeat to ensure the OS keeps the Foreground scope alive
        return START_NOT_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        super.onDestroy()
        serviceJob.cancel()
    }

    internal fun processRawMemoryBuffer(frame: RawFrame) {
        try {
            Log.d(
                TAG,
                "Background processing true sensor bounds: " +
                    "${frame.width}x${frame.height} native resolution."
            )
            val jpegOut = FilmicEngine.processExternalRawBytes(
                frame.data,
                frame.width,
                frame.height
            )

            if (jpegOut != null && jpegOut.isNotEmpty()) {
                val filename = "JCA-photo-${System.currentTimeMillis()}.jpg"
                val contentResolver = contentResolver
                val contentValues = ContentValues().apply {
                    put(MediaStore.MediaColumns.DISPLAY_NAME, filename)
                    put(MediaStore.MediaColumns.MIME_TYPE, "image/jpeg")
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        put(MediaStore.MediaColumns.RELATIVE_PATH, "DCIM/Camera")
                        put(MediaStore.MediaColumns.IS_PENDING, 1)
                    }
                }
                val collection = MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                val uri = contentResolver.insert(collection, contentValues)

                if (uri != null) {
                    contentResolver.openOutputStream(uri)?.use { outputStream ->
                        outputStream.write(jpegOut)
                    }

                    // Write EXIF orientation to correct the rotation
                    try {
                        contentResolver.openFileDescriptor(uri, "rw")?.use { pfd ->
                            val fd = pfd.fileDescriptor
                            if (fd != null && fd.valid()) {
                                val exif = ExifInterface(fd)
                                exif.setAttribute(
                                    ExifInterface.TAG_ORIENTATION,
                                    rotationDegreesToExifOrientation(
                                        frame.rotationDegrees
                                    ).toString()
                                )
                                exif.saveAttributes()
                            }
                        }
                    } catch (e: Exception) {
                        Log.e(TAG, "Failed to write EXIF orientation", e)
                    }

                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        contentValues.clear()
                        contentValues.put(MediaStore.MediaColumns.IS_PENDING, 0)
                        contentResolver.update(uri, contentValues, null, null)
                    }
                    Log.d(TAG, "Successfully finalized processed jpeg to MediaStore: $uri")
                } else {
                    Log.e(TAG, "Failed to create MediaStore entry for JPEG")
                }
            }

            // Also save the true .DNG file export containing raw sensor data
            val dngFilename = "JCA-raw-${System.currentTimeMillis()}.dng"
            val dngContentValues = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, dngFilename)
                put(MediaStore.MediaColumns.MIME_TYPE, "image/x-adobe-dng")
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    put(MediaStore.MediaColumns.RELATIVE_PATH, "DCIM/Camera")
                    put(MediaStore.MediaColumns.IS_PENDING, 1)
                }
            }
            val dngUri = contentResolver.insert(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                dngContentValues
            )
            if (dngUri != null) {
                val rawBytes = ByteArray(frame.data.remaining())
                frame.data.get(rawBytes)
                frame.data.rewind()

                val dngBytes = FilmicEngine.exportDng(rawBytes, frame.width, frame.height)
                if (dngBytes != null) {
                    contentResolver.openOutputStream(dngUri)?.use { outputStream ->
                        outputStream.write(dngBytes)
                    }
                } else {
                    Log.e(TAG, "Failed to export DNG via FilmicEngine")
                }

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    dngContentValues.clear()
                    dngContentValues.put(MediaStore.MediaColumns.IS_PENDING, 0)
                    contentResolver.update(dngUri, dngContentValues, null, null)
                }
                Log.d(TAG, "Successfully finalized raw DNG to MediaStore: $dngUri")
            } else {
                Log.e(TAG, "Failed to create MediaStore entry for DNG")
            }

        } catch (e: Exception) {
            Log.e(TAG, "Crash during background Raw Processing", e)
        } finally {
            ByteBufferPool.release(frame.data)
        }
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Filmic Processing",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Runs background ISP raw development"
            }
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            nm.createNotificationChannel(channel)
        }
    }

    companion object {
        private const val TAG = "RawProcessingService"
        private const val CHANNEL_ID = "filmic_channel_01"
        private const val NOTIFICATION_ID = 4829

        // Pure RAM high-throughput processing pipeline queue.
        // Eliminates eMMC / UFS hardware IO storage bottlenecks.
        val memoryQueue = kotlinx.coroutines.channels.Channel<RawFrame>(kotlinx.coroutines.channels.Channel.UNLIMITED)
    }
}

/**
 * Encapsulates the physical raw pixel plane and its true sensor resolution dynamically.
 */
data class RawFrame(
    val data: java.nio.ByteBuffer,
    val width: Int,
    val height: Int,
    val rotationDegrees: Int = 0
)

object ByteBufferPool {
    private const val MAX_POOL_SIZE = 5
    private val pool = java.util.concurrent.ConcurrentLinkedQueue<java.nio.ByteBuffer>()

    fun get(capacity: Int): java.nio.ByteBuffer {
        val buffer = pool.poll()
        if (buffer != null && buffer.capacity() == capacity) {
            buffer.clear()
            return buffer
        }
        return java.nio.ByteBuffer.allocateDirect(capacity)
    }

    fun release(buffer: java.nio.ByteBuffer) {
        if (pool.size < MAX_POOL_SIZE) {
            pool.offer(buffer)
        }
    }
}

/**
 * Converts rotation degrees (0, 90, 180, 270) to the corresponding EXIF orientation constant.
 * Accounts for the sensor orientation on Android devices where the sensor is typically
 * mounted at 90 degrees from the natural phone orientation.
 */
internal fun rotationDegreesToExifOrientation(degrees: Int): Int {
    return when (degrees) {
        0 -> ExifInterface.ORIENTATION_NORMAL
        90 -> ExifInterface.ORIENTATION_ROTATE_90
        180 -> ExifInterface.ORIENTATION_ROTATE_180
        270 -> ExifInterface.ORIENTATION_ROTATE_270
        else -> ExifInterface.ORIENTATION_NORMAL
    }
}
