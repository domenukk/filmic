//! Lossless archival DNG IFD-tree re-encoder: converts uncompressed (`Compression = 1`) 8/16-bit
//! Bayer CFA negatives into DNG 1.4 `Compression = 8` (Deflate) + `Predictor = 2` (horizontal
//! differencing) even-CFA-row ~256 KiB strips while preserving every metadata, calibration, EXIF,
//! GPS, XMP, and opcode tag byte-for-byte.

use std::{
    borrow::Cow,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::{
    strip_and_sensor::{
        SAMPLE_BITS_8, SAMPLE_BITS_16, SampleByteOrder, compress_cfa_strips_deflate,
        optimal_cfa_rows_per_strip,
    },
    types::{DngError, DngErrorKind, DngSize, DngTimestamp, Urational},
    writer::{DNG_BACKWARD_VERSION_TAG, DNG_VERSION_TAG, DngGps, TAG_GPS_IFD_POINTER},
};

const TYPE_SIZES: [usize; 14] = [0, 1, 1, 2, 4, 8, 1, 1, 2, 4, 8, 4, 8, 4];
const UNRELOCATABLE_TAGS: [u16; 4] = [0x0201, 0x0202, 0x927C, 0xC634];
const MAX_IFDS: usize = 64;
const DNG_VERSION_1_4: [u8; 4] = [1, 4, 0, 0];
const EXIF_GPS_VERSION_ID: [u8; 4] = [2, 3, 0, 0];
const TAG_GPS_VERSION_ID: u16 = 0x0000;
const TAG_GPS_LATITUDE_REF: u16 = 0x0001;
const TAG_GPS_LATITUDE: u16 = 0x0002;
const TAG_GPS_LONGITUDE_REF: u16 = 0x0003;
const TAG_GPS_LONGITUDE: u16 = 0x0004;
const TAG_GPS_ALTITUDE_REF: u16 = 0x0005;
const TAG_GPS_ALTITUDE: u16 = 0x0006;
const TAG_GPS_TIMESTAMP: u16 = 0x0007;
const TAG_GPS_DATE_STAMP: u16 = 0x001D;

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Action performed by the lossless archival DNG recompressor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArchivalDngOutcome {
    /// Uncompressed CFA mosaic was losslessly re-encoded with Deflate + horizontal prediction.
    Compressed,
    /// Primary CFA mosaic already uses lossless JPEG (`7`) or Deflate (`8` / `32946`).
    AlreadyCompressed,
    /// Layout cannot be safely rewritten (tiled, planar, non-CFA, or unrelocatable `MakerNotes`).
    NotApplicable,
}

/// Output of [`compress_dng_archival_lossless_bytes`] and [`finalize_archival_dng_bytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivalDngBytes<'a> {
    /// Resulting DNG bytes (`Cow::Borrowed` when nothing needed rewriting).
    pub bytes: Cow<'a, [u8]>,
    /// Strip recompression outcome.
    pub outcome: ArchivalDngOutcome,
    /// Whether civil capture timestamp tags were (re)stamped.
    pub capture_time_stamped: bool,
}

/// File-size summary returned by [`compress_dng_archival_lossless_file`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArchivalDngReport {
    /// Strip recompression outcome.
    pub outcome: ArchivalDngOutcome,
    /// File byte size before archival.
    pub original_bytes: u64,
    /// File byte size after archival.
    pub archived_bytes: u64,
}

const TAG_SAMPLE_FORMAT: u16 = 0x0153;
const TAG_EXTRA_CAMERA_PROFILES: u16 = 0xC6F5;
const CAMERA_PROFILE_MAGIC: u16 = 0x4352;

#[derive(Clone)]
enum EntryVal {
    Raw(Vec<u8>),
    Children(Vec<usize>),
    ExtraProfiles(Vec<Vec<u8>>),
    BlockOffsets,
    BlockCounts,
}

#[derive(Clone)]
struct TreeEntry {
    tag: u16,
    ft: u16,
    count: u32,
    val: EntryVal,
}

#[derive(Clone, Default)]
struct TreeIfd {
    entries: Vec<TreeEntry>,
    blocks: Vec<Vec<u8>>,
    next: Option<usize>,
}

struct TiffTree {
    order: SampleByteOrder,
    ifds: Vec<TreeIfd>,
}

fn malformed(detail: &str) -> DngError {
    DngError::new(
        DngErrorKind::Decode,
        format!("malformed TIFF/DNG: {detail}"),
    )
}

fn to_u32(v: usize) -> Result<u32, DngError> {
    u32::try_from(v).map_err(|_| malformed("file exceeds 4 GiB TIFF limit"))
}

fn entry_uints(order: SampleByteOrder, e: &TreeEntry) -> Result<Vec<u32>, DngError> {
    let EntryVal::Raw(ref b) = e.val else {
        return Err(malformed("expected raw integer entry"));
    };
    match e.ft {
        3 => (0..b.len() / 2)
            .map(|i| {
                order
                    .read_u16(b, i * 2)
                    .map(u32::from)
                    .ok_or_else(|| malformed("SHORT OOB"))
            })
            .collect(),
        4 | 13 => (0..b.len() / 4)
            .map(|i| {
                order
                    .read_u32(b, i * 4)
                    .ok_or_else(|| malformed("LONG OOB"))
            })
            .collect(),
        _ => Err(malformed("unexpected integer tag field type")),
    }
}

struct TreeParser<'a> {
    bytes: &'a [u8],
    order: SampleByteOrder,
    ifds: Vec<TreeIfd>,
    visited: Vec<usize>,
}

impl TreeParser<'_> {
    fn parse_entry(&self, pos: usize) -> Result<TreeEntry, DngError> {
        let tag = self
            .order
            .read_u16(self.bytes, pos)
            .ok_or_else(|| malformed("tag OOB"))?;
        let ft = self
            .order
            .read_u16(self.bytes, pos + 2)
            .ok_or_else(|| malformed("field type OOB"))?;
        let count = self
            .order
            .read_u32(self.bytes, pos + 4)
            .ok_or_else(|| malformed("count OOB"))?;
        let sz = TYPE_SIZES
            .get(usize::from(ft))
            .copied()
            .filter(|&s| s > 0)
            .ok_or_else(|| malformed("unknown TIFF field type"))?;
        let len = (count as usize)
            .checked_mul(sz)
            .ok_or_else(|| malformed("entry size overflow"))?;
        let start = if len <= 4 {
            pos + 8
        } else {
            self.order
                .read_u32(self.bytes, pos + 8)
                .ok_or_else(|| malformed("value offset OOB"))? as usize
        };
        let end = start
            .checked_add(len)
            .ok_or_else(|| malformed("value range overflow"))?;
        let raw = self
            .bytes
            .get(start..end)
            .ok_or_else(|| malformed("tag value out of bounds"))?;
        Ok(TreeEntry {
            tag,
            ft,
            count,
            val: EntryVal::Raw(raw.to_vec()),
        })
    }

    fn parse_ifd(&mut self, off: usize) -> Result<usize, DngError> {
        if self.visited.contains(&off) || self.visited.len() >= MAX_IFDS {
            return Err(malformed("cyclic or oversized IFD graph"));
        }
        self.visited.push(off);
        let idx = self.ifds.len();
        self.ifds.push(TreeIfd::default());
        let cnt = usize::from(
            self.order
                .read_u16(self.bytes, off)
                .ok_or_else(|| malformed("IFD count OOB"))?,
        );
        let tbl = off
            .checked_add(2)
            .ok_or_else(|| malformed("IFD overflow"))?;
        let mut entries = (0..cnt)
            .map(|i| self.parse_entry(tbl + i * 12))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(e) = entries.iter().find(|e| UNRELOCATABLE_TAGS.contains(&e.tag)) {
            return Err(DngError::new(
                DngErrorKind::UnsupportedFormat,
                format!("tag 0x{:04X} holds unrelocatable offsets", e.tag),
            ));
        }
        let mut blocks = Vec::new();
        for (ot, ct) in [(0x0111_u16, 0x0117_u16), (0x0144, 0x0145)] {
            if let (Some(oi), Some(ci)) = (
                entries.iter().position(|e| e.tag == ot),
                entries.iter().position(|e| e.tag == ct),
            ) {
                let starts = entry_uints(self.order, &entries[oi])?;
                let lens = entry_uints(self.order, &entries[ci])?;
                if starts.len() != lens.len() {
                    return Err(malformed("strip/tile offset/count length mismatch"));
                }
                blocks = starts
                    .iter()
                    .zip(&lens)
                    .map(|(&s, &n)| {
                        let b = s as usize;
                        let end = b
                            .checked_add(n as usize)
                            .ok_or_else(|| malformed("block overflow"))?;
                        self.bytes
                            .get(b..end)
                            .map(<[u8]>::to_vec)
                            .ok_or_else(|| malformed("strip/tile out of bounds"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                entries[oi].val = EntryVal::BlockOffsets;
                entries[ci].val = EntryVal::BlockCounts;
                break;
            }
        }
        for e in &mut entries {
            if matches!(e.tag, 0x014A | 0x8769 | 0x8825 | 0xA005) {
                let kids = entry_uints(self.order, e)?
                    .into_iter()
                    .map(|c| self.parse_ifd(c as usize))
                    .collect::<Result<Vec<_>, _>>()?;
                e.val = EntryVal::Children(kids);
            } else if e.tag == TAG_EXTRA_CAMERA_PROFILES {
                let offs = entry_uints(self.order, e)?;
                if !offs.is_empty() {
                    let all_dcp = offs
                        .iter()
                        .all(|&o| self.camera_profile_header(o as usize).is_some());
                    if all_dcp {
                        let blobs = offs
                            .into_iter()
                            .map(|o| self.extract_camera_profile_blob(o as usize))
                            .collect::<Result<Vec<_>, _>>()?;
                        e.val = EntryVal::ExtraProfiles(blobs);
                    } else {
                        let kids = offs
                            .into_iter()
                            .map(|c| self.parse_ifd(c as usize))
                            .collect::<Result<Vec<_>, _>>()?;
                        e.val = EntryVal::Children(kids);
                    }
                }
            }
        }
        let next_off = self
            .order
            .read_u32(self.bytes, tbl + cnt * 12)
            .ok_or_else(|| malformed("next IFD pointer OOB"))? as usize;
        let next = if next_off == 0 {
            None
        } else {
            Some(self.parse_ifd(next_off)?)
        };
        self.ifds[idx] = TreeIfd {
            entries,
            blocks,
            next,
        };
        Ok(idx)
    }

    fn camera_profile_header(&self, start: usize) -> Option<(SampleByteOrder, usize)> {
        let hdr = self.bytes.get(start..start.checked_add(8)?)?;
        let p_order = match &hdr[..2] {
            b"II" => SampleByteOrder::Little,
            b"MM" => SampleByteOrder::Big,
            _ => return None,
        };
        if p_order.read_u16(hdr, 2)? != CAMERA_PROFILE_MAGIC {
            return None;
        }
        let rel_ifd = p_order.read_u32(hdr, 4)? as usize;
        (rel_ifd >= 8).then_some((p_order, rel_ifd))
    }

    fn extract_camera_profile_blob(&self, start: usize) -> Result<Vec<u8>, DngError> {
        let (p_order, first_rel_ifd) = self
            .camera_profile_header(start)
            .ok_or_else(|| malformed("invalid ExtraCameraProfiles 0x4352 header"))?;
        let mut cur_rel = first_rel_ifd;
        let mut visited_rel = Vec::new();
        let mut max_rel = 8_usize;
        while cur_rel != 0 {
            if visited_rel.contains(&cur_rel) || visited_rel.len() >= MAX_IFDS {
                return Err(malformed(
                    "cyclic or oversized ExtraCameraProfiles IFD chain",
                ));
            }
            visited_rel.push(cur_rel);
            let ifd_abs = start
                .checked_add(cur_rel)
                .ok_or_else(|| malformed("ExtraCameraProfiles IFD overflow"))?;
            let cnt = usize::from(
                p_order
                    .read_u16(self.bytes, ifd_abs)
                    .ok_or_else(|| malformed("ExtraCameraProfiles IFD count OOB"))?,
            );
            let next_ptr_rel = cur_rel
                .checked_add(2)
                .and_then(|v| v.checked_add(cnt.checked_mul(12)?))
                .ok_or_else(|| malformed("ExtraCameraProfiles table overflow"))?;
            let tbl_end_rel = next_ptr_rel
                .checked_add(4)
                .ok_or_else(|| malformed("ExtraCameraProfiles table end overflow"))?;
            max_rel = max_rel.max(tbl_end_rel);
            for i in 0..cnt {
                let ep = ifd_abs + 2 + i * 12;
                let ft = p_order
                    .read_u16(self.bytes, ep + 2)
                    .ok_or_else(|| malformed("ExtraCameraProfiles field type OOB"))?;
                let count = p_order
                    .read_u32(self.bytes, ep + 4)
                    .ok_or_else(|| malformed("ExtraCameraProfiles count OOB"))?;
                let sz = TYPE_SIZES
                    .get(usize::from(ft))
                    .copied()
                    .filter(|&s| s > 0)
                    .ok_or_else(|| malformed("unknown ExtraCameraProfiles field type"))?;
                let len = (count as usize)
                    .checked_mul(sz)
                    .ok_or_else(|| malformed("ExtraCameraProfiles value len overflow"))?;
                if len > 4 {
                    let val_rel = p_order
                        .read_u32(self.bytes, ep + 8)
                        .ok_or_else(|| malformed("ExtraCameraProfiles value offset OOB"))?
                        as usize;
                    let end_rel = val_rel
                        .checked_add(len)
                        .ok_or_else(|| malformed("ExtraCameraProfiles value range overflow"))?;
                    max_rel = max_rel.max(end_rel);
                }
            }
            let next_abs = start
                .checked_add(next_ptr_rel)
                .ok_or_else(|| malformed("ExtraCameraProfiles next pointer overflow"))?;
            cur_rel = p_order
                .read_u32(self.bytes, next_abs)
                .ok_or_else(|| malformed("ExtraCameraProfiles next IFD pointer OOB"))?
                as usize;
        }
        let abs_end = start
            .checked_add(max_rel)
            .ok_or_else(|| malformed("ExtraCameraProfiles end overflow"))?;
        self.bytes
            .get(start..abs_end)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| malformed("ExtraCameraProfiles payload out of bounds"))
    }
}

const fn pad2(n: usize) -> usize {
    n + (n & 1)
}

fn val_len(ifd: &TreeIfd, e: &TreeEntry) -> usize {
    match &e.val {
        EntryVal::Raw(b) => b.len(),
        EntryVal::Children(k) => k.len() * 4,
        EntryVal::ExtraProfiles(p) => p.len() * 4,
        EntryVal::BlockOffsets | EntryVal::BlockCounts => ifd.blocks.len() * 4,
    }
}

struct SerializedLayout {
    ifd_offs: Vec<usize>,
    prof_offs: Vec<Vec<Vec<u32>>>,
    blk_offs: Vec<Vec<u32>>,
    total_bytes: usize,
}

impl TiffTree {
    fn parse(bytes: &[u8]) -> Result<Self, DngError> {
        let order = match bytes.get(..4) {
            Some(b"II*\0") => SampleByteOrder::Little,
            Some(b"MM\0*") => SampleByteOrder::Big,
            _ => return Err(malformed("missing TIFF header")),
        };
        let first = order
            .read_u32(bytes, 4)
            .ok_or_else(|| malformed("missing first IFD offset"))? as usize;
        let mut p = TreeParser {
            bytes,
            order,
            ifds: Vec::new(),
            visited: Vec::new(),
        };
        p.parse_ifd(first)?;
        Ok(Self {
            order,
            ifds: p.ifds,
        })
    }

    fn layout_offsets(&self) -> Result<SerializedLayout, DngError> {
        let mut ifd_offs = vec![0_usize; self.ifds.len()];
        let mut cur = 8_usize;
        for (slot, ifd) in ifd_offs.iter_mut().zip(&self.ifds) {
            *slot = cur;
            let ool: usize = ifd
                .entries
                .iter()
                .map(|e| val_len(ifd, e))
                .filter(|&n| n > 4)
                .map(pad2)
                .sum();
            cur += 2 + ifd.entries.len() * 12 + 4 + ool;
        }
        let mut prof_offs = Vec::with_capacity(self.ifds.len());
        for ifd in &self.ifds {
            let mut per_entry = Vec::with_capacity(ifd.entries.len());
            for e in &ifd.entries {
                if let EntryVal::ExtraProfiles(ref blobs) = e.val {
                    let mut offs = Vec::with_capacity(blobs.len());
                    for blob in blobs {
                        offs.push(to_u32(cur)?);
                        cur += pad2(blob.len());
                    }
                    per_entry.push(offs);
                } else {
                    per_entry.push(Vec::new());
                }
            }
            prof_offs.push(per_entry);
        }
        let mut blk_offs = Vec::with_capacity(self.ifds.len());
        for ifd in &self.ifds {
            let mut offs = Vec::with_capacity(ifd.blocks.len());
            for b in &ifd.blocks {
                offs.push(to_u32(cur)?);
                cur += pad2(b.len());
            }
            blk_offs.push(offs);
        }
        to_u32(cur)?;
        Ok(SerializedLayout {
            ifd_offs,
            prof_offs,
            blk_offs,
            total_bytes: cur,
        })
    }

    fn serialize(&self) -> Result<Vec<u8>, DngError> {
        let SerializedLayout {
            ifd_offs,
            prof_offs,
            blk_offs,
            total_bytes,
        } = self.layout_offsets()?;
        let mut out = Vec::with_capacity(total_bytes);
        out.extend_from_slice(match self.order {
            SampleByteOrder::Little => b"II*\0",
            SampleByteOrder::Big => b"MM\0*",
        });
        out.extend_from_slice(&self.order.u32_bytes(8));
        for (i, ifd) in self.ifds.iter().enumerate() {
            let cnt =
                u16::try_from(ifd.entries.len()).map_err(|_| malformed("too many entries"))?;
            out.extend_from_slice(&self.order.u16_bytes(cnt));
            let vals = ifd
                .entries
                .iter()
                .enumerate()
                .map(|(ei, e)| -> Result<Vec<u8>, DngError> {
                    match &e.val {
                        EntryVal::Raw(b) => Ok(b.clone()),
                        EntryVal::Children(k) => k
                            .iter()
                            .map(|&c| to_u32(ifd_offs[c]).map(|u| self.order.u32_bytes(u)))
                            .collect::<Result<Vec<_>, _>>()
                            .map(|q| q.concat()),
                        EntryVal::ExtraProfiles(_) => Ok(prof_offs[i][ei]
                            .iter()
                            .flat_map(|&u| self.order.u32_bytes(u))
                            .collect()),
                        EntryVal::BlockOffsets => Ok(blk_offs[i]
                            .iter()
                            .flat_map(|&u| self.order.u32_bytes(u))
                            .collect()),
                        EntryVal::BlockCounts => ifd
                            .blocks
                            .iter()
                            .map(|b| to_u32(b.len()).map(|u| self.order.u32_bytes(u)))
                            .collect::<Result<Vec<_>, _>>()
                            .map(|q| q.concat()),
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut vcur = out.len() + ifd.entries.len() * 12 + 4;
            for (e, b) in ifd.entries.iter().zip(&vals) {
                let (ft, c) = match e.val {
                    EntryVal::Raw(_) => (e.ft, e.count),
                    _ => (4, to_u32(b.len() / 4)?),
                };
                out.extend_from_slice(&self.order.u16_bytes(e.tag));
                out.extend_from_slice(&self.order.u16_bytes(ft));
                out.extend_from_slice(&self.order.u32_bytes(c));
                if b.len() <= 4 {
                    let mut inl = [0_u8; 4];
                    inl[..b.len()].copy_from_slice(b);
                    out.extend_from_slice(&inl);
                } else {
                    out.extend_from_slice(&self.order.u32_bytes(to_u32(vcur)?));
                    vcur += pad2(b.len());
                }
            }
            let next = ifd.next.map_or(Ok(0), |n| to_u32(ifd_offs[n]))?;
            out.extend_from_slice(&self.order.u32_bytes(next));
            for b in vals.iter().filter(|b| b.len() > 4) {
                out.extend_from_slice(b);
                out.resize(pad2(out.len()), 0);
            }
        }
        for ifd in &self.ifds {
            for e in &ifd.entries {
                if let EntryVal::ExtraProfiles(ref blobs) = e.val {
                    for blob in blobs {
                        out.extend_from_slice(blob);
                        out.resize(pad2(out.len()), 0);
                    }
                }
            }
        }
        for ifd in &self.ifds {
            for b in &ifd.blocks {
                out.extend_from_slice(b);
                out.resize(pad2(out.len()), 0);
            }
        }
        Ok(out)
    }
}

fn first_uint(tree: &TiffTree, entries: &[TreeEntry], tag: u16) -> Result<Option<u32>, DngError> {
    entries.iter().find(|e| e.tag == tag).map_or(Ok(None), |e| {
        Ok(entry_uints(tree.order, e)?.first().copied())
    })
}

fn upsert(entries: &mut Vec<TreeEntry>, rep: TreeEntry) {
    match entries.iter_mut().find(|e| e.tag == rep.tag) {
        Some(slot) => *slot = rep,
        None => entries.push(rep),
    }
}

fn ascii_entry(tag: u16, text: &str) -> TreeEntry {
    let mut b = text.as_bytes().to_vec();
    b.push(0);
    TreeEntry {
        tag,
        ft: 2,
        count: u32::try_from(b.len()).unwrap_or(u32::MAX),
        val: EntryVal::Raw(b),
    }
}

fn stamp_timestamp(tree: &mut TiffTree, time: DngTimestamp) {
    let (dt, off, sub) = (time.exif_datetime(), time.exif_offset(), time.exif_subsec());
    let existing = tree.ifds[0]
        .entries
        .iter()
        .find(|e| e.tag == 0x8769)
        .and_then(|e| match &e.val {
            EntryVal::Children(k) => k.first().copied(),
            _ => None,
        });
    let exif_idx = existing.unwrap_or_else(|| {
        let idx = tree.ifds.len();
        tree.ifds.push(TreeIfd::default());
        upsert(
            &mut tree.ifds[0].entries,
            TreeEntry {
                tag: 0x8769,
                ft: 4,
                count: 1,
                val: EntryVal::Children(vec![idx]),
            },
        );
        idx
    });
    upsert(&mut tree.ifds[0].entries, ascii_entry(0x0132, &dt));
    for (tag, text) in [
        (0x9003, dt.as_str()),
        (0x9004, dt.as_str()),
        (0x9010, off.as_str()),
        (0x9011, off.as_str()),
        (0x9012, off.as_str()),
        (0x9291, sub.as_str()),
    ] {
        upsert(&mut tree.ifds[exif_idx].entries, ascii_entry(tag, text));
    }
    tree.ifds[0].entries.sort_by_key(|e| e.tag);
    tree.ifds[exif_idx].entries.sort_by_key(|e| e.tag);
}

fn urat_entry(order: SampleByteOrder, tag: u16, vals: &[Urational]) -> TreeEntry {
    let mut raw = Vec::with_capacity(vals.len() * 8);
    for &Urational(num, den) in vals {
        raw.extend_from_slice(&order.u32_bytes(num));
        raw.extend_from_slice(&order.u32_bytes(den.max(1)));
    }
    TreeEntry {
        tag,
        ft: 5,
        count: u32::try_from(vals.len()).unwrap_or(u32::MAX),
        val: EntryVal::Raw(raw),
    }
}

fn gps_tree_entries(order: SampleByteOrder, gps: DngGps) -> Vec<TreeEntry> {
    let mut entries = vec![
        TreeEntry {
            tag: TAG_GPS_VERSION_ID,
            ft: 1,
            count: 4,
            val: EntryVal::Raw(EXIF_GPS_VERSION_ID.to_vec()),
        },
        ascii_entry(TAG_GPS_LATITUDE_REF, gps.latitude_ref()),
        urat_entry(order, TAG_GPS_LATITUDE, &gps.latitude_dms()),
        ascii_entry(TAG_GPS_LONGITUDE_REF, gps.longitude_ref()),
        urat_entry(order, TAG_GPS_LONGITUDE, &gps.longitude_dms()),
    ];
    if let Some((alt_ref, alt_rat)) = gps.altitude_ref_and_rational() {
        entries.push(TreeEntry {
            tag: TAG_GPS_ALTITUDE_REF,
            ft: 1,
            count: 1,
            val: EntryVal::Raw(vec![alt_ref]),
        });
        entries.push(urat_entry(order, TAG_GPS_ALTITUDE, &[alt_rat]));
    }
    if let Some((hms, date_stamp)) = gps.utc_time_and_date_stamp() {
        entries.push(urat_entry(order, TAG_GPS_TIMESTAMP, &hms));
        entries.push(ascii_entry(TAG_GPS_DATE_STAMP, &date_stamp));
    }
    entries.sort_by_key(|e| e.tag);
    entries
}

fn prune_unreachable_ifds(tree: &mut TiffTree) {
    let n = tree.ifds.len();
    let mut reachable = vec![false; n];
    let mut stack = vec![0_usize];
    while let Some(idx) = stack.pop() {
        if idx >= n || reachable[idx] {
            continue;
        }
        reachable[idx] = true;
        if let Some(next) = tree.ifds[idx].next {
            stack.push(next);
        }
        for e in &tree.ifds[idx].entries {
            if let EntryVal::Children(ref kids) = e.val {
                stack.extend(kids.iter().copied());
            }
        }
    }
    if reachable.iter().all(|&r| r) {
        return;
    }
    let mut remap = vec![0_usize; n];
    let mut next_idx = 0_usize;
    for (old, &keep) in reachable.iter().enumerate() {
        if keep {
            remap[old] = next_idx;
            next_idx += 1;
        }
    }
    let old_ifds = std::mem::take(&mut tree.ifds);
    tree.ifds = old_ifds
        .into_iter()
        .enumerate()
        .filter(|(i, _)| reachable[*i])
        .map(|(_, mut ifd)| {
            ifd.next = ifd.next.map(|n_idx| remap[n_idx]);
            for e in &mut ifd.entries {
                if let EntryVal::Children(ref mut kids) = e.val {
                    for k in kids.iter_mut() {
                        *k = remap[*k];
                    }
                }
            }
            ifd
        })
        .collect();
}

/// Writes, replaces, or removes the IFD0 `GPSInfoIFD` (`0x8825`) subtree on `tree`.
/// Returns `true` if `tree` was modified.
fn stamp_gps(tree: &mut TiffTree, gps: Option<DngGps>) -> bool {
    let existing = tree.ifds[0]
        .entries
        .iter()
        .find(|e| e.tag == TAG_GPS_IFD_POINTER)
        .and_then(|e| match &e.val {
            EntryVal::Children(k) => k.first().copied(),
            _ => None,
        });
    let Some(coords) = gps.filter(|g| g.is_valid()) else {
        if existing.is_none()
            && !tree.ifds[0]
                .entries
                .iter()
                .any(|e| e.tag == TAG_GPS_IFD_POINTER)
        {
            return false;
        }
        tree.ifds[0]
            .entries
            .retain(|e| e.tag != TAG_GPS_IFD_POINTER);
        prune_unreachable_ifds(tree);
        return true;
    };
    let new_entries = gps_tree_entries(tree.order, coords);
    if let Some(gps_idx) = existing {
        let identical = tree.ifds[gps_idx].entries.len() == new_entries.len()
            && tree.ifds[gps_idx]
                .entries
                .iter()
                .zip(&new_entries)
                .all(|(a, b)| {
                    a.tag == b.tag
                        && a.ft == b.ft
                        && a.count == b.count
                        && matches!((&a.val, &b.val), (EntryVal::Raw(ra), EntryVal::Raw(rb)) if ra == rb)
                });
        if identical {
            return false;
        }
        tree.ifds[gps_idx].entries = new_entries;
        return true;
    }
    let idx = tree.ifds.len();
    tree.ifds.push(TreeIfd {
        entries: new_entries,
        blocks: Vec::new(),
        next: None,
    });
    upsert(
        &mut tree.ifds[0].entries,
        TreeEntry {
            tag: TAG_GPS_IFD_POINTER,
            ft: 4,
            count: 1,
            val: EntryVal::Children(vec![idx]),
        },
    );
    tree.ifds[0].entries.sort_by_key(|e| e.tag);
    true
}

fn recompress_ifd(tree: &mut TiffTree, idx: usize) -> Result<(), DngError> {
    let unsup = |m: &str| DngError::new(DngErrorKind::UnsupportedFormat, m.to_owned());
    let req = |tag: u16| {
        first_uint(tree, &tree.ifds[idx].entries, tag)?.ok_or_else(|| unsup("missing CFA tag"))
    };
    let size = DngSize {
        width: req(0x0100)?,
        height: req(0x0101)?,
    };
    let sample_format = first_uint(tree, &tree.ifds[idx].entries, TAG_SAMPLE_FORMAT)?.unwrap_or(1);
    if sample_format != 1 {
        return Err(unsup(
            "non-integer SampleFormat (e.g. IEEE float SampleFormat=3) cannot use Predictor=2",
        ));
    }
    let Ok(bps @ (SAMPLE_BITS_8 | SAMPLE_BITS_16)) = u16::try_from(req(0x0102)?) else {
        return Err(unsup("unsupported CFA BitsPerSample"));
    };
    let spp = first_uint(tree, &tree.ifds[idx].entries, 0x0115)?.unwrap_or(1);
    let planar = first_uint(tree, &tree.ifds[idx].entries, 0x011C)?.unwrap_or(1);
    let striped = tree.ifds[idx].entries.iter().any(|e| e.tag == 0x0111);
    if spp != 1 || planar != 1 || size.is_empty() || !striped {
        return Err(unsup("unsupported or tiled CFA layout"));
    }
    let bps_bytes = usize::from(bps / 8);
    let expected = usize::try_from(size.pixel_count())
        .ok()
        .and_then(|p| p.checked_mul(bps_bytes))
        .ok_or_else(|| unsup("CFA mosaic overflow"))?;
    let mosaic = tree.ifds[idx].blocks.concat();
    if mosaic.len() < expected {
        return Err(DngError::new(
            DngErrorKind::Decode,
            "uncompressed CFA strips shorter than dimensions",
        ));
    }
    let rps = optimal_cfa_rows_per_strip(
        size.width,
        size.height,
        u32::try_from(bps_bytes).unwrap_or(2),
    );
    let strips = compress_cfa_strips_deflate(&mosaic[..expected], size, bps, rps, tree.order)?;
    let order = tree.order;
    let ifd = &mut tree.ifds[idx];
    for rep in [
        TreeEntry {
            tag: 0x0103,
            ft: 3,
            count: 1,
            val: EntryVal::Raw(order.u16_bytes(8).to_vec()),
        },
        TreeEntry {
            tag: 0x013D,
            ft: 3,
            count: 1,
            val: EntryVal::Raw(order.u16_bytes(2).to_vec()),
        },
        TreeEntry {
            tag: 0x0116,
            ft: 4,
            count: 1,
            val: EntryVal::Raw(order.u32_bytes(rps).to_vec()),
        },
    ] {
        upsert(&mut ifd.entries, rep);
    }
    for e in ifd
        .entries
        .iter_mut()
        .filter(|e| matches!(e.tag, DNG_VERSION_TAG | DNG_BACKWARD_VERSION_TAG))
    {
        if let EntryVal::Raw(ref mut b) = e.val
            && b.as_slice() < DNG_VERSION_1_4.as_slice()
        {
            *b = DNG_VERSION_1_4.to_vec();
        }
    }
    ifd.entries.sort_by_key(|e| e.tag);
    ifd.blocks = strips;
    Ok(())
}

/// Losslessly recompresses an uncompressed (`Compression = 1`) Bayer CFA DNG into DNG 1.4
/// Deflate (`Compression = 8`) + `Predictor = 2`, returning `Cow::Borrowed` when already compressed.
///
/// # Errors
///
/// See [`finalize_archival_dng_bytes`].
pub fn compress_dng_archival_lossless_bytes(
    bytes: &[u8],
) -> Result<ArchivalDngBytes<'_>, DngError> {
    finalize_archival_dng_bytes(bytes, None)
}

/// Losslessly recompresses an uncompressed Bayer CFA DNG and optionally (re)stamps `capture_time`
/// when it differs from the embedded EXIF timestamp.
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] on malformed TIFF/strips or [`DngErrorKind::Encode`] on Deflate error.
pub fn finalize_archival_dng_bytes(
    bytes: &[u8],
    capture_time: Option<DngTimestamp>,
) -> Result<ArchivalDngBytes<'_>, DngError> {
    finalize_archival_dng_bytes_with_gps(bytes, capture_time, None)
}

/// Losslessly recompresses an uncompressed Bayer CFA DNG and optionally (re)stamps `capture_time`
/// and/or `gps` (`GPSInfoIFD` `0x8825`) in a single TIFF IFD-tree pass.
///
/// Passing `gps: None` leaves any existing GPS `SubIFD` untouched; use [`stamp_dng_gps_bytes`]
/// with `None` to explicitly strip `0x8825`.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] for invalid GPS coordinates, [`DngErrorKind::Decode`]
/// on malformed TIFF/strips, or [`DngErrorKind::Encode`] on Deflate error.
pub fn finalize_archival_dng_bytes_with_gps(
    bytes: &[u8],
    capture_time: Option<DngTimestamp>,
    gps: Option<DngGps>,
) -> Result<ArchivalDngBytes<'_>, DngError> {
    if let Some(coords) = gps
        && !coords.is_valid()
    {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "invalid DNG GPS coordinates",
        ));
    }
    let untouched = |outcome| {
        Ok(ArchivalDngBytes {
            bytes: Cow::Borrowed(bytes),
            outcome,
            capture_time_stamped: false,
        })
    };
    let mut tree = match TiffTree::parse(bytes) {
        Ok(t) => t,
        Err(e) if e.kind == DngErrorKind::UnsupportedFormat => {
            return untouched(ArchivalDngOutcome::NotApplicable);
        }
        Err(e) => return Err(e),
    };
    let mut primary = None;
    for (i, ifd) in tree.ifds.iter().enumerate() {
        if first_uint(&tree, &ifd.entries, 0x00FE)?.unwrap_or(0) == 0
            && first_uint(&tree, &ifd.entries, 0x0106)? == Some(32_803)
        {
            primary = Some(i);
            break;
        }
    }
    let Some(idx) = primary else {
        return untouched(ArchivalDngOutcome::NotApplicable);
    };
    let sample_format = first_uint(&tree, &tree.ifds[idx].entries, TAG_SAMPLE_FORMAT)?.unwrap_or(1);
    let comp = first_uint(&tree, &tree.ifds[idx].entries, 0x0103)?.unwrap_or(1);
    let outcome = if sample_format == 1 {
        match comp {
            1 => match recompress_ifd(&mut tree, idx) {
                Ok(()) => ArchivalDngOutcome::Compressed,
                Err(e) if e.kind == DngErrorKind::UnsupportedFormat => {
                    return untouched(ArchivalDngOutcome::NotApplicable);
                }
                Err(e) => return Err(e),
            },
            7 | 8 | 32_946 | 50_000 | 52_546 => ArchivalDngOutcome::AlreadyCompressed,
            _ => ArchivalDngOutcome::NotApplicable,
        }
    } else {
        ArchivalDngOutcome::NotApplicable
    };
    let existing_ts = img_meta::inspect_exif(bytes)
        .timestamp
        .map(|t| DngTimestamp::new(t.unix_epoch_ms, t.utc_offset_minutes));
    let stamp = capture_time.filter(|&t| existing_ts != Some(t));
    if let Some(t) = stamp {
        stamp_timestamp(&mut tree, t);
    }
    let gps_changed = gps.is_some_and(|coords| stamp_gps(&mut tree, Some(coords)));
    if outcome != ArchivalDngOutcome::Compressed && stamp.is_none() && !gps_changed {
        return untouched(outcome);
    }
    Ok(ArchivalDngBytes {
        bytes: Cow::Owned(tree.serialize()?),
        outcome,
        capture_time_stamped: stamp.is_some(),
    })
}

/// Losslessly writes, replaces, or removes the IFD0 `GPSInfoIFD` (`0x8825`) subtree and
/// optionally stamps `DateTime` / `DateTimeOriginal` / `DateTimeDigitized` / `OffsetTime*` /
/// `SubSecTimeOriginal` in a single TIFF IFD-tree pass without re-encoding Bayer strips.
///
/// - `gps = None` removes `0x8825`; `Some` writes or replaces it.
/// - `capture_time = Some(ts)` stamps EXIF timestamp tags when different from the existing EXIF
///   timestamp; `None` leaves existing timestamp tags untouched.
///
/// Returns `Cow::Borrowed(bytes)` when the DNG already matches both `gps` and `capture_time`.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] for invalid GPS coordinates,
/// [`DngErrorKind::UnsupportedFormat`] if the DNG carries unrelocatable `MakerNotes`, or
/// [`DngErrorKind::Decode`]/[`DngErrorKind::Encode`] on malformed TIFF data.
pub fn stamp_dng_gps_and_timestamp_bytes(
    bytes: &[u8],
    gps: Option<DngGps>,
    capture_time: Option<DngTimestamp>,
) -> Result<Cow<'_, [u8]>, DngError> {
    if let Some(coords) = gps
        && !coords.is_valid()
    {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "invalid DNG GPS coordinates",
        ));
    }
    let mut tree = TiffTree::parse(bytes)?;
    let existing_ts = img_meta::inspect_exif(bytes)
        .timestamp
        .map(|t| DngTimestamp::new(t.unix_epoch_ms, t.utc_offset_minutes));
    let ts_to_stamp = capture_time.filter(|&t| existing_ts != Some(t));
    if let Some(ts) = ts_to_stamp {
        stamp_timestamp(&mut tree, ts);
    }
    let gps_changed = stamp_gps(&mut tree, gps);
    if !gps_changed && ts_to_stamp.is_none() {
        return Ok(Cow::Borrowed(bytes));
    }
    Ok(Cow::Owned(tree.serialize()?))
}

/// Losslessly writes, replaces, or removes the IFD0 `GPSInfoIFD` (`0x8825`) subtree on a DNG
/// byte buffer without re-encoding image strips (`None` removes `0x8825`; `Some` writes/replaces).
///
/// Returns `Cow::Borrowed(bytes)` when the DNG already matches `gps`.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] for invalid GPS coordinates,
/// [`DngErrorKind::UnsupportedFormat`] if the DNG carries unrelocatable `MakerNotes`, or
/// [`DngErrorKind::Decode`]/[`DngErrorKind::Encode`] on malformed TIFF data.
pub fn stamp_dng_gps_bytes(bytes: &[u8], gps: Option<DngGps>) -> Result<Cow<'_, [u8]>, DngError> {
    stamp_dng_gps_and_timestamp_bytes(bytes, gps, None)
}

/// Atomically replaces `path` with `bytes` via a sibling temporary file, `sync_all`, and `rename`.
///
/// # Errors
///
/// Returns [`DngErrorKind::Io`] if writing, syncing, or renaming fails.
pub fn write_file_atomically(path: &Path, bytes: &[u8]) -> Result<(), DngError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("negative.dng");
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{name}.{}.{seq}.archival_tmp", std::process::id()));
    let res = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, path));
    if let Err(err) = res {
        if let Err(rm_err) = fs::remove_file(&tmp) {
            return Err(DngError::new(
                DngErrorKind::Io,
                format!(
                    "atomic replace '{}' failed: {err} (cleanup '{}': {rm_err})",
                    path.display(),
                    tmp.display()
                ),
            ));
        }
        return Err(DngError::new(
            DngErrorKind::Io,
            format!("atomic replace '{}' failed: {err}", path.display()),
        ));
    }
    Ok(())
}

/// Losslessly recompresses the DNG file at `path` in place via atomic replacement.
///
/// # Errors
///
/// Returns [`DngErrorKind::Io`] on filesystem errors and [`DngError`] on corrupt DNG data.
pub fn compress_dng_archival_lossless_file(path: &Path) -> Result<ArchivalDngReport, DngError> {
    let orig = fs::read(path).map_err(|e| {
        DngError::new(
            DngErrorKind::Io,
            format!("reading '{}' failed: {e}", path.display()),
        )
    })?;
    let archived = compress_dng_archival_lossless_bytes(&orig)?;
    let original_bytes = u64::try_from(orig.len()).unwrap_or(u64::MAX);
    let archived_bytes = u64::try_from(archived.bytes.len()).unwrap_or(u64::MAX);
    if let Cow::Owned(ref rewritten) = archived.bytes {
        write_file_atomically(path, rewritten)?;
    }
    Ok(ArchivalDngReport {
        outcome: archived.outcome,
        original_bytes,
        archived_bytes,
    })
}
