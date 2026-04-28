package com.google.jetpackcamera.settings.model

data class FilmPreset(
    val name: String,
    val temperature: Float,
    val tint: Float,
    val shadowLift: Float,
    val highlightRolloff: Float,
    val clarity: Float,
    val grain: Float
)
