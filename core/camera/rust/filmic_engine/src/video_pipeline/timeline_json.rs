//! Strongly-typed RFC 8259 recipe JSON merging and video trim/speed envelope parsing backed by
//! `serde_json` (replacing hand-rolled Kotlin JSON lexers/scanners without `serde_json::Value`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const DEFAULT_JSON_OBJECT: &str = "{}";
const FILM_STOCK_KEY: &str = "film_stock";
const MICROS_PER_MILLI: i64 = 1_000;
const MICROS_PER_MILLI_U64: u64 = 1_000;
const MICROS_PER_SECOND_F64: f64 = 1_000_000.0;
const FFMPEG_ATEMPO_MIN_STAGE: f64 = 0.5;
const FFMPEG_ATEMPO_MAX_STAGE: f64 = 2.0;
const FFMPEG_ATEMPO_STAGE_EPSILON: f64 = 1.0e-6;
/// Tolerance within which playback speed is treated as identity `1.0×`.
pub const IDENTITY_VIDEO_PLAYBACK_SPEED_EPSILON: f64 = 5.0e-3;
/// Default identity playback speed (`1.0×`).
pub const DEFAULT_VIDEO_PLAYBACK_SPEED: f64 = 1.0;
/// Minimum clamped playback speed (`0.25×`).
pub const MIN_VIDEO_PLAYBACK_SPEED: f64 = 0.25;
/// Maximum clamped playback speed (`4.0×`).
pub const MAX_VIDEO_PLAYBACK_SPEED: f64 = 4.0;

/// Strongly-typed recursive RFC 8259 JSON node used to merge top-level recipe object keys without
/// `serde_json::Value` or `serde_json::Map`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum TypedJsonNode {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    List(Vec<Self>),
    Object(BTreeMap<String, Self>),
}

/// Sanitized non-destructive video trim range (`µs`) and playback speed multiplier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParsedVideoTrimRangeUs {
    /// Cut-in timestamp in microseconds (`>= 0`).
    pub start_us: i64,
    /// Optional cut-out timestamp in microseconds (`> start_us`).
    pub end_us: Option<i64>,
    /// Playback speed multiplier clamped to `[0.25, 4.0]`.
    pub playback_speed: f64,
}

impl Default for ParsedVideoTrimRangeUs {
    fn default() -> Self {
        Self {
            start_us: 0,
            end_us: None,
            playback_speed: DEFAULT_VIDEO_PLAYBACK_SPEED,
        }
    }
}

impl ParsedVideoTrimRangeUs {
    /// Cut-in timestamp in whole milliseconds (`>= 0`).
    #[must_use]
    pub const fn start_ms(&self) -> u64 {
        if self.start_us <= 0 {
            0
        } else {
            self.start_us.cast_unsigned() / MICROS_PER_MILLI_U64
        }
    }

    /// Optional cut-out timestamp in whole milliseconds (`> start_ms()`).
    #[must_use]
    pub const fn end_ms(&self) -> Option<u64> {
        match self.end_us {
            Some(end) if end > 0 => Some(end.cast_unsigned() / MICROS_PER_MILLI_U64),
            _ => None,
        }
    }

    /// Returns `true` when either a non-zero cut-in or explicit cut-out bound is active.
    #[must_use]
    pub const fn has_trim(&self) -> bool {
        self.start_us > 0 || self.end_us.is_some()
    }

    /// Returns playback speed sanitized to `[MIN_VIDEO_PLAYBACK_SPEED, MAX_VIDEO_PLAYBACK_SPEED]`.
    #[must_use]
    pub fn sanitized_speed(&self) -> f64 {
        if self.playback_speed.is_finite() && self.playback_speed > 0.0 {
            self.playback_speed
                .clamp(MIN_VIDEO_PLAYBACK_SPEED, MAX_VIDEO_PLAYBACK_SPEED)
        } else {
            DEFAULT_VIDEO_PLAYBACK_SPEED
        }
    }

    /// Returns `true` when playback speed differs from `1.0×` beyond the identity tolerance.
    #[must_use]
    pub fn has_custom_speed(&self) -> bool {
        (self.sanitized_speed() - DEFAULT_VIDEO_PLAYBACK_SPEED).abs()
            > IDENTITY_VIDEO_PLAYBACK_SPEED_EPSILON
    }

    /// Applies explicit validated CLI `--trim-start-ms`, `--trim-end-ms`, and `--speed` overrides.
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string if `speed` is outside `[0.25, 4.0]`, timestamps overflow,
    /// or `trim_end_ms <= trim_start_ms`.
    pub fn with_cli_overrides(
        &self,
        trim_start_ms: Option<u64>,
        trim_end_ms: Option<u64>,
        speed: Option<f64>,
    ) -> Result<Self, String> {
        let resolved_speed = match speed {
            Some(raw)
                if raw.is_finite()
                    && (MIN_VIDEO_PLAYBACK_SPEED..=MAX_VIDEO_PLAYBACK_SPEED).contains(&raw) =>
            {
                raw
            }
            Some(raw) => {
                return Err(format!(
                    "--speed must be between {MIN_VIDEO_PLAYBACK_SPEED} and {MAX_VIDEO_PLAYBACK_SPEED}, got {raw}"
                ));
            }
            None => self.sanitized_speed(),
        };
        let resolved_start_ms = trim_start_ms.unwrap_or_else(|| self.start_ms());
        let resolved_end_ms = match trim_end_ms {
            Some(end) if end <= resolved_start_ms => {
                return Err(format!(
                    "--trim-end-ms ({end}) must be greater than trim start ({resolved_start_ms})"
                ));
            }
            Some(end) => Some(end),
            None => match self.end_ms() {
                Some(existing_end) if existing_end <= resolved_start_ms => {
                    return Err(format!(
                        "--trim-start-ms ({resolved_start_ms}) must be less than video_trim_end_ms ({existing_end})"
                    ));
                }
                other => other,
            },
        };
        let start_us = i64::try_from(resolved_start_ms)
            .ok()
            .and_then(|ms| ms.checked_mul(MICROS_PER_MILLI))
            .ok_or_else(|| {
                format!("trim start timestamp ({resolved_start_ms} ms) overflows i64")
            })?;
        let end_us = match resolved_end_ms {
            Some(end) => Some(
                i64::try_from(end)
                    .ok()
                    .and_then(|ms| ms.checked_mul(MICROS_PER_MILLI))
                    .ok_or_else(|| format!("trim end timestamp ({end} ms) overflows i64"))?,
            ),
            None => None,
        };
        Ok(Self {
            start_us,
            end_us,
            playback_speed: resolved_speed,
        })
    }

    /// Validates and clamps trim bounds against a probed container duration (`source_duration_ms`).
    ///
    /// # Errors
    ///
    /// Returns an error if `start_ms() >= source_duration_ms`.
    pub fn clamped_to_source_duration_ms(&self, source_duration_ms: u64) -> Result<Self, String> {
        if source_duration_ms == 0 || !self.has_trim() {
            return Ok(*self);
        }
        let start_ms = self.start_ms();
        if start_ms >= source_duration_ms {
            return Err(format!(
                "trim start ({start_ms} ms) must be less than video duration ({source_duration_ms} ms)"
            ));
        }
        let clamped_end_ms = self.end_ms().map(|end| end.min(source_duration_ms));
        let end_us = match clamped_end_ms {
            Some(end) if start_ms == 0 && end >= source_duration_ms => None,
            Some(end) => i64::try_from(end)
                .ok()
                .and_then(|ms| ms.checked_mul(MICROS_PER_MILLI)),
            None => None,
        };
        Ok(Self {
            start_us: self.start_us,
            end_us,
            playback_speed: self.sanitized_speed(),
        })
    }

    /// Returns the trimmed source span in milliseconds when an upper bound is known.
    #[must_use]
    pub fn span_ms(&self, source_duration_ms: Option<u64>) -> Option<u64> {
        let end_ms = self.end_ms().or(source_duration_ms)?;
        end_ms.checked_sub(self.start_ms()).filter(|&span| span > 0)
    }

    /// Builds a sample-accurate `FFmpeg` `-af` audio filtergraph combining `atrim` + `asetpts`
    /// and chained `atempo` stages when trimming and/or retiming playback speed.
    ///
    /// Returns `None` for untrimmed `1.0×` playback so callers can perform lossless `-c:a copy`.
    #[must_use]
    pub fn build_ffmpeg_audio_filter(&self) -> Option<String> {
        let has_trim = self.has_trim();
        let has_speed = self.has_custom_speed();
        if !has_trim && !has_speed {
            return None;
        }
        let mut filters = Vec::new();
        if has_trim {
            #[expect(
                clippy::cast_precision_loss,
                reason = "video trim timestamps in microseconds stay exact to sub-millisecond in f64"
            )]
            let start_s = (self.start_us.max(0) as f64) / MICROS_PER_SECOND_F64;
            if let Some(end_us) = self.end_us {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "video trim timestamps in microseconds stay exact to sub-millisecond in f64"
                )]
                let end_s = (end_us.max(0) as f64) / MICROS_PER_SECOND_F64;
                filters.push(format!("atrim=start={start_s:.6}:end={end_s:.6}"));
            } else {
                filters.push(format!("atrim=start={start_s:.6}"));
            }
            filters.push("asetpts=PTS-STARTPTS".to_string());
        }
        if has_speed {
            filters.push(build_ffmpeg_atempo_filter_chain(self.sanitized_speed()));
        }
        Some(filters.join(","))
    }
}

/// Decomposes any playback speed multiplier in `[0.25, 4.0]` into valid chained `FFmpeg` `atempo`
/// filter stages, each strictly inside `FFmpeg`'s `[0.5, 2.0]` per-filter bounds.
#[must_use]
pub fn build_ffmpeg_atempo_filter_chain(speed: f64) -> String {
    let mut remaining = if speed.is_finite() && speed > 0.0 {
        speed.clamp(MIN_VIDEO_PLAYBACK_SPEED, MAX_VIDEO_PLAYBACK_SPEED)
    } else {
        DEFAULT_VIDEO_PLAYBACK_SPEED
    };
    let mut stages = Vec::new();
    while remaining < FFMPEG_ATEMPO_MIN_STAGE - FFMPEG_ATEMPO_STAGE_EPSILON {
        stages.push("atempo=0.5".to_string());
        remaining /= FFMPEG_ATEMPO_MIN_STAGE;
    }
    while remaining > FFMPEG_ATEMPO_MAX_STAGE + FFMPEG_ATEMPO_STAGE_EPSILON {
        stages.push("atempo=2.0".to_string());
        remaining /= FFMPEG_ATEMPO_MAX_STAGE;
    }
    if (remaining - FFMPEG_ATEMPO_MIN_STAGE).abs() <= FFMPEG_ATEMPO_STAGE_EPSILON {
        stages.push("atempo=0.5".to_string());
    } else if (remaining - FFMPEG_ATEMPO_MAX_STAGE).abs() <= FFMPEG_ATEMPO_STAGE_EPSILON {
        stages.push("atempo=2.0".to_string());
    } else {
        stages.push(format!("atempo={remaining:.6}"));
    }
    stages.join(",")
}

fn read_json_ms_i64(obj: &BTreeMap<String, TypedJsonNode>, key: &str) -> Option<i64> {
    match obj.get(key) {
        Some(TypedJsonNode::Int(v)) => Some(*v),
        Some(TypedJsonNode::Float(v)) if v.is_finite() => {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded video millisecond timestamp fits cleanly in i64"
            )]
            let rounded = v.round() as i64;
            Some(rounded)
        }
        _ => None,
    }
}

fn read_json_f64(obj: &BTreeMap<String, TypedJsonNode>, key: &str) -> Option<f64> {
    match obj.get(key) {
        Some(TypedJsonNode::Float(v)) => Some(*v),
        #[expect(
            clippy::cast_precision_loss,
            reason = "small playback speed integers convert cleanly to f64"
        )]
        Some(TypedJsonNode::Int(v)) => Some(*v as f64),
        _ => None,
    }
}

/// Parses `video_trim_start_ms`, `video_trim_end_ms`, and `video_playback_speed` via `serde_json`
/// with per-key fault isolation so one malformed or float-encoded field never discards valid siblings.
#[must_use]
pub fn parse_video_trim_range_us(recipe_json: &str) -> ParsedVideoTrimRangeUs {
    let trimmed = recipe_json.trim();
    if trimmed.is_empty() {
        return ParsedVideoTrimRangeUs::default();
    }
    let obj = match serde_json::from_str::<BTreeMap<String, TypedJsonNode>>(trimmed) {
        Ok(parsed) => parsed,
        Err(err) => {
            log::debug!("parse_video_trim_range_us ignored malformed JSON: {err}");
            return ParsedVideoTrimRangeUs::default();
        }
    };
    let start_ms = read_json_ms_i64(&obj, "video_trim_start_ms")
        .filter(|&v| v >= 0)
        .unwrap_or(0);
    let end_ms = read_json_ms_i64(&obj, "video_trim_end_ms").filter(|&v| v > start_ms);
    let playback_speed = read_json_f64(&obj, "video_playback_speed")
        .filter(|v| v.is_finite() && *v > 0.0)
        .map_or(DEFAULT_VIDEO_PLAYBACK_SPEED, |v| {
            v.clamp(MIN_VIDEO_PLAYBACK_SPEED, MAX_VIDEO_PLAYBACK_SPEED)
        });
    ParsedVideoTrimRangeUs {
        start_us: start_ms.saturating_mul(MICROS_PER_MILLI),
        end_us: end_ms.map(|ms| ms.saturating_mul(MICROS_PER_MILLI)),
        playback_speed,
    }
}

/// Merges `base_recipe_json` with optional `override_recipe_json` and injects `fallback_stock_name`
/// under `"film_stock"` whenever absent, `null`, or empty.
#[must_use]
pub fn merge_recipe_json_with_overrides(
    base_recipe_json: &str,
    override_recipe_json: Option<&str>,
    fallback_stock_name: Option<&str>,
) -> String {
    let clean_override = override_recipe_json
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != DEFAULT_JSON_OBJECT);
    let clean_stock = fallback_stock_name.map(str::trim).filter(|s| !s.is_empty());
    if clean_override.is_none() && clean_stock.is_none() {
        return if base_recipe_json.trim().is_empty() {
            DEFAULT_JSON_OBJECT.to_owned()
        } else {
            base_recipe_json.to_owned()
        };
    }

    let mut merged: BTreeMap<String, TypedJsonNode> =
        match serde_json::from_str::<BTreeMap<String, TypedJsonNode>>(base_recipe_json.trim()) {
            Ok(obj) => obj,
            Err(err) => {
                if !base_recipe_json.trim().is_empty() {
                    log::debug!("merge_recipe_json_with_overrides ignored malformed base: {err}");
                }
                BTreeMap::new()
            }
        };

    if let Some(ov_str) = clean_override {
        match serde_json::from_str::<BTreeMap<String, TypedJsonNode>>(ov_str) {
            Ok(ov_map) => {
                for (k, v) in ov_map {
                    merged.insert(k, v);
                }
            }
            Err(err) => {
                log::debug!("merge_recipe_json_with_overrides ignored malformed override: {err}");
            }
        }
    }

    if let Some(stock) = clean_stock {
        let missing_or_empty = match merged.get(FILM_STOCK_KEY) {
            None | Some(TypedJsonNode::Null) => true,
            Some(TypedJsonNode::Text(s)) => s.trim().is_empty(),
            _ => false,
        };
        if missing_or_empty {
            merged.insert(
                FILM_STOCK_KEY.to_owned(),
                TypedJsonNode::Text(stock.to_owned()),
            );
        }
    }

    match serde_json::to_string(&merged) {
        Ok(encoded) => encoded,
        Err(err) => {
            log::warn!("merge_recipe_json_with_overrides serialization failed: {err}");
            DEFAULT_JSON_OBJECT.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_recipe_json_and_parses_trim_range_cleanly() {
        let merged = merge_recipe_json_with_overrides(
            r#"{"contrast":1.1,"film_stock":null,"nested":{"a":[1,2]}}"#,
            Some(r#"{"contrast":1.25,"saturation":1.08}"#),
            Some("golden_200"),
        );
        assert!(merged.contains(r#""contrast":1.25"#));
        assert!(merged.contains(r#""saturation":1.08"#));
        assert!(merged.contains(r#""film_stock":"golden_200""#));
        assert!(merged.contains(r#""nested":{"a":[1,2]}"#));

        let preserved = merge_recipe_json_with_overrides(
            r#"{"film_stock":"street_neg"}"#,
            None,
            Some("golden_200"),
        );
        assert!(preserved.contains(r#""film_stock":"street_neg""#));

        let trim = parse_video_trim_range_us(
            r#"{"video_trim_start_ms":500,"video_trim_end_ms":2500,"video_playback_speed":2.0}"#,
        );
        assert_eq!(trim.start_us, 500_000);
        assert_eq!(trim.end_us, Some(2_500_000));
        assert!((trim.playback_speed - 2.0).abs() < 1e-9);

        let partial = parse_video_trim_range_us(
            r#"{"video_trim_start_ms":500.0,"video_trim_end_ms":"bad","video_playback_speed":1.5}"#,
        );
        assert_eq!(partial.start_us, 500_000);
        assert_eq!(partial.end_us, None);
        assert!((partial.playback_speed - 1.5).abs() < 1e-9);
    }

    #[test]
    fn builds_valid_chained_ffmpeg_atempo_and_audio_filters() {
        assert_eq!(
            build_ffmpeg_atempo_filter_chain(0.25),
            "atempo=0.5,atempo=0.5"
        );
        assert_eq!(
            build_ffmpeg_atempo_filter_chain(0.35),
            "atempo=0.5,atempo=0.700000"
        );
        assert_eq!(build_ffmpeg_atempo_filter_chain(0.5), "atempo=0.5");
        assert_eq!(build_ffmpeg_atempo_filter_chain(0.75), "atempo=0.750000");
        assert_eq!(build_ffmpeg_atempo_filter_chain(1.5), "atempo=1.500000");
        assert_eq!(build_ffmpeg_atempo_filter_chain(2.0), "atempo=2.0");
        assert_eq!(
            build_ffmpeg_atempo_filter_chain(3.0),
            "atempo=2.0,atempo=1.500000"
        );
        assert_eq!(
            build_ffmpeg_atempo_filter_chain(4.0),
            "atempo=2.0,atempo=2.0"
        );

        let identity = ParsedVideoTrimRangeUs::default();
        assert_eq!(identity.build_ffmpeg_audio_filter(), None);

        let trimmed_only = ParsedVideoTrimRangeUs {
            start_us: 300_000,
            end_us: Some(2_700_000),
            playback_speed: 1.0,
        };
        assert_eq!(
            trimmed_only.build_ffmpeg_audio_filter().as_deref(),
            Some("atrim=start=0.300000:end=2.700000,asetpts=PTS-STARTPTS")
        );

        let trimmed_and_slow = ParsedVideoTrimRangeUs {
            start_us: 500_000,
            end_us: Some(2_000_000),
            playback_speed: 0.25,
        };
        assert_eq!(
            trimmed_and_slow.build_ffmpeg_audio_filter().as_deref(),
            Some("atrim=start=0.500000:end=2.000000,asetpts=PTS-STARTPTS,atempo=0.5,atempo=0.5")
        );

        let speed_only = ParsedVideoTrimRangeUs {
            start_us: 0,
            end_us: None,
            playback_speed: 2.0,
        };
        assert_eq!(
            speed_only.build_ffmpeg_audio_filter().as_deref(),
            Some("atempo=2.0")
        );
    }

    #[test]
    fn cli_overrides_and_duration_clamping_fail_loudly_on_invalid_bounds() {
        let base = ParsedVideoTrimRangeUs {
            start_us: 200_000,
            end_us: Some(1_500_000),
            playback_speed: 1.0,
        };
        let overridden = base
            .with_cli_overrides(Some(400), Some(1_800), Some(1.5))
            .expect("valid overrides");
        assert_eq!(overridden.start_ms(), 400);
        assert_eq!(overridden.end_ms(), Some(1_800));
        assert!((overridden.sanitized_speed() - 1.5).abs() < 1e-9);

        assert!(base.with_cli_overrides(None, None, Some(0.1)).is_err());
        assert!(base.with_cli_overrides(None, None, Some(4.5)).is_err());
        assert!(base.with_cli_overrides(None, None, Some(f64::NAN)).is_err());
        assert!(
            base.with_cli_overrides(Some(1_000), Some(1_000), None)
                .is_err()
        );
        assert!(base.with_cli_overrides(Some(1_600), None, None).is_err());

        assert!(overridden.clamped_to_source_duration_ms(400).is_err());
        let clamped = overridden
            .clamped_to_source_duration_ms(1_200)
            .expect("clamp end to duration");
        assert_eq!(clamped.end_ms(), Some(1_200));

        let full_span = ParsedVideoTrimRangeUs {
            start_us: 0,
            end_us: Some(3_000_000),
            playback_speed: 1.0,
        }
        .clamped_to_source_duration_ms(3_000)
        .expect("full span clears redundant end");
        assert!(!full_span.has_trim());
        assert_eq!(full_span.build_ffmpeg_audio_filter(), None);
    }
}
