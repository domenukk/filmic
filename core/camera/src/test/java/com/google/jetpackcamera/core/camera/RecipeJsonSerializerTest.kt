package com.google.jetpackcamera.core.camera

import com.google.jetpackcamera.settings.model.FilmPreset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class RecipeJsonSerializerTest {
    @Test
    fun serializeDeserialize_preservesValues() {
        val preset = FilmPreset(
            name = "Test Preset",
            filmStock = "Test Stock",
            temperature = 5500f,
            tint = 0.5f,
            grain = 1.0f,
            halationAmount = 1.5f
        )
        val json = RecipeJsonSerializer.toJson(preset)
        val deserialized = RecipeJsonSerializer.fromJson(json)
        
        assertNotNull(deserialized)
        assertEquals("Test Stock", deserialized.filmStock)
        assertEquals(5500f, deserialized.temperature)
        assertEquals("Test Preset", deserialized.name)
    }
}
