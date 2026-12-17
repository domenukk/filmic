package co.dmnk.filmic

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.util.Log
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.abs

/**
 * Tracks live Camera2 physical sub-camera availability (`onPhysicalCameraAvailable` /
 * `onPhysicalCameraUnavailable` on API 30+) and filters foldable logical front cameras down to
 * the physical sensor facing the active display (inner unfolded vs outer cover).
 */
internal object FoldableCameraPostureFilter {
    private const val TAG = "FilmicCameraSelector"
    private const val FOCAL_MATCH_TOLERANCE_MM = 0.05

    internal data class PhysicalSignature(
        val orientation: Int? = null,
        val focalLengthMm: Double? = null,
        val aperture: Float? = null,
        val pixelWidth: Int? = null,
        val pixelHeight: Int? = null,
    )

    private val unavailableByLogical = ConcurrentHashMap<String, MutableSet<String>>()

    /** Records availability and returns `true` iff the tracked status changed. */
    fun recordAvailability(
        logicalCameraId: String,
        physicalCameraId: String,
        available: Boolean,
    ): Boolean {
        val unavailable = unavailableByLogical.computeIfAbsent(logicalCameraId) {
            ConcurrentHashMap.newKeySet()
        }
        val changed = if (available) {
            unavailable.remove(physicalCameraId)
        } else {
            unavailable.add(physicalCameraId)
        }
        if (changed) {
            Log.i(
                TAG,
                "Physical camera availability changed: logical=$logicalCameraId " +
                    "physical=$physicalCameraId available=$available",
            )
        }
        return changed
    }

    fun isUnavailable(logicalCameraId: String, physicalCameraId: String): Boolean =
        unavailableByLogical[logicalCameraId]?.contains(physicalCameraId) == true

    fun unavailableIdsFor(logicalCameraId: String): Set<String> =
        unavailableByLogical[logicalCameraId]?.toSet().orEmpty()

    fun clearForTest() {
        unavailableByLogical.clear()
    }

    fun isPostureCurrent(manager: CameraManager, selection: CameraSelection): Boolean {
        if (isUnavailable(selection.openableCameraId, selection.cameraId)) {
            return false
        }
        val liveChars = runCatching {
            manager.getCameraCharacteristics(selection.openableCameraId)
        }.onFailure {
            Log.d(TAG, "Posture characteristics refresh ignored for ${selection.openableCameraId}: ${it.message}")
        }.getOrNull() ?: return true
        val cachedOrientation = selection.logicalCharacteristics.get(CameraCharacteristics.SENSOR_ORIENTATION)
        val liveOrientation = liveChars.get(CameraCharacteristics.SENSOR_ORIENTATION)
        if (cachedOrientation != null && liveOrientation != null && cachedOrientation != liveOrientation) {
            return false
        }
        if (selection.lensFacing == LensFacingWire.FRONT) {
            val cachedFocal = selection.logicalCharacteristics
                .get(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)?.firstOrNull()
            val liveFocal = liveChars
                .get(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)?.firstOrNull()
            if (cachedFocal != null && liveFocal != null &&
                abs(cachedFocal - liveFocal) > FOCAL_MATCH_TOLERANCE_MM
            ) {
                return false
            }
            val cachedPixels = selection.logicalCharacteristics
                .get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE)
            val livePixels = liveChars.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE)
            if (cachedPixels != null && livePixels != null && cachedPixels != livePixels) {
                return false
            }
        }
        return true
    }

    fun selectActivePhysicalIds(
        ids: Collection<String>,
        facing: LensFacingWire,
        logicalOrientation: Int?,
        orientationForId: (String) -> Int?,
        unavailableIds: Set<String> = emptySet(),
        logicalSignature: PhysicalSignature? = null,
        signatureForId: ((String) -> PhysicalSignature?)? = null,
    ): Collection<String> {
        if (facing != LensFacingWire.FRONT || ids.size <= 1) {
            return ids
        }
        val availableCandidates = if (unavailableIds.isNotEmpty()) {
            ids.filterNot { unavailableIds.contains(it) }.ifEmpty { ids }
        } else {
            ids
        }
        if (availableCandidates.size <= 1) {
            return availableCandidates
        }
        if (logicalSignature != null && signatureForId != null) {
            val distinctOrientations = availableCandidates.mapNotNull { signatureForId(it)?.orientation }.toSet()
            // On foldable logical front cameras (cover vs inner screen sensors have distinct
            // orientations), match the logical camera's live focal/aperture/pixel signature before
            // SENSOR_ORIENTATION so compat orientation overrides never select the back-facing lid cam.
            if (distinctOrientations.size > 1) {
                val hardwareMatched = availableCandidates.filter { id ->
                    matchesLogicalHardware(logicalSignature, signatureForId(id))
                }
                if (hardwareMatched.isNotEmpty() && hardwareMatched.size < availableCandidates.size) {
                    return hardwareMatched
                }
            }
        }
        if (logicalOrientation == null) {
            return availableCandidates
        }
        val matching = availableCandidates.filter { id ->
            val physOrientation = orientationForId(id)
            physOrientation == null || physOrientation == logicalOrientation
        }
        return matching.ifEmpty { availableCandidates }
    }

    private fun matchesLogicalHardware(
        logical: PhysicalSignature,
        candidate: PhysicalSignature?,
    ): Boolean {
        if (candidate == null) return false
        val focalOk = logical.focalLengthMm == null ||
            candidate.focalLengthMm == null ||
            abs(candidate.focalLengthMm - logical.focalLengthMm) <= FOCAL_MATCH_TOLERANCE_MM
        val pixelsOk = logical.pixelWidth == null ||
            logical.pixelHeight == null ||
            candidate.pixelWidth == null ||
            candidate.pixelHeight == null ||
            (candidate.pixelWidth == logical.pixelWidth && candidate.pixelHeight == logical.pixelHeight)
        val apertureOk = logical.aperture == null ||
            candidate.aperture == null ||
            abs(candidate.aperture - logical.aperture) <= FOCAL_MATCH_TOLERANCE_MM.toFloat()
        val hasDistinguishingField = (logical.focalLengthMm != null && candidate.focalLengthMm != null) ||
            (logical.pixelWidth != null && candidate.pixelWidth != null) ||
            (logical.aperture != null && candidate.aperture != null)
        return hasDistinguishingField && focalOk && pixelsOk && apertureOk
    }

    fun filterForActivePosture(
        manager: CameraManager,
        logicalId: String,
        logicalChars: CameraCharacteristics,
        ids: Set<String>,
        facing: LensFacingWire,
    ): Collection<String> {
        val unavailable = unavailableIdsFor(logicalId)
        val logicalSig = signatureFromCharacteristics(logicalChars)
        val sigById = HashMap<String, PhysicalSignature>(ids.size)
        for (id in ids) {
            runCatching { signatureFromCharacteristics(manager.getCameraCharacteristics(id)) }
                .onFailure { Log.d(TAG, "Skipping posture characteristics read for $id: ${it.message}") }
                .getOrNull()
                ?.let { sigById[id] = it }
        }
        val chosen = selectActivePhysicalIds(
            ids = ids,
            facing = facing,
            logicalOrientation = logicalSig.orientation,
            orientationForId = { sigById[it]?.orientation },
            unavailableIds = unavailable,
            logicalSignature = logicalSig,
            signatureForId = sigById::get,
        )
        if (facing == LensFacingWire.FRONT && ids.size > 1) {
            Log.i(
                TAG,
                "Front posture filter: logical=$logicalId orient=${logicalSig.orientation} " +
                    "focal=${logicalSig.focalLengthMm} ap=${logicalSig.aperture} " +
                    "px=${logicalSig.pixelWidth}x${logicalSig.pixelHeight} " +
                    "all=$ids unavailable=$unavailable -> chosen=$chosen",
            )
        }
        return chosen
    }

    private fun signatureFromCharacteristics(chars: CameraCharacteristics): PhysicalSignature {
        val pixels = chars.get(CameraCharacteristics.SENSOR_INFO_PIXEL_ARRAY_SIZE)
        return PhysicalSignature(
            orientation = chars.get(CameraCharacteristics.SENSOR_ORIENTATION),
            focalLengthMm = chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_FOCAL_LENGTHS)
                ?.firstOrNull()?.toDouble(),
            aperture = CameraSelector.minPositiveApertureOrNull(
                chars.get(CameraCharacteristics.LENS_INFO_AVAILABLE_APERTURES),
            ),
            pixelWidth = pixels?.width,
            pixelHeight = pixels?.height,
        )
    }
}
