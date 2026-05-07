package co.dmnk.filmic.core.camera

import android.content.Context
import android.net.Uri
import androidx.exifinterface.media.ExifInterface
import androidx.test.core.app.ApplicationProvider
import co.dmnk.filmic.settings.SettingsRepository
import co.dmnk.filmic.settings.model.CameraAppSettings
import co.dmnk.filmic.settings.model.FilmPreset
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.io.File

@RunWith(RobolectricTestRunner::class)
class RecipeExifPostProcessorTest {

    private lateinit context: Context
    private lateinit: settingsRepository: FakeSettingsRepository
    private lateinit: processor: RecipeExifPostProcessor

    @Before
    fun setup() {
        context = ApplicationProvider.getApplicationContext()
        settingsRepository = FakeSettingsRepository()
        processor = RecipeExifPostProcessor(context, settingsRepository)
    }

    @Test
    fun postProcessImage_injectsExif() = runTest {
        val testFile = File(context.cacheDir, "test.jpg")
        testFile.writeBytes(byteArrayOf()) // Not a real JPEG, but ExifInterface might fail if not real, let's create a real-ish JPEG or use Robolectric's ExifInterface mock.
    }
}
