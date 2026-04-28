package com.google.jetpackcamera.core.camera

import org.robolectric.shadows.ShadowPowerManager

fun main() {
    val clazz = ShadowPowerManager::class.java
    clazz.methods.forEach { println(it.name) }
}
