use std::sync::Arc;

/// Packed, top-down RGBA8 frame. Cloning is cheap because the pixel buffer is
/// shared; capture threads publish complete frames and never mutate old ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub data: Arc<Vec<u8>>,
}

impl RgbaFrame {
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), width as usize * height as usize * 4);
        Self {
            width,
            height,
            data: Arc::new(data),
        }
    }

    /// Convert the BGRA frames produced by `scap` into RGBA, forcing alpha to
    /// opaque because screen captures should never punch holes in the stage.
    pub fn from_bgra(width: u32, height: u32, bgra: Vec<u8>) -> Self {
        let expected = width as usize * height as usize * 4;
        let mut data = bgra;
        if data.len() < expected {
            data.resize(expected, 0);
        } else {
            data.truncate(expected);
        }
        for px in data.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255;
        }
        Self::new(width, height, data)
    }

    pub fn pixels(&self) -> &[u8] {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_conversion_swaps_red_and_blue_and_sets_opaque_alpha() {
        let frame = RgbaFrame::from_bgra(1, 1, vec![10, 20, 30, 0]);
        assert_eq!(frame.pixels(), &[30, 20, 10, 255]);
    }
}
