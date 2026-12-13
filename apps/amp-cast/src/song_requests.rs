//! Explicit requests target the running server DJ, never browser playback.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::VecDeque;

#[derive(Serialize)]
pub(super) struct Queue {
    epoch: String,
    owner: u64,
    pending: VecDeque<Request>,
    seen: VecDeque<Request>,
}
#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    id: String,
    song: PathBuf,
    library_id: String,
    session: u64,
    epoch: String,
}
impl Default for Queue {
    fn default() -> Self {
        Self {
            epoch: amp_core::coordination::token(),
            owner: 0,
            pending: Default::default(),
            seen: Default::default(),
        }
    }
}
impl Queue {
    fn add(&mut self, request: Request) -> Result<(), &'static str> {
        if request.epoch != self.epoch {
            return Err("Request host restarted. Refresh Requests.");
        }
        if self.owner != request.session {
            self.owner = request.session;
            self.pending.clear();
            self.seen.clear();
        }
        if let Some(previous) = self.seen.iter().find(|r| r.id == request.id) {
            return if *previous == request {
                Ok(())
            } else {
                Err("Request identity reused")
            };
        }
        if self.pending.len() >= 100 {
            return Err("Request queue is full");
        }
        self.pending.push_back(request.clone());
        self.seen.push_back(request);
        if self.seen.len() > 256 {
            self.seen.pop_front();
        }
        Ok(())
    }
    fn take(&mut self, owner: u64) -> Option<Request> {
        (self.owner == owner)
            .then(|| self.pending.pop_front())
            .flatten()
    }
}
pub fn routes() -> Router<Arc<Cast>> {
    Router::new().route("/api/station/requests", get(list).post(add))
}
async fn list(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.can_read(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let station = cast.station.lock().await;
    let Ok(queue) = cast.requests.lock() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Request queue unavailable").into_response();
    };
    Json(json!({"session":station.generation,"epoch":queue.epoch,"library_id":cast.library_id,"available":station.running && station.source=="smart_radio","message":if station.source=="live_dj" {"This server is receiving live audio. Open Remote Control for the sending DJ device to request its songs."} else {"This host is not running an automatic DJ mix. Open its DJ source, then refresh Requests."},"host":format!("{} · {}",super::casting::host_label(),cast.station_name),"pending":if queue.owner==station.generation {queue.pending.iter().map(|r|json!({"id":r.id,"song":r.song})).collect::<Vec<_>>()} else {vec![]}})).into_response()
}
async fn add(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(request): Json<Request>,
) -> Response {
    if !cast.device_write_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let station = cast.station.lock().await;
    if !station.running
        || station.source != "smart_radio"
        || station.generation != request.session
        || cast.library_id.as_deref() != Some(&request.library_id)
    {
        return (
            StatusCode::CONFLICT,
            "The server DJ changed or is not playing. Refresh Requests.",
        )
            .into_response();
    }
    let track = cast.tracks.iter().find(|t| t.path == request.song);
    if request.id.is_empty() || request.id.len() > 128 || track.is_none() {
        return (
            StatusCode::BAD_REQUEST,
            "Choose a song from this host library",
        )
            .into_response();
    }
    let Ok(selection) = cast.selection.lock() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Playlist rules unavailable",
        )
            .into_response();
    };
    if let Some(value) = selection
        .as_ref()
        .and_then(|v| v.get("rules"))
        .filter(|v| !v.is_null())
    {
        let Ok(rules) = serde_json::from_value::<amp_core::show::SmartPlaylist>(value.clone())
        else {
            return (
                StatusCode::CONFLICT,
                "Current playlist rules are unreadable",
            )
                .into_response();
        };
        let Some(track) = track else {
            return (StatusCode::BAD_REQUEST, "Song unavailable").into_response();
        };
        if rules.excluded.contains(&amp_core::show::song_id(track))
            || !rules.filters.iter().all(|filter| filter.matches(track))
            || (!rules.genres.is_empty()
                && !amp_core::genres::matches(&rules.genres, &track.preparation))
        {
            return (
                StatusCode::BAD_REQUEST,
                "That song does not match this playlist's filters or is excluded",
            )
                .into_response();
        }
    }
    let Ok(mut queue) = cast.requests.lock() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Request queue unavailable").into_response();
    };
    match queue.add(request) {
        Ok(())=>Json(json!({"ok":true,"status":"Requested for the next available DJ selection; already staged audio is kept"})).into_response(),
        Err(error)=>(StatusCode::CONFLICT,error).into_response(),
    }
}
pub(super) fn take(cast: &Cast, owner: u64) -> Result<Option<usize>, String> {
    let request = cast
        .requests
        .lock()
        .map_err(|_| "Request queue unavailable")?
        .take(owner);
    request
        .map(|r| {
            if cast.library_id.as_deref() != Some(&r.library_id) {
                return Err("Requested library changed".into());
            }
            cast.tracks
                .iter()
                .position(|t| t.path == r.song)
                .ok_or_else(|| "Requested song is no longer in this library".into())
        })
        .transpose()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn request(id: &str, session: u64) -> Request {
        Request {
            id: id.into(),
            song: "song.mp3".into(),
            library_id: "library".into(),
            session,
            epoch: "epoch".into(),
        }
    }
    #[test]
    fn requests_are_idempotent_bounded_and_cannot_cross_playback_sessions() {
        let mut q = Queue {
            epoch: "epoch".into(),
            ..Default::default()
        };
        q.add(request("one", 1)).unwrap();
        q.add(request("one", 1)).unwrap();
        let mut stale = request("restarted-host", 2);
        stale.epoch = "old-process".into();
        assert!(q.add(stale).is_err());
        assert!(q.take(2).is_none());
        assert_eq!(q.take(1).unwrap().id, "one");
        q.add(request("one", 1)).unwrap();
        assert!(q.take(1).is_none());
        let mut changed = request("one", 1);
        changed.song = "other.mp3".into();
        assert!(q.add(changed).is_err());
        q.add(request("new", 2)).unwrap();
        assert!(q.take(1).is_none());
        assert_eq!(q.take(2).unwrap().id, "new");
        for i in 0..100 {
            q.add(request(&format!("q{i}"), 2)).unwrap();
        }
        assert!(q.add(request("overflow", 2)).is_err());
    }
    #[tokio::test]
    async fn remote_request_search_selection_keeps_audio_and_rejects_foreign_or_stale_hosts() {
        use tower::ServiceExt;
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::Library {
                tracks: vec![amp_core::Track {
                    path: "song.mp3".into(),
                    title: "Outside playlist".into(),
                    preparation: Default::default(),
                }],
                tree: amp_core::Folder {
                    name: "fixture".into(),
                    folders: vec![],
                    tracks: vec![],
                },
            },
            Some("secret".into()),
        );
        {
            let mut station = cast.station.lock().await;
            station.running = true;
            station.source = "smart_radio".into();
            station.generation = 7;
            station.now_playing = Some("Current song".into());
        }
        let app = routes().with_state(cast.clone());
        let mut command = request("remote", 7);
        command.library_id = cast.library_id.clone().unwrap();
        command.epoch = cast.requests.lock().unwrap().epoch.clone();
        for (password, session, expected) in [
            ("wrong", 7, StatusCode::UNAUTHORIZED),
            ("secret", 6, StatusCode::CONFLICT),
            ("secret", 7, StatusCode::OK),
            ("secret", 7, StatusCode::OK),
        ] {
            command.session = session;
            let response = app
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method("POST")
                        .uri("/api/station/requests")
                        .header("x-amp-password", password)
                        .header("content-type", "application/json")
                        .body(Body::from(serde_json::to_vec(&command).unwrap()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
        assert_eq!(take(&cast, 7).unwrap(), Some(0));
        assert_eq!(take(&cast, 7).unwrap(), None);
        let station = cast.station.lock().await;
        assert!(station.running);
        assert_eq!(station.now_playing.as_deref(), Some("Current song"));
        assert_eq!(station.source, "smart_radio");
    }
}
