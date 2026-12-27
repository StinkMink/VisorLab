//! Normalize a captured RGBA region into a fixed-size grayscale portrait.
//! Coordinates are normalized to the full frame, matching the region editor.
pub const PORTRAIT_WIDTH: usize = 32;
pub const PORTRAIT_HEIGHT: usize = 32;

/// Sample pixel centers with nearest-neighbor scaling. Invalid frames and
/// regions return None rather than panicking or reading outside the buffer.
pub fn crop_gray(rgba: &[u8], width: usize, height: usize, rect: [f32; 4]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgba.len() != width.checked_mul(height)?.checked_mul(4)? {
        return None;
    }
    let [left, top, right, bottom] = rect;
    if !rect.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)
        || right <= left || bottom <= top {
        return None;
    }
    let mut out = Vec::with_capacity(PORTRAIT_WIDTH * PORTRAIT_HEIGHT);
    for y in 0..PORTRAIT_HEIGHT {
        let fy = top as f64 + (bottom - top) as f64 * (y as f64 + 0.5) / PORTRAIT_HEIGHT as f64;
        let sy = ((fy * height as f64) as usize).min(height - 1);
        for x in 0..PORTRAIT_WIDTH {
            let fx = left as f64 + (right - left) as f64 * (x as f64 + 0.5) / PORTRAIT_WIDTH as f64;
            let sx = ((fx * width as f64) as usize).min(width - 1);
            let i = (sy * width + sx) * 4;
            // Integer luminance approximation, with rounding.
            let luma = (77u32 * rgba[i] as u32 + 150u32 * rgba[i+1] as u32
                + 29u32 * rgba[i+2] as u32 + 128) >> 8;
            out.push(luma as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_input() {
        assert!(crop_gray(&[], 0, 0, [0.,0.,1.,1.]).is_none());
        assert!(crop_gray(&[0; 4], 1, 1, [0.,0.,0.,1.]).is_none());
        assert!(crop_gray(&[0; 4], 1, 1, [0.,0.,f32::NAN,1.]).is_none());
        assert!(crop_gray(&[0; 3], 1, 1, [0.,0.,1.,1.]).is_none());
    }
    #[test]
    fn crops_and_resizes() {
        let frame = [0,0,0,255, 255,255,255,255];
        let crop = crop_gray(&frame, 2, 1, [0.5,0.,1.,1.]).unwrap();
        assert_eq!(crop.len(), PORTRAIT_WIDTH * PORTRAIT_HEIGHT);
        assert!(crop.iter().all(|&p| p == 255));
    }
    #[test]
    fn rgba_channel_order() {
        let crop = crop_gray(&[255,0,0,255], 1, 1, [0.,0.,1.,1.]).unwrap();
        assert!(crop.iter().all(|&p| p == 77));
    }
}
