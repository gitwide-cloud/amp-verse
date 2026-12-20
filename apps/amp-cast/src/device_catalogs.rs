//! Song lists from each paired device, so every app can show "Pedro's phone ·
//! 812 songs" and which of those the server already has.
//!
//! - `PUT /api/library/devices/catalog`: a paired device replaces its own list.
//! - `GET /api/library/devices`: every device with a list, its name and count.
//! - `GET /api/library/devices/{id}/songs?q=&offset=&limit=`: one device's
//!   songs, each marked `on_server` (same bytes, or a copy the server kept
//!   instead) or `only_on_device`.
//!
//! Lists hold song details only; the audio itself moves through Music backup
//! (`/api/library/ingest`) and offline sync.
use super::*;
use axum::extract::{DefaultBodyLimit, Path as RoutePath, Query};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MAX_SONGS: usize = 100_000;
const MAX_BODY: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct Song {
    /// The device's own id for the song.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub bpm: Option<f64>,
    #[serde(default)]
    pub key: String,
    /// Content hash when the device has computed it (Music backup does).
    #[serde(default)]
    pub sha256: Option<String>,
    /// Saved for offline play (a copy of a server song) rather than the
    /// device's own music.
    #[serde(default)]
    pub offline_copy: bool,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    device_id: String,
    updated: u64,
    songs: Vec<Song>,
}

fn folder(cast: &Cast) -> PathBuf {
    cast.root.join("ampdj/device-catalogs")
}

fn file_for(cast: &Cast, device: &str) -> Option<PathBuf> {
    // Device ids are server-issued tokens; refuse anything that could be a path.
    (!device.is_empty()
        && device.len() <= 128
        && device
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then(|| folder(cast).join(format!("{device}.json")))
}

fn clean(mut song: Song) -> Option<Song> {
    let cut = |s: &mut String, n: usize| {
        *s = s.chars().filter(|c| !c.is_control()).take(n).collect();
    };
    cut(&mut song.id, 300);
    cut(&mut song.title, 300);
    cut(&mut song.artist, 300);
    cut(&mut song.album, 300);
    cut(&mut song.key, 16);
    song.sha256 = song
        .sha256
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    song.duration = song
        .duration
        .filter(|d| d.is_finite() && *d > 0. && *d < 86_400.);
    song.bpm = song.bpm.filter(|b| b.is_finite() && *b > 0. && *b < 400.);
    (!song.id.is_empty() && !song.title.trim().is_empty()).then_some(song)
}

async fn upload(State(cast): State<Arc<Cast>>, headers: HeaderMap, body: Body) -> Response {
    let Some(device) = devices::verified(&headers).map(str::to_string) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"error":"Only paired devices can share their song list"})),
        )
            .into_response();
    };
    if !cast.device_write_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(file) = file_for(&cast, &device) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Ok(bytes) = axum::body::to_bytes(body, MAX_BODY).await else {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({"error":"Song list too large"})),
        )
            .into_response();
    };
    #[derive(Deserialize)]
    struct Upload {
        songs: Vec<Song>,
    }
    let Ok(upload) = serde_json::from_slice::<Upload>(&bytes) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":"Invalid song list"})),
        )
            .into_response();
    };
    if upload.songs.len() > MAX_SONGS {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({"error":"Too many songs in one list"})),
        )
            .into_response();
    }
    let mut seen = BTreeSet::new();
    let songs: Vec<Song> = upload
        .songs
        .into_iter()
        .filter_map(clean)
        .filter(|s| seen.insert(s.id.clone()))
        .collect();
    let count = songs.len();
    let stored = Stored {
        device_id: device.clone(),
        updated: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        songs,
    };
    let result = tokio::task::spawn_blocking(move || {
        amp_core::coordination::directory(file.parent().ok_or("folder")?)?;
        amp_core::coordination::atomic_write(&file, &stored)
    })
    .await;
    match result {
        Ok(Ok(())) => Json(serde_json::json!({"device_id":device,"songs":count})).into_response(),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"error":"Song list could not be saved"})),
        )
            .into_response(),
    }
}

fn read(file: &Path) -> Option<Stored> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

fn names(cast: &Cast) -> std::collections::BTreeMap<String, (String, devices::Status)> {
    cast.config_dir
        .lock()
        .ok()
        .and_then(|d| d.clone())
        .map(|dir| cast.devices.summary(&dir))
        .unwrap_or_default()
}

async fn list(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.can_read(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let names = names(&cast);
    let dir = folder(&cast);
    let cast2 = cast.clone();
    let devices = tokio::task::spawn_blocking(move || {
        let on_server = server_songs(&cast2);
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Some(stored) = read(&path) else { continue };
            // Only paired devices are shown; a removed or banned device's list stays hidden.
            let Some((name, status)) = names.get(&stored.device_id) else {
                continue;
            };
            if *status != devices::Status::Paired {
                continue;
            }
            let own = stored.songs.iter().filter(|s| !s.offline_copy).count();
            let backed_up = stored
                .songs
                .iter()
                .filter(|s| s.sha256.as_ref().is_some_and(|h| on_server.contains_key(h)))
                .count();
            let playlists = owned_playlists(&cast2, &stored.device_id).len();
            out.push(serde_json::json!({
                "device_id": stored.device_id, "name": name, "songs": stored.songs.len(),
                "own_songs": own, "backed_up": backed_up,
                "waiting": own.saturating_sub(backed_up), "playlists": playlists,
                "updated": stored.updated, "shared": true,
            }));
        }
        // Every paired device gets a card, even before it has shared a song
        // list (an empty phone, or one whose first backup hasn't reported yet).
        for (id, (name, status)) in &names {
            if *status != devices::Status::Paired
                || out.iter().any(|d| d["device_id"] == id.as_str())
            {
                continue;
            }
            out.push(serde_json::json!({
                "device_id": id, "name": name, "songs": 0, "own_songs": 0, "backed_up": 0,
                "waiting": 0, "playlists": owned_playlists(&cast2, id).len(),
                "updated": serde_json::Value::Null, "shared": false,
            }));
        }
        out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        out
    })
    .await
    .unwrap_or_default();
    Json(serde_json::json!({"devices":devices})).into_response()
}

/// Songs the server holds, by content hash: every song's own hash, the
/// hashes of uploads it filed, and uploads it kept a better copy of instead.
fn server_songs(cast: &Cast) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = cast
        .tracks
        .iter()
        .filter_map(|t| {
            Some((
                t.preparation.source_sha256.clone()?,
                crate::player_control::portable_path(&t.path),
            ))
        })
        .collect();
    for entry in std::fs::read_dir(cast.root.join("ampdj/music-ingest"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(hash) = name
            .strip_suffix(".covered.json")
            .or_else(|| name.strip_suffix(".json"))
            .filter(|h| h.len() == 64)
        else {
            continue;
        };
        let path = std::fs::read(entry.path())
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v["relative_path"].as_str().map(str::to_string))
            .unwrap_or_default();
        out.entry(hash.to_string()).or_insert(path);
    }
    // Videos waiting for (or done with) conversion are stored on the server too.
    for folder in ["ampdj/convert-queue", "ampdj/converted"] {
        for entry in std::fs::read_dir(cast.root.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name();
            let Some(hash) = name
                .to_str()
                .and_then(|n| n.strip_suffix(".json"))
                .filter(|h| h.len() == 64)
            else {
                continue;
            };
            if let Some(path) = crate::convert_queue::known(&cast.root, hash) {
                out.entry(hash.to_string())
                    .or_insert_with(|| crate::player_control::portable_path(&path));
            }
        }
    }
    out
}

/// Playlists a device owns on the server: name and number of songs.
fn owned_playlists(cast: &Cast, device: &str) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for document in amp_core::catalog_db::playlist_paths(&cast.root).unwrap_or_default() {
        let bytes = match amp_core::catalog_db::read(&document) {
            Ok(Some(bytes)) => bytes,
            _ => match std::fs::read(&document) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            },
        };
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        if amp_core::playlist_sync_contract::is_deleted(&value)
            || value[amp_core::playlist_sync_contract::OWNER].as_str() != Some(device)
        {
            continue;
        }
        out.push(serde_json::json!({
            "name": value["name"],
            "songs": value["tracks"].as_array().map_or(0, Vec::len),
        }));
    }
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    out
}

#[derive(Deserialize)]
struct SongsQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    offset: usize,
    #[serde(default)]
    limit: Option<usize>,
    /// "backup": only songs whose copy is stored on the server.
    #[serde(default)]
    view: String,
}

async fn songs(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    RoutePath(device): RoutePath<String>,
    Query(query): Query<SongsQuery>,
) -> Response {
    if !cast.can_read(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(file) = file_for(&cast, &device) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let paired = names(&cast)
        .get(&device)
        .is_some_and(|(_, s)| *s == devices::Status::Paired);
    if !paired {
        return StatusCode::NOT_FOUND.into_response();
    }
    let cast2 = cast.clone();
    let result = tokio::task::spawn_blocking(move || {
        let stored = read(&file)?;
        let on_server = server_songs(&cast2);
        let backup_only = query.view == "backup";
        let q = query.q.to_lowercase();
        let matching: Vec<&Song> = stored
            .songs
            .iter()
            .filter(|s| {
                !backup_only || s.sha256.as_ref().is_some_and(|h| on_server.contains_key(h))
            })
            .filter(|s| {
                q.is_empty()
                    || format!("{} {} {}", s.title, s.artist, s.album)
                        .to_lowercase()
                        .contains(&q)
            })
            .collect();
        let limit = query.limit.unwrap_or(100).clamp(1, 500);
        let page: Vec<serde_json::Value> = matching
            .iter()
            .skip(query.offset)
            .take(limit)
            .map(|s| {
                let server_path = s.sha256.as_ref().and_then(|h| on_server.get(h));
                let status = if server_path.is_some() {
                    "on_server"
                } else if s.offline_copy {
                    "offline_copy"
                } else {
                    "only_on_device"
                };
                let mut v = serde_json::to_value(s).unwrap_or_default();
                v["status"] = serde_json::json!(status);
                if let Some(path) = server_path.filter(|p| !p.is_empty()) {
                    v["server_path"] = serde_json::json!(path);
                }
                v
            })
            .collect();
        let playlists = owned_playlists(&cast2, &stored.device_id);
        Some(serde_json::json!({"device_id":stored.device_id,"total":matching.len(),"songs":page,"playlists":playlists,"updated":stored.updated}))
    })
    .await;
    match result {
        Ok(Some(value)) => Json(value).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/library/devices/catalog", axum::routing::put(upload))
        .route("/api/library/devices", get(list))
        .route("/api/library/devices/{id}/songs", get(songs))
        .layer(DefaultBodyLimit::max(MAX_BODY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_are_trimmed_and_bad_ones_dropped() {
        let ok = clean(Song {
            id: "42".into(),
            title: "Run\u{7}".into(),
            sha256: Some("A".repeat(64)),
            duration: Some(-1.),
            bpm: Some(128.),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(ok.title, "Run");
        assert_eq!(ok.sha256, Some("a".repeat(64)));
        assert_eq!(ok.duration, None);
        assert_eq!(ok.bpm, Some(128.));
        assert!(
            clean(Song {
                id: "1".into(),
                title: " ".into(),
                ..Default::default()
            })
            .is_none()
        );
        assert!(
            clean(Song {
                id: String::new(),
                title: "x".into(),
                ..Default::default()
            })
            .is_none()
        );
    }

    #[tokio::test]
    async fn paired_phone_shares_its_list_and_others_see_what_the_server_has() {
        use amp_core::device_auth::DeviceKey;
        use axum::http::Request;
        use tower::ServiceExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        std::fs::create_dir_all(root.join("ampdj/music-ingest")).unwrap();
        let on_server = "b".repeat(64);
        std::fs::write(
            root.join(format!("ampdj/music-ingest/{on_server}.json")),
            b"{}",
        )
        .unwrap();
        let cast = Cast::new(
            root.clone(),
            amp_core::scan(&root).unwrap(),
            Some("secret".into()),
        );
        *cast.config_dir.lock().unwrap() = Some(dir.path().join("private"));
        let app = router(cast.clone());
        let key_dir = tempfile::tempdir().unwrap();
        let phone = DeviceKey::load_from(key_dir.path(), "phone".into()).unwrap();
        let signed = |method: &str, path: &str, body: Option<serde_json::Value>| {
            let mut r = Request::builder().method(method).uri(path);
            for (n, v) in phone.headers(method, path) {
                r = r.header(n, v);
            }
            match body {
                Some(b) => r
                    .header("content-type", "application/json")
                    .body(Body::from(b.to_string()))
                    .unwrap(),
                None => r.body(Body::empty()).unwrap(),
            }
        };
        let call = |request: Request<Body>| {
            let app = app.clone();
            async move {
                let response = app.oneshot(request).await.unwrap();
                let status = response.status();
                let bytes = http_body_util::BodyExt::collect(response.into_body())
                    .await
                    .unwrap()
                    .to_bytes();
                (
                    status,
                    serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default(),
                )
            }
        };
        let list = serde_json::json!({"songs":[
            {"id":"1","title":"Run","artist":"Band","sha256":on_server},
            {"id":"2","title":"Walk","artist":"Band","sha256":"c".repeat(64)},
            {"id":"3","title":"Mix copy","offline_copy":true},
            {"id":"3","title":"Duplicate id is dropped"}
        ]});
        // Unpaired devices can't share a list.
        let (status, _) = call(signed(
            "PUT",
            "/api/library/devices/catalog",
            Some(list.clone()),
        ))
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let pair = serde_json::json!({"name":"Pedro's phone","public_key":phone.public_key(),"platform":"android"});
        let (status, _) = call(signed("POST", "/api/devices/pair", Some(pair))).await;
        assert_eq!(status, StatusCode::OK);
        // A paired device has a card before it shares anything (an empty phone).
        let (_, body) = call(signed("GET", "/api/library/devices", None)).await;
        assert_eq!(body["devices"][0]["name"], "Pedro's phone");
        assert_eq!(body["devices"][0]["shared"], false);
        assert_eq!(body["devices"][0]["backed_up"], 0);
        let (status, body) = call(signed("PUT", "/api/library/devices/catalog", Some(list))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["songs"], 3);
        let (_, body) = call(signed("GET", "/api/library/devices", None)).await;
        assert_eq!(body["devices"][0]["name"], "Pedro's phone");
        assert_eq!(body["devices"][0]["own_songs"], 2);
        assert_eq!(body["devices"][0]["backed_up"], 1);
        assert_eq!(body["devices"][0]["waiting"], 1);
        assert_eq!(body["devices"][0]["shared"], true);
        assert_eq!(
            body["devices"].as_array().unwrap().len(),
            1,
            "one card per device"
        );
        let id = body["devices"][0]["device_id"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, body) = call(signed(
            "GET",
            &format!("/api/library/devices/{id}/songs"),
            None,
        ))
        .await;
        let status: Vec<_> = body["songs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["status"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(status, ["on_server", "only_on_device", "offline_copy"]);
        let (_, body) = call(signed(
            "GET",
            &format!("/api/library/devices/{id}/songs?view=backup"),
            None,
        ))
        .await;
        assert_eq!(body["total"], 1, "only the backed-up song");
        assert_eq!(body["songs"][0]["title"], "Run");
        let (_, body) = call(signed(
            "GET",
            &format!("/api/library/devices/{id}/songs?q=walk"),
            None,
        ))
        .await;
        assert_eq!(body["total"], 1);
        let (status, _) = call(signed("GET", "/api/library/devices/..%2Fx/songs", None)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
