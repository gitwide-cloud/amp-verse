//! Explicit local model installation. No downloads, inference or music writes.
use crate::{Result, bundle, digest, hash, pack, section_bundle};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};

const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;
const MAX_FILE: u64 = 100 * 1024 * 1024;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;
#[derive(Clone, Copy)]
enum Kind {
    Beats,
    Sections,
}
impl Kind {
    fn selection_file(self) -> &'static str {
        match self {
            Self::Beats => "selected.json",
            Self::Sections => "sections-selected.json",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub header_sha256: String,
    pub archive_sha256: String,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    active: Option<Selection>,
    previous: Option<Selection>,
}
pub struct Store {
    root: PathBuf,
}
impl Store {
    /// The parent must already exist. Caller chooses app-owned model storage.
    pub fn open(root: &Path) -> Result<Self> {
        pack::original_path(root.parent().ok_or("Model storage needs a parent")?)?;
        if !root.exists() {
            fs::create_dir(root)?;
        }
        pack::original_path(root)?;
        if !fs::metadata(root)?.is_dir() {
            return Err("Model storage is not a directory".into());
        }
        let root = root.canonicalize()?;
        let versions = root.join("versions");
        if !versions.exists() {
            fs::create_dir(&versions)?;
        }
        pack::original_path(&versions)?;
        Ok(Self { root })
    }
    fn lock(&self) -> Result<fs::File> {
        let path = self.root.join("install.lock");
        if path.try_exists()? {
            pack::original_path(&path)?;
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        file.try_lock_exclusive()
            .map_err(|_| "Another model installation is running")?;
        Ok(file)
    }
    fn state(&self, kind: Kind) -> Result<State> {
        let path = self.root.join(kind.selection_file());
        if !path.try_exists()? {
            return Ok(State::default());
        }
        pack::original_path(&path)?;
        let state: State = serde_json::from_slice(&pack::bounded(&path, 4096)?)?;
        for selection in [&state.active, &state.previous].into_iter().flatten() {
            if !digest(&selection.header_sha256) || !digest(&selection.archive_sha256) {
                return Err("Saved model identity is invalid".into());
            }
        }
        Ok(state)
    }
    fn save(&self, kind: Kind, state: &State) -> Result<()> {
        let path = self.root.join(kind.selection_file());
        if path.try_exists()? {
            pack::original_path(&path)?;
        }
        let mut file = tempfile::NamedTempFile::new_in(&self.root)?;
        file.write_all(&serde_json::to_vec(state)?)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    fn inspect<T>(&self, selection: &Selection, verify: fn(&Path, &str) -> Result<T>) -> Result<T> {
        if !digest(&selection.header_sha256) {
            return Err("Invalid model identity".into());
        }
        verify(
            &self
                .root
                .join("versions")
                .join(&selection.header_sha256)
                .join(bundle::HEADER),
            &selection.header_sha256,
        )
    }
    /// Full integrity check on explicit refresh/job admission, never per UI frame.
    pub fn selected(&self) -> Result<Option<bundle::Bundle>> {
        self.selected_with(Kind::Beats, bundle::inspect)
    }
    /// Sections use the same version store and lock, without replacing the legacy beat selection.
    pub fn selected_sections(&self) -> Result<Option<section_bundle::Bundle>> {
        self.selected_with(Kind::Sections, section_bundle::inspect)
    }
    fn selected_with<T>(
        &self,
        kind: Kind,
        verify: fn(&Path, &str) -> Result<T>,
    ) -> Result<Option<T>> {
        self.state(kind)?
            .active
            .as_ref()
            .map(|s| self.inspect(s, verify))
            .transpose()
    }
    /// `expected_sha256` comes from the verified catalog or explicit local import.
    /// The old selection is changed only after extraction and all checks succeed.
    pub fn install(&self, archive: &Path, expected_sha256: &str) -> Result<bundle::Bundle> {
        self.install_with(archive, expected_sha256, Kind::Beats, bundle::inspect)
    }
    pub fn install_sections(
        &self,
        archive: &Path,
        expected_sha256: &str,
    ) -> Result<section_bundle::Bundle> {
        self.install_with(
            archive,
            expected_sha256,
            Kind::Sections,
            section_bundle::inspect,
        )
    }
    fn install_with<T>(
        &self,
        archive: &Path,
        expected_sha256: &str,
        kind: Kind,
        verify: fn(&Path, &str) -> Result<T>,
    ) -> Result<T> {
        if !digest(expected_sha256) {
            return Err("Model archive SHA256 is required".into());
        }
        let _lock = self.lock()?;
        let mut state = self.state(kind)?;
        pack::original_path(archive)?;
        if !fs::symlink_metadata(archive)?.is_file() {
            return Err("Model archive must be a regular file".into());
        }
        let mut source = fs::File::open(archive)?;
        if !source.metadata()?.is_file() || source.metadata()?.len() > MAX_ARCHIVE {
            return Err("Model archive exceeds 128 MiB".into());
        }
        // Parse an owned snapshot, so a changed source cannot alter the ZIP mid-read.
        let mut snapshot = tempfile::tempfile_in(&self.root)?;
        let count = std::io::copy(&mut (&mut source).take(MAX_ARCHIVE + 1), &mut snapshot)?;
        if count > MAX_ARCHIVE {
            return Err("Model archive grew beyond its limit".into());
        }
        snapshot.rewind()?;
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        let mut buffer = [0; 65536];
        loop {
            let n = snapshot.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
        }
        if format!("{:x}", hasher.finalize()) != expected_sha256 {
            return Err("Model archive checksum differs; previous model kept".into());
        }
        snapshot.rewind()?;
        let stage = tempfile::tempdir_in(self.root.join("versions"))?;
        extract(snapshot, stage.path())?;
        let header = pack::bounded(&stage.path().join(bundle::HEADER), 65536)?;
        let pin = hash(&header);
        verify(&stage.path().join(bundle::HEADER), &pin)?;
        let selection = Selection {
            header_sha256: pin.clone(),
            archive_sha256: expected_sha256.into(),
        };
        let destination = self.root.join("versions").join(&pin);
        if destination.try_exists()? {
            self.inspect(&selection, verify)?;
        } else {
            // The lock serializes writers; a failed rename never changes selection.
            fs::rename(stage.path(), &destination)?;
        }
        let verified = self.inspect(&selection, verify)?;
        if state.active.as_ref().map(|s| &s.header_sha256) != Some(&selection.header_sha256) {
            state.previous = state.active.take();
            state.active = Some(selection);
            self.save(kind, &state)?;
        }
        Ok(verified)
    }
    /// Swap back only after the previous version passes its complete integrity check.
    pub fn rollback(&self) -> Result<bundle::Bundle> {
        self.rollback_with(Kind::Beats, bundle::inspect)
    }
    pub fn rollback_sections(&self) -> Result<section_bundle::Bundle> {
        self.rollback_with(Kind::Sections, section_bundle::inspect)
    }
    fn rollback_with<T>(&self, kind: Kind, verify: fn(&Path, &str) -> Result<T>) -> Result<T> {
        let _lock = self.lock()?;
        let mut state = self.state(kind)?;
        let previous = state
            .previous
            .as_ref()
            .ok_or("No previous model version is saved")?;
        let verified = self.inspect(previous, verify)?;
        std::mem::swap(&mut state.active, &mut state.previous);
        self.save(kind, &state)?;
        Ok(verified)
    }
}

fn extract(mut file: fs::File, root: &Path) -> Result<()> {
    preflight(&mut file)?;
    let mut archive = zip::ZipArchive::new(file)?;
    if archive.is_empty() || archive.len() > 41 {
        return Err("Model ZIP member count differs".into());
    }
    let mut names = HashSet::new();
    let mut total = 0_u64;
    for i in 0..archive.len() {
        let mut member = archive.by_index(i)?;
        let name = member.name().to_owned();
        if !name.is_ascii()
            || name.len() > 256
            || name.contains(['\\', ':'])
            || name
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
            || !names.insert(name.to_ascii_lowercase())
            || member.is_dir()
            || member
                .unix_mode()
                .is_some_and(|m| m & 0o170000 != 0 && m & 0o170000 != 0o100000)
            || member.size() == 0
            || member.size() > MAX_FILE
        {
            return Err("Model ZIP path, type or size differs".into());
        }
        total = total
            .checked_add(member.size())
            .ok_or("Model ZIP size overflow")?;
        if total > MAX_TOTAL {
            return Err("Model ZIP exceeds unpacked size limit".into());
        }
        let path = root.join(&name);
        fs::create_dir_all(path.parent().ok_or("Invalid ZIP path")?)?;
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let expected = member.size();
        let count = std::io::copy(&mut (&mut member).take(expected + 1), &mut output)?;
        if count != expected {
            return Err("Model ZIP member length differs".into());
        }
        output.sync_all()?;
        #[cfg(unix)]
        if name.starts_with("worker/") && member.unix_mode().is_some_and(|m| m & 0o111 != 0) {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

// Model packs are small, ordinary ZIPs. Reject ZIP64 before the ZIP parser can
// allocate from its untrusted 64-bit member count. All publisher packs fit here.
fn preflight(file: &mut fs::File) -> Result<()> {
    use std::io::SeekFrom;
    let length = file.metadata()?.len();
    let tail_len = length.min(65557) as usize;
    file.seek(SeekFrom::End(-(tail_len as i64)))?;
    let mut tail = vec![0; tail_len];
    file.read_exact(&mut tail)?;
    let end = (0..tail_len.saturating_sub(21))
        .rev()
        .find(|&i| {
            tail[i..].starts_with(b"PK\x05\x06")
                && i + 22 + u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize == tail_len
        })
        .ok_or("Model ZIP end record is invalid")?;
    let record = &tail[end..end + 22];
    let short = |i| u16::from_le_bytes([record[i], record[i + 1]]);
    let long =
        |i| u32::from_le_bytes([record[i], record[i + 1], record[i + 2], record[i + 3]]) as u64;
    let count = short(10);
    let directory_size = long(12);
    let directory_offset = long(16);
    let end_offset = length - tail_len as u64 + end as u64;
    if short(4) != 0
        || short(6) != 0
        || short(8) != count
        || !(1..=41).contains(&count)
        || directory_size > 256 * 1024
        || directory_offset + directory_size != end_offset
    {
        return Err("Model ZIP directory count or bounds differ; ZIP64 is unsupported".into());
    }
    if end_offset >= 20 {
        file.seek(SeekFrom::Start(end_offset - 20))?;
        let mut signature = [0; 4];
        file.read_exact(&mut signature)?;
        if signature == *b"PK\x06\x07" {
            return Err("ZIP64 model archives are unsupported".into());
        }
    }
    file.rewind()?;
    Ok(())
}

#[cfg(all(
    test,
    target_arch = "x86_64",
    any(target_os = "windows", target_os = "linux")
))]
#[path = "store_tests.rs"]
mod tests;
