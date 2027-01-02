//! Original browser SVG coverage, shared verbatim by every rendering backend.
//! Regenerate with `node examples/web_demo/build_crosshair_icon.mjs`.

use crate::draw_list::RasterImage;

pub const MAX_ICON_SIZE: u32 = 96;
const ADD_MASKS: &[u8] = include_bytes!("crosshair_add.alpha");
const ALERT_MASKS: &[u8] = include_bytes!("alert_badge.alpha");

/// Decode one bounded mask. The engine retains only its current size, so steady frames
/// neither decode nor allocate. High-bit image keys are reserved for this built-in asset.
pub fn crosshair_icon(size: u32) -> RasterImage {
    decode(ADD_MASKS, 1 << 63, [255, 255, 255], size)
}

/// The alert badge glyph in `ink`. Each size and ink has its own image key.
pub fn alert_icon(size: u32, ink: [u8; 3]) -> RasterImage {
    let rgb = u64::from(u32::from_be_bytes([0, ink[0], ink[1], ink[2]]));
    decode(ALERT_MASKS, (3 << 62) | (rgb << 8), ink, size)
}

fn decode(masks: &[u8], key: u64, ink: [u8; 3], size: u32) -> RasterImage {
    let size = size.clamp(1, MAX_ICON_SIZE);
    let offset = |index: u32| {
        let start = index as usize * 4;
        u32::from_le_bytes(
            masks[start..start + 4]
                .try_into()
                .expect("built-in mask offset"),
        ) as usize
    };
    let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);
    let (runs, remainder) = masks[offset(size - 1)..offset(size)].as_chunks::<2>();
    assert!(remainder.is_empty(), "built-in mask runs");
    for run in runs {
        for _ in 0..run[0] {
            pixels.extend_from_slice(&[ink[0], ink[1], ink[2], run[1]]);
        }
    }
    assert_eq!(
        pixels.len(),
        size as usize * size as usize * 4,
        "built-in mask dimensions"
    );
    RasterImage {
        key: key | u64::from(size),
        width: size,
        height: size,
        pixels: pixels.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mask_decodes_to_its_declared_size() {
        for size in 1..=MAX_ICON_SIZE {
            let image = crosshair_icon(size);
            assert_eq!(image.pixels.len(), (size * size * 4) as usize);
            assert!(
                image
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] > 0)
            );
        }
        for size in 1..=MAX_ICON_SIZE {
            let image = alert_icon(size, [0, 0, 0]);
            assert_eq!(image.pixels.len(), (size * size * 4) as usize);
            assert_ne!(image.key, alert_icon(size, [255, 255, 255]).key);
            assert_ne!(image.key, crosshair_icon(size).key);
        }
        assert_eq!(crosshair_icon(0).width, 1);
        assert_eq!(crosshair_icon(u32::MAX).width, MAX_ICON_SIZE);
    }
}
