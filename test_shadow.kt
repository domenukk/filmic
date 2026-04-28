package com.google.jetpackcamera.core.camera

import android.os.PowerManager
import org.robolectric.shadows.ShadowPowerManager

fun test(spm: ShadowPowerManager) {
    spm.setCurrentThermalStatus(PowerManager.THERMAL_STATUS_SEVERE)
}
