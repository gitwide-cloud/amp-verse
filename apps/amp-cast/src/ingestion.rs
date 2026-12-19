//! Authenticated immutable-original ingestion. Audio publication never starts playback.
use super::*;
use axum::{
    extract::{DefaultBodyLimit, Path as RoutePath},
    routing::put,
};
use http_body_util::BodyExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use tokio::io::AsyncWriteExt;

const MAX_AUDIO: u64 = 512 * 1024 * 1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    sha256: String,
    size: u64,
}
pub(super) fn routes(host: Arc<catalog::Catalog>) -> Router {
    Router::new()
        .route("/api/library/ingest/lookup", post(lookup))
        .route("/api/library/ingest/{hash}", put(upload))
        .layer(DefaultBodyLimit::disable())
        .with_state(host)
}
fn authorized(cast: &Cast, headers: &HeaderMap) -> bool {
    cast.catalog_ready
        && cast.device_write_allowed(headers)
        && headers.get("x-amp-server").and_then(|v| v.to_str().ok())
            == Some(cast.server_id.as_str())
        && headers.get("x-amp-library").and_then(|v| v.to_str().ok()) == cast.library_id.as_deref()
}
fn valid(hash: &str, size: u64) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && size > 0
        && size <= MAX_AUDIO
}
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&value[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn error(code: StatusCode, message: impl ToString) -> Response {
    (code, Json(serde_json::json!({"error":message.to_string()}))).into_response()
}
fn identity_record(root: &Path, hash: &str) -> PathBuf {
    root.join("ampdj/music-ingest").join(format!("{hash}.json"))
}
fn remember(root: &Path, hash: &str, path: &Path) -> Result<(), String> {
    let directory = root.join("ampdj/music-ingest");
    amp_core::coordination::directory(&root.join("ampdj"))?;
    amp_core::coordination::directory(&directory)?;
    let mut record = tempfile::NamedTempFile::new_in(&directory).map_err(|e| e.to_string())?;
    std::io::Write::write_all(
        &mut record,
        serde_json::json!({"relative_path":player_control::portable_path(path)})
            .to_string()
            .as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    record.as_file().sync_all().map_err(|e| e.to_string())?;
    record
        .persist(identity_record(root, hash))
        .map_err(|e| e.to_string())?;
    Ok(())
}
/// Hash actual originals, never trust stale preparation hashes or caller paths.
fn existing(
    root: &Path,
    library: &Library,
    hash: &str,
    size: u64,
) -> Result<Option<PathBuf>, String> {
    let record = identity_record(root, hash);
    if record.metadata().is_ok_and(|m| m.len() <= 4096)
        && let Ok(bytes) = std::fs::read(record)
        && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes)
        && let Some(path) = value["relative_path"].as_str()
        && let path = path.replace(char::from(92), "/")
        && let Ok(file) = amp_core::resolve(root, Path::new(&path))
        && file.metadata().is_ok_and(|m| m.len() == size)
        && amp_core::preparation::fingerprint(&file)? == hash
    {
        return Ok(Some(path.into()));
    }
    // An upload the server chose not to store because it already has a better copy.
    if let Some(path) = super::import_place::covered(root, hash) {
        return Ok(Some(path));
    }
    // A video waiting for (or done with) conversion to MP3.
    if let Some(path) = super::convert_queue::known(root, hash) {
        return Ok(Some(path));
    }
    // Prepared positives avoid an O(library) stat walk for music already shared.
    let candidates = library
        .tracks
        .iter()
        .filter(|t| t.preparation.source_sha256.as_deref() == Some(hash))
        .chain(
            library
                .tracks
                .iter()
                .filter(|t| t.preparation.source_sha256.as_deref() != Some(hash)),
        );
    for track in candidates {
        let file = match amp_core::resolve(root, &track.path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        let meta = match file.metadata() {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        if meta.len() == size && amp_core::preparation::fingerprint(&file)? == hash {
            remember(root, hash, &track.path)?;
            return Ok(Some(track.path.clone()));
        }
    }
    Ok(None)
}
async fn publish(
    host: &catalog::Catalog,
    root: &Path,
    library: Library,
    identity: &str,
    path: PathBuf,
    hash: &str,
    reused: bool,
) -> Response {
    if let Err(e) = host.append(root, library, identity).await {
        return error(StatusCode::CONFLICT, e);
    }
    let cast = host.current();
    let queue_path = path.clone();
    let queued =
        tokio::task::spawn_blocking(move || cast.ingest_analysis.enqueue(&cast, queue_path)).await;
    let analysis_state = match queued {
        Ok(Ok(state)) => state,
        _ => "unavailable".into(),
    };
    let analysis_queued = matches!(analysis_state.as_str(), "pending" | "running");
    Json(
        serde_json::json!({"present":true,"sha256":hash,"server_id":host.current().server_id,"library_id":identity,
        "relative_path":player_control::portable_path(&path),"reused":reused,
        "analysis_queued":analysis_queued,"analysis_state":analysis_state}),
    )
    .into_response()
}
async fn lookup(
    State(host): State<Arc<catalog::Catalog>>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let cast = host.current();
    if !authorized(&cast, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let verify = cast.clone();
    match tokio::task::spawn_blocking(move || super::playlist_sync::verify_library(&verify)).await {
        Ok(Ok(())) => (),
        _ => {
            return error(
                StatusCode::CONFLICT,
                "Mounted library identity changed; previous music retained",
            );
        }
    }
    let Ok(_permit) = host.ingestion.try_lock() else {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Another music transfer is active; retry shortly",
        );
    };
    let bytes = match axum::body::to_bytes(body, 4096).await {
        Ok(v) => v,
        Err(_) => return error(StatusCode::PAYLOAD_TOO_LARGE, "Lookup exceeds 4096 bytes"),
    };
    let request: Lookup = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => return error(StatusCode::BAD_REQUEST, "Invalid lookup"),
    };
    if !valid(&request.sha256, request.size) {
        return error(StatusCode::BAD_REQUEST, "Invalid content identity or size");
    }
    let root = cast.root.clone();
    let hash = request.sha256.clone();
    let work_root = root.clone();
    let known = cast.tracks.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut library = Library {
            tracks: (*known).clone(),
            tree: amp_core::Folder {
                name: String::new(),
                tracks: vec![],
                folders: vec![],
            },
        };
        let path = existing(&work_root, &library, &hash, request.size)?;
        if path
            .as_ref()
            .is_some_and(|path| !library.tracks.iter().any(|t| &t.path == path))
        {
            library = amp_core::scan(&work_root).map_err(|e| e.to_string())?;
        }
        Ok::<_, String>((library, path))
    })
    .await;
    match outcome {
        Ok(Ok((library, Some(path)))) => {
            publish(
                &host,
                &root,
                library,
                cast.library_id.as_deref().unwrap(),
                path,
                &request.sha256,
                true,
            )
            .await
        }
        Ok(Ok((library, None))) => {
            if let Err(e) = host
                .append(&root, library, cast.library_id.as_deref().unwrap())
                .await
            {
                return error(StatusCode::CONFLICT, e);
            }
            Json(serde_json::json!({"present":false,"sha256":request.sha256,"server_id":cast.server_id,"library_id":cast.library_id})).into_response()
        }
        Ok(Err(e)) => error(StatusCode::SERVICE_UNAVAILABLE, e),
        Err(_) => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Content lookup worker failed",
        ),
    }
}
async fn upload(
    State(host): State<Arc<catalog::Catalog>>,
    RoutePath(hash): RoutePath<String>,
    headers: HeaderMap,
    mut body: Body,
) -> Response {
    let cast = host.current();
    if !authorized(&cast, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let verify = cast.clone();
    match tokio::task::spawn_blocking(move || super::playlist_sync::verify_library(&verify)).await {
        Ok(Ok(())) => (),
        _ => {
            return error(
                StatusCode::CONFLICT,
                "Mounted library identity changed; previous music retained",
            );
        }
    }
    let size = headers
        .get("x-amp-content-size")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let extension = headers
        .get("x-amp-extension")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    // Optional, percent-encoded: the sender's file name, used only when the
    // song has no title tag ("Artist - Title.mp3").
    let original_name = headers
        .get("x-amp-filename")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default();
    if !valid(&hash, size)
        || !(["mp3", "wav", "flac", "ogg", "opus", "m4a", "m4b", "aac"]
            .contains(&extension.as_str())
            || super::convert_queue::is_video(&extension))
    {
        return error(
            StatusCode::BAD_REQUEST,
            "Invalid content identity, size or audio format",
        );
    }
    // One bounded upload per server. Competing clients retry an idempotent content hash.
    let Ok(_permit) = host.ingestion.try_lock() else {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Another music upload is active; retry shortly",
        );
    };
    if let Err(e) = amp_core::coordination::directory(&cast.root.join("ampdj")) {
        return error(StatusCode::SERVICE_UNAVAILABLE, e);
    }
    let pending = cast.root.join("ampdj/ingest-pending");
    if let Err(e) = amp_core::coordination::directory(&pending) {
        return error(StatusCode::SERVICE_UNAVAILABLE, e);
    }
    match fs2::available_space(&pending) {
        Ok(available) if available >= size.saturating_add(64 * 1024 * 1024) => (),
        _ => {
            return error(
                StatusCode::INSUFFICIENT_STORAGE,
                "Not enough free storage; original retained",
            );
        }
    }
    let staged = match tempfile::NamedTempFile::new_in(&pending) {
        Ok(v) => v,
        Err(e) => return error(StatusCode::SERVICE_UNAVAILABLE, e),
    };
    let output = match staged.reopen() {
        Ok(v) => v,
        Err(e) => return error(StatusCode::SERVICE_UNAVAILABLE, e),
    };
    let mut output = tokio::fs::File::from_std(output);
    let mut received = 0u64;
    let mut digest = Sha256::new();
    let began = Instant::now();
    loop {
        if began.elapsed() > Duration::from_secs(600) {
            return error(
                StatusCode::REQUEST_TIMEOUT,
                "Music upload timed out; original retained",
            );
        }
        let frame = match tokio::time::timeout(Duration::from_secs(30), body.frame()).await {
            Ok(Some(Ok(v))) => v,
            Ok(None) => break,
            _ => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "Upload interrupted; previous music was retained",
                );
            }
        };
        if let Ok(bytes) = frame.into_data() {
            received = match received.checked_add(bytes.len() as u64) {
                Some(v) => v,
                None => MAX_AUDIO + 1,
            };
            if received > size || received > MAX_AUDIO {
                return error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Upload exceeds its declared size",
                );
            }
            digest.update(&bytes);
            if let Err(e) = output.write_all(&bytes).await {
                return error(StatusCode::INSUFFICIENT_STORAGE, e);
            }
        }
    }
    if received != size || format!("{:x}", digest.finalize()) != hash {
        return error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Audio checksum or length mismatch; nothing published",
        );
    }
    if let Err(e) = output.sync_all().await {
        return error(StatusCode::INSUFFICIENT_STORAGE, e);
    }
    drop(output);
    let mut probe = tokio::process::Command::new("ffprobe");
    probe
        .kill_on_drop(true)
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
        ])
        .arg(staged.path());
    match tokio::time::timeout(Duration::from_secs(15), probe.output()).await {
        Ok(Ok(v)) if v.status.success() && String::from_utf8_lossy(&v.stdout).trim() == "audio" => {
        }
        _ => {
            return error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "The uploaded file is not readable audio; nothing published",
            );
        }
    }
    // Genius looks the song up before it is filed, so the file gets its
    // name from Genius's labels. Done before the publication lock; a failed
    // lookup never fails the upload.
    let genius = if super::genius::enabled(&cast) {
        let staged_path = staged.path().to_path_buf();
        let (ext, name) = (extension.clone(), original_name.clone());
        tokio::task::spawn_blocking(move || {
            let info = amp_core::import_organize::read_as(&staged_path, &ext, &name);
            super::genius::lookup_for_filing(&info)
        })
        .await
        .ok()
    } else {
        None
    };
    let root = cast.root.clone();
    let work_root = root.clone();
    let content_hash = hash.clone();
    let publication_cast = cast.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let metadata = work_root.join("ampdj");
        amp_core::coordination::directory(&metadata)?;
        let _shared =
            amp_core::coordination::Lock::acquire(&metadata.join("music-ingest-publication"))?;
        super::playlist_sync::verify_library(&publication_cast)?;
        let mut library = amp_core::scan(&work_root).map_err(|e| e.to_string())?;
        if let Some(path) = existing(&work_root, &library, &content_hash, size)? {
            return Ok::<_, String>((library, path, true));
        }
        if super::convert_queue::is_video(&extension) {
            // The library plays audio; the Downloader turns this into an MP3.
            let (_, file) = staged.keep().map_err(|e| e.to_string())?;
            let queued = super::convert_queue::enqueue(
                &work_root,
                &file,
                &content_hash,
                &extension,
                &original_name,
                "",
            )?;
            return Ok((library, queued, true));
        }
        let originals = work_root.join("AMP Imports");
        amp_core::coordination::directory(&originals)?;
        let mut upgraded = Vec::new();
        let relative = match super::import_place::place(
            &work_root,
            &library,
            staged,
            &content_hash,
            &extension,
            &original_name,
            genius.as_ref(),
        )? {
            // A better copy is already here; tell the sender it's covered.
            super::import_place::Placement::Covered(path) => return Ok((library, path, true)),
            super::import_place::Placement::Stored(path) => path,
            super::import_place::Placement::Replaced(path) => path,
            super::import_place::Placement::Upgraded { old, new } => {
                upgraded.push((old, new.clone()));
                new
            }
        };
        remember(&work_root, &content_hash, &relative)?;
        publish_generation(&work_root)?;
        library = amp_core::scan(&work_root).map_err(|e| e.to_string())?;
        if !library.tracks.iter().any(|t| t.path == relative) {
            return Err("Original saved but catalog did not index it; retry content lookup".into());
        }
        // Playlists follow the song to its better copy (and any other song
        // that moved) by name.
        if let Err(e) = amp_core::playlist_names::relink(&work_root, &library, &upgraded) {
            eprintln!("Playlists not relinked after import: {e}");
        }
        Ok((library, relative, false))
    })
    .await;
    match outcome {
        Ok(Ok((library, path, reused))) => {
            if !reused {
                super::genius::request(&cast, &path);
            }
            publish(
                &host,
                &root,
                library,
                cast.library_id.as_deref().unwrap(),
                path,
                &hash,
                reused,
            )
            .await
        }
        Ok(Err(e)) => error(StatusCode::CONFLICT, e),
        Err(_) => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Upload publication worker failed; retry content lookup",
        ),
    }
}

pub(super) fn publish_generation(root: &Path) -> Result<(), String> {
    write_generation(root, "music-ingest.generation")
}
pub(super) fn publish_preparation_generation(root: &Path) -> Result<(), String> {
    write_generation(root, "music-preparation.generation")
}
fn write_generation(root: &Path, name: &str) -> Result<(), String> {
    let metadata = root.join("ampdj");
    amp_core::coordination::directory(&metadata)?;
    let mut generation = tempfile::NamedTempFile::new_in(&metadata).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut generation, amp_core::coordination::token().as_bytes())
        .map_err(|e| e.to_string())?;
    generation.as_file().sync_all().map_err(|e| e.to_string())?;
    generation
        .persist(metadata.join(name))
        .map_err(|e| e.to_string())?;
    Ok(())
}
/// Refresh only on a real local/peer/native change event. No marker polling.
pub(super) fn watch(host: &Arc<catalog::Catalog>) -> tokio::task::JoinHandle<()> {
    let weak = Arc::downgrade(host);
    let mut changes = host.events.subscribe();
    tokio::spawn(async move {
        let mut previous = changes.borrow_and_update().changes.clone();
        while changes.changed().await.is_ok() {
            let latest = changes.borrow_and_update().changes.clone();
            let refresh = latest.catalog != previous.catalog || latest.library != previous.library;
            previous = latest;
            if !refresh {
                continue;
            }
            let Some(host) = weak.upgrade() else { return };
            let cast = host.current();
            if !cast.catalog_ready {
                continue;
            }
            // A real catalog/native-source edit or authoritative peer-ready edge
            // admits one append refresh. A marker is insufficient for external edits,
            // and analysis/task/connection-state changes must never touch NAS here.
            let root = cast.root.clone();
            let worker_root = root.clone();
            if let Ok(Ok(library)) = tokio::task::spawn_blocking(move || {
                // Video files become MP3s through the Downloader's queue.
                let videos = super::convert_queue::sweep(&worker_root);
                if videos > 0 {
                    eprintln!("{videos} video file(s) queued for conversion to MP3");
                }
                let library = amp_core::scan(&worker_root)?;
                // The engine keeps playlists pointed at songs by name.
                if let Err(e) = amp_core::playlist_names::relink(&worker_root, &library, &[]) {
                    eprintln!("Playlists not relinked: {e}");
                }
                Ok::<_, std::io::Error>(library)
            })
            .await
            {
                let _ = host
                    .append(&root, library, cast.library_id.as_deref().unwrap())
                    .await;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt;
    fn wav(value: i16) -> Vec<u8> {
        let length = 1600u32;
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + length).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend(16000u32.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(length.to_le_bytes());
        for _ in 0..800 {
            bytes.extend(value.to_le_bytes());
        }
        bytes
    }
    async fn host(root: &Path) -> Arc<catalog::Catalog> {
        std::fs::create_dir_all(root.join("ampdj")).unwrap();
        if !root.join("ampdj/library.json").exists() {
            std::fs::write(
                root.join("ampdj/library.json"),
                r#"{"version":1,"id":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"}"#,
            )
            .unwrap();
        }
        let host = catalog::Catalog::loading(
            root.into(),
            Some("secret".into()),
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        host.publish_initial(
            root.into(),
            amp_core::scan(root).unwrap(),
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".into(),
        )
        .await;
        host
    }
    fn request(method: &str, path: &str, body: Body) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(path)
            .header("x-amp-password", "secret")
            .header("x-amp-server", "server")
            .header("x-amp-library", "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa")
            .body(body)
            .unwrap()
    }
    async fn json(response: Response) -> serde_json::Value {
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }
    fn upload_request(hash: &str, bytes: Vec<u8>, extension: &str) -> Request<Body> {
        let mut value = request(
            "PUT",
            &format!("/api/library/ingest/{hash}"),
            Body::from(bytes.clone()),
        );
        value.headers_mut().insert(
            "x-amp-content-size",
            bytes.len().to_string().parse().unwrap(),
        );
        value
            .headers_mut()
            .insert("x-amp-extension", extension.parse().unwrap());
        value
    }
    #[tokio::test]
    async fn verified_original_is_live_indexed_idempotent_and_shared_without_audio_commands() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("existing.wav"), wav(1)).unwrap();
        let first = host(root.path()).await;
        let second = catalog::Catalog::loading(
            root.path().into(),
            Some("secret".into()),
            "server-b".into(),
            "station-b".into(),
            "Radio".into(),
        );
        second
            .publish_initial(
                root.path().into(),
                amp_core::scan(root.path()).unwrap(),
                "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".into(),
            )
            .await;
        let old = first.current();
        old.station.lock().await.current_index = Some(0);
        let bytes = wav(2);
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let response = first
            .router()
            .oneshot(upload_request(&hash, bytes.clone(), "wav"))
            .await
            .unwrap();
        let response_status = response.status();
        let answer = json(response).await;
        assert_eq!(response_status, StatusCode::OK, "{answer}");
        let relative = answer["relative_path"].as_str().unwrap();
        assert_eq!(std::fs::read(root.path().join(relative)).unwrap(), bytes);
        assert_eq!(first.current().tracks.len(), 2);
        assert_eq!(old.tracks.len(), 1);
        assert_eq!(
            first.current().tracks[0].path,
            PathBuf::from("existing.wav")
        );
        assert_eq!(first.current().station.lock().await.current_index, Some(0));
        assert!(!first.current().station.lock().await.running);
        let response = first
            .router()
            .oneshot(upload_request(&hash, bytes.clone(), "mp3"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json(response).await["reused"], true);
        assert_eq!(
            std::fs::read_dir(root.path().join("AMP Imports"))
                .unwrap()
                .count(),
            1
        );
        let query = serde_json::json!({"sha256":hash,"size":bytes.len()});
        let mut second_request = request(
            "POST",
            "/api/library/ingest/lookup",
            Body::from(query.to_string()),
        );
        second_request
            .headers_mut()
            .insert("x-amp-server", "server-b".parse().unwrap());
        let response = second.router().oneshot(second_request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(json(response).await["relative_path"], relative);
        assert_eq!(second.current().tracks.len(), 2);
    }
    #[tokio::test]
    async fn invalid_identity_origin_extension_and_interrupted_bytes_never_publish() {
        let root = tempfile::tempdir().unwrap();
        let host = host(root.path()).await;
        let bytes = wav(1);
        let hash = format!("{:x}", Sha256::digest(&bytes));
        for (header, value) in [
            ("x-amp-password", "wrong"),
            ("x-amp-server", "other"),
            ("x-amp-library", "other"),
            ("origin", "http://outside.invalid"),
        ] {
            let mut req = upload_request(&hash, bytes.clone(), "wav");
            req.headers_mut().insert(header, value.parse().unwrap());
            assert_eq!(
                host.router().oneshot(req).await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
        }
        assert_eq!(
            host.router()
                .oneshot(upload_request(&hash, bytes.clone(), "../../escape.wav"))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let wrong = "0".repeat(64);
        assert_eq!(
            host.router()
                .oneshot(upload_request(&wrong, bytes.clone(), "wav"))
                .await
                .unwrap()
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        let stream = async_stream::stream! {
            yield Ok::<_,std::io::Error>(Bytes::from_static(b"partial"));
            yield Err(std::io::Error::new(std::io::ErrorKind::Interrupted,"cancelled"));
        };
        let mut req = request(
            "PUT",
            &format!("/api/library/ingest/{hash}"),
            Body::from_stream(stream),
        );
        req.headers_mut().insert(
            "x-amp-content-size",
            bytes.len().to_string().parse().unwrap(),
        );
        req.headers_mut()
            .insert("x-amp-extension", "wav".parse().unwrap());
        assert_eq!(
            host.router().oneshot(req).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(host.current().tracks.len(), 0);
        assert!(!root.path().join("AMP Imports").exists());
        assert_eq!(
            std::fs::read_dir(root.path().join("ampdj/ingest-pending"))
                .unwrap()
                .count(),
            0
        );
    }
    #[tokio::test]
    async fn replacement_root_identity_cannot_receive_or_publish_audio_under_the_old_id() {
        let root = tempfile::tempdir().unwrap();
        let host = host(root.path()).await;
        let document = root.path().join("ampdj/library.json");
        let replacement = br#"{"version":1,"id":"replacement-library"}"#;
        if !amp_core::catalog_db::write(&document, replacement).unwrap() {
            std::fs::write(&document, replacement).unwrap();
        }
        let bytes = wav(1);
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let response = host
            .router()
            .oneshot(upload_request(&hash, bytes.clone(), "wav"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let response = host
            .router()
            .oneshot(request(
                "POST",
                "/api/library/ingest/lookup",
                Body::from(serde_json::json!({"sha256":hash,"size":bytes.len()}).to_string()),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert!(host.current().tracks.is_empty());
        assert!(!root.path().join("AMP Imports").exists());
        assert!(
            host.append(
                root.path(),
                amp_core::scan(root.path()).unwrap(),
                "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"
            )
            .await
            .is_err()
        );
        assert!(!host.current().station.lock().await.running);
    }
    #[tokio::test]
    async fn oversized_lookup_is_rejected_without_catalog_or_audio_mutation() {
        let root = tempfile::tempdir().unwrap();
        let host = host(root.path()).await;
        let response = host
            .router()
            .oneshot(request(
                "POST",
                "/api/library/ingest/lookup",
                Body::from(vec![b' '; 4097]),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert!(host.current().tracks.is_empty());
        assert!(!host.current().station.lock().await.running);
        assert!(!root.path().join("AMP Imports").exists());
    }
    #[test]
    fn shared_content_index_uses_portable_paths_and_reads_legacy_windows_records() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("Album")).unwrap();
        let bytes = wav(1);
        let hash = format!("{:x}", Sha256::digest(&bytes));
        std::fs::write(root.path().join("Album/song.wav"), &bytes).unwrap();
        let windows = format!("Album{}song.wav", char::from(92));
        remember(root.path(), &hash, Path::new(&windows)).unwrap();
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(identity_record(root.path(), &hash)).unwrap())
                .unwrap();
        assert_eq!(record["relative_path"], "Album/song.wav");
        std::fs::write(
            identity_record(root.path(), &hash),
            serde_json::json!({"relative_path":windows}).to_string(),
        )
        .unwrap();
        let empty = Library {
            tracks: vec![],
            tree: amp_core::Folder {
                name: String::new(),
                tracks: vec![],
                folders: vec![],
            },
        };
        assert_eq!(
            existing(root.path(), &empty, &hash, bytes.len() as u64).unwrap(),
            Some(PathBuf::from("Album/song.wav"))
        );
    }
    #[test]
    fn content_index_rechecks_actual_bytes_and_reuses_existing_original_paths() {
        let root = tempfile::tempdir().unwrap();
        let original = wav(1);
        std::fs::write(root.path().join("phone-song.wav"), &original).unwrap();
        let hash = format!("{:x}", Sha256::digest(&original));
        let library = amp_core::scan(root.path()).unwrap();
        assert_eq!(
            existing(root.path(), &library, &hash, original.len() as u64).unwrap(),
            Some("phone-song.wav".into())
        );
        std::fs::write(root.path().join("phone-song.wav"), wav(2)).unwrap();
        assert!(
            existing(root.path(), &library, &hash, original.len() as u64)
                .unwrap()
                .is_none()
        );
    }
}
