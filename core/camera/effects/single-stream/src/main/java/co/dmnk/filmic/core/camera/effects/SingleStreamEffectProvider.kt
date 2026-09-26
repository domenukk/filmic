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
package co.dmnk.filmic.core.camera.effects

import android.os.Build
import androidx.annotation.RequiresApi
import androidx.camera.core.CameraEffect
import co.dmnk.filmic.core.camera.CameraEffectProvider
import co.dmnk.filmic.model.CameraEffectId
import co.dmnk.filmic.model.CameraEffectTarget
import javax.inject.Inject
import kotlinx.coroutines.CoroutineScope

/**
 * A [CameraEffectFeatureKey] for the single stream camera effect.
 */
object SingleStreamEffectKey : CameraEffectFeatureKey {
    override val id: CameraEffectId = CameraEffectId("single_stream")
}

/**
 * Implementation of [CameraEffectProvider] that provides [SingleSurfaceForcingEffect].
 */
internal class SingleStreamEffectProvider @Inject constructor() : CameraEffectProvider {

    override val targets: Set<CameraEffectTarget> = setOf(
        CameraEffectTarget.PREVIEW,
        CameraEffectTarget.VIDEO_CAPTURE
    )

    @RequiresApi(Build.VERSION_CODES.Q)
    override fun create(coroutineScope: CoroutineScope): CameraEffect {
        return SingleSurfaceForcingEffect(coroutineScope)
    }
}
