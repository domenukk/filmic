use filmic_engine::{pipeline::formats::OutputFormat, recipe::FilmRecipe};

/// Safety limit: 1 GiB. Allocations beyond this risk SIGABRT from the OS
/// allocator, which `catch_unwind` cannot intercept.
const MAX_ALLOC: u64 = 1_073_741_824;

/// Returns `true` when `width × height × bytes_per_pixel` would overflow
/// `usize` arithmetic — the function under test *must* reject these with `Err`
/// because its internal checked arithmetic will also overflow.
fn overflows_usize(width: u32, height: u32, bytes_per_pixel: usize) -> bool {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(bytes_per_pixel))
        .is_none()
}

/// Returns `true` when the allocation fits in pointer arithmetic but exceeds
/// [`MAX_ALLOC`]. These sizes are dangerous: `catch_unwind` cannot intercept
/// the SIGABRT that the allocator may raise. Functions under test may or may
/// not validate against such sizes, so we must not call them at all.
fn exceeds_safe_alloc(width: u32, height: u32, bytes_per_pixel: u64) -> bool {
    let total = (width as u64)
        .checked_mul(height as u64)
        .and_then(|pixels| pixels.checked_mul(bytes_per_pixel));
    matches!(total, Some(t) if t > MAX_ALLOC)
}

// ---------------------------------------------------------------------------
// The three stress tests exercise every combination of extreme dimensions.
//
// Each (width, height) pair falls into one of three buckets:
//
//   1. **usize overflow** — the function's own checked arithmetic rejects it
//      before any allocation. We assert `Err`.
//
//   2. **Exceeds safe limit** — fits in usize on 64-bit, but the resulting
//      allocation would exceed 1 GiB. Functions validate against this cap
//      and return `Err`. We assert `Err` (no `catch_unwind` needed since
//      no allocation attempt is made).
//
//   3. **Safe** — allocation is within 1 GiB. We call the function under
//      `catch_unwind` and accept any Ok/Err result (no panics allowed).
// ---------------------------------------------------------------------------

#[test]
fn generator_overflow_stress() {
    let recipe = FilmRecipe::default();
    let sizes = [
        0,
        1,
        2,
        0xFFFF,
        0x10000,
        0x7FFFFFFF,
        0x80000000,
        0xFFFFFFFD,
        0xFFFFFFFE,
        u32::MAX,
    ];

    for &width in sizes.iter() {
        for &height in sizes.iter() {
            // process_external_raw_bytes checks file_bytes.len() < w*h, which
            // catches most large-dimension cases. But the buffer length check
            // uses u64 arithmetic, so it does not itself allocate.
            // The minimum per-pixel cost in the processing pipeline is 1 byte.
            if overflows_usize(width, height, 1) {
                // The function's early validation or internal arithmetic
                // rejects this — verify it returns Err.
                let result = filmic_engine::process_external_raw_bytes(
                    vec![0; 4],
                    recipe.clone(),
                    width,
                    height,
                    95,
                    OutputFormat::Jpeg,
                );
                assert!(
                    result.is_err(),
                    "Expected Err for overflowing dimensions w={width} h={height}, got Ok",
                );
            } else if exceeds_safe_alloc(width, height, 1) {
                // This function has a buffer-length check (`file_bytes.len()
                // < pixel_count`) that rejects these before allocating, but we
                // still verify the rejection explicitly.
                let result = filmic_engine::process_external_raw_bytes(
                    vec![0; 4],
                    recipe.clone(),
                    width,
                    height,
                    95,
                    OutputFormat::Jpeg,
                );
                assert!(
                    result.is_err(),
                    "Expected Err for oversized dimensions w={width} h={height}, got Ok",
                );
            } else {
                // Allocation is feasible — use catch_unwind as belt-and-suspenders.
                std::panic::catch_unwind(|| {
                    drop(filmic_engine::process_external_raw_bytes(
                        vec![0; 4],
                        recipe.clone(),
                        width,
                        height,
                        95,
                        OutputFormat::Jpeg,
                    ));
                })
                .unwrap_or_else(|err| panic!("Panicked on w={width} h={height}: {err:?}"));
            }
        }
    }
}

#[test]
fn generator_try_new_rgb_stress() {
    let sizes = [
        0,
        1,
        2,
        0xFFFF,
        0x10000,
        0x7FFFFFFF,
        0x80000000,
        0xFFFFFFFD,
        0xFFFFFFFE,
        u32::MAX,
    ];
    for &width in sizes.iter() {
        for &height in sizes.iter() {
            // try_new_rgb allocates width*height*3 bytes via vec![].
            if overflows_usize(width, height, 3) {
                // Internal checked_mul on usize overflows → must be Err.
                let result = filmic_engine::pipeline::RgbBuffer::try_new_rgb(width, height);
                assert!(
                    result.is_err(),
                    "Expected Err for overflowing RGB w={width} h={height}, got Ok",
                );
            } else if exceeds_safe_alloc(width, height, 3) {
                // Fits in usize but exceeds the 1 GiB safety cap that
                // try_new_rgb now enforces — must be Err.
                let result = filmic_engine::pipeline::RgbBuffer::try_new_rgb(width, height);
                assert!(
                    result.is_err(),
                    "Expected Err for oversized RGB w={width} h={height}, got Ok",
                );
            } else {
                std::panic::catch_unwind(|| {
                    drop(filmic_engine::pipeline::RgbBuffer::try_new_rgb(
                        width, height,
                    ));
                })
                .unwrap_or_else(|err| {
                    panic!("try_new_rgb panicked on w={width} h={height}: {err:?}")
                });
            }
        }
    }
}

#[test]
fn generator_export_dng_stress() {
    let sizes = [0, 1, 2, 0xFFFF, 0x10000, u32::MAX];
    for &width in sizes.iter() {
        for &height in sizes.iter() {
            // DNG export ultimately allocates based on width*height.
            if overflows_usize(width, height, 1) {
                let result = filmic_engine::export_dng(vec![0; 4], width, height);
                assert!(
                    result.is_err(),
                    "Expected Err for overflowing DNG w={width} h={height}, got Ok",
                );
            } else if exceeds_safe_alloc(width, height, 1) {
                // export_dng validates raw_data.len() against width*height
                // before allocating, so it should reject with Err.
                let result = filmic_engine::export_dng(vec![0; 4], width, height);
                assert!(
                    result.is_err(),
                    "Expected Err for oversized DNG w={width} h={height}, got Ok",
                );
            } else {
                std::panic::catch_unwind(|| {
                    drop(filmic_engine::export_dng(vec![0; 4], width, height));
                })
                .unwrap_or_else(|err| {
                    panic!("export_dng panicked on w={width} h={height}: {err:?}")
                });
            }
        }
    }
}
