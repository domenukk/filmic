# `filmic` CLI Reference

`filmic` is a standalone command-line tool compiled from `core/camera/rust/filmic_engine` (`--bin filmic`). It executes the exact same GPU (Vulkan) and SIMD (`wide`) RAW, color science, framing, video grading, and metadata-scrubbing pipeline used by the Flutter app.

## Building

```bash
cargo build --release -j 4 -p filmic_engine --bin filmic
./target/release/filmic --help
```

## Subcommands

| Command | Summary |
| --- | --- |
| `develop` | Develop a single `DNG`, vendor `RAW`, `RAF`, `JPEG`, or `PNG` through a film stock preset, `.filmic` recipe, or `.cube` LUT. (Also accepted as shorthand: `filmic photo.dng -p chrome-64 -o out.jpg`.) |
| `batch` | Develop a directory or list of images in parallel across `-j <N>` worker threads. |
| `burst` | Align, Wiener/HDR-merge, and develop a multi-frame DNG RAW burst. |
| `video develop` | Grade an `MP4`/`MOV`/`WebM` clip (via `ffmpeg`/`ffprobe`) or tightly packed raw `--raw-bgra` / `--raw-p010` frame stream. |
| `dng inspect` | Inspect TIFF/DNG Bayer/X-Trans tags, dimensions, calibration matrices, opcodes, and embedded XMP. |
| `preset` | List, inspect, or export any of the 12 built-in canonical film stocks (`preset list`, `preset info <id>`, `preset export <id> -o out.filmic`). |
| `preset-info` | Shorthand for detailed built-in preset parameter printout. |
| `recipe` | Inspect, validate, format, or extract `.filmic` recipe documents (`inspect`, `validate`, `format`, `extract`). |
| `recipe-info` | Inspect parameters of a `.filmic` file, embedded photo XMP, or built-in preset. |
| `recipe-extract` | Extract an embedded `.filmic` recipe from a JPEG or DNG photo's XMP metadata. |
| `lut` | Inspect, validate, and export Adobe/Iridas `.cube` 3D lookup tables. |
| `scopes` | Compute 256-bin histogram, 64-column IRE waveform, focus metrics, and AWB telemetry. |
| `diff` | Compare two `.filmic` recipes or built-in presets and print parameter deltas. |
| `completions` | Generate shell completion scripts (`bash`, `zsh`, `fish`, `powershell`, `elvish`). |

Pass `--json` to emit machine-readable JSON output where supported.

## Common Examples

### 1. Single RAW/DNG Development

```bash
# 16-bit Display P3 JPEG XL with AgX tonemapping, classic mist, and 35mm film rebate
filmic develop photo.dng \
  -p chrome-64 \
  --tonemap agx \
  --gamut display-p3 \
  --bit-depth 16 \
  --mist-profile classic-mist \
  --mist-strength 0.35 \
  --frame-style film-rebate-35mm \
  --frame-caption "2026-12-01 · 1A" \
  --strip-metadata \
  -o out.jxl --json
```

### 2. Spectral Optical Glass Filtration & Monochrome Darkroom

```bash
# Classic B&W with red-blind 550 nm orthochromatic glass filter and selenium toning
filmic develop portrait.dng \
  -p classic-bw \
  --glass-filter ortho550 \
  --toner selenium \
  --toner-intensity 0.35 \
  --zone-gamma 1.15 \
  -o portrait_bw.jpg
```

Available `--glass-filter` values: `none`, `yellow8`, `orange21`, `red25`, `green11`, `yellow-green`, `ortho580`, `ortho550`, `blue47`, `sodium-notch`.

Available `--mist-profile` values: `classic-mist`, `soft-micro`, `warm-halo`, `atmospheric-bloom` (paired with `--mist-strength <0.0..=1.0>`).

### 3. Photo Borders & Aspect Crops

```bash
filmic develop street.dng \
  -p street-neg \
  --frame-style gallery-white \
  --frame-aspect 3:2 \
  -o framed.jpg
```

- `--frame-style`: `none`, `gallery-white`, `obsidian-matte`, `instant-caption`, `film-rebate-35mm`
- `--frame-aspect`: `original`, `1:1`, `4:5`, `3:2`, `16:9`
- `--hide-frame-sim` / `--hide-frame-exif`: omit the film stock title or optical EXIF imprint

### 4. Parallel Batch Processing

```bash
filmic batch ./raw_roll \
  -o ./developed \
  -p golden-200 \
  --frame-style gallery-white \
  --strip-metadata \
  -j 4
```

### 5. Multi-Frame RAW Burst Merge

```bash
filmic burst frame_01.dng frame_02.dng frame_03.dng \
  -p standard -o merged.jpg --json
```

### 6. Video Grading & Metadata Scrubbing

```bash
# Transcode and grade an HLG10/Log MP4 to HEVC, stripping all container & stream tags
filmic video develop clip.mp4 \
  -o graded_clean.mp4 \
  -p tungsten-800t \
  --log-profile auto \
  --codec hevc \
  --crf 20 \
  --strip-metadata \
  --json

# Process a raw 10-bit P010 frame stream without ffmpeg
filmic video develop input.p010 \
  --raw-p010 --width 1920 --height 1080 \
  -p chrome-64 -o output.bgra
```

Key `video develop` flags:

- `--log-profile`: `auto`, `sdr`, `hlg10`, `aces-cct`, `apple-log`
- `--codec`: `h264`, `hevc`
- `--crf`: `0..=51` (lower is higher quality)
- `--speed <FACTOR>`: pitch-preserving playback speed (`0.25..=4.0`)
- `--no-audio`: drop the audio stream instead of stream-copying
- `--frames <N>`: stop after `N` frames
- `--strip-metadata`: passes `-map_metadata -1 -map_chapters -1 -fflags +bitexact` to `ffmpeg` and runs `img_meta::scrub_video_stream_in_place` in place (removing the output file if scrubbing fails)

### 7. Presets, Recipes, LUTs, Scopes, & Completions

```bash
filmic preset list
filmic preset export chrome-64 -o chrome-64.filmic
filmic recipe validate chrome-64.filmic
filmic recipe-extract framed.jpg -o extracted.filmic
filmic diff chrome-64 street-neg
filmic lut validate custom_look.cube
filmic dng inspect photo.dng --json
filmic scopes photo.dng --json
filmic completions bash > ~/.local/share/bash-completion/completions/filmic
```
