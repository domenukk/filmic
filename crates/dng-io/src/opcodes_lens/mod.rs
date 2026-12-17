//! Adobe DNG 1.7.1.0 geometric & radial lens opcodes (`WarpRectilinear` `ID = 1`, `WarpFisheye`
//! `ID = 2`, `FixVignetteRadial` `ID = 3`, `TrimBounds` `ID = 6`, `WarpRectilinear2` `ID = 14`),
//! unified `OpcodeList` binary parser with DNG 1.6 skip rule, staged [`DngOpcodeLists`] container,
//! and `wide::f32x8` SIMD + `6×6` `Lanczos3` evaluators.

mod eval;
mod warp2;

pub use eval::{
    LANCZOS3_LUT_INTERVALS, LANCZOS3_LUT_LEN, apply_fix_vignette_radial_cfa_f32_simd,
    apply_fix_vignette_radial_rgb_f32_simd, apply_warp_fisheye_rgb_f32,
    apply_warp_rectilinear_rgb_f32_simd, eval_warp_fisheye_source_coord, sample_lanczos3_rgb_f32,
};
use warp2::InlineWarpRect2;
pub use warp2::{
    DngWarpRectilinear2Opcode, DngWarpRectilinear2Plane, WARP_RECTILINEAR2_RADIAL_TERMS,
    apply_warp_rectilinear2_rgb_f32_simd, eval_warp_rectilinear2_source_coord,
};

use crate::{
    opcodes::{
        DngFixBadPixelsConstantOpcode, DngFixBadPixelsListOpcode, DngGainMapOpcode,
        DngLineCalibOpcode, DngMapPolynomialOpcode, DngMapTableOpcode, DngTrimBoundsOpcode,
        LineCalibKind, OPCODE_HEADER_BYTES, OpcodeId, encode_dng_opcode_list_stream,
        encode_opcode_header, parse_single_gain_map_opcode, read_be_f64, read_be_u32,
        read_be_usize,
    },
    types::DngOrientation,
};

const MAX_OPCODES_PER_LIST: usize = 32;
pub(super) const WARP_PLANE_COEFFS: usize = 6;
const WARP_BYTES_PER_PLANE: usize = WARP_PLANE_COEFFS * 8;
pub(super) const FISHEYE_COEFFS: usize = 4;
const FISHEYE_PLANE_BYTES: usize = FISHEYE_COEFFS * 8;
pub(super) const FIX_VIGNETTE_COEFFS: usize = 5;
pub(super) const OPTICAL_CENTER_BYTES: usize = 16;
const FIX_VIGNETTE_PARAM_BYTES: usize = FIX_VIGNETTE_COEFFS * 8 + OPTICAL_CENTER_BYTES;
pub(super) const IDENTITY_EPS_F64: f64 = 1.0e-9;
const CAMERA2_IDENTITY_EPS: f64 = 1.0e-7;
const FISHEYE_COEFF_LIMIT: f64 = 64.0;
const FISHEYE_MIN_KR0: f64 = 0.01;
const MAX_EMBEDDED_STAGE3_OPS: usize = 2;
pub(super) const RGB_WARP_PLANES: usize = 3;
const OPCODE_FLAG_OPTIONAL: u32 = 1;

pub(super) const fn orientation_axis_ops(o: DngOrientation) -> (bool, bool, bool) {
    match o {
        DngOrientation::TopLeft => (false, false, false),
        DngOrientation::TopRight => (true, false, false),
        DngOrientation::BottomRight => (true, true, false),
        DngOrientation::BottomLeft => (false, true, false),
        DngOrientation::LeftTop => (false, false, true),
        DngOrientation::RightTop => (false, true, true),
        DngOrientation::RightBottom => (true, true, true),
        DngOrientation::LeftBottom => (true, false, true),
    }
}

pub(super) fn transform_center((cx, cy): (f64, f64), orientation: DngOrientation) -> (f64, f64) {
    let (fx, fy, sw) = orientation_axis_ops(orientation);
    let (mx, my) = (
        if fx { 1.0 - cx } else { cx },
        if fy { 1.0 - cy } else { cy },
    );
    if sw { (my, mx) } else { (mx, my) }
}

pub(super) fn read_be_f64_array<const N: usize>(
    params: &[u8],
    off: usize,
    limit: f64,
) -> Option<[f64; N]> {
    let mut out = [0.0_f64; N];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = read_be_f64(params, off + i * 8).filter(|v| v.is_finite() && v.abs() <= limit)?;
    }
    Some(out)
}

/// Adobe DNG 1.7.1.0 `FixVignetteRadial` (`ID = 3`): `g(r^2) = 1 + k0*r^2 + ... + k4*r^10`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DngFixVignetteRadialOpcode {
    /// Five even-degree radial polynomial terms `[k_0..=k_4]`.
    pub coeffs: [f64; FIX_VIGNETTE_COEFFS],
    /// Normalized optical center `(cx, cy)` in `[0, 1]`.
    pub optical_center: (f64, f64),
}

impl DngFixVignetteRadialOpcode {
    /// Returns `true` when all coefficients are effectively zero.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.coeffs.iter().all(|c| c.abs() <= IDENTITY_EPS_F64)
    }

    /// Maps the optical center through `orientation`.
    #[must_use]
    pub fn transformed_for_orientation(&self, orientation: DngOrientation) -> Self {
        Self {
            coeffs: self.coeffs,
            optical_center: transform_center(self.optical_center, orientation),
        }
    }

    /// Encodes a single `FixVignetteRadial` opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + FIX_VIGNETTE_PARAM_BYTES);
        encode_opcode_header(
            OpcodeId::FixVignetteRadial,
            flags,
            FIX_VIGNETTE_PARAM_BYTES,
            &mut out,
        );
        for v in self.coeffs {
            out.extend_from_slice(&v.to_be_bytes());
        }
        out.extend_from_slice(&self.optical_center.0.to_be_bytes());
        out.extend_from_slice(&self.optical_center.1.to_be_bytes());
        out
    }

    fn parse(params: &[u8]) -> Option<Self> {
        (params.len() >= FIX_VIGNETTE_PARAM_BYTES).then_some(())?;
        let coeffs = read_be_f64_array::<FIX_VIGNETTE_COEFFS>(params, 0, 64.0)?;
        let [cx, cy] = read_be_f64_array::<2>(params, 40, 2.0)?;
        (cx >= -1.0 && cy >= -1.0).then_some(Self {
            coeffs,
            optical_center: (cx, cy),
        })
    }
}

/// Adobe DNG 1.7.1.0 `WarpRectilinear` (`ID = 1`, 1 or 3 planes `[kr0..kr3, kt0, kt1]`).
#[derive(Debug, Clone, PartialEq)]
pub struct DngWarpRectilinearOpcode {
    /// Per-plane radial + tangential coefficients (`len == 1` or `3`).
    pub plane_coeffs: Vec<[f64; WARP_PLANE_COEFFS]>,
    /// Normalized optical center `(cx, cy)`.
    pub optical_center: (f64, f64),
}

impl DngWarpRectilinearOpcode {
    /// Builds a single-plane achromatic rectilinear warp.
    #[must_use]
    pub fn single_plane(coeffs: [f64; WARP_PLANE_COEFFS], optical_center: (f64, f64)) -> Self {
        Self {
            plane_coeffs: vec![coeffs],
            optical_center,
        }
    }

    /// Returns `true` when all planes are the identity transform (`kr0 = 1`, others `0`).
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.plane_coeffs.iter().all(|c| {
            (c[0] - 1.0).abs() <= IDENTITY_EPS_F64
                && c[1..].iter().all(|v| v.abs() <= IDENTITY_EPS_F64)
        })
    }

    /// Transforms tangential signs/axes and optical center for `orientation`.
    #[must_use]
    pub fn transformed_for_orientation(&self, orientation: DngOrientation) -> Self {
        let (fx, fy, sw) = orientation_axis_ops(orientation);
        let plane_coeffs = self
            .plane_coeffs
            .iter()
            .map(|&[r0, r1, r2, r3, t0, t1]| {
                let (st1, st0) = (if fx { -t1 } else { t1 }, if fy { -t0 } else { t0 });
                let (nt0, nt1) = if sw { (st1, st0) } else { (st0, st1) };
                [r0, r1, r2, r3, nt0, nt1]
            })
            .collect();
        Self {
            plane_coeffs,
            optical_center: transform_center(self.optical_center, orientation),
        }
    }

    /// Encodes a single `WarpRectilinear` opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let n = self.plane_coeffs.len();
        let param_bytes = 4 + n * WARP_BYTES_PER_PLANE + OPTICAL_CENTER_BYTES;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header(OpcodeId::WarpRectilinear, flags, param_bytes, &mut out);
        out.extend_from_slice(&u32::try_from(n).unwrap_or(0).to_be_bytes());
        for plane in &self.plane_coeffs {
            for &v in plane {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        out.extend_from_slice(&self.optical_center.0.to_be_bytes());
        out.extend_from_slice(&self.optical_center.1.to_be_bytes());
        out
    }

    fn parse(params: &[u8]) -> Option<Self> {
        let n = read_be_usize(params, 0).filter(|&v| matches!(v, 1 | 3))?;
        let c_off = 4 + n * WARP_BYTES_PER_PLANE;
        (params.len() >= c_off + OPTICAL_CENTER_BYTES).then_some(())?;
        let mut plane_coeffs = Vec::with_capacity(n);
        for p in 0..n {
            let c =
                read_be_f64_array::<WARP_PLANE_COEFFS>(params, 4 + p * WARP_BYTES_PER_PLANE, 16.0)?;
            (c[0] > 0.05).then_some(())?;
            plane_coeffs.push(c);
        }
        let [cx, cy] = read_be_f64_array::<2>(params, c_off, 2.0)?;
        (cx >= -1.0 && cy >= -1.0).then_some(Self {
            plane_coeffs,
            optical_center: (cx, cy),
        })
    }
}

/// DNG 1.7.1.0 §7.4.2 `WarpFisheye` (`ID = 2`, 1 or 3 planes `[kr0..=kr3]`).
#[derive(Debug, Clone, PartialEq)]
pub struct DngWarpFisheyeOpcode {
    /// Per-plane odd-degree radial polynomial terms
    /// (`f(theta) = kr0*theta + kr1*theta^3 + kr2*theta^5 + kr3*theta^7`, `theta = atan(r)`).
    pub plane_coeffs: Vec<[f64; FISHEYE_COEFFS]>,
    /// Normalized optical center `(cx, cy)`.
    pub optical_center: (f64, f64),
}

impl DngWarpFisheyeOpcode {
    /// Builds a single-plane achromatic fisheye warp (`NumPlanes = 1`).
    #[must_use]
    pub fn single_plane(coeffs: [f64; FISHEYE_COEFFS], optical_center: (f64, f64)) -> Self {
        Self {
            plane_coeffs: vec![coeffs],
            optical_center,
        }
    }

    /// Transforms the optical center for `orientation`.
    #[must_use]
    pub fn transformed_for_orientation(&self, orientation: DngOrientation) -> Self {
        Self {
            plane_coeffs: self.plane_coeffs.clone(),
            optical_center: transform_center(self.optical_center, orientation),
        }
    }

    /// Encodes a single `WarpFisheye` opcode entry (`4 + 32 * NumPlanes + 16` param bytes).
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let n = self.plane_coeffs.len();
        let param_bytes = 4 + n * FISHEYE_PLANE_BYTES + OPTICAL_CENTER_BYTES;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header(OpcodeId::WarpFisheye, flags, param_bytes, &mut out);
        out.extend_from_slice(&u32::try_from(n).unwrap_or(0).to_be_bytes());
        for plane in &self.plane_coeffs {
            for &v in plane {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        out.extend_from_slice(&self.optical_center.0.to_be_bytes());
        out.extend_from_slice(&self.optical_center.1.to_be_bytes());
        out
    }

    fn parse(params: &[u8]) -> Option<Self> {
        let n = read_be_usize(params, 0).filter(|&v| matches!(v, 1 | RGB_WARP_PLANES))?;
        let c_off = 4 + n * FISHEYE_PLANE_BYTES;
        (params.len() >= c_off + OPTICAL_CENTER_BYTES).then_some(())?;
        let mut plane_coeffs = Vec::with_capacity(n);
        for p in 0..n {
            let c = read_be_f64_array::<FISHEYE_COEFFS>(
                params,
                4 + p * FISHEYE_PLANE_BYTES,
                FISHEYE_COEFF_LIMIT,
            )?;
            (c[0] > FISHEYE_MIN_KR0).then_some(())?;
            plane_coeffs.push(c);
        }
        let [cx, cy] = read_be_f64_array::<2>(params, c_off, 2.0)?;
        (cx >= -1.0 && cy >= -1.0).then_some(Self {
            plane_coeffs,
            optical_center: (cx, cy),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct InlineWarpRect {
    num_planes: u8,
    planes: [[f64; WARP_PLANE_COEFFS]; RGB_WARP_PLANES],
    optical_center: (f64, f64),
}

impl InlineWarpRect {
    const EMPTY: Self = Self {
        num_planes: 0,
        planes: [[0.0; WARP_PLANE_COEFFS]; RGB_WARP_PLANES],
        optical_center: (0.5, 0.5),
    };

    fn from_opcode(op: &DngWarpRectilinearOpcode) -> Option<Self> {
        let mut planes = [[0.0; WARP_PLANE_COEFFS]; RGB_WARP_PLANES];
        let num_planes = match op.plane_coeffs.as_slice() {
            [p0] => {
                planes[0] = *p0;
                1_u8
            }
            [p0, p1, p2, ..] => {
                planes = [*p0, *p1, *p2];
                3_u8
            }
            _ => return None,
        };
        Some(Self {
            num_planes,
            planes,
            optical_center: op.optical_center,
        })
    }

    fn to_opcode(self) -> DngWarpRectilinearOpcode {
        DngWarpRectilinearOpcode {
            plane_coeffs: self.planes[..usize::from(self.num_planes)].to_vec(),
            optical_center: self.optical_center,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct InlineWarpFisheye {
    num_planes: u8,
    planes: [[f64; FISHEYE_COEFFS]; RGB_WARP_PLANES],
    optical_center: (f64, f64),
}

impl InlineWarpFisheye {
    const EMPTY: Self = Self {
        num_planes: 0,
        planes: [[0.0; FISHEYE_COEFFS]; RGB_WARP_PLANES],
        optical_center: (0.5, 0.5),
    };

    fn from_opcode(op: &DngWarpFisheyeOpcode) -> Option<Self> {
        let mut planes = [[0.0; FISHEYE_COEFFS]; RGB_WARP_PLANES];
        let num_planes = match op.plane_coeffs.as_slice() {
            [p0] => {
                planes[0] = *p0;
                1_u8
            }
            [p0, p1, p2, ..] => {
                planes = [*p0, *p1, *p2];
                3_u8
            }
            _ => return None,
        };
        Some(Self {
            num_planes,
            planes,
            optical_center: op.optical_center,
        })
    }

    fn to_opcode(self) -> DngWarpFisheyeOpcode {
        DngWarpFisheyeOpcode {
            plane_coeffs: self.planes[..usize::from(self.num_planes)].to_vec(),
            optical_center: self.optical_center,
        }
    }
}

/// Zero-allocation value-embedded post-demosaic (`OpcodeList3`) `FixVignetteRadial`,
/// `WarpRectilinear`, `WarpRectilinear2`, and `WarpFisheye` opcode bundle stored directly on
/// [`crate::DngColorCalibration`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DngStage3LensSpec {
    vignette_count: u8,
    warp_count: u8,
    warp2_count: u8,
    fisheye_count: u8,
    vignettes: [DngFixVignetteRadialOpcode; MAX_EMBEDDED_STAGE3_OPS],
    warps: [InlineWarpRect; MAX_EMBEDDED_STAGE3_OPS],
    warps2: [InlineWarpRect2; MAX_EMBEDDED_STAGE3_OPS],
    fisheyes: [InlineWarpFisheye; MAX_EMBEDDED_STAGE3_OPS],
    trim_bounds: Option<DngTrimBoundsOpcode>,
}

impl Default for DngStage3LensSpec {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl DngStage3LensSpec {
    /// Empty (no-op) Stage-3 lens opcode bundle.
    pub const EMPTY: Self = Self {
        vignette_count: 0,
        warp_count: 0,
        warp2_count: 0,
        fisheye_count: 0,
        vignettes: [DngFixVignetteRadialOpcode {
            coeffs: [0.0; FIX_VIGNETTE_COEFFS],
            optical_center: (0.5, 0.5),
        }; MAX_EMBEDDED_STAGE3_OPS],
        warps: [InlineWarpRect::EMPTY; MAX_EMBEDDED_STAGE3_OPS],
        warps2: [InlineWarpRect2::EMPTY; MAX_EMBEDDED_STAGE3_OPS],
        fisheyes: [InlineWarpFisheye::EMPTY; MAX_EMBEDDED_STAGE3_OPS],
        trim_bounds: None,
    };

    /// Packs post-demosaic vignette, rectilinear warp, and fisheye warp opcodes by value.
    #[must_use]
    pub fn from_slices(
        vignettes: &[DngFixVignetteRadialOpcode],
        warps: &[DngWarpRectilinearOpcode],
        fisheyes: &[DngWarpFisheyeOpcode],
    ) -> Self {
        Self::from_slices_with_rectilinear2(vignettes, warps, &[], fisheyes)
    }

    /// Packs post-demosaic vignette, `WarpRectilinear`, DNG 1.6 `WarpRectilinear2`, and
    /// `WarpFisheye` opcodes by value.
    #[must_use]
    pub fn from_slices_with_rectilinear2(
        vignettes: &[DngFixVignetteRadialOpcode],
        warps: &[DngWarpRectilinearOpcode],
        warps2: &[DngWarpRectilinear2Opcode],
        fisheyes: &[DngWarpFisheyeOpcode],
    ) -> Self {
        let mut out = Self::EMPTY;
        for op in vignettes.iter().filter(|o| !o.is_identity()) {
            let idx = usize::from(out.vignette_count);
            if idx >= MAX_EMBEDDED_STAGE3_OPS {
                break;
            }
            out.vignettes[idx] = *op;
            out.vignette_count += 1;
        }
        for op in warps
            .iter()
            .filter(|o| !o.is_identity())
            .filter_map(InlineWarpRect::from_opcode)
        {
            let idx = usize::from(out.warp_count);
            if idx >= MAX_EMBEDDED_STAGE3_OPS {
                break;
            }
            out.warps[idx] = op;
            out.warp_count += 1;
        }
        for op in warps2
            .iter()
            .filter(|o| !o.is_identity())
            .filter_map(InlineWarpRect2::from_opcode)
        {
            let idx = usize::from(out.warp2_count);
            if idx >= MAX_EMBEDDED_STAGE3_OPS {
                break;
            }
            out.warps2[idx] = op;
            out.warp2_count += 1;
        }
        for op in fisheyes.iter().filter_map(InlineWarpFisheye::from_opcode) {
            let idx = usize::from(out.fisheye_count);
            if idx >= MAX_EMBEDDED_STAGE3_OPS {
                break;
            }
            out.fisheyes[idx] = op;
            out.fisheye_count += 1;
        }
        out
    }

    /// Appends DNG 1.6 `WarpRectilinear2` opcodes onto an existing [`Self`] bundle.
    #[must_use]
    pub fn with_warp_rectilinear2(mut self, warps2: &[DngWarpRectilinear2Opcode]) -> Self {
        for op in warps2
            .iter()
            .filter(|o| !o.is_identity())
            .filter_map(InlineWarpRect2::from_opcode)
        {
            let idx = usize::from(self.warp2_count);
            if idx >= MAX_EMBEDDED_STAGE3_OPS {
                break;
            }
            self.warps2[idx] = op;
            self.warp2_count += 1;
        }
        self
    }

    /// Returns `true` when any DNG 1.6 `WarpRectilinear2` opcode is attached.
    #[inline]
    #[must_use]
    pub const fn has_warp_rectilinear2(&self) -> bool {
        self.warp2_count > 0
    }

    /// Composes post-demosaic `OpcodeList3` `TrimBounds` opcodes onto this bundle.
    #[must_use]
    pub fn with_trim_bounds_3(mut self, trims: &[DngTrimBoundsOpcode]) -> Self {
        for &trim in trims {
            self.trim_bounds = Some(match self.trim_bounds {
                None => trim,
                Some(prev) => {
                    let top = prev.top.saturating_add(trim.top);
                    let left = prev.left.saturating_add(trim.left);
                    let bottom = prev.top.saturating_add(trim.bottom).min(prev.bottom);
                    let right = prev.left.saturating_add(trim.right).min(prev.right);
                    DngTrimBoundsOpcode {
                        top,
                        left,
                        bottom,
                        right,
                    }
                }
            });
        }
        self
    }

    /// Returns the composed post-demosaic `OpcodeList3` `TrimBounds` rectangle, if present.
    #[inline]
    #[must_use]
    pub const fn trim_bounds(&self) -> Option<DngTrimBoundsOpcode> {
        self.trim_bounds
    }

    /// Reorients any attached Stage-3 `TrimBounds` rectangle across `orientation` for an image of
    /// `(height, width)`.
    #[must_use]
    pub fn with_oriented_trim_bounds(
        mut self,
        orientation: DngOrientation,
        height: usize,
        width: usize,
    ) -> Self {
        if let Some(trim) = self.trim_bounds {
            self.trim_bounds = Some(trim.transformed_for_orientation(orientation, height, width));
        }
        self
    }

    /// Returns `true` when no post-demosaic vignette or geometric warp opcodes are present.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.vignette_count == 0
            && self.warp_count == 0
            && self.warp2_count == 0
            && self.fisheye_count == 0
    }

    /// Reorients all attached optical centers and tangential terms across `orientation`.
    #[must_use]
    pub fn transformed_for_orientation(&self, orientation: DngOrientation) -> Self {
        if self.is_empty() || orientation == DngOrientation::TopLeft {
            return *self;
        }
        let mut out = *self;
        for i in 0..usize::from(self.vignette_count) {
            out.vignettes[i] = self.vignettes[i].transformed_for_orientation(orientation);
        }
        for i in 0..usize::from(self.warp_count) {
            if let Some(inl) = InlineWarpRect::from_opcode(
                &self.warps[i]
                    .to_opcode()
                    .transformed_for_orientation(orientation),
            ) {
                out.warps[i] = inl;
            }
        }
        for i in 0..usize::from(self.warp2_count) {
            if let Some(inl) = InlineWarpRect2::from_opcode(
                &self.warps2[i]
                    .to_opcode()
                    .transformed_for_orientation(orientation),
            ) {
                out.warps2[i] = inl;
            }
        }
        for i in 0..usize::from(self.fisheye_count) {
            if let Some(inl) = InlineWarpFisheye::from_opcode(
                &self.fisheyes[i]
                    .to_opcode()
                    .transformed_for_orientation(orientation),
            ) {
                out.fisheyes[i] = inl;
            }
        }
        out
    }

    /// Applies attached vignette, rectilinear warp, `WarpRectilinear2`, and fisheye warp opcodes
    /// to `rgb_plane`.
    pub fn apply_to_rgb_f32(&self, width: usize, height: usize, rgb_plane: &mut [[f32; 3]]) {
        if self.vignette_count > 0 {
            apply_fix_vignette_radial_rgb_f32_simd(
                &self.vignettes[..usize::from(self.vignette_count)],
                width,
                height,
                rgb_plane,
            );
        }
        if self.warp_count > 0 {
            let ops: Vec<DngWarpRectilinearOpcode> = self.warps[..usize::from(self.warp_count)]
                .iter()
                .map(|w| w.to_opcode())
                .collect();
            apply_warp_rectilinear_rgb_f32_simd(&ops, width, height, rgb_plane);
        }
        if self.warp2_count > 0 {
            let ops: Vec<DngWarpRectilinear2Opcode> = self.warps2[..usize::from(self.warp2_count)]
                .iter()
                .map(|w| w.to_opcode())
                .collect();
            apply_warp_rectilinear2_rgb_f32_simd(&ops, width, height, rgb_plane);
        }
        if self.fisheye_count > 0 {
            let ops: Vec<DngWarpFisheyeOpcode> = self.fisheyes[..usize::from(self.fisheye_count)]
                .iter()
                .map(|f| f.to_opcode())
                .collect();
            apply_warp_fisheye_rgb_f32(rgb_plane, width, height, &ops);
        }
    }

    /// Encodes all attached Stage-3 lens opcodes into individual big-endian opcode entries.
    #[must_use]
    pub fn encode_opcode_entries(&self, flags: u32) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for op in &self.vignettes[..usize::from(self.vignette_count)] {
            out.push(op.encode_opcode_bytes(flags));
        }
        for op in &self.warps[..usize::from(self.warp_count)] {
            out.push(op.to_opcode().encode_opcode_bytes(flags));
        }
        for op in &self.warps2[..usize::from(self.warp2_count)] {
            out.push(op.to_opcode().encode_opcode_bytes(flags));
        }
        for op in &self.fisheyes[..usize::from(self.fisheye_count)] {
            out.push(op.to_opcode().encode_opcode_bytes(flags));
        }
        out
    }
}

/// All recognized opcodes decoded from a single DNG `OpcodeList` binary blob.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ParsedDngOpcodeSlice {
    /// `GainMap` (`ID = 9`) entries.
    pub gain_maps: Vec<DngGainMapOpcode>,
    /// `FixVignetteRadial` (`ID = 3`) entries.
    pub fix_vignette_radial: Vec<DngFixVignetteRadialOpcode>,
    /// `WarpRectilinear` (`ID = 1`) entries.
    pub warp_rectilinear: Vec<DngWarpRectilinearOpcode>,
    /// DNG 1.6 `WarpRectilinear2` (`ID = 14`) entries.
    pub warp_rectilinear2: Vec<DngWarpRectilinear2Opcode>,
    /// `WarpFisheye` (`ID = 2`) entries.
    pub warp_fisheye: Vec<DngWarpFisheyeOpcode>,
    /// `FixBadPixelsConstant` (`ID = 4`) entries.
    pub bad_pixels_constant: Vec<DngFixBadPixelsConstantOpcode>,
    /// `FixBadPixelsList` (`ID = 5`) entries.
    pub bad_pixels_list: Vec<DngFixBadPixelsListOpcode>,
    /// `TrimBounds` (`ID = 6`) entries.
    pub trim_bounds: Vec<DngTrimBoundsOpcode>,
    /// `MapTable` (`ID = 7`) entries.
    pub map_tables: Vec<DngMapTableOpcode>,
    /// `MapPolynomial` (`ID = 8`) entries.
    pub map_polynomials: Vec<DngMapPolynomialOpcode>,
    /// `Delta/ScalePerRow/Column` (`ID = 10..=13`) entries.
    pub line_calibs: Vec<DngLineCalibOpcode>,
}

/// Separated DNG `OpcodeList1` (`0xC740`), `OpcodeList2` (`0xC741`), and `OpcodeList3` (`0xC74E`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct DngOpcodeLists {
    /// Pre-black `GainMap`s from `OpcodeList1`.
    pub opcode_list_1: Vec<DngGainMapOpcode>,
    /// Linear CFA `GainMap`s from `OpcodeList2`.
    pub opcode_list_2: Vec<DngGainMapOpcode>,
    /// Post-demosaic RGB `GainMap`s from `OpcodeList3`.
    pub opcode_list_3: Vec<DngGainMapOpcode>,
    /// `FixVignetteRadial` from `OpcodeList2`.
    pub vignette_radial_2: Vec<DngFixVignetteRadialOpcode>,
    /// `FixVignetteRadial` from `OpcodeList3`.
    pub vignette_radial_3: Vec<DngFixVignetteRadialOpcode>,
    /// `WarpRectilinear` from `OpcodeList2`.
    pub warp_rectilinear_2: Vec<DngWarpRectilinearOpcode>,
    /// `WarpRectilinear` from `OpcodeList3`.
    pub warp_rectilinear_3: Vec<DngWarpRectilinearOpcode>,
    /// DNG 1.6 `WarpRectilinear2` from `OpcodeList2`.
    pub warp_rectilinear2_2: Vec<DngWarpRectilinear2Opcode>,
    /// DNG 1.6 `WarpRectilinear2` from `OpcodeList3`.
    pub warp_rectilinear2_3: Vec<DngWarpRectilinear2Opcode>,
    /// `WarpFisheye` from `OpcodeList2/3`.
    pub warp_fisheye_3: Vec<DngWarpFisheyeOpcode>,
    /// `FixBadPixelsConstant` from `OpcodeList1`.
    pub bad_pixels_const_1: Vec<DngFixBadPixelsConstantOpcode>,
    /// `FixBadPixelsList` from `OpcodeList1`.
    pub bad_pixels_list_1: Vec<DngFixBadPixelsListOpcode>,
    /// `TrimBounds` from `OpcodeList1`.
    pub trim_bounds_1: Vec<DngTrimBoundsOpcode>,
    /// `TrimBounds` from `OpcodeList2`.
    pub trim_bounds_2: Vec<DngTrimBoundsOpcode>,
    /// `TrimBounds` from `OpcodeList3`.
    pub trim_bounds_3: Vec<DngTrimBoundsOpcode>,
    /// `MapTable` from `OpcodeList1`.
    pub map_tables_1: Vec<DngMapTableOpcode>,
    /// `MapPolynomial` from `OpcodeList1/2`.
    pub map_polynomials_2: Vec<DngMapPolynomialOpcode>,
    /// `Delta/ScalePerRow/Column` from `OpcodeList1/2`.
    pub line_calibs_2: Vec<DngLineCalibOpcode>,
}

impl DngOpcodeLists {
    /// Returns `true` when all opcode collections across stages 1, 2, and 3 are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.opcode_list_1.is_empty()
            && self.opcode_list_2.is_empty()
            && self.opcode_list_3.is_empty()
            && self.vignette_radial_2.is_empty()
            && self.vignette_radial_3.is_empty()
            && self.warp_rectilinear_2.is_empty()
            && self.warp_rectilinear_3.is_empty()
            && self.warp_rectilinear2_2.is_empty()
            && self.warp_rectilinear2_3.is_empty()
            && self.warp_fisheye_3.is_empty()
            && self.bad_pixels_const_1.is_empty()
            && self.bad_pixels_list_1.is_empty()
            && self.trim_bounds_1.is_empty()
            && self.trim_bounds_2.is_empty()
            && self.trim_bounds_3.is_empty()
            && self.map_tables_1.is_empty()
            && self.map_polynomials_2.is_empty()
            && self.line_calibs_2.is_empty()
    }

    /// Returns `true` when `OpcodeList1` carries any defect-pixel or `MapTable` opcodes.
    #[must_use]
    pub fn has_stage1_defect_or_table_opcodes(&self) -> bool {
        !self.bad_pixels_const_1.is_empty()
            || !self.bad_pixels_list_1.is_empty()
            || !self.map_tables_1.is_empty()
    }

    /// Merges a [`ParsedDngOpcodeSlice`] into stage `1`, `2`, or `3`.
    pub fn extend_stage(&mut self, stage: u8, parsed: ParsedDngOpcodeSlice) {
        match stage {
            1 => {
                self.opcode_list_1.extend(parsed.gain_maps);
                self.bad_pixels_const_1.extend(parsed.bad_pixels_constant);
                self.bad_pixels_list_1.extend(parsed.bad_pixels_list);
                self.trim_bounds_1.extend(parsed.trim_bounds);
                self.map_tables_1.extend(parsed.map_tables);
                self.map_polynomials_2.extend(parsed.map_polynomials);
                self.line_calibs_2.extend(parsed.line_calibs);
            }
            2 => {
                self.opcode_list_2.extend(parsed.gain_maps);
                self.vignette_radial_2.extend(parsed.fix_vignette_radial);
                self.warp_rectilinear_2.extend(parsed.warp_rectilinear);
                self.warp_rectilinear2_2.extend(parsed.warp_rectilinear2);
                self.warp_fisheye_3.extend(parsed.warp_fisheye);
                self.trim_bounds_2.extend(parsed.trim_bounds);
                self.map_polynomials_2.extend(parsed.map_polynomials);
                self.line_calibs_2.extend(parsed.line_calibs);
            }
            _ => {
                self.opcode_list_3.extend(parsed.gain_maps);
                self.vignette_radial_3.extend(parsed.fix_vignette_radial);
                self.warp_rectilinear_3.extend(parsed.warp_rectilinear);
                self.warp_rectilinear2_3.extend(parsed.warp_rectilinear2);
                self.warp_fisheye_3.extend(parsed.warp_fisheye);
                self.trim_bounds_3.extend(parsed.trim_bounds);
            }
        }
    }
}

/// Parses all supported DNG 1.7.1.0 opcodes (`ID = 1..=14`) from `opcode_bytes`, honoring the DNG
/// 1.6 `WarpRectilinear2` optional-fallback skip rule for immediately following `WarpRectilinear`
/// or `WarpFisheye` opcodes.
#[must_use]
pub fn parse_dng_opcode_slice(opcode_bytes: &[u8]) -> ParsedDngOpcodeSlice {
    let Some(count_u32) = read_be_u32(opcode_bytes, 0) else {
        return ParsedDngOpcodeSlice::default();
    };
    let count = usize::try_from(count_u32)
        .unwrap_or(0)
        .min(MAX_OPCODES_PER_LIST);
    let (mut off, mut out) = (4_usize, ParsedDngOpcodeSlice::default());
    let mut prev_optional_warp2 = false;
    for _ in 0..count {
        let (Some(raw_id), Some(flags), Some(param_len)) = (
            read_be_u32(opcode_bytes, off),
            read_be_u32(opcode_bytes, off + 8),
            read_be_usize(opcode_bytes, off + 12),
        ) else {
            break;
        };
        let Some(end) = off
            .checked_add(OPCODE_HEADER_BYTES)
            .and_then(|s| s.checked_add(param_len))
        else {
            break;
        };
        let Some(params) = opcode_bytes.get(off + OPCODE_HEADER_BYTES..end) else {
            break;
        };
        let opcode_id = OpcodeId::from_u32(raw_id);
        if prev_optional_warp2
            && matches!(
                opcode_id,
                Some(OpcodeId::WarpRectilinear | OpcodeId::WarpFisheye)
            )
        {
            prev_optional_warp2 = false;
            off = end;
            continue;
        }
        prev_optional_warp2 = false;
        match opcode_id {
            Some(OpcodeId::GainMap) => out.gain_maps.extend(parse_single_gain_map_opcode(params)),
            Some(OpcodeId::FixVignetteRadial) => out
                .fix_vignette_radial
                .extend(DngFixVignetteRadialOpcode::parse(params)),
            Some(OpcodeId::WarpRectilinear) => out
                .warp_rectilinear
                .extend(DngWarpRectilinearOpcode::parse(params)),
            Some(OpcodeId::WarpRectilinear2) => {
                if let Some(op) = DngWarpRectilinear2Opcode::parse(params) {
                    out.warp_rectilinear2.push(op);
                    prev_optional_warp2 = (flags & OPCODE_FLAG_OPTIONAL) != 0;
                }
            }
            Some(OpcodeId::WarpFisheye) => {
                out.warp_fisheye.extend(DngWarpFisheyeOpcode::parse(params));
            }
            Some(OpcodeId::FixBadPixelsConstant) => out
                .bad_pixels_constant
                .extend(DngFixBadPixelsConstantOpcode::parse(params)),
            Some(OpcodeId::FixBadPixelsList) => out
                .bad_pixels_list
                .extend(DngFixBadPixelsListOpcode::parse(params)),
            Some(OpcodeId::TrimBounds) => {
                out.trim_bounds.extend(DngTrimBoundsOpcode::parse(params));
            }
            Some(OpcodeId::MapTable) => out.map_tables.extend(DngMapTableOpcode::parse(params)),
            Some(OpcodeId::MapPolynomial) => out
                .map_polynomials
                .extend(DngMapPolynomialOpcode::parse(params)),
            Some(OpcodeId::DeltaPerRow) => out.line_calibs.extend(DngLineCalibOpcode::parse(
                LineCalibKind::DeltaPerRow,
                params,
            )),
            Some(OpcodeId::DeltaPerColumn) => out.line_calibs.extend(DngLineCalibOpcode::parse(
                LineCalibKind::DeltaPerColumn,
                params,
            )),
            Some(OpcodeId::ScalePerRow) => out.line_calibs.extend(DngLineCalibOpcode::parse(
                LineCalibKind::ScalePerRow,
                params,
            )),
            Some(OpcodeId::ScalePerColumn) => out.line_calibs.extend(DngLineCalibOpcode::parse(
                LineCalibKind::ScalePerColumn,
                params,
            )),
            None => {}
        }
        off = end;
    }
    out
}

/// Parses only `GainMap` (`ID = 9`) entries from a DNG `OpcodeList` binary blob.
#[must_use]
pub fn parse_dng_opcode_list_gain_maps(opcode_bytes: &[u8]) -> Vec<DngGainMapOpcode> {
    parse_dng_opcode_slice(opcode_bytes).gain_maps
}

/// Converts Android Camera2 `LENS_DISTORTION` (`[k1, k2, k3, p1, p2]`) and
/// `LENS_INTRINSIC_CALIBRATION` (`[fx, fy, cx, cy, s]`) into a DNG `OpcodeList3` `WarpRectilinear`.
#[must_use]
pub fn build_camera2_warp_rectilinear_opcode_list3(
    lens_distortion: &[f32],
    intrinsics: &[f32],
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    if lens_distortion.len() < 5 || width < 4 || height < 4 {
        return None;
    }
    let [k1, k2, k3, p1, p2] = std::array::from_fn(|i| f64::from(lens_distortion[i]));
    if ![k1, k2, k3, p1, p2].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (wf, hf) = (f64::from(width), f64::from(height));
    let (fx, fy, cx, cy) = if intrinsics.len() >= 4
        && intrinsics[..4].iter().all(|v| v.is_finite())
        && intrinsics[0] > 1.0
        && intrinsics[1] > 1.0
    {
        (
            f64::from(intrinsics[0]),
            f64::from(intrinsics[1]),
            f64::from(intrinsics[2]).clamp(0.0, wf),
            f64::from(intrinsics[3]).clamp(0.0, hf),
        )
    } else {
        let diag = wf.hypot(hf);
        (0.8 * diag, 0.8 * diag, 0.5 * wf, 0.5 * hf)
    };
    let f_mean = (fx * fy).sqrt().max(1.0);
    let m = cx
        .abs()
        .max((wf - cx).abs())
        .hypot(cy.abs().max((hf - cy).abs()))
        .max(1.0);
    let s1 = m / f_mean;
    let s2 = s1 * s1;
    let coeffs = [
        1.0,
        (k1 * s2).clamp(-2.0, 2.0),
        (k2 * s2 * s2).clamp(-2.0, 2.0),
        (k3 * s2 * s2 * s2).clamp(-2.0, 2.0),
        (p1 * s1).clamp(-0.5, 0.5),
        (p2 * s1).clamp(-0.5, 0.5),
    ];
    if coeffs[1..].iter().all(|c| c.abs() <= CAMERA2_IDENTITY_EPS) {
        return None;
    }
    let op = DngWarpRectilinearOpcode::single_plane(coeffs, (cx / wf, cy / hf));
    Some(encode_dng_opcode_list_stream(&[op.encode_opcode_bytes(1)]))
}
