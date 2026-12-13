//! Exact-length mono four-part assembly. No inference, file writes or publication.
use crate::{Result, stem_window::MAX_FRAMES};

pub const OVERLAP: usize = 22_050;
/// Same sample bound as the optional section frontend (32768 hops at 441 samples).
pub const MAX_SAMPLES: usize = 32_768 * 441;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    start: usize,
    frames: usize,
    last: bool,
}
impl Window {
    pub fn start(self) -> usize {
        self.start
    }
    pub fn frames(self) -> usize {
        self.frames
    }
}

/// Retains only the pending half-second tail, never a complete song.
pub struct Assembly {
    total: usize,
    emitted: usize,
    next: Option<Window>,
    tail: Option<[Vec<f32>; 4]>,
}
pub struct Block {
    pub start: usize,
    /// Mono bass/drums/other/vocals, in feature order.
    pub parts: [Vec<f32>; 4],
}
impl Assembly {
    pub fn new(total: usize) -> Result<Self> {
        if !(1..=MAX_SAMPLES).contains(&total) {
            return Err("Section audio is empty or exceeds the complete-song sample bound".into());
        }
        Ok(Self {
            total,
            emitted: 0,
            next: Some(Window {
                start: 0,
                frames: total.min(MAX_FRAMES),
                last: total <= MAX_FRAMES,
            }),
            tail: None,
        })
    }
    pub fn next_window(&self) -> Option<Window> {
        self.next
    }
    /// Validate before changing state. Rejected or out-of-order windows emit nothing.
    pub fn accept(&mut self, window: Window, mut parts: [Vec<f32>; 4]) -> Result<Block> {
        if self.next != Some(window)
            || parts.iter().any(|part| {
                part.len() != window.frames || part.iter().any(|sample| !sample.is_finite())
            })
        {
            return Err("Separated section window identity, shape or finite samples differ".into());
        }
        if let Some(tail) = &self.tail {
            for (current, previous) in parts.iter_mut().zip(tail) {
                for i in 0..OVERLAP {
                    let fraction = i as f64 / (OVERLAP - 1) as f64;
                    current[i] = (f64::from(previous[i]) * (1. - fraction)
                        + f64::from(current[i]) * fraction) as f32;
                }
            }
        }
        let frames = if window.last {
            window.frames
        } else {
            window.frames - OVERLAP
        };
        self.tail = if window.last {
            None
        } else {
            Some(std::array::from_fn(|i| parts[i].split_off(frames)))
        };
        let start = self.emitted;
        self.emitted += frames;
        self.next = if window.last {
            None
        } else {
            let start = window.start + frames;
            let remaining = self.total - start;
            Some(Window {
                start,
                frames: remaining.min(MAX_FRAMES),
                last: remaining <= MAX_FRAMES,
            })
        };
        Ok(Block { start, parts })
    }
    /// Call only after all returned blocks have been written successfully.
    pub fn finish(self) -> Result<usize> {
        if self.next.is_some() || self.tail.is_some() || self.emitted != self.total {
            return Err("Section audio ended before every source sample was assembled".into());
        }
        Ok(self.emitted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn signal(window: Window) -> [Vec<f32>; 4] {
        std::array::from_fn(|part| {
            (window.start..window.start + window.frames)
                .map(|i| ((i % 997) as f32 - 400.) * (part + 1) as f32 / 4096.)
                .collect()
        })
    }
    #[test]
    fn complete_source_survives_exact_and_partial_window_boundaries() {
        for total in [
            1,
            OVERLAP,
            MAX_FRAMES - 1,
            MAX_FRAMES,
            MAX_FRAMES + 1,
            2 * MAX_FRAMES - OVERLAP,
            2 * MAX_FRAMES - OVERLAP + 1,
            MAX_SAMPLES,
        ] {
            let mut assembly = Assembly::new(total).unwrap();
            let mut emitted = 0;
            while let Some(window) = assembly.next_window() {
                let block = assembly.accept(window, signal(window)).unwrap();
                assert_eq!(block.start, emitted);
                let expected = signal(Window {
                    start: emitted,
                    frames: block.parts[0].len(),
                    last: true,
                });
                for (actual, expected) in block.parts.iter().zip(expected) {
                    assert_eq!(*actual, expected);
                }
                emitted += block.parts[0].len();
            }
            assert_eq!(emitted, total);
            assert_eq!(assembly.finish().unwrap(), total);
        }
    }
    #[test]
    fn overlap_uses_both_window_endpoints_without_double_counting() {
        let mut assembly = Assembly::new(MAX_FRAMES + 1).unwrap();
        let first = assembly.next_window().unwrap();
        let old = assembly
            .accept(first, std::array::from_fn(|_| vec![1.; first.frames]))
            .unwrap();
        assert_eq!(old.parts[0].len(), MAX_FRAMES - OVERLAP);
        let second = assembly.next_window().unwrap();
        let new = assembly
            .accept(second, std::array::from_fn(|_| vec![3.; second.frames]))
            .unwrap();
        assert_eq!(new.parts[0][0], 1.);
        assert_eq!(new.parts[0][OVERLAP - 1], 3.);
        assert_eq!(new.parts[0][OVERLAP], 3.);
        assert!((new.parts[0][OVERLAP / 2] - 2.).abs() < 0.001);
        assert_eq!(assembly.finish().unwrap(), MAX_FRAMES + 1);
    }
    #[test]
    fn rejected_windows_preserve_pending_tail_and_position() {
        let mut assembly = Assembly::new(MAX_FRAMES + 1).unwrap();
        let first = assembly.next_window().unwrap();
        assembly.accept(first, signal(first)).unwrap();
        let second = assembly.next_window().unwrap();
        assert!(assembly.accept(first, signal(first)).is_err());
        let mut malformed = signal(second);
        malformed[2][0] = f32::NAN;
        assert!(assembly.accept(second, malformed).is_err());
        let mut malformed = signal(second);
        malformed[1].pop();
        assert!(assembly.accept(second, malformed).is_err());
        assert_eq!(assembly.next_window(), Some(second));
        let block = assembly.accept(second, signal(second)).unwrap();
        assert_eq!(block.parts, signal(second));
        assert_eq!(assembly.finish().unwrap(), MAX_FRAMES + 1);
    }
    #[test]
    fn empty_oversized_incomplete_and_extra_audio_are_rejected() {
        assert!(Assembly::new(0).is_err());
        assert!(Assembly::new(MAX_SAMPLES + 1).is_err());
        assert!(Assembly::new(1).unwrap().finish().is_err());
        let mut assembly = Assembly::new(1).unwrap();
        let window = assembly.next_window().unwrap();
        assembly.accept(window, signal(window)).unwrap();
        assert!(assembly.accept(window, signal(window)).is_err());
    }
}
