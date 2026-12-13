//! Complete bounded PCM snapshot -> owned four-part raw stems, with exact overlap.
//! This is a disposable analysis artifact, never an existing cache or music file.
use crate::{Result, digest, process::Stop, section_audio, separator, stem_window};
use amp_structure::{pack, section_bundle};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};
pub const NAMES: [&str; 4] = ["bass", "drums", "other", "vocals"];
pub struct Pcm {
    path: PathBuf,
    sha256: String,
    frames: usize,
}
impl Pcm {
    /// Explicit interleaved stereo float32/44100Hz snapshot, not a compressed song.
    pub fn selected(path: PathBuf, sha256: String, frames: usize) -> Result<Self> {
        if !path.is_absolute() || !digest(&sha256) {
            return Err("Section PCM path or SHA256 differs".into());
        }
        section_audio::Assembly::new(frames)?;
        Ok(Self {
            path,
            sha256,
            frames,
        })
    }
    async fn verify(&self, stop: &Stop) -> Result<()> {
        pack::original_path(&self.path).map_err(|e| e.to_string())?;
        let metadata = std::fs::metadata(&self.path).map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.len() != (self.frames * 8) as u64 {
            return Err("Section PCM snapshot length differs".into());
        }
        let mut file = File::open(&self.path).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut block = [0u8; 65536];
        let mut total = 0;
        loop {
            check(stop)?;
            tokio::task::yield_now().await;
            let n = file.read(&mut block).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            total += n;
            if total > self.frames * 8 {
                return Err("Section PCM grew beyond its declared length".into());
            }
            hash.update(&block[..n]);
        }
        if total != self.frames * 8 || format!("{:x}", hash.finalize()) != self.sha256 {
            return Err("Section PCM snapshot changed".into());
        }
        Ok(())
    }
}
pub struct Prepared {
    directory: tempfile::TempDir,
    pub frames: usize,
    pub assets: [pack::Asset; 4],
    pub windows: usize,
    pub peak_worker_rss_bytes: u64,
    pub inference_seconds: f64,
}
impl Prepared {
    /// The returned directory remains owned and is removed when this artifact drops.
    pub fn directory(&self) -> &Path {
        self.directory.path()
    }
}
fn check(stop: &Stop) -> Result<()> {
    if stop.flag.load(Ordering::Acquire) {
        return Err("Complete section separation cancelled".into());
    }
    Ok(())
}
pub async fn separate(
    bundle: &section_bundle::Bundle,
    separator: &separator::Separator,
    pcm: &Pcm,
    scratch: &Path,
    admission: &mut separator::Admission,
    stop: &mut Stop,
) -> Result<Prepared> {
    pcm.verify(stop).await?;
    if !scratch.is_absolute() {
        return Err("Section scratch directory must be absolute".into());
    }
    pack::original_path(scratch).map_err(|e| e.to_string())?;
    let directory = tempfile::Builder::new()
        .prefix("section-stems-")
        .tempdir_in(scratch)
        .map_err(|e| e.to_string())?;
    let mut files: Vec<_> = NAMES
        .iter()
        .map(|name| File::create_new(directory.path().join(format!("{name}.f32"))))
        .collect::<std::io::Result<_>>()
        .map_err(|e| e.to_string())?;
    let mut hashes: [Sha256; 4] = std::array::from_fn(|_| Sha256::new());
    let mut source = File::open(&pcm.path).map_err(|e| e.to_string())?;
    let mut assembly = section_audio::Assembly::new(pcm.frames)?;
    let mut windows = 0;
    let mut peak_worker_rss_bytes = 0u64;
    let mut inference_seconds = 0.;
    while let Some(window) = assembly.next_window() {
        check(stop)?;
        tokio::task::yield_now().await;
        source
            .seek(SeekFrom::Start((window.start() * 8) as u64))
            .map_err(|e| e.to_string())?;
        let mut bytes = vec![0u8; window.frames() * 8];
        source.read_exact(&mut bytes).map_err(|e| e.to_string())?;
        let values: Vec<_> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes(*v))
            .collect();
        let request = stem_window::Request::new(&format!("window-{windows}"), &values)?;
        let result = separator
            .separate(bundle, &request, admission, stop)
            .await?;
        peak_worker_rss_bytes = peak_worker_rss_bytes.max(result.peak_rss_bytes);
        inference_seconds += result.inference_seconds;
        let block = assembly.accept(window, result.into_feature_order())?;
        for ((file, hash), part) in files.iter_mut().zip(&mut hashes).zip(block.parts) {
            check(stop)?;
            let bytes: Vec<_> = part.into_iter().flat_map(f32::to_le_bytes).collect();
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            hash.update(&bytes);
        }
        windows += 1;
    }
    let frames = assembly.finish()?;
    for file in &files {
        file.sync_all().map_err(|e| e.to_string())?;
    }
    drop(files);
    pcm.verify(stop).await?;
    check(stop)?;
    let assets = std::array::from_fn(|i| pack::Asset {
        file: format!("{}.f32", NAMES[i]),
        bytes: frames * 4,
        sha256: format!("{:x}", hashes[i].clone().finalize()),
    });
    Ok(Prepared {
        directory,
        frames,
        assets,
        windows,
        peak_worker_rss_bytes,
        inference_seconds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn snapshot_identity_length_and_cancellation_are_enforced() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("input.f32");
        let bytes = [0u8; 16];
        std::fs::write(&path, bytes).unwrap();
        let pcm = Pcm::selected(path.clone(), crate::hash(&bytes), 2).unwrap();
        let (control, stop) = crate::process::cancellation();
        pcm.verify(&stop).await.unwrap();
        std::fs::write(&path, [1u8; 16]).unwrap();
        assert!(pcm.verify(&stop).await.is_err());
        std::fs::write(&path, [0u8; 24]).unwrap();
        assert!(pcm.verify(&stop).await.is_err());
        std::fs::write(&path, bytes).unwrap();
        control.cancel();
        assert!(pcm.verify(&stop).await.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(Pcm::selected(path, crate::hash(&bytes), section_audio::MAX_SAMPLES + 1).is_err());
    }
}
