use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use parking_lot::{Mutex, RwLock};

use crate::frame::RgbaFrame;

/// Latest-frame mailbox for one video source.
///
/// Capture threads overwrite the slot; the compositor reads whichever complete
/// frame is newest. There is intentionally no queue: a slow encoder must not
/// make the preview drift further and further behind live action.
#[derive(Default)]
pub struct FrameSlot {
    frame: RwLock<Option<RgbaFrame>>,
    error: Mutex<Option<String>>,
    published: AtomicU64,
}

impl FrameSlot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn publish(&self, frame: RgbaFrame) {
        *self.frame.write() = Some(frame);
        self.published.fetch_add(1, Ordering::Relaxed);
        *self.error.lock() = None;
    }

    /// Total frames published by the capture worker since it started.
    pub fn published_count(&self) -> u64 {
        self.published.load(Ordering::Relaxed)
    }

    pub fn latest(&self) -> Option<RgbaFrame> {
        self.frame.read().clone()
    }

    pub fn has_frame(&self) -> bool {
        self.frame.read().is_some()
    }

    pub fn set_error(&self, message: impl Into<String>) {
        *self.error.lock() = Some(message.into());
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().clone()
    }

    pub fn clear(&self) {
        *self.frame.write() = None;
        *self.error.lock() = None;
    }
}

/// Bounded microphone ring buffer. Audio is stored as mono `f32` at the
/// device's native rate; the engine pulls an exact sample count per video
/// frame and pads with silence when the device is late.
pub struct AudioSlot {
    inner: Mutex<AudioRing>,
    sample_rate: AtomicU32,
    error: Mutex<Option<String>>,
}

struct AudioRing {
    samples: VecDeque<f32>,
    capacity: usize,
}

impl Default for AudioSlot {
    fn default() -> Self {
        Self::new(48_000)
    }
}

impl AudioSlot {
    pub fn new(sample_rate: u32) -> Self {
        let rate = if sample_rate == 0 {
            48_000
        } else {
            sample_rate
        };
        Self {
            inner: Mutex::new(AudioRing {
                samples: VecDeque::with_capacity(rate as usize),
                capacity: rate as usize * 2,
            }),
            sample_rate: AtomicU32::new(rate),
            error: Mutex::new(None),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate.load(Ordering::Relaxed)
    }

    pub fn set_sample_rate(&self, rate: u32) {
        if rate > 0 {
            let changed = self.sample_rate.swap(rate, Ordering::Relaxed) != rate;
            if changed {
                let mut inner = self.inner.lock();
                inner.capacity = rate as usize * 2;
            }
        }
    }

    /// Called from the audio callback. Must stay allocation-light.
    pub fn push(&self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let mut inner = self.inner.lock();
        for &sample in samples {
            let sample = if sample.is_finite() { sample } else { 0.0 };
            if inner.samples.len() >= inner.capacity {
                inner.samples.pop_front();
            }
            inner.samples.push_back(sample);
        }
        *self.error.lock() = None;
    }

    /// Pull exactly `count` samples. Missing input becomes silence.
    /// Returns the chunk plus a smoothed normalized level in `0.0..=1.0`.
    pub fn pull(&self, count: usize) -> (Vec<f32>, f32) {
        let mut inner = self.inner.lock();
        let mut out = Vec::with_capacity(count);
        let mut sum_sq = 0.0f32;
        let mut real = 0usize;
        for _ in 0..count {
            match inner.samples.pop_front() {
                Some(sample) => {
                    sum_sq += sample * sample;
                    real += 1;
                    out.push(sample);
                }
                None => out.push(0.0),
            }
        }
        if real == 0 {
            return (out, 0.0);
        }
        let rms = (sum_sq / real as f32).sqrt();
        let level = (rms * 4.0).clamp(0.0, 1.0);
        (out, level)
    }

    pub fn reset(&self) {
        let mut inner = self.inner.lock();
        inner.samples.clear();
    }

    pub fn buffered(&self) -> usize {
        self.inner.lock().samples.len()
    }

    pub fn set_error(&self, message: impl Into<String>) {
        *self.error.lock() = Some(message.into());
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_slot_keeps_only_the_latest_frame() {
        let slot = FrameSlot::new();
        assert!(slot.latest().is_none());
        slot.publish(RgbaFrame::new(1, 1, vec![1, 2, 3, 255]));
        slot.publish(RgbaFrame::new(1, 1, vec![9, 8, 7, 255]));
        assert_eq!(slot.latest().unwrap().pixels(), &[9, 8, 7, 255]);
    }

    #[test]
    fn audio_pull_pads_missing_samples_with_silence() {
        let slot = AudioSlot::new(48_000);
        slot.push(&[0.5, -0.5]);
        let (chunk, level) = slot.pull(4);
        assert_eq!(chunk, vec![0.5, -0.5, 0.0, 0.0]);
        assert!(level > 0.0);
        let (silence, level) = slot.pull(4);
        assert_eq!(silence, vec![0.0; 4]);
        assert_eq!(level, 0.0);
    }

    #[test]
    fn audio_ring_drops_oldest_samples_when_over_capacity() {
        let slot = AudioSlot::new(10);
        slot.push(&[1.0; 25]);
        assert_eq!(slot.buffered(), 20);
    }
}
