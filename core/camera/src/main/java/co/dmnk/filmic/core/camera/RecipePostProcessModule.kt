package co.dmnk.filmic.core.camera

import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessor
import co.dmnk.filmic.core.camera.postprocess.ImagePostProcessorFeatureKey
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import dagger.multibindings.IntoSet
import javax.inject.Provider

@Module
@InstallIn(SingletonComponent::class)
object RecipePostProcessModule {
    @Provides
    @IntoSet
    fun provideRecipeExifPostProcessorEntry(
        processorProvider: Provider<RecipeExifPostProcessor>
    ): Map.Entry<ImagePostProcessorFeatureKey, @JvmSuppressWildcards Provider<ImagePostProcessor>> {
        val provider = Provider<ImagePostProcessor> { processorProvider.get() }
        return java.util.AbstractMap.SimpleImmutableEntry(
            RecipeExifPostProcessorFeatureKey,
            provider
        )
    }
}
