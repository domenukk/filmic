package com.google.jetpackcamera.feature.preview

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun StatusTag(text: String, color: Color) {
    Box(
        modifier = Modifier
            .background(
                Color.Black.copy(alpha = 0.4f),
                RoundedCornerShape(4.dp)
            )
            .padding(horizontal = 6.dp, vertical = 2.dp)
    ) {
        Text(
            text = text,
            color = color,
            fontSize = 10.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.Bold
        )
    }
}

@Composable
fun NumericalOverlay(
    draggedLabel: String?,
    draggedValue: String?
) {
    AnimatedVisibility(
        visible = draggedLabel != null,
        enter = fadeIn(),
        exit = fadeOut()
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            modifier = Modifier
                .background(Color.Black.copy(alpha = 0.4f), RoundedCornerShape(8.dp))
                .padding(horizontal = 24.dp, vertical = 12.dp)
        ) {
            Text(
                text = draggedLabel?.uppercase() ?: "",
                color = Color.White.copy(alpha = 0.7f),
                fontSize = 12.sp,
                fontFamily = FontFamily.Monospace,
                letterSpacing = 2.sp
            )
            Text(
                text = draggedValue ?: "",
                color = Color.White,
                fontSize = 48.sp,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold
            )
        }
    }
}

@Composable
fun MonitoringToolStatusIndicators(
    peakingSensitivity: Float,
    zebraStripesEnabled: Boolean,
    zslEnabled: Boolean,
    hiResEnabled: Boolean,
    modifier: Modifier = Modifier
) {
    Box(
        modifier = modifier.fillMaxSize().padding(16.dp),
        contentAlignment = Alignment.TopEnd
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (peakingSensitivity > 0) {
                StatusTag(
                    text = "PEAK",
                    color = Color(0xFFE53935)
                )
            }
            if (zebraStripesEnabled) {
                StatusTag(text = "ZEBRA", color = Color.White)
            }
            if (zslEnabled) {
                StatusTag(text = "ZSL", color = Color.Green)
            }
            if (hiResEnabled) {
                StatusTag(text = "HI-RES", color = Color.Cyan)
            }
        }
    }
}
