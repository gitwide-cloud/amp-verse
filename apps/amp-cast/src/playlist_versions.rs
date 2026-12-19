//! Switching a playlist entry to another version of its song, and the list
//! of songs waiting for the Downloader.
//!
//! - `GET /api/library/versions?path=&playlist=`: the song at `path` and every
//!   version of it; versions the Library lacks have no `path`. With
//!   `playlist`, the version wanted for that entry is marked.
//! - `POST /api/library/playlists/{id}/version` `{path, version}`: switches
//!   every entry of `path`, or remembers the version and asks the Downloader.
//! - `GET /api/library/playlists/{id}/wanted`: entries waiting for a version,
//!   and whether it has been imported.
//! - `GET /api/library/download-requests`, `POST …/{id}/done`.
use super::*;
use amp_core::playlist_versions as versions;
use axum::extract::{Path as RoutePath, Query};
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;

fn library(cast: &Cast) -> amp_core::Library {
    amp_core::Library {
        tracks: cast.tracks.as_ref().clone(),
        tree: amp_core::Folder {
            name: String::new(),
            folders: Vec::new(),
            tracks: Vec::new(),
        },
    }
}

/// The document of a normal playlist id ("normal_x" or "x").
fn document(cast: &Cast, id: &str) -> Option<PathBuf> {
    let id = id.strip_prefix("normal_").unwrap_or(id);
    amp_core::playlist_sync_contract::safe_existing_id(id)
        .then(|| cast.root.join("ampdj/playlists").join(format!("{id}.json")))
}

/// A refusal, or None when the caller may change the playlist.
fn may_edit(cast: &Cast, headers: &HeaderMap, document: &std::path::Path) -> Option<Response> {
    if !cast.device_write_allowed(headers) {
        return Some(StatusCode::UNAUTHORIZED.into_response());
    }
    // A paired device may only change its own playlists; the Studio (signed
    // in, no device signature) may change any.
    let device = devices::verified(headers)?;
    let owner = amp_core::catalog_db::read(document)
        .ok()
        .flatten()
        .or_else(|| std::fs::read(document).ok())
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| amp_core::playlist_sync_contract::owner(&v).map(str::to_string));
    match owner {
        Some(owner) if owner != device => Some((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the device that made this playlist can change it. Use Copy to my playlists first."})),
        )
            .into_response()),
        _ => None,
    }
}

fn bad(text: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error":text}))).into_response()
}

#[derive(Deserialize)]
struct VersionsQuery {
    path: String,
    #[serde(default)]
    playlist: String,
}

async fn list(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Query(query): Query<VersionsQuery>,
) -> Response {
    if !cast.can_read(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let reply = tokio::task::spawn_blocking(move || {
        let lib = library(&cast);
        let path = query.path.replace('\\', "/");
        let wanted = document(&cast, &query.playlist)
            .map(|d| versions::wanted(&cast.root, &d))
            .unwrap_or_default()
            .remove(&path);
        let song = lib
            .tracks
            .iter()
            .find(|t| t.path.to_string_lossy().replace('\\', "/") == path)
            .map(versions::of)
            .or_else(|| {
                wanted.as_ref().map(|w| versions::Song {
                    artist: w.artist.clone(),
                    title: w.title.clone(),
                    version: String::new(),
                })
            })?;
        let choices = versions::versions(&lib, &song, wanted.as_ref().map(|w| w.version.as_str()));
        let options: Vec<_> = choices
            .iter()
            .map(|c| {
                json!({
                    "version": c.version, "label": c.label,
                    "path": c.path.as_ref().map(|p| p.to_string_lossy().replace('\\', "/")),
                    "available": c.path.is_some(),
                    "current": c.version == song.version,
                    "wanted": wanted.as_ref().is_some_and(|w| w.version == c.version),
                })
            })
            .collect();
        Some(json!({"song": song, "options": options}))
    })
    .await
    .ok()
    .flatten();
    match reply {
        Some(body) => Json(body).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct SwitchBody {
    path: String,
    version: String,
}

async fn switch(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    RoutePath(id): RoutePath<String>,
    Json(body): Json<SwitchBody>,
) -> Response {
    let Some(doc) = document(&cast, &id) else {
        return bad("Unknown playlist");
    };
    if let Some(denied) = may_edit(&cast, &headers, &doc) {
        return denied;
    }
    if body.path.len() > 4096 || body.version.len() > 120 {
        return bad("Song path or version is too long");
    }
    let result = tokio::task::spawn_blocking(move || {
        let lib = library(&cast);
        let _guard = amp_core::coordination::Lock::acquire(&cast.root.join("ampdj/playlist-edit"))?;
        versions::switch(
            &cast.root,
            &lib,
            &doc,
            std::path::Path::new(&body.path),
            &body.version,
        )
    })
    .await;
    match result {
        Ok(Ok(done)) => Json(done).into_response(),
        Ok(Err(e)) => bad(&e),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn wanted(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    RoutePath(id): RoutePath<String>,
) -> Response {
    if !cast.can_read(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(doc) = document(&cast, &id) else {
        return bad("Unknown playlist");
    };
    let entries = tokio::task::spawn_blocking(move || {
        let lib = library(&cast);
        versions::wanted(&cast.root, &doc)
            .into_iter()
            .map(|(path, w)| {
                let song = versions::Song {
                    artist: w.artist.clone(),
                    title: w.title.clone(),
                    version: w.version.clone(),
                };
                let ready = versions::versions(&lib, &song, Some(&w.version))
                    .into_iter()
                    .find(|c| c.version == w.version)
                    .and_then(|c| c.path);
                json!({
                    "path": path, "artist": w.artist, "title": w.title,
                    "version": w.version, "label": versions::display(&w.version),
                    "ready": ready.is_some(),
                    "ready_path": ready.map(|p| p.to_string_lossy().replace('\\', "/")),
                })
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    Json(json!({"entries": entries})).into_response()
}

async fn requests(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.can_read(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let list = tokio::task::spawn_blocking(move || versions::requests(&cast.root))
        .await
        .unwrap_or_default();
    Json(json!({"requests": list})).into_response()
}

async fn done(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    RoutePath(id): RoutePath<String>,
) -> Response {
    if !cast.device_write_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match tokio::task::spawn_blocking(move || versions::finish(&cast.root, &id)).await {
        Ok(Ok(true)) => StatusCode::NO_CONTENT.into_response(),
        Ok(Ok(false)) => StatusCode::NOT_FOUND.into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/library/versions", get(list))
        .route("/api/library/playlists/{id}/version", post(switch))
        .route("/api/library/playlists/{id}/wanted", get(wanted))
        .route("/api/library/download-requests", get(requests))
        .route("/api/library/download-requests/{id}/done", post(done))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn an_entry_switches_version_or_asks_the_downloader() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        std::fs::create_dir_all(root.join("Band")).unwrap();
        std::fs::create_dir_all(root.join("ampdj/playlists")).unwrap();
        std::fs::write(root.join("Band/Song.mp3"), b"audio").unwrap();
        std::fs::write(root.join("Band/Song (Live).mp3"), b"audio2").unwrap();
        amp_core::Playlist {
            song_references: Vec::new(),
            companion_available: false,
            sync: None,
            version: 1,
            name: "Mix".into(),
            tracks: vec!["Band/Song.mp3".into()],
        }
        .save_in_library(&root.join("ampdj/playlists/mix.json"), &root)
        .unwrap();
        let mut library = amp_core::scan(&root).unwrap();
        for t in &mut library.tracks {
            t.preparation
                .extensions
                .insert("artist".into(), json!("Band"));
        }
        let cast = Cast::new(root.clone(), library, None);
        let app = router(cast);
        let call = |method: &str, uri: &str, body: Option<serde_json::Value>| {
            let app = app.clone();
            let mut r = Request::builder().method(method).uri(uri);
            if body.is_some() {
                r = r.header("content-type", "application/json");
            }
            let r = r
                .body(axum::body::Body::from(
                    body.map(|b| b.to_string()).unwrap_or_default(),
                ))
                .unwrap();
            async move {
                let response = app.oneshot(r).await.unwrap();
                let status = response.status();
                let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
                    .await
                    .unwrap();
                (
                    status,
                    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default(),
                )
            }
        };
        let (status, body) = call(
            "GET",
            "/api/library/versions?path=Band/Song.mp3&playlist=normal_mix",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let options = body["options"].as_array().unwrap();
        assert_eq!(options[0]["label"], "Original");
        assert_eq!(options[0]["current"], true);
        assert!(
            options
                .iter()
                .any(|o| o["label"] == "Live" && o["available"] == true)
        );
        assert!(
            options
                .iter()
                .any(|o| o["label"] == "Music video" && o["available"] == false)
        );

        let (status, body) = call(
            "POST",
            "/api/library/playlists/normal_mix/version",
            Some(json!({"path":"Band/Song.mp3","version":"Music video"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["result"], "requested");
        let (_, body) = call("GET", "/api/library/download-requests", None).await;
        assert_eq!(
            body["requests"][0]["search"],
            "Band - Song (Official Music Video)"
        );
        let (_, body) = call("GET", "/api/library/playlists/mix/wanted", None).await;
        assert_eq!(body["entries"][0]["label"], "Music video");
        assert_eq!(body["entries"][0]["ready"], false);

        let (status, body) = call(
            "POST",
            "/api/library/playlists/mix/version",
            Some(json!({"path":"Band/Song.mp3","version":"Live"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["result"], "now");
        assert_eq!(body["path"], "Band/Song (Live).mp3");
    }
}
