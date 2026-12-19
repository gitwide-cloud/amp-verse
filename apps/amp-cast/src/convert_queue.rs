//! Video files waiting to become MP3s. The library only plays audio, so video
//! files (mp4, mkv, webm, mov, m4v) found in the music folder or sent by a
//! device go into `ampdj/convert-queue/`, and the Downloader converts them:
//!
//! - `GET  /api/library/convert-queue` lists waiting videos.
//! - `GET  /api/library/convert-queue/{sha256}/source` streams one.
//! - `POST /api/library/convert-queue/{sha256}/done` after the MP3 has been
//!   uploaded through Music backup; the video moves to `ampdj/converted/`
//!   (kept, never deleted).
use super::*;
use axum::extract::Path as RoutePath;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub(crate) const VIDEO: [&str; 5] = ["mp4", "m4v", "mkv", "webm", "mov"];
const QUEUE: &str = "ampdj/convert-queue";
const DONE: &str = "ampdj/converted";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Entry {
    pub sha256: String,
    pub extension: String,
    /// The file's name before it was queued, used to name the MP3.
    pub name: String,
    pub size: u64,
    /// Where it was found in the music folder, if it was.
    #[serde(default)]
    pub from: String,
    pub added: u64,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn is_video(extension: &str) -> bool {
    VIDEO.contains(&extension.to_ascii_lowercase().as_str())
}

fn record(root: &Path, hash: &str) -> PathBuf {
    root.join(QUEUE).join(format!("{hash}.json"))
}

/// Whether a video with these bytes is waiting (or was converted).
pub(crate) fn known(root: &Path, hash: &str) -> Option<PathBuf> {
    if !valid_hash(hash) {
        return None;
    }
    [QUEUE, DONE].iter().find_map(|folder| {
        let bytes = std::fs::read(root.join(folder).join(format!("{hash}.json"))).ok()?;
        let entry: Entry = serde_json::from_slice(&bytes).ok()?;
        let file = PathBuf::from(folder).join(format!("{hash}.{}", entry.extension));
        root.join(&file).is_file().then_some(file)
    })
}

/// Moves a video file into the queue. `file` is consumed (moved).
pub(crate) fn enqueue(
    root: &Path,
    file: &Path,
    hash: &str,
    extension: &str,
    name: &str,
    from: &str,
) -> Result<PathBuf, String> {
    if !valid_hash(hash) || !is_video(extension) {
        return Err("Not a video file".into());
    }
    let folder = root.join(QUEUE);
    amp_core::coordination::directory(&folder)?;
    let relative = PathBuf::from(QUEUE).join(format!("{hash}.{}", extension.to_ascii_lowercase()));
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if root.join(&relative).exists() {
        // Same bytes already waiting.
        std::fs::remove_file(file).map_err(|e| e.to_string())?;
    } else {
        std::fs::rename(file, root.join(&relative)).map_err(|e| e.to_string())?;
    }
    let entry = Entry {
        sha256: hash.into(),
        extension: extension.to_ascii_lowercase(),
        name: Path::new(name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .chars()
            .take(200)
            .collect(),
        size,
        from: from.into(),
        added: now(),
    };
    amp_core::coordination::atomic_write(&record(root, hash), &entry)?;
    Ok(relative)
}

fn sha256_file(file: &Path) -> Result<String, String> {
    use sha2::Digest;
    use std::io::Read;
    let mut hasher = sha2::Sha256::new();
    let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut buffer = vec![0; 1 << 20];
    loop {
        let n = f.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Moves video files out of the main music folder into the queue, so the
/// Downloader can turn them into MP3s. Returns how many were queued.
pub(crate) fn sweep(root: &Path) -> usize {
    let mut queued = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                let name = entry.file_name();
                if dir == root && name == "ampdj" {
                    continue;
                }
                if !name.to_string_lossy().starts_with('.') {
                    stack.push(path);
                }
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !is_video(ext) {
                continue;
            }
            let Ok(hash) = sha256_file(&path) else {
                continue;
            };
            let from = path
                .strip_prefix(root)
                .map(crate::player_control::portable_path)
                .unwrap_or_default();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            match enqueue(root, &path, &hash, ext, &name, &from) {
                Ok(_) => queued += 1,
                Err(e) => eprintln!("Video not queued for conversion: {}: {e}", path.display()),
            }
        }
    }
    queued
}

pub(crate) fn waiting(root: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = std::fs::read_dir(root.join(QUEUE))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .filter(|e: &Entry| {
            root.join(QUEUE)
                .join(format!("{}.{}", e.sha256, e.extension))
                .is_file()
        })
        .collect();
    out.sort_by_key(|e| e.added);
    out
}

/// Marks a video converted: it moves to `ampdj/converted/` and leaves the queue.
pub(crate) fn finish(root: &Path, hash: &str) -> Result<(), String> {
    if !valid_hash(hash) {
        return Err("Invalid video id".into());
    }
    let entry: Entry = serde_json::from_slice(
        &std::fs::read(record(root, hash)).map_err(|_| "Not in the conversion queue")?,
    )
    .map_err(|e| e.to_string())?;
    let done = root.join(DONE);
    amp_core::coordination::directory(&done)?;
    let name = format!("{hash}.{}", entry.extension);
    std::fs::rename(root.join(QUEUE).join(&name), done.join(&name)).map_err(|e| e.to_string())?;
    std::fs::rename(record(root, hash), done.join(format!("{hash}.json")))
        .map_err(|e| e.to_string())?;
    Ok(())
}

async fn list(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.device_write_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let root = cast.root.clone();
    let entries = tokio::task::spawn_blocking(move || waiting(&root))
        .await
        .unwrap_or_default();
    Json(serde_json::json!({"videos": entries})).into_response()
}

async fn source(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    RoutePath(hash): RoutePath<String>,
) -> Response {
    if !cast.device_write_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !valid_hash(&hash) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(entry) = waiting(&cast.root).into_iter().find(|e| e.sha256 == hash) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = cast
        .root
        .join(QUEUE)
        .join(format!("{hash}.{}", entry.extension));
    let Ok(mut f) = tokio::fs::File::open(&file).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let stream = async_stream::stream! {
        use tokio::io::AsyncReadExt;
        let mut buffer = vec![0u8; 256 * 1024];
        loop {
            match f.read(&mut buffer).await {
                Ok(0) => break,
                Ok(n) => yield Ok::<bytes::Bytes, std::io::Error>(bytes::Bytes::copy_from_slice(&buffer[..n])),
                Err(e) => { yield Err(e); break; }
            }
        }
    };
    let body = Body::from_stream(stream);
    (
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/octet-stream".to_string(),
            ),
            (axum::http::header::CONTENT_LENGTH, entry.size.to_string()),
        ],
        body,
    )
        .into_response()
}

async fn done(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    RoutePath(hash): RoutePath<String>,
) -> Response {
    if !cast.device_write_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let root = cast.root.clone();
    match tokio::task::spawn_blocking(move || finish(&root, &hash)).await {
        Ok(Ok(())) => Json(serde_json::json!({"done":true})).into_response(),
        Ok(Err(e)) => (StatusCode::NOT_FOUND, Json(serde_json::json!({"error":e}))).into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/library/convert-queue", get(list))
        .route("/api/library/convert-queue/{hash}/source", get(source))
        .route(
            "/api/library/convert-queue/{hash}/done",
            axum::routing::post(done),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_in_the_music_folder_move_to_the_queue_and_finish_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Music/Clips")).unwrap();
        std::fs::create_dir_all(root.join("ampdj")).unwrap();
        std::fs::write(
            root.join("Music/Clips/Artist - Song (Official Video).mp4"),
            b"video",
        )
        .unwrap();
        std::fs::write(root.join("Music/Clips/song.mp3"), b"audio").unwrap();
        std::fs::write(root.join("ampdj/ignored.mkv"), b"x").unwrap();
        assert_eq!(sweep(root), 1);
        assert!(root.join("Music/Clips/song.mp3").exists(), "audio stays");
        assert!(
            !root
                .join("Music/Clips/Artist - Song (Official Video).mp4")
                .exists()
        );
        let list = waiting(root);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Artist - Song (Official Video).mp4");
        assert_eq!(
            list[0].from,
            "Music/Clips/Artist - Song (Official Video).mp4"
        );
        let hash = list[0].sha256.clone();
        assert!(known(root, &hash).is_some());
        finish(root, &hash).unwrap();
        assert!(waiting(root).is_empty());
        assert!(
            root.join(format!("ampdj/converted/{hash}.mp4")).is_file(),
            "kept, not deleted"
        );
        assert!(
            known(root, &hash).is_some(),
            "a converted video isn't queued again"
        );
        assert!(finish(root, &hash).is_err());
    }
}
