//! Pretty printing and human-readable terminal formatting for recipe diffs.

use std::fmt::Write;

use super::{ParameterDelta, RecipeDiff};

pub const DIFF_NAME_COL_WIDTH: usize = 30;
pub const DIFF_VALUE_COL_WIDTH: usize = 8;
pub const PERCENT_FRACTIONAL_THRESHOLD: f32 = 0.05;
pub const FLOAT_HUNDREDTH_THRESHOLD: f32 = 0.01;
pub const HUNDREDTH_SCALE: f32 = 100.0;

macro_rules! log_writeln {
    ($out:expr, $($arg:tt)*) => {
        if let Err(err) = writeln!($out, $($arg)*) {
            log::warn!("Formatting error: {err}");
        }
    };
}

impl RecipeDiff {
    /// Formats the recipe difference as a clean, categorized terminal report.
    #[must_use]
    pub fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        self.format_header(&mut out);

        if self.differences.is_empty() {
            out.push_str("✓ Recipes are identical (all parameters match).\n");
            out.push_str(crate::constants::BOX_DIVIDER_NL);
            return out;
        }

        log_writeln!(
            out,
            "Differences: {} parameter(s) modified, {} unchanged\n",
            self.differences.len(),
            self.unchanged_count
        );

        let mut current_category = "";
        for diff in &self.differences {
            if diff.category != current_category {
                current_category = &diff.category;
                log_writeln!(out, "  [{current_category}]");
            }
            Self::format_single_delta(&diff.parameter_name, &diff.delta, &mut out);
        }
        out.push_str(crate::constants::BOX_DIVIDER_NL);
        out
    }

    fn format_header(&self, out: &mut String) {
        out.push_str(crate::constants::BOX_DIVIDER_NL);
        log_writeln!(
            out,
            "Recipe Diff: \"{}\"  →  \"{}\"",
            self.recipe_a_name,
            self.recipe_b_name
        );
        out.push_str(crate::constants::BOX_DIVIDER_NL);
    }

    fn format_single_delta(name: &str, delta: &ParameterDelta, out: &mut String) {
        match delta {
            ParameterDelta::Float { old, new, delta } => {
                let needs_thousandths = delta.abs() < FLOAT_HUNDREDTH_THRESHOLD
                    || (old * HUNDREDTH_SCALE).fract().abs() > PERCENT_FRACTIONAL_THRESHOLD
                    || (new * HUNDREDTH_SCALE).fract().abs() > PERCENT_FRACTIONAL_THRESHOLD;
                if needs_thousandths {
                    log_writeln!(
                        out,
                        "    {name:<DIFF_NAME_COL_WIDTH$} {old:>DIFF_VALUE_COL_WIDTH$.3} → {new:>DIFF_VALUE_COL_WIDTH$.3}  (Δ {delta:+.3})"
                    );
                } else {
                    log_writeln!(
                        out,
                        "    {name:<DIFF_NAME_COL_WIDTH$} {old:>DIFF_VALUE_COL_WIDTH$.2} → {new:>DIFF_VALUE_COL_WIDTH$.2}  (Δ {delta:+.2})"
                    );
                }
            }
            ParameterDelta::Percent { old, new, delta } => {
                let is_fractional = old.fract().abs() > PERCENT_FRACTIONAL_THRESHOLD
                    || new.fract().abs() > PERCENT_FRACTIONAL_THRESHOLD
                    || delta.fract().abs() > PERCENT_FRACTIONAL_THRESHOLD;
                let (old_fmt, new_fmt, delta_fmt) = if is_fractional {
                    (
                        format!("{old:.1}%"),
                        format!("{new:.1}%"),
                        format!("{delta:+.1}%"),
                    )
                } else {
                    (
                        format!("{old:.0}%"),
                        format!("{new:.0}%"),
                        format!("{delta:+.0}%"),
                    )
                };
                log_writeln!(
                    out,
                    "    {name:<DIFF_NAME_COL_WIDTH$} {old_fmt:>DIFF_VALUE_COL_WIDTH$} → {new_fmt:>DIFF_VALUE_COL_WIDTH$}  (Δ {delta_fmt})"
                );
            }
            ParameterDelta::Uint32 { old, new } => {
                log_writeln!(
                    out,
                    "    {name:<DIFF_NAME_COL_WIDTH$} {old:>DIFF_VALUE_COL_WIDTH$} → {new:>DIFF_VALUE_COL_WIDTH$}"
                );
            }
            ParameterDelta::Bool { old, new } => {
                log_writeln!(
                    out,
                    "    {name:<DIFF_NAME_COL_WIDTH$} {old:>DIFF_VALUE_COL_WIDTH$} → {new:>DIFF_VALUE_COL_WIDTH$}"
                );
            }
            ParameterDelta::Text { old, new } => {
                log_writeln!(
                    out,
                    "    {name:<DIFF_NAME_COL_WIDTH$} \"{old}\" → \"{new}\""
                );
            }
            ParameterDelta::Enum { old, new } => {
                log_writeln!(out, "    {name:<DIFF_NAME_COL_WIDTH$} {old} → {new}");
            }
            ParameterDelta::Matrix { changed_elements } => {
                log_writeln!(
                    out,
                    "    {name:<DIFF_NAME_COL_WIDTH$} 4×4 affine matrix ({changed_elements} elements changed)"
                );
            }
        }
    }
}
