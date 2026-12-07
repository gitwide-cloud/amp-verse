//! Bounded whole-piece split/keep-first merge proof for pinned MIT Beat This.
//! CPJKU/beat_this b95c8ab, inference.py; see licenses/beat-this/LICENSE.
use std::ops::Range;
pub(super) const MAX_PROOF_FRAMES: usize = 30_000;
const CHUNK: usize = 1500;
const BORDER: usize = 6;
const BINS: usize = 128;
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Chunk {
    pub start: i64,
    pub source: Range<usize>,
    pub padding: [usize; 2],
    pub frames: usize,
    pub destination: Range<usize>,
}
pub(super) struct Plan {
    frames: usize,
    chunks: Vec<Chunk>,
}
impl Plan {
    pub fn new(frames: usize) -> Result<Self, &'static str> {
        if frames == 0 || frames > MAX_PROOF_FRAMES {
            return Err("Whole-piece proof requires 1–30000 frames");
        }
        let count = frames.div_ceil(CHUNK - 2 * BORDER);
        let mut chunks = Vec::with_capacity(count);
        for index in 0..count {
            let mut start = (index * (CHUNK - 2 * BORDER)) as i64 - BORDER as i64;
            if frames > CHUNK - 2 * BORDER && index + 1 == count {
                start = frames as i64 - (CHUNK - BORDER) as i64;
            }
            let source = start.max(0) as usize..(start + CHUNK as i64).min(frames as i64) as usize;
            let padding = [
                (-start).max(0) as usize,
                (start + CHUNK as i64 - frames as i64).clamp(0, BORDER as i64) as usize,
            ];
            let chunk_frames = source.len() + padding.iter().sum::<usize>();
            let destination = (start + BORDER as i64) as usize
                ..(start + (CHUNK - BORDER) as i64).min(frames as i64) as usize;
            if chunk_frames > CHUNK
                || chunk_frames <= 2 * BORDER
                || destination.len() != chunk_frames - 2 * BORDER
            {
                return Err("Invalid bounded chunk geometry");
            }
            chunks.push(Chunk {
                start,
                source,
                padding,
                frames: chunk_frames,
                destination,
            });
        }
        Ok(Self { frames, chunks })
    }
    pub fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }
    pub fn input(&self, spectrogram: &[f32], index: usize) -> Result<Vec<f32>, &'static str> {
        if spectrogram.len() != self.frames * BINS || spectrogram.iter().any(|v| !v.is_finite()) {
            return Err("Whole-piece input must have finite 128-bin rows");
        }
        let chunk = self.chunks.get(index).ok_or("Chunk index outside plan")?;
        let mut input = vec![0.; chunk.frames * BINS];
        input[chunk.padding[0] * BINS..(chunk.padding[0] + chunk.source.len()) * BINS]
            .copy_from_slice(&spectrogram[chunk.source.start * BINS..chunk.source.end * BINS]);
        Ok(input)
    }
    pub fn merge(&self, heads: &[[Vec<f32>; 2]]) -> Result<[Vec<f32>; 2], &'static str> {
        if heads.len() != self.chunks.len()
            || heads.iter().zip(&self.chunks).any(|(h, c)| {
                h.iter()
                    .any(|v| v.len() != c.frames || v.iter().any(|x| !x.is_finite()))
            })
        {
            return Err("Chunk heads must match the plan and contain finite logits");
        }
        let mut merged = std::array::from_fn(|_| vec![-1000.; self.frames]);
        let mut covered = vec![false; self.frames];
        // Reverse overwrite is upstream keep_first: the earliest chunk wins.
        for (chunk, output) in self.chunks.iter().zip(heads).rev() {
            for head in 0..2 {
                merged[head][chunk.destination.clone()]
                    .copy_from_slice(&output[head][BORDER..chunk.frames - BORDER]);
            }
            covered[chunk.destination.clone()].fill(true);
        }
        if covered.iter().any(|v| !v) {
            return Err("Chunk plan left uncovered frames");
        }
        Ok(merged)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn heads(plan: &Plan) -> Vec<[Vec<f32>; 2]> {
        plan.chunks()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                std::array::from_fn(|h| {
                    let mut v = vec![(i * 10 + h + 1) as f32; c.frames];
                    v[..BORDER].fill(900_000.);
                    v[c.frames - BORDER..].fill(800_000.);
                    v
                })
            })
            .collect()
    }
    #[test]
    fn exact_thresholds_and_tail_starts() {
        for (frames, starts) in [
            (1, vec![-6]),
            (1488, vec![-6]),
            (1489, vec![-6, -5]),
            (1500, vec![-6, 6]),
            (2976, vec![-6, 1482]),
            (2977, vec![-6, 1482, 1483]),
        ] {
            let p = Plan::new(frames).unwrap();
            assert_eq!(
                p.chunks().iter().map(|c| c.start).collect::<Vec<_>>(),
                starts
            );
            assert_eq!(p.chunks().first().unwrap().destination.start, 0);
            assert_eq!(p.chunks().last().unwrap().destination.end, frames);
            for c in p.chunks() {
                assert_eq!(c.source.len() + c.padding.iter().sum::<usize>(), c.frames);
                assert_eq!(c.frames - 2 * BORDER, c.destination.len());
            }
        }
    }
    #[test]
    fn short_piece_is_not_padded_to_full_chunk() {
        let p = Plan::new(1).unwrap();
        assert_eq!(
            p.chunks()[0],
            Chunk {
                start: -6,
                source: 0..1,
                padding: [6, 6],
                frames: 13,
                destination: 0..1
            }
        );
    }
    #[test]
    fn tail_padding_is_asymmetric() {
        let p = Plan::new(1489).unwrap();
        assert_eq!(p.chunks()[0].padding, [6, 5]);
        assert_eq!(p.chunks()[1].padding, [5, 6]);
        assert_eq!(p.chunks()[1].destination, 1..1489);
    }
    #[test]
    fn input_rows_are_preserved_between_zero_borders() {
        let p = Plan::new(1489).unwrap();
        let spect: Vec<f32> = (1..=1489).flat_map(|x| [x as f32; BINS]).collect();
        for (i, c) in p.chunks().iter().enumerate() {
            let actual = p.input(&spect, i).unwrap();
            assert_eq!(actual.len(), c.frames * BINS);
            assert!(actual[..c.padding[0] * BINS].iter().all(|x| *x == 0.));
            assert_eq!(
                &actual[c.padding[0] * BINS..(c.padding[0] + c.source.len()) * BINS],
                &spect[c.source.start * BINS..c.source.end * BINS]
            );
            assert!(
                actual[(c.padding[0] + c.source.len()) * BINS..]
                    .iter()
                    .all(|x| *x == 0.)
            );
        }
    }
    #[test]
    fn earlier_chunk_wins_extreme_final_overlap() {
        let p = Plan::new(1489).unwrap();
        let merged = p.merge(&heads(&p)).unwrap();
        assert_eq!(&merged[0][..1488], &vec![1.; 1488]);
        assert_eq!(merged[0][1488], 11.);
        assert_eq!(&merged[1][..1488], &vec![2.; 1488]);
        assert_eq!(merged[1][1488], 12.);
    }
    #[test]
    fn three_chunk_tail_preserves_middle_winner() {
        let p = Plan::new(2977).unwrap();
        let m = p.merge(&heads(&p)).unwrap();
        assert_eq!(&m[0][..1488], &vec![1.; 1488]);
        assert_eq!(&m[0][1488..2976], &vec![11.; 1488]);
        assert_eq!(m[0][2976], 21.);
    }
    #[test]
    fn bounds_and_bad_shapes_are_errors() {
        for n in [0, MAX_PROOF_FRAMES + 1, usize::MAX] {
            assert!(Plan::new(n).is_err());
        }
        let p = Plan::new(1).unwrap();
        assert!(p.input(&[], 0).is_err());
        assert!(p.input(&[0.; BINS], 1).is_err());
        assert!(p.merge(&[]).is_err());
        let mut h = heads(&p);
        h[0][0].pop();
        assert!(p.merge(&h).is_err());
    }
    #[test]
    fn nonfinite_values_are_rejected_even_in_discarded_borders() {
        let p = Plan::new(1).unwrap();
        assert!(p.input(&[f32::NAN; BINS], 0).is_err());
        let mut h = heads(&p);
        h[0][1][0] = f32::INFINITY;
        assert!(p.merge(&h).is_err());
    }
}
