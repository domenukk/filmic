# Shooting Experience Design

How Filmic turns a phone (or any connected camera) into a camera that is fast, honest, and fun to shoot with.

Only two kinds of features belong here:

1. **Shooting-optimal**: it directly makes the photo sharper, better exposed, better framed, or makes sure the shot is never missed or lost.
2. **Fun**: it makes shooting feel like a real mechanical camera.

Anything else (batch tools, extra export formats, gimmick lens effects) is out of scope for this document.

Tracks S1–S10 in [TODO.md](../../TODO.md) implement this design.

---

## Ground Rules

- **Real sensor data only.** Photos and video come from the device's camera HAL (RAW first, hardware JPEG where RAW does not exist). No synthetic substitution, ever. When the camera is missing or fails, the UI says so and the shutter is disabled.
- **Synthetic scenes are a test bench.** `synthetic_scenes.rs` exists so `cargo test` / `flutter test` / screenshot tours have deterministic ground truth without a camera. It is never the default source and never used to fill a gap in live mode.
- **Rust is the single source of truth** for all math: lens routing, crop geometry, coordinate mapping, orientation, DoF, exposure. Native plugins (Kotlin, Swift, Dart for V4L2/Web) only move pixels and talk to the HAL.
- **Device truth, not constants.** Focal lengths, sensor size, resolution, ISO/shutter ranges, and focus calibration are read from the device. No hardcoded "the phone is 24 mm / 12 MP".
- **Big buffers never cross Dart.** Full-resolution frames move as files or native handles; Dart only sees previews, thumbnails, and metadata.

---

## Where We Are (2026-09-29)

| Area | Today | Problem |
| --- | --- | --- |
| Default source | `CameraFeedSourceMode.rustSensorSimulator` | App boots into a fake scene. |
| Preview | `pollPreviewFrame` copies 640×480 RGB over a `MethodChannel` | Low-res, janky, not the real framing. |
| Still size | `triggerShutterCapture()` renders at `darkroomRenderWidth/Height` | Photos are preview-sized. |
| Native API | `probeCapabilities`, `startLiveStream`, `pollPreviewFrame`, `captureStillPhoto`, `stopLiveStream` | No focus, metering, orientation, lens selection, or video. |
| Lens turret | `FocalLensPreset.zoomFactor` hardcoded | Ignores the phone's real lenses; 14 mm is faked. |
| Roll | `CapturedFrameRecord` holds full JPEG/DNG bytes in memory | Photos are lost on restart and RAM explodes at full res. |
| Orientation | Not tracked | Landscape shots come out sideways. |
| Haptics / hardware keys | None | Shutter only works by touching the screen. |

---

## S1 — Live Camera First, 60 fps Viewfinder

**Boot into the real camera.** `FilmicStudioController.build()` starts in `webOrDeviceCamera`. If no camera exists, the viewfinder shows a clear "No camera connected" plate with a Retry button; the shutter is disabled. The synthetic bench moves to *Settings → Calibration Bench* and is selected explicitly (tests select it explicitly too).

**Graded preview on a GPU texture.** Replace RGB polling with a Flutter `Texture`:

- Android: `TextureRegistry.SurfaceProducer` → the engine's existing Vulkan preview renderer (`vulkan/preview/`) renders the graded frame straight into that surface.
- iOS / macOS: `FlutterTexture` backed by a `CVPixelBuffer` pool, graded by the engine on Metal via `gpu-compute` (wgpu).
- Web: `<video>` → WebGPU grade → `HtmlElementView` canvas.
- Linux / Windows: V4L2 / Media Foundation frames → engine → texture via `flutter_texture_registrar`.

Scopes (histogram, waveform, peaking, zebra) are computed on a downscaled copy inside Rust and returned as small structs, not images.

**Acceptance:** viewfinder holds 60 fps (30 fps minimum on low-end) with grading on; switching film stock updates the next frame.

---

## S2 — Full-Resolution Capture

**Capture at native sensor size.**

- Android: `RAW_SENSOR` at `SENSOR_INFO_PIXEL_ARRAY_SIZE`; on quad-Bayer sensors offer the unbinned mode through `SENSOR_PIXEL_MODE_MAXIMUM_RESOLUTION` (API 31+) when the device lists it. JPEG tier uses the largest `JPEG` output size.
- iOS: `AVCapturePhotoOutput.maxPhotoDimensions` from the active format; ProRAW when available, Bayer RAW otherwise.
- Web: `ImageCapture.getPhotoCapabilities()` → max `imageWidth` / `imageHeight`.
- Linux: largest V4L2 frame size for the Bayer format; `gphoto2` returns the DSLR's own RAW.

**Output size is a JPEG decision, not a sensor decision.** New enum `OutputResolution { Native, Mp24, Mp16, Mp12 }`. The DNG always keeps every sensor pixel. The developed JPEG is downscaled (Lanczos3 via `fast_image_resize`) only if the chosen size is *smaller* than the effective pixels after cropping. We never upscale; the UI shows the real megapixels.

**Files, not bytes.** Native writes the DNG / JPEG into the app capture cache and returns a path. Rust develops from the path (`develop_capture_file(path, recipe, framing, orientation, output)`) and writes the final JPEG next to it. Dart receives paths + a 1080-px preview + metadata.

**Tiled GPU development.** A 48 MP frame in RGBA f32 is ~768 MB, far above wgpu's default 128 MiB storage-binding limit. `FilmicComputePipeline` develops in tiles:

- Tile size derived from `device.limits()`, not a constant.
- Halo = the largest neighborhood radius in the chain, declared once per kernel (demosaic, denoise, sharpen) and summed by the pipeline.
- Wide effects (halation, bloom, local tone mapping) run once on a full-frame low-res pyramid; tiles sample it, so there are no seams.

**Acceptance:** a 12 MP DNG from a real phone opens in Lightroom at 12 MP; the JPEG matches the chosen output size; a tiled develop is bit-identical to an untiled develop on a frame small enough for both.

---

## S3 — Real Lenses, Honest Framing, Non-Destructive Crop

**Lens routing.** The turret (`14 · 28 · 35 · 50 · 85 · 135`) maps to a `LensRoute { physical_camera, crop_factor }` computed in Rust from real hardware:

1. For every physical camera, compute the 35 mm-equivalent focal length from `LENS_INFO_AVAILABLE_FOCAL_LENGTHS` and `SENSOR_INFO_PHYSICAL_SIZE` (iOS: `AVCaptureDevice` field of view).
2. For a target focal `f`, pick the camera with the longest equivalent focal `≤ f` (so crop ≥ 1.0) and `crop = f / f_eq`.
3. Effective megapixels = native MP / crop².

Pills show what you really get (`85 · 7MP`). A focal length no camera can reach (e.g. 14 mm on a phone without an ultra-wide) is **disabled**, not faked.

**Two ways to see the frame (fun + useful):**

- **Crop view** (default): the viewfinder shows exactly the output frame.
- **Frame lines**: Leica-M style — the full sensor stays visible and the chosen lens is drawn as a brightline frame, so you see people walking into the shot. Reuses the existing brightline painter.

**Crop lives in post.** `FramingSpec { crop_factor, aspect: AspectFrame }` (`3:2`, `4:3`, `1:1`, `16:9`, `65:24`) is recorded at capture:

- JPEG: cropped during development.
- DNG: full sensor pixels, plus `DefaultCropOrigin` (`0xC61F`) / `DefaultCropSize` (`0xC620`) tags, so Lightroom and Capture One open it with the same crop and you can still undo it.
- Darkroom: "Show full negative" toggle to re-frame from the uncropped sensor data and re-develop.

**Acceptance:** DNG crop tags round-trip through a TIFF reader; the viewfinder crop and the JPEG crop match to the pixel.

---

## S4 — Orientation

**One orientation model, in Rust.** Native sends the gravity vector (Android `TYPE_GRAVITY`, iOS `CMMotionManager`, Web `DeviceOrientationEvent`; desktops report their fixed orientation). `resolve_capture_orientation(gravity, previous) -> CaptureOrientation { Deg0, Deg90, Deg180, Deg270 }`:

- Hysteresis: the orientation only changes after the phone is clearly past the 45° boundary, so it never flickers.
- Phone flat (face up / down): keep the last orientation.
- The same stream drives the existing horizon level.

**Snapshot at shutter press**, not at save time, together with the sensor mount (`SENSOR_ORIENTATION`, front-camera mirroring).

**Output:**

- JPEG: pixels rotated during development, EXIF `Orientation = 1`. Works in every viewer, including ones that ignore EXIF.
- DNG: pixels stay sensor-native, `Orientation` (`0x0112`) tag set. The crop from S3 is computed in display space and mapped back to sensor coordinates before writing `DefaultCrop*`.
- Video: rotation written to the MP4 track matrix (`MediaMuxer.setOrientationHint`, `AVAssetWriterInput.transform`).

**UI:** the app layout stays portrait (like a real camera body); icons, dial labels, badges, and the roll thumbnail counter-rotate with a short ease so they are readable in landscape.

**Acceptance:** shots taken at 0/90/180/270° show upright in Photos, Lightroom, and a browser; unit tests cover the resolver thresholds and crop mapping for all four orientations and front/back cameras.

---

## S5 — Focus & Exposure That Feel Like a Camera

**One coordinate mapper.** `map_view_point_to_sensor(point, ViewTransform) -> SensorRegion` (Rust) handles preview scaling, `BoxFit.cover`, lens crop, orientation, and mirroring. Every platform uses it for AF/AE regions, so a tap always lands on the right subject.

**Gestures on the viewfinder:**

| Gesture | Action |
| --- | --- |
| Tap | Focus + meter on that point. Reticle `⌜ ⌝ ⌞ ⌟` springs in, turns green on AF lock, shows distance (`1.4 m`) when the HAL reports it. |
| Vertical drag next to the reticle | Exposure bias, ±3 EV in 1/3 stops with a haptic tick per stop. |
| Long-press | AE/AF lock (`AE·AF L` badge). Recompose freely. Tap elsewhere to release. |
| Pinch | Step through the lens turret. |

**Hardware mapping:**

- Android: `CONTROL_AF_REGIONS` / `CONTROL_AE_REGIONS` + `CONTROL_AF_TRIGGER`; lock via `CONTROL_AE_LOCK` and AF `CONTROL_AF_MODE_AUTO` hold; bias via `CONTROL_AE_EXPOSURE_COMPENSATION`.
- iOS: `focusPointOfInterest`, `exposurePointOfInterest`, `setExposureTargetBias`.
- Web: `applyConstraints({ advanced: [{ pointsOfInterest, focusMode: 'single-shot' }] })`.
- Linux / Windows: `V4L2_CID_FOCUS_ABSOLUTE` / `IAMCameraControl` where the camera supports it; otherwise the tap-to-focus control is hidden for that camera.

**Manual focus:**

- The `MF` dial drives the real lens: diopters on Android (`LENS_FOCUS_DISTANCE`, limited by `LENS_INFO_MINIMUM_FOCUS_DISTANCE`), `setFocusModeLocked(lensPosition:)` on iOS, `focusDistance` on Web.
- Units are honest: `FocusScale::Metric` when the HAL says `CALIBRATED`/`APPROXIMATE`, `FocusScale::Relative` (near ↔ ∞) otherwise.
- **Focus loupe:** while the MF dial is being turned, a 5×/10× punch-in of the focus point appears with peaking on. Released → back to full view.
- **Zone focusing (street fun):** the dial shows the depth-of-field range for the real focal length and aperture (`sharp 1.1–2.3 m`). Double-tap snaps to hyperfocal.
- **Rangefinder patch on real frames:** the split-image offset follows the patch's measured sharpness: `offset = k · (1 − S / S_peak)`, where `S` is the Sobel energy inside the patch and `S_peak` is the running peak during the current focus gesture. The direction comes from whether sharpness rises or falls as the dial moves. No depth sensor needed, and it converges exactly when the image is sharpest.
- The synthetic bench gets a real depth map + circle-of-confusion blur, so the patch, peaking, and loupe logic have deterministic tests.

**Manual exposure on the real sensor:** `SS` / `ISO` dials use `SENSOR_EXPOSURE_TIME` / `SENSOR_SENSITIVITY` (Android, AE off) and `setExposureModeCustom(duration:iso:)` (iOS). Dial ranges come from the device (`SENSOR_INFO_EXPOSURE_TIME_RANGE`, `SENSOR_INFO_SENSITIVITY_RANGE`). The preview shows the manual exposure live.

**Shake hint:** when the shutter is slower than `1 / (2 × equivalent focal)` and the gyro shows the hand moving, a small amber hand icon appears. It disappears when you hold still.

**Darkroom 1:1 loupe:** press and hold on a photo to jump to 100% at your finger on the full-resolution image. This is how you check focus after the shot.

---

## S6 — Never Miss a Shot, Never Lose One

**Shutter latency.** Press → exposure in under 100 ms using the ZSL RAW ring buffer (engine Phase 13.1). Half-press (hardware key or finger down on the shutter) runs AF; release fires.

**Keep shooting while developing.** Capture writes the file and returns immediately. The roll shows the new frame with a "developing" shimmer; Rust develops in the background and replaces it. Target: ready for the next shot in < 300 ms, with a small capture queue for bursts.

**Saved like a real camera.** Every capture goes to the system photo library right away:

- Android: MediaStore `DCIM/Filmic`, JPEG + DNG with the same base name, `IS_PENDING` while writing.
- iOS: `PHAssetCreationRequest` with the JPEG as `.photo` and the DNG as `.alternatePhoto` (one RAW+JPEG asset in Photos).
- macOS / Linux / Windows: `~/Pictures/Filmic` (macOS also offers the Photos library).
- Web: File System Access directory (Chromium) or a download.

The Darkroom roll is a persistent index over those files (paths + thumbnails + `.filmic` sidecar). It survives restarts.

**Metadata that travels.** JPEG EXIF is written with an off-the-shelf EXIF writer crate: real device make/model, exposure time, ISO, focal length (actual and equivalent), lens name, orientation. The recipe is embedded as XMP. **Fun part:** share a photo and the receiver can pull the exact film recipe out of it (`filmic://` import from image).

---

## S7 — Video Through the Same Pipeline

**Same look, every frame.** Video uses the same `FilmRecipe` and the same `film_grade_image` kernels as the preview and stills (Strategy A in [pipeline_architecture_findings.md](../../pipeline_architecture_findings.md#video-pipeline)). What you see in the viewfinder is what gets recorded.

**Frames never touch Dart:**

- Android: Camera2 → engine Vulkan grade → `MediaCodec.createInputSurface()` (the same renderer that feeds the preview texture). `MediaMuxer` for MP4, AAC audio from `AudioRecord`.
- iOS / macOS: `AVCaptureVideoDataOutput` → engine grade (Metal) → `AVAssetWriter` (HEVC / H.264).
- Web: WebGPU grade → WebCodecs `VideoEncoder` → MP4 via the `mp4` crate (wasm).
- Linux / Windows: engine grade → Media Foundation encoder (Windows) / GStreamer pipeline (Linux).

No hand-written encoders or muxers.

**Temporal behavior:**

- Grain gets a new seed per frame (it moves like film). Halation and vignette stay stable.
- Auto WB and auto exposure are smoothed over time, so there's no pumping.
- Manual mode defaults to the 180° shutter rule (`1 / (2 × fps)`), with a hint when the light is too bright for it.

**Honest modes.** On first use of each resolution/fps pair, a short on-device benchmark checks whether grading keeps up. Only modes the device can sustain are offered. Dropped frames are counted and shown on the record badge; nothing is silently downgraded.

**Recording UI:** `CaptureMode.video` turns the shutter red. A `● REC 00:12` badge sits in the top bar and a stop control appears. States are a sealed type: `Idle → Arming → Recording(elapsed) → Finalizing → Saved | Failed(reason)`.

**Roll:** `RollItem` becomes a sealed type (`PhotoRollItem | VideoRollItem`); clips show duration, resolution, fps and a poster frame, and play inline in the Darkroom.

---

## S7b — Log Recording, Grade in Post

Yes: record flat, keep the latitude, apply any film recipe later. This is Strategy B + C from [pipeline_architecture_findings.md](../../pipeline_architecture_findings.md#video-pipeline).

**The rule: log only from linear-light data.** Converting the phone's 8-bit, already tone-mapped Rec.709 output to "log" gives you banding and no real extra latitude. That would be a fake. Log is only offered when the device can deliver real scene data, in this order:

1. **Native device log**: iPhone `AVCaptureColorSpace.appleLog` (ProRes 422 HQ / HEVC 10-bit); Android 10-bit `DynamicRangeProfiles.HLG10` (API 33+) on devices that list it. We record what the camera gives and tag it correctly.
2. **Filmic Log from the RAW stream**: when Camera2 can deliver `RAW_SENSOR` at video rate (`StreamConfigurationMap.getOutputMinFrameDuration(RAW_SENSOR, size) ≤ 1/fps`), the engine does black level → white balance → demosaic → camera-to-AP1 via the device's forward matrix, then encodes to 10-bit.
3. **Neither** → the Log switch is hidden for that camera. No 8-bit fallback.

**Filmic Log = ACEScct in ACES AP1.** We don't invent a curve. ACEScct is an open Academy spec that DaVinci Resolve, Premiere, Final Cut and Baselight already support. Any editor can grade our clips with no custom LUT. Encode/decode lives in Rust (`color_science/aces_cct.rs`) with a round-trip test.

**10-bit or nothing.** HEVC Main10 (MediaCodec / VideoToolbox / Media Foundation) or ProRes on Apple. If the device has no 10-bit encoder, Log is not offered. Files carry the right color tags (MP4 `colr`: BT.2020 or AP1 primaries, HLG = transfer 18) plus a recipe XMP sidecar.

**Shoot flat, see the look.** While recording log, the viewfinder shows the active film recipe applied to the log feed (monitoring LUT), with a `LOG` badge and a one-tap "flat view" to check exposure. False color and zebra work on the log signal, which is where they matter most.

**Grade in post, two ways:**

- **In the Darkroom:** "Develop clip" decodes the log clip (platform decoder), goes log → linear, runs the same `film_grade_image` kernels with any recipe, and encodes a new graded file. The original log clip is never modified. You can re-develop with different stocks as often as you like.
- **In your editor:** "Export look as LUT" writes a 33³ `.cube` that maps ACEScct → Rec.709 with the chosen recipe, so the Filmic look can be used in Resolve/Premiere on the original clip.

---

## S8 — Tactile Controls (fun)

- **Hardware shutter:** volume up/down fire the shutter (this also covers Bluetooth selfie remotes and gimbals, which send volume keys). `KEYCODE_FOCUS` / `KEYCODE_CAMERA` do half-press / full-press where the phone has them. iOS uses `AVCaptureEventInteraction` (17.2+). Desktop and Web: `Space` fires, `F` focuses.
- **Haptics with meaning:** a light tick per dial detent and per EV third, a firmer tick on AF lock, rising tension while winding the film-advance lever, and a sharp thump when the shutter fires. Each gets its own named haptic pattern; nothing is generic buzzing.

## S9 — Black & White Contrast Filters (fun)

Real B&W shooters use colored glass. For monochrome stocks (`Acros 100`, `Silver 400`), add `MonoContrastFilter { None, Yellow, Orange, Red, Green }` to `FilmRecipe`:

- Applied as spectral channel weights in linear light *before* the mono conversion (`color_science.tmpl.wgsl` + `cpu_reference.rs` parity).
- Red turns blue skies nearly black and makes clouds pop, orange smooths skin, green separates foliage.
- Shown as small colored glass chips on the stock strip, only when a mono stock is active.

## S10 — Film Roll Mode (fun)

Optional "load a roll". Unlimited digital shooting stays the normal mode; roll mode is for when you want to shoot like it's film.

**Loading.** Pick a stock and 24 or 36 exposures. The stock is locked for the roll, just like real film. The existing exposure counter drum counts down. After the last frame, a rewind-crank animation plays.

**Each roll has its own character.** A roll is one batch of faux film, described by `RollCharacter { batch_seed, expiry, push_pull, authentic_leader }`, stored with the roll. Rust (`roll_character.rs`) turns it into adjustments of existing `FilmRecipe` fields (grain, black lift/fog, color matrix, split toning, light leak). The same roll always looks the same, and the GPU and CPU reference produce identical results.

- **Batch variation:** the seed gives each roll a very slight, consistent color and density offset and its own grain pattern. Two rolls of the same stock are never quite identical, like real film.
- **Expired film:** `Fresh`, `Expired5y`, `Expired15y`, `Expired30y`. Older means more base fog, lower contrast, a color drift toward magenta or cyan (picked by the seed), and more grain.
- **Push / pull:** `Pull1`, `BoxSpeed`, `Push1`, `Push2`. Like a real lab, you decide this **when developing the roll**, not when loading it. Pushing adds contrast and grain and lifts the exposure; pulling softens.
- **Authentic leader:** optional. Frame 1 gets a partial light-leak fog, like the first frame loaded in daylight. Off by default.

**Develop later (optional).** A "no peeking" switch hides photos until the roll is rewound, like a disposable camera. The files are still written to storage the moment you shoot (S6), so nothing can be lost; only the preview is hidden. After rewinding, "Develop roll" asks for push/pull and reveals the roll with a short darkroom animation.

**Contact sheet.** A finished roll becomes a contact sheet in the Darkroom, with edge print: stock name, DX-style frame numbers (`▷ 12A`), and roll number. Exported JPEGs are clean unless "Print with borders" is chosen.

**Nothing is destructive.** RAW negatives are never changed. The roll character is only applied at development and can be switched off to re-develop a frame "fresh".

---

## Order of Work

```mermaid
flowchart LR
    S1["S1 Live camera + texture preview"] --> S2["S2 Full-res capture"]
    S2 --> S3["S3 Lens routing + crop"]
    S2 --> S4["S4 Orientation"]
    S2 --> S6["S6 Instant shutter + camera roll"]
    S3 --> S5["S5 Focus + exposure"]
    S4 --> S5
    S1 --> S7["S7 Video"]
    S4 --> S7
    S7 --> S7b["S7b Log + grade in post"]
    S5 --> S8["S8 Tactile"]
    S6 --> S10["S10 Roll mode"]
    S2 --> S9["S9 Mono filters"]
```

S1–S6 are what make it a real camera. S7/S7b extend the same pipeline to motion, graded live or in post. S8–S10 are the fun layer on top.
