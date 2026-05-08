/*
 * Copyright (C) 2024 The Android Open Source Project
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

import android.graphics.SurfaceTexture
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLExt
import android.opengl.GLES11Ext
import android.opengl.GLES20
import android.opengl.GLES30
import android.util.Log
import android.view.Surface
import androidx.annotation.WorkerThread
import androidx.camera.core.DynamicRange
import androidx.graphics.opengl.egl.EGLConfigAttributes
import androidx.graphics.opengl.egl.EGLManager
import androidx.graphics.opengl.egl.EGLSpec
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import uniffi.filmic_engine.FilmRecipe

class ShaderCopy(private val dynamicRange: DynamicRange) : RenderCallbacks {

    // Called on worker thread only
    private var externalTextureId: Int = -1
    private var programHandle = -1
    private var texMatrixLoc = -1
    private var samplerLoc = -1
    private var positionLoc = -1
    private var texCoordLoc = -1
    private var curvesMidpointLoc = -1
    private var vignetteAmountLoc = -1
    private var grainAmountLoc = -1
    private var shadowLiftLoc = -1
    private var highlightRolloffLoc = -1
    private var temperatureLoc = -1
    private var timeLoc = -1
    private var exposureCompensationLoc = -1
    private var tintLoc = -1
    private var saturationLoc = -1
    private var contrastLoc = -1
    private var peakingSensitivityLoc = -1
    private var peakingColorLoc = -1
    private var zebraStripesEnabledLoc = -1
    private var resolutionLoc = -1

    private val programCache = mutableMapOf<Int, Int>()
    private var currentProgramKey = -1

    private val activeProgramKey: Int
        get() {
            var key = 0
            if (currentRecipe.zebraStripesEnabled) key = key or 1
            if (currentRecipe.peakingSensitivity > 0.0f) key = key or 2
            return key
        }

    @Volatile
    private var currentRecipe: uniffi.filmic_engine.FilmRecipe = uniffi.filmic_engine.FilmRecipe(colorMatrix = listOf(1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f, 0f, 0f, 0f, 0f, 1f))

    fun setFilmRecipe(recipe: uniffi.filmic_engine.FilmRecipe) {
        currentRecipe = recipe
    }
    private val glExtensions: Set<String> by lazy {
        checkGlThread()
        buildSet {
            GLES20.glGetString(GLES20.GL_EXTENSIONS)?.split(" ")?.also {
                addAll(it)
            }
        }
    }
    private val use10bitPipeline: Boolean
        get() = dynamicRange.bitDepth == DynamicRange.BIT_DEPTH_10_BIT

    val threadId = threadIdCounter++
    override val glThreadName: String = "$GL_THREAD_NAME_PREFIX-$threadId"

    override val provideEGLSpec: () -> EGLSpec
        get() = { if (use10bitPipeline) EGLSpec.V14ES3 else EGLSpec.V14 }

    override val initConfig: EGLManager.() -> EGLConfig
        get() = {
            checkNotNull(
                loadConfig(
                    EGLConfigAttributes {
                        if (use10bitPipeline) {
                            TEN_BIT_REQUIRED_EGL_EXTENSIONS.forEach {
                                check(isExtensionSupported(it)) {
                                    "Required extension for 10-bit HDR is not " +
                                        "supported: $it"
                                }
                            }
                            include(EGLConfigAttributes.RGBA_1010102)
                            EGL14.EGL_RENDERABLE_TYPE to
                                EGLExt.EGL_OPENGL_ES3_BIT_KHR
                            EGL14.EGL_SURFACE_TYPE to
                                (EGL14.EGL_WINDOW_BIT or EGL14.EGL_PBUFFER_BIT)
                        } else {
                            include(EGLConfigAttributes.RGBA_8888)
                        }
                    }
                )
            ) {
                "Unable to select EGLConfig"
            }
        }

    override val initRenderer: () -> Unit
        get() = {
            if (use10bitPipeline && glExtensions.contains("GL_KHR_debug")) {
                GLDebug.enableES3DebugErrorLogging()
            }

            createTexture()

            if (use10bitPipeline) {
                val vaos = IntArray(1)
                GLES30.glGenVertexArrays(1, vaos, 0)
                GLES30.glBindVertexArray(vaos[0])
                checkGlErrorOrThrow("glBindVertexArray")
            }

            val vbos = IntArray(2)
            GLES20.glGenBuffers(2, vbos, 0)
            checkGlErrorOrThrow("glGenBuffers")

            // Connect vertexBuffer
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, vbos[0])
            GLES20.glBufferData(
                GLES20.GL_ARRAY_BUFFER,
                VERTEX_BUF.capacity() * SIZEOF_FLOAT,
                VERTEX_BUF,
                GLES20.GL_STATIC_DRAW
            )
            GLES20.glEnableVertexAttribArray(0)
            GLES20.glVertexAttribPointer(0, 2, GLES20.GL_FLOAT, false, 0, 0)

            // Connect texBuffer
            GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, vbos[1])
            GLES20.glBufferData(
                GLES20.GL_ARRAY_BUFFER,
                TEX_BUF.capacity() * SIZEOF_FLOAT,
                TEX_BUF,
                GLES20.GL_STATIC_DRAW
            )
            GLES20.glEnableVertexAttribArray(1)
            GLES20.glVertexAttribPointer(1, 2, GLES20.GL_FLOAT, false, 0, 0)
        }

    override val createSurfaceTexture
        get() = { width: Int, height: Int ->
            SurfaceTexture(externalTextureId).apply {
                setDefaultBufferSize(width, height)
            }
        }

    override val createOutputSurface
        get() = { eglSpec: EGLSpec,
                config: EGLConfig,
                surface: Surface,
                _: Int,
                _: Int ->
            eglSpec.eglCreateWindowSurface(
                config,
                surface,
                EGLConfigAttributes {
                    if (use10bitPipeline) {
                        EGL_GL_COLORSPACE_KHR to EGL_GL_COLORSPACE_BT2020_HLG_EXT
                    }
                }
            )
        }

    override val drawFrame
        get() = { outputWidth: Int,
                outputHeight: Int,
                surfaceTransform: FloatArray ->
            checkGlThread()
            GLES20.glViewport(
                0,
                0,
                outputWidth,
                outputHeight
            )
            GLES20.glScissor(
                0,
                0,
                outputWidth,
                outputHeight
            )

            val key = activeProgramKey
            if (key != currentProgramKey) {
                if (!programCache.containsKey(key)) {
                    val enableZebra = (key and 1) != 0
                    val enablePeaking = (key and 2) != 0
                    val defines = buildString {
                        if (enableZebra) append("#define ENABLE_ZEBRA\n")
                        if (enablePeaking) append("#define ENABLE_PEAKING\n")
                    }
                    val vert = if (use10bitPipeline) {
                        TEN_BIT_VERTEX_SHADER
                    } else {
                        DEFAULT_VERTEX_SHADER
                    }
                    val fragBase = if (use10bitPipeline) {
                        TEN_BIT_FRAGMENT_SHADER
                    } else {
                        DEFAULT_FRAGMENT_SHADER
                    }
                    val frag = fragBase.replaceFirst(
                        "precision mediump float;",
                        "precision mediump float;\n$defines"
                    )
                    programCache[key] = createProgram(vert, frag)
                }
                programHandle = programCache[key]!!
                currentProgramKey = key
                GLES20.glUseProgram(programHandle)

                // Set the texture.
                GLES20.glActiveTexture(GLES20.GL_TEXTURE0)
                GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, externalTextureId)
                loadLocations()
                GLES20.glUniform1i(samplerLoc, 0)
            }

            GLES20.glUniformMatrix4fv(
                texMatrixLoc,
                /*count=*/
                1,
                /*transpose=*/
                false,
                surfaceTransform,
                /*offset=*/
                0
            )
            checkGlErrorOrThrow("glUniformMatrix4fv")

            // Set recipe uniforms
            val recipe = currentRecipe
            GLES20.glUniform1f(curvesMidpointLoc, recipe.curvesMidpoint)
            GLES20.glUniform1f(vignetteAmountLoc, recipe.vignetteAmount)
            GLES20.glUniform1f(grainAmountLoc, recipe.grainAmount)
            GLES20.glUniform1f(shadowLiftLoc, recipe.shadowLift)
            GLES20.glUniform1f(highlightRolloffLoc, recipe.highlightRolloff)
            GLES20.glUniform1f(temperatureLoc, recipe.temperature)

            GLES20.glUniform1f(exposureCompensationLoc, recipe.exposureCompensation)
            GLES20.glUniform1f(tintLoc, recipe.tint)
            GLES20.glUniform1f(saturationLoc, recipe.saturation)
            GLES20.glUniform1f(contrastLoc, recipe.contrast)

            // Monitor Aids
            GLES20.glUniform1f(timeLoc, (android.os.SystemClock.elapsedRealtime() % 100000) / 1000f)
            GLES20.glUniform1f(peakingSensitivityLoc, recipe.peakingSensitivity)
            GLES20.glUniform1i(peakingColorLoc, recipe.peakingColor)
            GLES20.glUniform1i(zebraStripesEnabledLoc, if (recipe.zebraStripesEnabled) 1 else 0)
            GLES20.glUniform2f(resolutionLoc, outputWidth.toFloat(), outputHeight.toFloat())

            checkGlErrorOrThrow("glUniform1f recipe")

            // Draw the rect.
            GLES20.glDrawArrays(
                GLES20.GL_TRIANGLE_STRIP,
                /*firstVertex=*/
                0,
                /*vertexCount=*/
                4
            )
            checkGlErrorOrThrow("glDrawArrays")
        }

    @WorkerThread
    fun createTexture() {
        checkGlThread()
        val textures = IntArray(1)
        GLES20.glGenTextures(1, textures, 0)
        checkGlErrorOrThrow("glGenTextures")
        val texId = textures[0]
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, texId)
        checkGlErrorOrThrow("glBindTexture $texId")
        GLES20.glTexParameterf(
            GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
            GLES20.GL_TEXTURE_MIN_FILTER,
            GLES20.GL_NEAREST.toFloat()
        )
        GLES20.glTexParameterf(
            GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
            GLES20.GL_TEXTURE_MAG_FILTER,
            GLES20.GL_LINEAR.toFloat()
        )
        GLES20.glTexParameteri(
            GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
            GLES20.GL_TEXTURE_WRAP_S,
            GLES20.GL_CLAMP_TO_EDGE
        )
        GLES20.glTexParameteri(
            GLES11Ext.GL_TEXTURE_EXTERNAL_OES,
            GLES20.GL_TEXTURE_WRAP_T,
            GLES20.GL_CLAMP_TO_EDGE
        )
        checkGlErrorOrThrow("glTexParameter")
        externalTextureId = texId
    }

    @WorkerThread
    private fun createProgram(vertShader: String, fragShader: String): Int {
        checkGlThread()
        var vertexShader = -1
        var fragmentShader = -1
        var program = -1
        try {
            fragmentShader = loadShader(
                GLES20.GL_FRAGMENT_SHADER,
                fragShader
            )
            vertexShader = loadShader(
                GLES20.GL_VERTEX_SHADER,
                vertShader
            )
            program = GLES20.glCreateProgram()
            checkGlErrorOrThrow("glCreateProgram")
            GLES20.glAttachShader(program, vertexShader)
            checkGlErrorOrThrow("glAttachShader")
            GLES20.glAttachShader(program, fragmentShader)
            checkGlErrorOrThrow("glAttachShader")
            GLES20.glBindAttribLocation(program, 0, "aPosition")
            GLES20.glBindAttribLocation(program, 1, "aTextureCoord")
            GLES20.glLinkProgram(program)
            val linkStatus = IntArray(1)
            GLES20.glGetProgramiv(
                program,
                GLES20.GL_LINK_STATUS,
                linkStatus,
                /*offset=*/
                0
            )
            check(linkStatus[0] == GLES20.GL_TRUE) {
                "Could not link program: " + GLES20.glGetProgramInfoLog(
                    program
                )
            }
            return program
        } catch (e: Exception) {
            if (vertexShader != -1) {
                GLES20.glDeleteShader(vertexShader)
            }
            if (fragmentShader != -1) {
                GLES20.glDeleteShader(fragmentShader)
            }
            if (program != -1) {
                GLES20.glDeleteProgram(program)
            }
            throw e
        }
    }

    @WorkerThread
    private fun loadLocations() {
        checkGlThread()
        positionLoc = 0
        texCoordLoc = 1
        texMatrixLoc = GLES20.glGetUniformLocation(programHandle, "uTexMatrix")
        checkLocationOrThrow(texMatrixLoc, "uTexMatrix")
        samplerLoc = GLES20.glGetUniformLocation(programHandle, VAR_TEXTURE)
        checkLocationOrThrow(samplerLoc, VAR_TEXTURE)

        curvesMidpointLoc = GLES20.glGetUniformLocation(programHandle, "uCurvesMidpoint")
        vignetteAmountLoc = GLES20.glGetUniformLocation(programHandle, "uVignetteAmount")
        grainAmountLoc = GLES20.glGetUniformLocation(programHandle, "uGrainAmount")
        shadowLiftLoc = GLES20.glGetUniformLocation(programHandle, "uShadowLift")
        highlightRolloffLoc = GLES20.glGetUniformLocation(programHandle, "uHighlightRolloff")
        temperatureLoc = GLES20.glGetUniformLocation(programHandle, "uTemperature")
        exposureCompensationLoc = GLES20.glGetUniformLocation(
            programHandle,
            "uExposureCompensation"
        )
        tintLoc = GLES20.glGetUniformLocation(programHandle, "uTint")
        saturationLoc = GLES20.glGetUniformLocation(programHandle, "uSaturation")
        contrastLoc = GLES20.glGetUniformLocation(programHandle, "uContrast")
        timeLoc = GLES20.glGetUniformLocation(programHandle, "uTime")
        peakingSensitivityLoc = GLES20.glGetUniformLocation(programHandle, "uPeakingSensitivity")
        peakingColorLoc = GLES20.glGetUniformLocation(programHandle, "uPeakingColor")
        zebraStripesEnabledLoc = GLES20.glGetUniformLocation(programHandle, "uZebraStripesEnabled")
        resolutionLoc = GLES20.glGetUniformLocation(programHandle, "uResolution")
    }

    @WorkerThread
    private fun loadShader(shaderType: Int, source: String): Int {
        checkGlThread()
        val shader = GLES20.glCreateShader(shaderType)
        checkGlErrorOrThrow("glCreateShader type=$shaderType")
        GLES20.glShaderSource(shader, source)
        GLES20.glCompileShader(shader)
        val compiled = IntArray(1)
        GLES20.glGetShaderiv(
            shader,
            GLES20.GL_COMPILE_STATUS,
            compiled,
            /*offset=*/
            0
        )
        check(compiled[0] == GLES20.GL_TRUE) {
            Log.w(TAG, "Could not compile shader: $source")
            try {
                return@check "Could not compile shader type " +
                    "$shaderType: ${GLES20.glGetShaderInfoLog(shader)}"
            } finally {
                GLES20.glDeleteShader(shader)
            }
        }
        return shader
    }

    @WorkerThread
    private fun checkGlErrorOrThrow(op: String) {
        val error = GLES20.glGetError()
        check(error == GLES20.GL_NO_ERROR) { op + ": GL error 0x" + Integer.toHexString(error) }
    }

    private fun checkLocationOrThrow(location: Int, label: String) {
        check(location >= 0) { "Unable to locate '$label' in program" }
    }

    companion object {
        private const val SIZEOF_FLOAT = 4

        private val VERTEX_BUF = floatArrayOf(
            // 0 bottom left
            -1.0f,
            -1.0f,
            // 1 bottom right
            1.0f,
            -1.0f,
            // 2 top left
            -1.0f,
            1.0f,
            // 3 top right
            1.0f,
            1.0f
        ).toBuffer()

        private val TEX_BUF = floatArrayOf(
            // 0 bottom left
            0.0f,
            0.0f,
            // 1 bottom right
            1.0f,
            0.0f,
            // 2 top left
            0.0f,
            1.0f,
            // 3 top right
            1.0f,
            1.0f
        ).toBuffer()

        private const val TAG = "ShaderCopy"
        private val GL_THREAD_NAME_PREFIX = TAG
        private var threadIdCounter = 0

        private const val VAR_TEXTURE_COORD = "vTextureCoord"
        private val DEFAULT_VERTEX_SHADER =
            """
        uniform mat4 uTexMatrix;
        attribute vec4 aPosition;
        attribute vec4 aTextureCoord;
        varying vec2 $VAR_TEXTURE_COORD;
        void main() {
            gl_Position = aPosition;
            $VAR_TEXTURE_COORD = (uTexMatrix * aTextureCoord).xy;
        }
            """.trimIndent()

        private val TEN_BIT_VERTEX_SHADER =
            """
        #version 300 es
        in vec4 aPosition;
        in vec4 aTextureCoord;
        uniform mat4 uTexMatrix;
        out vec2 $VAR_TEXTURE_COORD;
        void main() {
          gl_Position = aPosition;
          $VAR_TEXTURE_COORD = (uTexMatrix * aTextureCoord).xy;
        }
            """.trimIndent()

        private const val VAR_TEXTURE = "sTexture"
        private val DEFAULT_FRAGMENT_SHADER =
            """
        #extension GL_OES_EGL_image_external : require
        precision mediump float;
        varying vec2 $VAR_TEXTURE_COORD;
        uniform samplerExternalOES $VAR_TEXTURE;
        
        uniform float uCurvesMidpoint;
        uniform float uVignetteAmount;
        uniform float uGrainAmount;
        uniform float uShadowLift;
        uniform float uHighlightRolloff;
        
        
        uniform float uTemperature;
        uniform float uExposureCompensation;
        uniform float uTint;
        uniform float uSaturation;
        uniform float uContrast;
        uniform float uTime;
        uniform float uPeakingSensitivity;
        uniform int uPeakingColor;
        uniform int uZebraStripesEnabled;
        uniform vec2 uResolution;



        
        void main() {
            vec4 color = texture2D($VAR_TEXTURE, $VAR_TEXTURE_COORD);
            color.r *= 0.5;
            color.b *= 0.5;
            
            color.rgb *= pow(2.0, uExposureCompensation);
            
            // Apply white balance (simplified)
            float offset_factor = uTemperature / 5500.0;
            color.r *= clamp(1.0 / offset_factor, 0.5, 2.0);
            color.g *= clamp(1.0 + uTint / 100.0, 0.5, 2.0);
            color.b *= clamp(offset_factor, 0.5, 2.0);
            
            // Apply curves (ACES)
            float luma = 0.299 * color.r + 0.587 * color.g + 0.114 * color.b;
            float x_param = luma;
            if (uShadowLift > 0.0) {
                x_param += uShadowLift * pow(1.0 - luma, 3.0);
            }
            if (uHighlightRolloff > 0.0) {
                x_param *= 1.0 - uHighlightRolloff * pow(luma, 3.0);
            }
            
            float aces_a = 2.51;
            float aces_b = 0.03;
            float aces_c = 2.43;
            float aces_d = 0.59;
            float aces_e = 0.14;
            float aces = clamp((x_param * (aces_a * x_param + aces_b))
                / (x_param * (aces_c * x_param + aces_d) + aces_e), 0.0, 1.0);
                
            float ratio = aces / max(luma, 0.001);
            color.rgb *= ratio;
            
            // Apply curves (simplified gamma)
            float curve = uCurvesMidpoint * 2.0;
            if (abs(curve - 1.0) > 0.01) {
                color.r = pow(color.r, 1.0 / curve);
                color.g = pow(color.g, 1.0 / curve);
                color.b = pow(color.b, 1.0 / curve);
            }
            
            // Apply vignette
            if (uVignetteAmount > 0.0) {
                vec2 uv = $VAR_TEXTURE_COORD - 0.5;
                float dist = length(uv);
                float mask = 1.0 - (dist * dist * uVignetteAmount);
                color.rgb *= mask;
            }
            
            // Apply grain (very simple noise)
            if (uGrainAmount > 0.0) {
                float noise = fract(sin(dot($VAR_TEXTURE_COORD, vec2(12.9898,
                    78.233))) * 43758.5453);
                color.rgb += (noise - 0.5) * uGrainAmount * 0.1; // Scale down grain
            }
            
            // Saturation
            float finalLuma = 0.299 * color.r + 0.587 * color.g + 0.114 * color.b;
            color.rgb = mix(vec3(finalLuma), color.rgb, uSaturation);
            // Contrast
            color.rgb = (color.rgb - 0.5) * uContrast + 0.5;
            
            #ifdef ENABLE_ZEBRA
            if (luma > 0.95) {
                float stripe = fract((gl_FragCoord.x + gl_FragCoord.y + uTime * 50.0) / 20.0);
                if (stripe > 0.5) {
                    color.rgb = vec3(1.0, 0.0, 0.0); // Red zebra
                }
            }
            #endif
            
            #ifdef ENABLE_PEAKING
            {
                vec2 texel = 1.0 / uResolution;
                
                float lumaL = texture2D(sTexture, vTextureCoord + vec2(-texel.x, 0.0)).g;
                float lumaR = texture2D(sTexture, vTextureCoord + vec2(texel.x, 0.0)).g;
                float lumaU = texture2D(sTexture, vTextureCoord + vec2(0.0, -texel.y)).g;
                float lumaD = texture2D(sTexture, vTextureCoord + vec2(0.0, texel.y)).g;
                
                float edgeX = lumaL - lumaR;
                float edgeY = lumaU - lumaD;
                float edge = sqrt(edgeX * edgeX + edgeY * edgeY);
                if (edge > (1.0 - uPeakingSensitivity * 0.9)) {
                    if (uPeakingColor == 0) color.rgb = vec3(1.0, 0.0, 0.0);
                    else if (uPeakingColor == 1) color.rgb = vec3(0.0, 1.0, 0.0);
                    else color.rgb = vec3(1.0, 1.0, 1.0);
                }
            }
            #endif

            gl_FragColor = color;
        }
            """.trimIndent()

        private val TEN_BIT_FRAGMENT_SHADER =
            """
        #version 300 es
        #extension GL_EXT_YUV_target : require
        precision mediump float;
        uniform __samplerExternal2DY2YEXT $VAR_TEXTURE;
        in vec2 $VAR_TEXTURE_COORD;
        out vec3 outColor;
        
        uniform float uCurvesMidpoint;
        uniform float uVignetteAmount;
        uniform float uGrainAmount;
        uniform float uShadowLift;
        uniform float uHighlightRolloff;
        
        
        uniform float uTemperature;
        uniform float uExposureCompensation;
        uniform float uTint;
        uniform float uSaturation;
        uniform float uContrast;
        uniform float uTime;
        uniform float uPeakingSensitivity;
        uniform int uPeakingColor;
        uniform int uZebraStripesEnabled;
        uniform vec2 uResolution;



        
        vec3 yuvToRgb(vec3 yuv) {
          const vec3 yuvOffset = vec3(0.0625, 0.5, 0.5);
          const mat3 yuvToRgbColorTransform = mat3(
            1.1689f, 1.1689f, 1.1689f,
            0.0000f, -0.1881f, 2.1502f,
            1.6853f, -0.6530f, 0.0000f
          );
          return clamp(yuvToRgbColorTransform * (yuv - yuvOffset), 0.0, 1.0);
        }
        
        void main() {
          vec3 color = yuvToRgb(texture($VAR_TEXTURE, $VAR_TEXTURE_COORD).xyz);
          
          color.rgb *= pow(2.0, uExposureCompensation);
          
          // Apply white balance (simplified)
          float offset_factor = uTemperature / 5500.0;
          color.r *= clamp(1.0 / offset_factor, 0.5, 2.0);
          color.g *= clamp(1.0 + uTint / 100.0, 0.5, 2.0);
          color.b *= clamp(offset_factor, 0.5, 2.0);
          
          // Apply curves (ACES)
          float luma = 0.299 * color.r + 0.587 * color.g + 0.114 * color.b;
          float x_param = luma;
          if (uShadowLift > 0.0) {
              x_param += uShadowLift * pow(1.0 - luma, 3.0);
          }
          if (uHighlightRolloff > 0.0) {
              x_param *= 1.0 - uHighlightRolloff * pow(luma, 3.0);
          }
          
          float aces_a = 2.51;
          float aces_b = 0.03;
          float aces_c = 2.43;
          float aces_d = 0.59;
          float aces_e = 0.14;
          float aces = clamp((x_param * (aces_a * x_param + aces_b))
              / (x_param * (aces_c * x_param + aces_d) + aces_e), 0.0, 1.0);
              
          float ratio = aces / max(luma, 0.001);
          color.rgb *= ratio;
          
          // Apply curves (simplified gamma)
          float curve = uCurvesMidpoint * 2.0;
          if (abs(curve - 1.0) > 0.01) {
              color.r = pow(color.r, 1.0 / curve);
              color.g = pow(color.g, 1.0 / curve);
              color.b = pow(color.b, 1.0 / curve);
          }
          
          // Apply vignette
          if (uVignetteAmount > 0.0) {
              vec2 uv = $VAR_TEXTURE_COORD - 0.5;
              float dist = length(uv);
              float mask = 1.0 - (dist * dist * uVignetteAmount);
              color.rgb *= mask;
          }
          
          // Apply grain (very simple noise)
          if (uGrainAmount > 0.0) {
              float noise = fract(sin(dot($VAR_TEXTURE_COORD, vec2(12.9898, 78.233))) * 43758.5453);
              color.rgb += (noise - 0.5) * uGrainAmount * 0.1;
          }
          
          // Saturation
          float finalLuma = 0.299 * color.r + 0.587 * color.g + 0.114 * color.b;
          color.rgb = mix(vec3(finalLuma), color.rgb, uSaturation);
          // Contrast
          color.rgb = (color.rgb - 0.5) * uContrast + 0.5;
          
            #ifdef ENABLE_ZEBRA
            if (luma > 0.95) {
                float stripe = fract((gl_FragCoord.x + gl_FragCoord.y + uTime * 50.0) / 20.0);
                if (stripe > 0.5) {
                    color.rgb = vec3(1.0, 0.0, 0.0); // Red zebra
                }
            }
            #endif
            
            #ifdef ENABLE_PEAKING
            {
                vec2 texel = 1.0 / uResolution;
                
                float lumaL = yuvToRgb(texture(
                    sTexture, vTextureCoord + vec2(-texel.x, 0.0)).xyz).g;
                float lumaR = yuvToRgb(texture(
                    sTexture, vTextureCoord + vec2(texel.x, 0.0)).xyz).g;
                float lumaU = yuvToRgb(texture(
                    sTexture, vTextureCoord + vec2(0.0, -texel.y)).xyz).g;
                float lumaD = yuvToRgb(texture(
                    sTexture, vTextureCoord + vec2(0.0, texel.y)).xyz).g;
                
                float edgeX = lumaL - lumaR;
                float edgeY = lumaU - lumaD;
                float edge = sqrt(edgeX * edgeX + edgeY * edgeY);
                if (edge > (1.0 - uPeakingSensitivity * 0.9)) {
                    if (uPeakingColor == 0) color.rgb = vec3(1.0, 0.0, 0.0);
                    else if (uPeakingColor == 1) color.rgb = vec3(0.0, 1.0, 0.0);
                    else color.rgb = vec3(1.0, 1.0, 1.0);
                }
            }
            #endif

          outColor = color;
        }
            """.trimIndent()

        private const val EGL_GL_COLORSPACE_KHR = 0x309D
        private const val EGL_GL_COLORSPACE_BT2020_HLG_EXT = 0x3540

        private val TEN_BIT_REQUIRED_EGL_EXTENSIONS = listOf(
            "EGL_EXT_gl_colorspace_bt2020_hlg"
        )

        private fun FloatArray.toBuffer(): FloatBuffer {
            val bb = ByteBuffer.allocateDirect(size * SIZEOF_FLOAT)
            bb.order(ByteOrder.nativeOrder())
            val fb = bb.asFloatBuffer()
            fb.put(this)
            fb.position(0)
            return fb
        }

        private fun checkGlThread() {
            check(Thread.currentThread().name.startsWith(GL_THREAD_NAME_PREFIX))
        }
    }
}
