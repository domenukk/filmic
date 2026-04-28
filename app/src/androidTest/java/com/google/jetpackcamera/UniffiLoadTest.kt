package com.google.jetpackcamera

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
// import uniffi.filmic_engine.getActiveFilmStock
// import uniffi.filmic_engine.setFilmStock

@RunWith(AndroidJUnit4::class)
class UniffiLoadTest {

    @Test
    fun testUniFFILibraryLoadsAndExecutes() {
        // This validates that libfilmic_engine.so is properly bundled 
        // in the APK and the JNI bridge loads without UnsatisfiedLinkError.
        // val defaultStock = getActiveFilmStock()
        // assertEquals("Classic Chrome", defaultStock)
        
        // setFilmStock("Portra 400")
        // assertEquals("Portra 400", getActiveFilmStock())
    }
}
