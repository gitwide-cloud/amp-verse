//! Explicit refresh requests use the existing queue and protected publication.
use super::*;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    library_id: String,
    scope: String,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    playlist_id: String,
    #[serde(default)]
    token: Option<String>,
}
pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/analysis/reanalyse", post(request))
        .route("/api/analysis/reanalyse/pause", post(pause))
        .layer(axum::extract::DefaultBodyLimit::max(65536))
}
fn plan(cast: &Cast, request: &Request) -> Result<(Vec<PathBuf>, String), String> {
    crate::playlist_sync::verify_library(cast)?;
    if cast.library_id.as_deref() != Some(request.library_id.as_str()) {
        return Err("Library changed; reopen re-analysis".into());
    }
    let folder = std::path::Path::new(&request.folder);
    if request.scope == "folder"
        && (folder.as_os_str().is_empty()
            || folder.is_absolute()
            || request.folder.contains(':')
            || folder
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_))))
    {
        return Err("Choose a folder inside this library".into());
    }
    if !matches!(request.scope.as_str(), "all" | "folder" | "playlist") {
        return Err("Choose All music, Folder or Playlist".into());
    }
    let list = if request.scope == "playlist" {
        Some(
            crate::sharing::contents_source(cast, &request.playlist_id, None)?
                .ok_or("Playlist is no longer available")?,
        )
    } else {
        None
    };
    let rules: Option<amp_core::show::SmartPlaylist> = list
        .as_ref()
        .filter(|list| list["kind"] == "smart")
        .map(|list| serde_json::from_value(list["rules"].clone()))
        .transpose()
        .map_err(|error| error.to_string())?;
    let selected: std::collections::HashSet<usize> = list
        .as_ref()
        .and_then(|list| list["tracks"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|index| index.as_u64().and_then(|index| usize::try_from(index).ok()))
        .collect();
    let mut seen = std::collections::HashSet::new();
    let paths: Vec<_> = cast
        .tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| amp_core::media_kind::is_music(&track.path, &track.preparation))
        .filter(|(index, track)| match request.scope.as_str() {
            "folder" => track.path.starts_with(folder),
            "playlist" => rules.as_ref().map_or_else(
                || selected.contains(index),
                |rules| amp_core::show::eligible(rules, track),
            ),
            _ => true,
        })
        .filter(|(_, track)| seen.insert(&track.path))
        .map(|(_, track)| track.path.clone())
        .collect();
    let token = format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_vec(&(&request.library_id, &paths)).map_err(|error| error.to_string())?
        )
    );
    Ok((paths, token))
}
async fn request(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(input): Json<Request>,
) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let host = cast.clone();
    let result=tokio::task::spawn_blocking(move ||->Result<Value,String>{
        let (paths,token)=plan(&host,&input)?;
        if let Some(confirmed)=input.token{
            if confirmed!=token{return Err("Selection changed; preview the count again".into());}
            if paths.is_empty(){return Err("No music songs match this selection".into());}
            let queued=host.refresh_analysis.enqueue_refresh(&host,&paths)?;
            host.library_events.publish("tasks");host.status_events.publish(crate::status_events::Topic::Status);
            Ok(json!({"queued":queued,"selected":paths.len(),"message":"Re-analysis queued. Manual and reviewed work stays protected."}))
        }else{Ok(json!({"count":paths.len(),"token":token,"estimate_seconds":null,"estimate_note":"Processing speed has not been measured for this engine and computer. Progress appears in the analysis queue.","preserves":["manual cues","reviewed beat grids","tags","playlists","dislikes"]}))}
    }).await;
    match result {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(message)) => (StatusCode::CONFLICT, Json(json!({"error":message}))).into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error":"Re-analysis request stopped. Existing preparation was kept."})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PauseRequest {
    library_id: String,
    paused: bool,
}
async fn pause(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(input): Json<PauseRequest>,
) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if cast.library_id.as_deref() != Some(input.library_id.as_str()) {
        return StatusCode::CONFLICT.into_response();
    }
    cast.refresh_analysis.pause(input.paused);
    cast.status_events
        .publish(crate::status_events::Topic::Status);
    Json(json!({"paused":input.paused})).into_response()
}
