//! Opt-in playlist sharing. Audio is original; preparation remains portable and read-only.
use super::*;
use axum::extract::Path;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering::Relaxed;

pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/smart/enable", post(enable))
        .route("/api/smart/manifest", get(manifest))
        .route("/api/smart/tracks/{id}/metadata", get(metadata))
        .route("/api/smart/tracks/{id}/basic", get(basic_metadata))
        .route("/api/smart/tracks/{id}/preparation", get(metadata))
        .route("/api/smart/tracks/{id}/audio", get(audio))
        .route("/api/smart/playlists/{id}/play", post(play))
}
async fn enable(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Some(dir) = cast.config_dir.lock().unwrap().as_ref()
        && let Err(error) = config::Config::set_sharing(dir, true)
    {
        return (StatusCode::SERVICE_UNAVAILABLE, error).into_response();
    }
    cast.sharing.store(true, Relaxed);
    StatusCode::NO_CONTENT.into_response()
}
pub(crate) fn normal_playlist_data(
    cast: &Cast,
    path: &std::path::Path,
) -> Result<(amp_core::Playlist, Value), String> {
    use std::io::Read;
    const MAX: usize = 4 * 1024 * 1024;
    let bytes = if let Some(bytes) = amp_core::catalog_db::read(path)? {
        bytes
    } else {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|_| "Playlist unavailable")?
            .take(MAX as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Playlist unavailable")?;
        bytes
    };
    if bytes.len() > MAX {
        return Err("Playlist metadata exceeds supported size".into());
    }
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Playlist metadata is invalid")?;
    if amp_core::playlist_sync_contract::is_deleted(&value) {
        return Err("This playlist was deleted".into());
    }
    let mut playlist: amp_core::Playlist =
        serde_json::from_value(value.clone()).map_err(|_| "Playlist metadata is invalid")?;
    if playlist.version != 1 || playlist.tracks.len() > 20000 {
        return Err("Playlist metadata is unsupported".into());
    }
    if playlist.sync.as_ref().is_some_and(|r| {
        !r.library_id.is_empty() && Some(r.library_id.as_str()) != cast.library_id.as_deref()
    }) {
        return Err("Playlist belongs to another library".into());
    }
    for path in &mut playlist.tracks {
        let portable = player_control::portable_path(path);
        let library = cast.library_id.clone().unwrap_or_default();
        let reference = amp_core::playlist_sync_contract::TrackRef {
            library_id: library.clone(),
            track_key: format!("song_{:x}", Sha256::digest(portable.as_bytes())),
            relative_path: portable.clone(),
        };
        reference.validate(&library)?;
        *path = PathBuf::from(portable);
    }
    // Availability is deliberately not validated here. Missing audio must not
    // hide the rest of a saved playlist or rewrite its durable references.
    Ok((playlist, value))
}
#[cfg(test)]
fn normal_playlist(cast: &Cast, path: &std::path::Path) -> Result<amp_core::Playlist, String> {
    normal_playlist_data(cast, path).map(|(playlist, _)| playlist)
}
fn visible_playlist_path(cast: &Cast, path: &std::path::Path) -> bool {
    path.starts_with(cast.root.join("ampdj/playlists"))
        && !(path.exists()
            && path
                .canonicalize()
                .is_ok_and(|path| !path.starts_with(&cast.root)))
}

/// Read only the requested editor source; do not evaluate unrelated playlists.
pub(super) fn contents_source(
    cast: &Cast,
    id: &str,
    device: Option<&str>,
) -> Result<Option<Value>, String> {
    source_with_cues(cast, id, device, false)
}

pub(super) fn source_with_cues(
    cast: &Cast,
    id: &str,
    device: Option<&str>,
    recover: bool,
) -> Result<Option<Value>, String> {
    let viewer = playlist_sync::PlaylistViewer::new(cast, device);
    if let Some(id) = id.strip_prefix("smart_") {
        let settings = amp_core::show::Settings::load_playlist_view(&cast.root, |playlist| {
            viewer.can_read_smart(playlist)
        })?;
        return Ok(settings
            .playlists
            .into_iter()
            .find(|playlist| playlist.id == id)
            .map(|playlist| json!({"kind":"smart","rules":playlist})));
    }
    let Some(id) = id.strip_prefix("normal_") else {
        return Ok(None);
    };
    let mut paths = amp_core::catalog_db::playlist_paths(&cast.root)?;
    paths.sort();
    let Some(path) = paths.into_iter().take(1000).find(|path| {
        visible_playlist_path(cast, path)
            && path.file_stem().unwrap_or_default().to_string_lossy() == id
    }) else {
        return Ok(None);
    };
    let (playlist, raw) = normal_playlist_data(cast, &path)?;
    if !viewer.can_read(&format!("normal_{id}"), &raw)
        || amp_core::playlist_sync_contract::is_phone_source_document(&raw)
    {
        return Ok(None);
    }
    let mut moved = serde_json::Map::new();
    let tracks = Placer::new(cast).place_with(&playlist.tracks, &raw, |old, index| {
        if recover && let Some(cues) = moved_cues(cast, old, index) {
            moved.insert(index.to_string(), cues);
        }
    });
    let mut result = json!({"kind":"playlist","unavailable":playlist.tracks.len().saturating_sub(tracks.len()),"tracks":tracks});
    if recover {
        result["moved_cues"] = Value::Object(moved);
    }
    Ok(Some(result))
}

/// Only recover cues for identical audio. A replacement with the same
/// artist and title can have entirely different timing. Never write either file.
fn moved_cues(cast: &Cast, old: &std::path::Path, index: usize) -> Option<Value> {
    let track = cast.tracks.get(index)?;
    let p = &track.preparation;
    if p.manual_override
        || !p.manual_cues.is_empty()
        || !p.cues.is_empty()
        || p.cue_in != 0.
        || p.cue_out.is_some()
        || amp_core::song_registry::registered_id(p).is_some()
    {
        return None;
    }
    let prior = amp_core::preparation::verified_previous(&cast.root, old, &track.path)?;
    Some(
        json!({"manual_cues":prior.manual_cues,"cues":prior.cues,"manual_override":prior.manual_override,"cue_in":prior.cue_in,"cue_out":prior.cue_out,"source_sha256":prior.source_sha256}),
    )
}

/// Finds the Library song for each playlist entry. Playlists follow songs by
/// name: an entry whose file moved, or was replaced by a better copy, is found
/// by the artist, title and version saved with the playlist (`_amp_names`)
/// when exactly one song has them. Live and Original stay apart; an entry no
/// single song matches stays unavailable.
struct Placer<'a> {
    cast: &'a Cast,
    by_path: std::collections::HashMap<String, usize>,
    by_name:
        std::cell::OnceCell<std::collections::HashMap<(String, String, String), Option<usize>>>,
}
impl<'a> Placer<'a> {
    fn new(cast: &'a Cast) -> Self {
        Self {
            cast,
            by_path: cast
                .tracks
                .iter()
                .enumerate()
                .map(|(i, t)| (player_control::portable_path(&t.path), i))
                .collect(),
            by_name: std::cell::OnceCell::new(),
        }
    }
    fn by_name(&self) -> &std::collections::HashMap<(String, String, String), Option<usize>> {
        self.by_name.get_or_init(|| {
            let mut found = std::collections::HashMap::new();
            for (i, track) in self.cast.tracks.iter().enumerate() {
                found
                    .entry(amp_core::playlist_versions::of(track).identity())
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(i));
            }
            found
        })
    }
    fn place(&self, entries: &[PathBuf], document: &Value) -> Vec<usize> {
        self.place_with(entries, document, |_, _| {})
    }
    fn place_with(
        &self,
        entries: &[PathBuf],
        document: &Value,
        mut moved: impl FnMut(&std::path::Path, usize),
    ) -> Vec<usize> {
        let mut names: Option<
            std::collections::BTreeMap<String, amp_core::playlist_names::EntryName>,
        > = None;
        entries
            .iter()
            .filter_map(|entry| {
                let key = player_control::portable_path(entry);
                if let Some(&index) = self.by_path.get(&key) {
                    return Some(index);
                }
                let names = names.get_or_insert_with(|| {
                    document
                        .get(amp_core::playlist_names::FIELD)
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default()
                });
                let name = names.get(&key)?;
                let song = amp_core::playlist_versions::Song {
                    artist: name.artist.clone(),
                    title: name.title.clone(),
                    version: name.version.clone(),
                };
                let index = (*self.by_name().get(&song.identity())?)?;
                moved(entry, index);
                Some(index)
            })
            .collect()
    }
}

pub(crate) fn lists(cast: &Cast) -> Result<Vec<Value>, String> {
    lists_for(cast, None)
}

pub(super) fn lists_for(cast: &Cast, device: Option<&str>) -> Result<Vec<Value>, String> {
    let viewer = playlist_sync::PlaylistViewer::new(cast, device);
    let mut result = Vec::new();
    let settings = amp_core::show::Settings::load_playlist_view(&cast.root, |playlist| {
        viewer.can_read_smart(playlist)
    })?;
    for p in settings.playlists {
        let ordered: Vec<_> = cast
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| amp_core::show::eligible(&p, t))
            .map(|(i, _)| i)
            .collect();
        result.push(json!({"id":format!("smart_{}",p.id),"name":p.name,"kind":"smart","rules":p,"tracks":ordered}));
    }
    let mut files = amp_core::catalog_db::playlist_paths(&cast.root)?;
    files.sort();
    let placer = Placer::new(cast);
    for path in files.into_iter().take(1000) {
        if !visible_playlist_path(cast, &path) {
            continue;
        }
        if let Ok((p, raw)) = normal_playlist_data(cast, &path) {
            let id = format!(
                "normal_{}",
                path.file_stem().unwrap_or_default().to_string_lossy()
            );
            if !viewer.can_read(&id, &raw)
                || amp_core::playlist_sync_contract::is_phone_source_document(&raw)
            {
                continue;
            }
            let tracks = placer.place(&p.tracks, &raw);
            result.push(json!({"id":id,"name":p.name,"kind":"playlist","unavailable":p.tracks.len().saturating_sub(tracks.len()),"tracks":tracks}));
        }
    }
    Ok(result)
}
fn allowed(cast: &Cast, headers: &HeaderMap) -> bool {
    cast.sharing.load(Relaxed) && cast.authorized(headers)
}
fn readable(cast: &Cast, headers: &HeaderMap) -> bool {
    cast.sharing.load(Relaxed) && cast.can_read(headers)
}
#[cfg(test)]
mod playback_tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt;
    #[tokio::test]
    async fn source_helpers_are_hidden_from_station_lists_but_retained_by_sync_snapshot() {
        use tower::ServiceExt;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj/playlists")).unwrap();
        let helper = serde_json::json!({"version":1,"name":"Phone source","tracks":[],
            "phone_sync":{"version":1,"kind":"source","owner":"phone-owner","local_id":"source-id"}});
        let user = serde_json::json!({"version":1,"name":"User mix","tracks":[]});
        std::fs::write(
            root.path().join("ampdj/playlists/helper.json"),
            helper.to_string(),
        )
        .unwrap();
        std::fs::write(
            root.path().join("ampdj/playlists/user.json"),
            user.to_string(),
        )
        .unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let visible = lists(&cast).unwrap();
        assert!(visible.iter().any(|v| v["name"] == "User mix"));
        assert!(!visible.iter().any(|v| v["name"] == "Phone source"));
        let response = super::super::router(cast.clone())
            .oneshot(
                axum::http::Request::get("/api/sync/v1/playlists")
                    .header("x-amp-server", cast.server_id.as_str())
                    .header("x-amp-library", cast.library_id.as_deref().unwrap())
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let snapshot: Value = serde_json::from_slice(&bytes).unwrap();
        assert!(
            snapshot["documents"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["document"]["phone_sync"]["kind"] == "source")
        );
    }
    #[tokio::test]
    #[ignore = "requires FFmpeg; no hardware playback"]
    async fn remote_smart_playlist_streams_only_its_selected_folder() {
        let root = tempfile::tempdir().unwrap();
        for folder in ["allowed", "excluded"] {
            std::fs::create_dir(root.path().join(folder)).unwrap();
            let result = amp_core::command("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=1",
                ])
                .arg(root.path().join(folder).join("song.wav"))
                .output()
                .unwrap();
            assert!(result.status.success());
        }
        let mut rules = amp_core::show::Settings::default();
        let mut profile = rules.playlists[0].clone();
        profile.id = "remote".into();
        profile.folders = vec!["allowed".into()];
        profile.restrict_folders = true;
        profile.restrict_allowed = false;
        profile.allowed.clear();
        rules.playlists = vec![profile];
        rules.save(root.path()).unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        cast.sharing.store(true, Relaxed);
        let mut audio = cast.audio.subscribe();
        let result = router(cast.clone())
            .oneshot(
                Request::post("/api/smart/playlists/smart_remote/play")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(result.status(), 204);
        let bytes = tokio::time::timeout(std::time::Duration::from_secs(5), audio.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(!bytes.is_empty());
        let index = cast.station.lock().await.current_index.unwrap();
        assert!(cast.tracks[index].path.starts_with("allowed"));
        cast.shutdown().await;
    }
}
async fn play(
    State(cast): State<Arc<Cast>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !allowed(&cast, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let source = cast.clone();
    let selection = tokio::task::spawn_blocking(move || {
        lists(&source)?
            .into_iter()
            .find(|p| p["id"].as_str() == Some(&id))
            .ok_or_else(|| "Playlist unavailable".to_string())
    })
    .await;
    let value = match selection {
        Ok(Ok(value)) => value,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    if value["tracks"]
        .as_array()
        .is_none_or(|tracks| tracks.is_empty())
    {
        return (StatusCode::CONFLICT, "Playlist has no songs").into_response();
    }
    let _operation = cast.operation.lock().await;
    cast.shutdown().await;
    *cast.selection.lock().unwrap() = Some(value);
    super::start_unlocked(State(cast.clone()), headers).await
}
fn shared_track(cast: &Cast, id: usize) -> Result<&Track, StatusCode> {
    let lists = lists(cast).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if !lists.iter().any(|p| {
        p["tracks"]
            .as_array()
            .is_some_and(|a| a.iter().any(|i| i.as_u64() == Some(id as u64)))
    }) {
        return Err(StatusCode::NOT_FOUND);
    }
    cast.tracks.get(id).ok_or(StatusCode::NOT_FOUND)
}
async fn manifest(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !readable(&cast, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let work=tokio::task::spawn_blocking(move|| -> Result<Value,String> {
        let playlists=lists(&cast)?;
        let playback=amp_core::loudness::settings::load(&cast.root)?;
        let shared:std::collections::HashSet<u64>=playlists.iter().filter_map(|p|p["tracks"].as_array()).flatten().filter_map(Value::as_u64).collect();
        Ok(json!({"version":1,"server_id":cast.server_id,"station_id":cast.station_id,"library_id":cast.library_id,"name":cast.station_name,"playback":playback,"playlists":playlists,"tracks":cast.tracks.iter().enumerate().filter(|(id,_)|shared.contains(&(*id as u64))).map(|(id,t)|json!({"id":id,"title":t.title,"track_key":amp_core::show::song_id(t),"extension":t.path.extension().unwrap_or_default().to_string_lossy()})).collect::<Vec<_>>() }))
    }).await;
    match work {
        Ok(Ok(value)) => Json(value).into_response(),
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
pub(super) fn basic_tags(track: &Track) -> serde_json::Map<String, Value> {
    let mut tags = serde_json::Map::new();
    for key in [
        "title",
        "artist",
        "album",
        "album_artist",
        "genre",
        "genres",
        "year",
        "date",
        "track",
        "disc",
        "comment",
        "media_kind",
    ] {
        if let Some(value) = track.preparation.extensions.get(key) {
            tags.insert(key.to_string(), value.clone());
        }
    }
    if amp_core::music_annotations::validate(&track.preparation).is_ok() {
        let categories = amp_core::music_annotations::Category::ALL
            .iter()
            .map(|&category| {
                (
                    category.id().to_owned(),
                    json!(amp_core::music_annotations::marked(
                        &track.preparation,
                        category
                    )),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        tags.insert("track_annotations".into(), Value::Object(categories));
        if let Some(value) = track.preparation.extensions.get("track_notes") {
            tags.insert("track_notes".into(), value.clone());
        }
    }
    // Scanner keys are Lofty ItemKey names, not the manual extension names.
    // Project only known ordinary tags; an explicit manual value (including empty) wins.
    if let Some(embedded) = track.preparation.extensions.get("embedded_tags") {
        for (key, source) in [
            ("title", "TrackTitle"),
            ("artist", "TrackArtist"),
            ("album", "AlbumTitle"),
            ("album_artist", "AlbumArtist"),
            ("date", "RecordingDate"),
            ("year", "Year"),
            ("track", "TrackNumber"),
            ("disc", "DiscNumber"),
            ("comment", "Comment"),
        ] {
            if tags.contains_key(key) {
                continue;
            }
            let Some(values) = embedded.get(source).and_then(Value::as_array) else {
                continue;
            };
            let mut text = Vec::new();
            for value in values
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                if !text.contains(&value) {
                    text.push(value);
                }
            }
            if !text.is_empty() {
                tags.insert(key.into(), json!(text.join("; ")));
            }
        }
    }
    let genres = amp_core::genres::values(&track.preparation);
    if !genres.is_empty() {
        tags.entry("genre")
            .or_insert_with(|| json!(genres.join("; ")));
        tags.insert("genres".into(), json!(genres));
    }
    tags.insert(
        "content_advisory".into(),
        json!(amp_core::content_advisory::classification(
            &track.preparation
        )),
    );
    tags.entry("title").or_insert_with(|| json!(track.title));
    tags
}

// Basic playback has no dependency on a preparation record, its revision or schema.
// Tags come from the already-loaded catalog snapshot; only non-DJ fields cross this API.
async fn basic_metadata(
    State(cast): State<Arc<Cast>>,
    Path(id): Path<usize>,
    headers: HeaderMap,
) -> Response {
    if !readable(&cast, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let work = tokio::task::spawn_blocking(move || -> Result<Value, StatusCode> {
        let track = shared_track(&cast, id)?;
        let path = amp_core::resolve(&cast.root, &track.path).map_err(|_| StatusCode::NOT_FOUND)?;
        let before = std::fs::metadata(&path).map_err(|_| StatusCode::NOT_FOUND)?;
        let mut file = std::fs::File::open(&path).map_err(|_| StatusCode::NOT_FOUND)?;
        let mut hasher = Sha256::new();
        let mut buffer = [0; 65536];
        let mut size = 0u64;
        loop {
            let n = std::io::Read::read(&mut file, &mut buffer).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            if n == 0 { break; }
            size += n as u64;
            hasher.update(&buffer[..n]);
        }
        let after = std::fs::metadata(&path).map_err(|_| StatusCode::NOT_FOUND)?;
        if before.len() != size || before.len() != after.len() || before.modified().ok() != after.modified().ok() {
            return Err(StatusCode::CONFLICT);
        }
        let tags = basic_tags(track);
        Ok(json!({"version":1,"id":id,"title":tags.get("title").and_then(Value::as_str).unwrap_or(&track.title),"server_id":cast.server_id,"station_id":cast.station_id,"library_id":cast.library_id,"bytes":size,"sha256":format!("{:x}",hasher.finalize()),"track_key":amp_core::show::song_id(track),"tags":tags}))
    }).await;
    match work {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(code)) => code.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn metadata(
    State(cast): State<Arc<Cast>>,
    Path(id): Path<usize>,
    headers: HeaderMap,
) -> Response {
    if !readable(&cast, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let work=tokio::task::spawn_blocking(move||->Result<Value,StatusCode>{
        let track=shared_track(&cast,id)?; let path=amp_core::resolve(&cast.root,&track.path).map_err(|_|StatusCode::NOT_FOUND)?;
        let (preparation,revision)=amp_core::preparation::load_with_revision(&path).map_err(|_|StatusCode::UNPROCESSABLE_ENTITY)?;
        let before=std::fs::metadata(&path).map_err(|_|StatusCode::NOT_FOUND)?;
        let mut file=std::fs::File::open(&path).map_err(|_|StatusCode::NOT_FOUND)?;
        let mut hasher=Sha256::new(); let mut buffer=[0;65536]; let mut size=0u64;
        loop {let n=std::io::Read::read(&mut file,&mut buffer).map_err(|_|StatusCode::SERVICE_UNAVAILABLE)?;if n==0 {break;} size+=n as u64;hasher.update(&buffer[..n]);}
        if amp_core::preparation::revision(&path)!=revision {return Err(StatusCode::CONFLICT);}
        let checksum=format!("{:x}",hasher.finalize());
        let after=std::fs::metadata(&path).map_err(|_|StatusCode::NOT_FOUND)?;
        if before.len()!=after.len()||before.modified().ok()!=after.modified().ok(){return Err(StatusCode::CONFLICT);}
        let preparation_current=preparation.source_sha256.as_deref().is_none_or(|saved|saved==checksum);
        let metadata_revision=amp_core::coordination::revision(&serde_json::to_value(&preparation).map_err(|_|StatusCode::UNPROCESSABLE_ENTITY)?);
        Ok(json!({"version":1,"id":id,"title":track.title,"server_id":cast.server_id,"station_id":cast.station_id,"library_id":cast.library_id,"bytes":size,"sha256":checksum,"track_key":amp_core::show::song_id(track),"preparation_current":preparation_current,"revision":metadata_revision,"preparation":preparation}))
    }).await;
    match work {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(code)) => code.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}
async fn audio(
    State(cast): State<Arc<Cast>>,
    Path(id): Path<usize>,
    headers: HeaderMap,
    method: axum::http::Method,
) -> Response {
    if !readable(&cast, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let location = tokio::task::spawn_blocking(move || {
        let t = shared_track(&cast, id)?;
        amp_core::resolve(&cast.root, &t.path).map_err(|_| StatusCode::NOT_FOUND)
    })
    .await;
    let path = match location {
        Ok(Ok(p)) => p,
        Ok(Err(code)) => return code.into_response(),
        _ => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let mime = match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        "m4a" | "m4b" | "mp4" => "audio/mp4",
        "aac" => "audio/aac",
        _ => "application/octet-stream",
    };
    let mut file = match tokio::fs::File::open(path).await {
        Ok(f) => f,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let size = match file.metadata().await {
        Ok(m) => m.len(),
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let range = if method == axum::http::Method::GET && !headers.contains_key("if-range") {
        match headers
            .get("range")
            .and_then(|v| v.to_str().ok())
            .map(|value| byte_range(value, size))
            .transpose()
        {
            Ok(value) => value.flatten(),
            Err(()) => {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header("content-range", format!("bytes */{size}"))
                    .body(Body::empty())
                    .unwrap();
            }
        }
    } else {
        None
    };
    let (start, length) = range.map_or((0, size), |(start, end)| (start, end - start + 1));
    use tokio::io::AsyncSeekExt;
    if start > 0 && file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let mut remaining = length;
    let stream = async_stream::stream! {
        let mut buffer=vec![0;65536];
        while remaining>0 {let limit=remaining.min(buffer.len() as u64) as usize;
            match file.read(&mut buffer[..limit]).await {
                Ok(0)=>{yield Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof,"Shared audio changed during transfer"));break;},
                Ok(n)=>{remaining-=n as u64;yield Ok::<Bytes,std::io::Error>(Bytes::copy_from_slice(&buffer[..n]));},
                Err(e)=>{yield Err(e);break;}
            }
        }
    };
    let mut response = Response::builder()
        .status(if range.is_some() {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        })
        .header("content-type", mime)
        .header("accept-ranges", "bytes")
        .header("content-length", length)
        .header("cache-control", "no-store");
    if let Some((start, end)) = range {
        response = response.header("content-range", format!("bytes {start}-{end}/{size}"));
    }
    response.body(Body::from_stream(stream)).unwrap()
}

// Multiple ranges/unknown units are deliberately ignored (full response), not
// incorrectly represented as a single partial response. If-Range is ignored
// until a strong validator is available, so changed files cannot be stitched.
fn byte_range(value: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = value.strip_prefix("bytes=") else {
        return Ok(None);
    };
    if spec.contains(',') {
        return Ok(None);
    }
    let (first, last) = spec.trim().split_once('-').ok_or(())?;
    if size == 0 {
        return Err(());
    }
    let (start, end) = if first.is_empty() {
        let suffix = last.parse::<u64>().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        (size.saturating_sub(suffix), size - 1)
    } else {
        let start = first.parse::<u64>().map_err(|_| ())?;
        let end = if last.is_empty() {
            size - 1
        } else {
            last.parse::<u64>().map_err(|_| ())?.min(size - 1)
        };
        (start, end)
    };
    if start >= size || start > end {
        return Err(());
    }
    Ok(Some((start, end)))
}
#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt;
    #[tokio::test]
    async fn shared_audio_supports_seeking_head_and_unsatisfiable_ranges() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("song.mp3"), b"0123456789").unwrap();
        amp_core::show::Settings::default()
            .save(dir.path())
            .unwrap();
        let cast = Cast::new(dir.path().into(), amp_core::scan(dir.path()).unwrap(), None);
        cast.sharing.store(true, Relaxed);
        let app = router(cast);
        for (range, status, body) in [
            ("bytes=2-4", 206, "234"),
            ("bytes=-3", 206, "789"),
            ("bytes=8-", 206, "89"),
            ("bytes=0-999", 206, "0123456789"),
            ("bytes=20-", 416, ""),
            ("bytes=0-1,4-5", 200, "0123456789"),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::get("/api/smart/tracks/0/audio")
                        .header("range", range)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), status, "{range}");
            assert_eq!(
                &axum::body::to_bytes(response.into_body(), 100)
                    .await
                    .unwrap()[..],
                body.as_bytes()
            );
        }
        let response = app
            .oneshot(
                Request::head("/api/smart/tracks/0/audio")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.headers()["content-type"], "audio/mpeg");
        assert_eq!(response.headers()["content-length"], "10");
        assert!(
            axum::body::to_bytes(response.into_body(), 100)
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(byte_range("bytes=0-0", 0), Err(()));
        assert_eq!(byte_range("bytes=-0", 10), Err(()));
    }
    #[test]
    fn basic_advisory_uses_shared_conservative_classification() {
        let mut track = Track {
            path: "song.mp3".into(),
            title: "Song".into(),
            preparation: amp_core::Preparation::default(),
        };
        assert_eq!(basic_tags(&track)["content_advisory"], "Unknown");
        track.preparation.extensions.insert(
            "embedded_tags".into(),
            json!({"ParentalAdvisory":["2"], "Bpm":["128"]}),
        );
        assert_eq!(basic_tags(&track)["content_advisory"], "Clean");
        amp_core::content_advisory::set_manual(
            &mut track.preparation,
            amp_core::content_advisory::Classification::Explicit,
        );
        assert_eq!(basic_tags(&track)["content_advisory"], "Explicit");
        amp_core::content_advisory::set_manual(
            &mut track.preparation,
            amp_core::content_advisory::Classification::Unknown,
        );
        assert_eq!(
            basic_tags(&track)["content_advisory"],
            "Unknown",
            "manual Unknown must defeat embedded Clean"
        );
        track.preparation.extensions.remove("content_advisory");
        track.preparation.extensions.insert(
            "embedded_tags".into(),
            json!({"ParentalAdvisory":["2","1"]}),
        );
        let tags = basic_tags(&track);
        assert_eq!(tags["content_advisory"], "Unknown");
        assert!(!tags.contains_key("embedded_tags"));
        assert!(!tags.contains_key("bpm"));
    }

    #[test]
    fn basic_tags_include_scanned_metadata_without_exposing_analysis() {
        let mut preparation = amp_core::Preparation::default();
        preparation.extensions.insert(
            "embedded_tags".into(),
            json!({
                "TrackTitle":["Embedded title"], "TrackArtist":["First artist","Second artist"],
                "AlbumTitle":["Real album"], "AlbumArtist":["Album artist"],
                "RecordingDate":["2024-03-12"], "TrackNumber":["7"], "DiscNumber":["2"],
                "Comment":["Ordinary note"], "Bpm":["128"], "InitialKey":["8A"]
            }),
        );
        preparation
            .extensions
            .insert("embedded_genres".into(), json!(["Rnb", "House"]));
        preparation
            .extensions
            .insert("analysis".into(), json!({"secret_dj_data":true}));
        let mut track = Track {
            path: "song.mp3".into(),
            title: "Catalog title".into(),
            preparation,
        };
        amp_core::music_annotations::set(
            &mut track.preparation,
            amp_core::music_annotations::Category::Clip,
            true,
        );
        track
            .preparation
            .extensions
            .insert("track_notes".into(), json!("Event intro"));
        let tags = basic_tags(&track);
        assert_eq!(tags["track_annotations"]["clip"], true);
        assert_eq!(tags["track_notes"], "Event intro");
        track
            .preparation
            .extensions
            .insert("track_notes".into(), json!("x".repeat(4097)));
        let rejected = basic_tags(&track);
        assert!(!rejected.contains_key("track_notes"));
        assert!(!rejected.contains_key("track_annotations"));
        track
            .preparation
            .extensions
            .insert("track_notes".into(), json!("Event intro"));
        assert_eq!(tags["artist"], "First artist; Second artist");
        assert_eq!(tags["album"], "Real album");
        assert_eq!(tags["album_artist"], "Album artist");
        assert_eq!(tags["date"], "2024-03-12");
        assert_eq!(tags["track"], "7");
        assert_eq!(tags["disc"], "2");
        assert_eq!(tags["comment"], "Ordinary note");
        assert_eq!(tags["title"], "Embedded title");
        assert_eq!(tags["genres"], json!(["R&B", "house"]));
        for key in ["embedded_tags", "analysis", "bpm", "key", "InitialKey"] {
            assert!(!tags.contains_key(key));
        }
        track
            .preparation
            .extensions
            .insert("title".into(), json!("Manual title"));
        track
            .preparation
            .extensions
            .insert("artist".into(), json!("Manual artist"));
        track
            .preparation
            .extensions
            .insert("album".into(), json!("Manual album"));
        track
            .preparation
            .extensions
            .insert("genre".into(), json!("Rock"));
        let tags = basic_tags(&track);
        assert_eq!(tags["artist"], "Manual artist");
        assert_eq!(tags["album"], "Manual album");
        assert_eq!(tags["genres"], json!(["Rock"]));
        assert_eq!(tags["title"], "Manual title");
        track
            .preparation
            .extensions
            .insert("artist".into(), json!(""));
        assert_eq!(
            basic_tags(&track)["artist"],
            "",
            "intentional manual clearing must not resurrect embedded tags"
        );
    }

    #[tokio::test]
    async fn basic_metadata_does_not_require_or_expose_dj_preparation() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("song.mp3"), b"original audio bytes").unwrap();
        amp_core::show::Settings::default()
            .save(dir.path())
            .unwrap();
        let library = amp_core::scan(dir.path()).unwrap();
        let cast = Cast::new(dir.path().into(), library, Some("access".into()));
        cast.sharing.store(true, Relaxed);
        // Broken optional preparation must not prevent basic playback metadata.
        std::fs::write(amp_core::sidecar(&dir.path().join("song.mp3")), b"invalid").unwrap();
        let app = router(cast);
        let request = |path| {
            Request::get(path)
                .header("x-amp-password", "access")
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            app.clone()
                .oneshot(
                    Request::get("/api/smart/tracks/0/basic")
                        .header("x-amp-password", "wrong")
                        .body(Body::empty())
                        .unwrap()
                )
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let response = app
            .clone()
            .oneshot(request("/api/smart/tracks/0/basic"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let basic: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            basic["sha256"],
            format!("{:x}", Sha256::digest(b"original audio bytes"))
        );
        assert_eq!(basic["bytes"], 20);
        assert!(basic["track_key"].as_str().unwrap().starts_with("song_"));
        for field in [
            "preparation",
            "preparation_current",
            "revision",
            "stems",
            "bpm",
            "cues",
        ] {
            assert!(basic.get(field).is_none(), "DJ field leaked: {field}");
        }
        assert_eq!(
            app.oneshot(request("/api/smart/tracks/0/preparation"))
                .await
                .unwrap()
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[tokio::test]
    async fn sharing_is_opt_in_authenticated_and_copies_originals_with_cues() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("song.mp3"), b"original audio bytes").unwrap();
        let mut prep = amp_core::Preparation {
            bpm: Some(128.),
            manual_override: true,
            ..Default::default()
        };
        prep.manual_cues.push(amp_core::preparation::Cue {
            id: "my-drop".into(),
            label: "My drop".into(),
            seconds: 12.,
            number: Some(3),
            ..Default::default()
        });
        prep.source_sha256 = Some(format!("{:x}", Sha256::digest(b"original audio bytes")));
        amp_core::preparation::save(dir.path(), std::path::Path::new("song.mp3"), &prep).unwrap();
        amp_core::show::Settings::default()
            .save(dir.path())
            .unwrap();
        let library = amp_core::scan(dir.path()).unwrap();
        std::fs::create_dir_all(dir.path().join("ampdj/playlists")).unwrap();
        amp_core::Playlist {
            song_references: Vec::new(),
            companion_available: false,
            sync: None,
            version: 1,
            name: "My saved playlist".into(),
            tracks: vec!["song.mp3".into(), "song.mp3".into()],
        }
        .save_in_library(&dir.path().join("ampdj/playlists/test.json"), dir.path())
        .unwrap();
        let cast = Cast::new(dir.path().into(), library, Some("access".into()));
        let app = router(cast.clone());
        let request = |path: &str, password: &str| {
            Request::get(path)
                .header("x-amp-password", password)
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            app.clone()
                .oneshot(request("/api/smart/manifest", "access"))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        cast.sharing.store(true, Relaxed);
        assert_eq!(
            app.clone()
                .oneshot(request("/api/smart/manifest", "wrong"))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let response = app
            .clone()
            .oneshot(request("/api/smart/manifest", "access"))
            .await
            .unwrap();
        let value: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert!(
            value["playlists"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["kind"] == "smart")
        );
        let regular = value["playlists"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["kind"] == "playlist")
            .unwrap();
        assert_eq!(regular["tracks"].as_array().unwrap().len(), 2);
        let response = app
            .clone()
            .oneshot(request("/api/smart/tracks/0/metadata", "access"))
            .await
            .unwrap();
        let metadata: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(metadata["preparation"]["manual_cues"][0]["id"], "my-drop");
        assert!(metadata["track_key"].as_str().unwrap().starts_with("song_"));
        assert!(metadata["revision"].is_object());
        let response = app
            .clone()
            .oneshot(request("/api/smart/tracks/0/preparation", "access"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let explicit: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            metadata, explicit,
            "legacy and explicit DJ preparation contracts retain the same identities/revisions"
        );
        let response = app
            .clone()
            .oneshot(request("/api/smart/tracks/0/basic", "access"))
            .await
            .unwrap();
        let basic: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        for key in [
            "track_key",
            "sha256",
            "bytes",
            "server_id",
            "station_id",
            "library_id",
        ] {
            assert_eq!(basic[key], metadata[key], "identity mismatch: {key}");
        }
        assert_eq!(basic["tags"]["title"], "song");

        std::fs::write(dir.path().join("song.mp3"), b"changed audio bytes").unwrap();
        let changed = app
            .clone()
            .oneshot(request("/api/smart/tracks/0/metadata", "access"))
            .await
            .unwrap();
        assert_eq!(changed.status(), StatusCode::OK);
        let changed: Value = serde_json::from_slice(
            &axum::body::to_bytes(changed.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(changed["preparation_current"], false);
        assert_eq!(changed["preparation"]["manual_cues"][0]["id"], "my-drop");
        std::fs::write(dir.path().join("song.mp3"), b"original audio bytes").unwrap();

        let response = app
            .clone()
            .oneshot(request("/api/smart/tracks/0/audio", "access"))
            .await
            .unwrap();
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap()
                .as_ref(),
            b"original audio bytes"
        );
        assert_eq!(
            app.oneshot(request("/api/smart/tracks/999/audio", "access"))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            amp_core::preparation::load(&dir.path().join("song.mp3"))
                .unwrap()
                .manual_cues[0]
                .seconds,
            12.
        );
    }
}

#[cfg(test)]
mod catalog_station_tests {
    use super::*;
    #[test]
    fn server_clean_selection_excludes_explicit_and_unknown_after_saved_rule_reload() {
        use amp_core::content_advisory::{Classification, set_manual};
        let root = tempfile::tempdir().unwrap();
        let mut settings = amp_core::show::Settings::default();
        settings.playlists[0]
            .filters
            .push(amp_core::smart_filters::Filter::new(
                amp_core::smart_filters::Field::Clean,
            ));
        settings.save(root.path()).unwrap();
        let mut library = amp_core::scan(root.path()).unwrap();
        for (i, advisory) in [
            Classification::Clean,
            Classification::Explicit,
            Classification::Unknown,
        ]
        .into_iter()
        .enumerate()
        {
            let mut preparation = amp_core::Preparation::default();
            set_manual(&mut preparation, advisory);
            library.tracks.push(Track {
                path: format!("{i}.mp3").into(),
                title: "Clean radio edit".into(),
                preparation,
            });
        }
        let cast = Cast::new(root.path().into(), library, None);
        let sources = lists(&cast).unwrap();
        let smart = sources.iter().find(|v| v["kind"] == "smart").unwrap();
        assert_eq!(smart["tracks"], json!([0]));
        assert_eq!(smart["rules"]["filters"][0]["field"], "Clean");
    }
    #[test]
    fn station_sources_read_database_documents_without_loose_json() {
        let root = tempfile::tempdir().unwrap();
        amp_core::show::Settings::default()
            .save(root.path())
            .unwrap();
        let normal = root.path().join("ampdj/playlists/test.json");
        amp_core::Playlist {
            song_references: Vec::new(),
            companion_available: false,
            sync: None,
            version: 1,
            name: "Saved normal".into(),
            tracks: vec![],
        }
        .save_in_library(&normal, root.path())
        .unwrap();
        amp_core::catalog_db::compact(root.path()).unwrap();
        assert!(
            amp_core::catalog_db::read(&root.path().join("ampdj/smart-playlists.json"))
                .unwrap()
                .is_some()
        );
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let sources = lists(&cast).unwrap();
        assert!(sources.iter().any(|p| p["name"] == "Demo"));
        assert!(sources.iter().any(|p| p["name"] == "Saved normal"));
    }
}

#[cfg(test)]
mod normal_metadata_tests {
    use super::*;
    fn song(path: &str, artist: &str, title: &str, version: Option<&str>) -> amp_core::Track {
        let mut preparation = amp_core::Preparation::default();
        preparation
            .extensions
            .insert("artist".into(), json!(artist));
        if let Some(version) = version {
            preparation
                .extensions
                .insert("version".into(), json!(version));
        }
        amp_core::Track {
            path: path.into(),
            title: title.into(),
            preparation,
        }
    }
    #[test]
    fn cold_tags_recover_only_verified_moved_cues() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("ampdj/tracks/Old")).unwrap();
        std::fs::create_dir(root.join("New")).unwrap();
        let audio = root.join("New/Song.mp3");
        std::fs::write(&audio, b"generated fixture").unwrap();
        let hash = amp_core::preparation::fingerprint(&audio).unwrap();
        let prior = json!({"cue_in":0.0,"source_sha256":hash,"manual_cues":[{"id":"drop","kind":"cue","label":"Test","seconds":1.5}]});
        std::fs::write(
            root.join("ampdj/tracks/Old/Song.mp3.json"),
            prior.to_string(),
        )
        .unwrap();
        let mut track = song("New/Song.mp3", "", "Song", None);
        track.preparation.extensions.remove("artist");
        track.preparation.extensions.insert(
            "embedded_tags".into(),
            json!({"TrackArtist":["Test Band"],"TrackTitle":["Song"]}),
        );
        let mut library = amp_core::scan(&root).unwrap();
        library.tracks = vec![track];
        let cast = Cast::new(root, library, None);
        let raw = json!({"_amp_names":{"Old/Song.mp3":{"artist":"Test Band","title":"Song","version":""}}});
        let entries = [PathBuf::from("Old/Song.mp3")];
        assert_eq!(Placer::new(&cast).place(&entries, &raw), vec![0]);
        assert_eq!(
            moved_cues(&cast, &entries[0], 0).unwrap()["manual_cues"][0]["seconds"],
            1.5
        );
        std::fs::write(&audio, b"different version").unwrap();
        assert!(moved_cues(&cast, &entries[0], 0).is_none());
    }
    #[test]
    fn a_moved_song_stays_in_its_playlist_and_versions_stay_apart() {
        let root = tempfile::tempdir().unwrap();
        // RC62 check 4.8: Old/Song.mp3 moved to New/Song.mp3, then a cold rescan.
        let tracks = vec![
            song("New/Song.mp3", "Band", "Song", None),
            song("Live/Song (Live).mp3", "Band", "Song", Some("Live")),
            song("Old/Finale.mp3", "Band", "Finale", None),
        ];
        let library = amp_core::Library {
            tracks,
            tree: amp_core::Folder {
                name: String::new(),
                folders: Vec::new(),
                tracks: Vec::new(),
            },
        };
        let cast = Cast::new(root.path().into(), library, None);
        let document = json!({"_amp_names": {
            "Old/Song.mp3": {"artist":"Band","title":"Song","version":""},
            "Live/Song (Live).mp3": {"artist":"Band","title":"Song","version":"Live"},
            "Old/Finale.mp3": {"artist":"Band","title":"Finale","version":""},
            "Old/Gone.mp3": {"artist":"Band","title":"Gone","version":""}
        }});
        let entries: Vec<PathBuf> = [
            "Old/Song.mp3",
            "Live/Song (Live).mp3",
            "Old/Finale.mp3",
            "Old/Gone.mp3",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        // Order kept; the moved Original finds New/Song.mp3, not the Live one;
        // a song that's gone stays unavailable.
        assert_eq!(Placer::new(&cast).place(&entries, &document), vec![0, 1, 2]);
        // Without saved names nothing is guessed.
        assert_eq!(Placer::new(&cast).place(&entries, &json!({})), vec![1, 2]);
    }
    #[test]
    fn two_copies_of_the_same_song_are_not_guessed_between() {
        let root = tempfile::tempdir().unwrap();
        let library = amp_core::Library {
            tracks: vec![
                song("A/Song.mp3", "Band", "Song", None),
                song("B/Song.mp3", "Band", "Song", None),
            ],
            tree: amp_core::Folder {
                name: String::new(),
                folders: Vec::new(),
                tracks: Vec::new(),
            },
        };
        let cast = Cast::new(root.path().into(), library, None);
        let document =
            json!({"_amp_names": {"Old/Song.mp3": {"artist":"Band","title":"Song","version":""}}});
        assert!(
            Placer::new(&cast)
                .place(&[PathBuf::from("Old/Song.mp3")], &document)
                .is_empty()
        );
    }
    #[test]
    fn oversized_raw_normal_document_is_rejected_without_rewriting_it() {
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            None,
        );
        let file = root.path().join("oversized.json");
        let bytes = vec![b' '; 4 * 1024 * 1024 + 1];
        std::fs::write(&file, &bytes).unwrap();
        assert!(normal_playlist(&cast, &file).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
    }
}
