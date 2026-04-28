package com.google.jetpackcamera.core.camera.service

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import com.google.jetpackcamera.core.camera.FilmicEngine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import java.io.File
import java.io.FileOutputStream

/**
 * Ensures uninterrupted background pipeline execution for Raw photo processing.
 * Keeps the camera viewfinder frame rate entirely free of post-processing calculations.
 */
class RawProcessingService : Service() {

    private val serviceJob = Job()
    private val serviceScope = CoroutineScope(Dispatchers.IO + serviceJob)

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
                val frame = memoryQueue.take() 
                processRawMemoryBuffer(frame)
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

    private fun processRawMemoryBuffer(frame: RawFrame) {
        try {
            Log.d(TAG, "Background processing true sensor bounds: ${frame.width}x${frame.height} native resolution.")
            val jpegOut = FilmicEngine.processExternalRawBytesNative(frame.data)
            
            if (jpegOut != null && jpegOut.isNotEmpty()) {
                val filename = "FilmicCapture_${System.currentTimeMillis()}.jpg"
                val outPath = File(application.cacheDir, filename).absolutePath
                FileOutputStream(outPath).use { it.write(jpegOut) }
                Log.d(TAG, "Successfully finalized processed jpeg at: $outPath")
            }
        } catch (e: Exception) {
            Log.e(TAG, "Crash during background Raw Processing", e)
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
        val memoryQueue = java.util.concurrent.LinkedBlockingQueue<RawFrame>()
    }
}

/**
 * Encapsulates the physical raw pixel plane and its true sensor resolution dynamically.
 */
data class RawFrame(
    val data: ByteArray,
    val width: Int,
    val height: Int
)
