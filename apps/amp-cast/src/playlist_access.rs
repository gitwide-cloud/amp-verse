//! Playlist access belongs to the paired recipient and survives server restarts.
use super::*;
use amp_core::{coordination, playlist_sync_contract as contract};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io::Read};

const MAX_BYTES: u64 = 2 * 1024 * 1024;
const REQUEST_TTL: u64 = 7 * 24 * 60 * 60 * 1000;
const MAX_OPEN: usize = 50;
const MAX_LISTED: usize = 200;
type Failure = (StatusCode, &'static str);
const UNAVAILABLE: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "Playlist sharing is unavailable",
);
const MISSING: Failure = (
    StatusCode::NOT_FOUND,
    "Playlist sharing is unavailable for this item",
);
const FORBIDDEN: Failure = (
    StatusCode::FORBIDDEN,
    "Pair this device before sharing playlists",
);

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
struct Target {
    library: String,
    playlist: String,
    owner: String,
    generation: String,
}
impl Target {
    fn from_playlist(library: &str, id: &str, saved: &Value) -> Option<Self> {
        Some(Self {
            library: library.to_owned(),
            playlist: id.to_owned(),
            owner: contract::owner(saved)?.to_owned(),
            generation: saved.get(contract::SHARE_GENERATION)?.as_str()?.to_owned(),
        })
    }
}

#[derive(Deserialize, Serialize)]
struct Request {
    id: String,
    from: String,
    target: Target,
    created: u64,
    accepted: Option<bool>,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
struct Grant {
    recipient: String,
    target: Target,
}

#[derive(Deserialize, Serialize)]
struct Link {
    code_hash: String,
    target: Target,
}

#[derive(Default, Deserialize, Serialize)]
pub(super) struct AccessBook {
    requests: Vec<Request>,
    grants: Vec<Grant>,
    links: Vec<Link>,
}
impl AccessBook {
    fn load(path: &std::path::Path) -> Result<Self, Failure> {
        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err(UNAVAILABLE),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| UNAVAILABLE)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(UNAVAILABLE);
        }
        serde_json::from_slice(&bytes).map_err(|_| UNAVAILABLE)
    }

    pub(super) fn for_viewer(cast: &Cast, viewer: Option<&str>) -> Self {
        if viewer.is_none() {
            return Self::default();
        }
        config_dir(cast)
            .and_then(|dir| Self::load(&dir.join("playlist-access.json")))
            .unwrap_or_default()
    }

    pub(super) fn permits(&self, library: &str, id: &str, saved: &Value, viewer: &str) -> bool {
        Target::from_playlist(library, id, saved).is_some_and(|target| {
            self.grants
                .iter()
                .any(|grant| grant.recipient == viewer && grant.target == target)
        })
    }

    fn grant(&mut self, recipient: &str, target: Target) {
        let grant = Grant {
            recipient: recipient.to_owned(),
            target,
        };
        if !self.grants.contains(&grant) {
            self.grants.push(grant);
        }
    }

    fn prune_requests(&mut self, now: u64) {
        self.requests
            .retain(|r| now.saturating_sub(r.created) < REQUEST_TTL);
    }

    fn ask(&mut self, sender: &str, target: Target, now: u64) -> Result<String, Failure> {
        self.prune_requests(now);
        if self
            .grants
            .iter()
            .any(|grant| grant.recipient == sender && grant.target == target)
        {
            return Err((
                StatusCode::CONFLICT,
                "You already have access to this playlist",
            ));
        }
        if let Some(request) = self
            .requests
            .iter()
            .find(|r| r.from == sender && r.target == target && r.accepted.is_none())
        {
            return Ok(request.id.clone());
        }
        let open = self
            .requests
            .iter()
            .filter(|r| r.from == sender && r.accepted.is_none())
            .count();
        if open >= MAX_OPEN {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                "Wait for some playlist requests to be answered",
            ));
        }
        let id = coordination::token();
        self.requests.push(Request {
            id: id.clone(),
            from: sender.to_owned(),
            target,
            created: now,
            accepted: None,
        });
        Ok(id)
    }
}

fn config_dir(cast: &Cast) -> Result<PathBuf, Failure> {
    cast.config_dir
        .lock()
        .map_err(|_| UNAVAILABLE)?
        .clone()
        .ok_or(UNAVAILABLE)
}

fn verify(cast: &Cast, headers: &HeaderMap) -> Result<String, Failure> {
    let id = devices::verified(headers)
        .filter(|_| cast.can_read(headers))
        .ok_or(FORBIDDEN)?;
    if headers.get("x-amp-server").and_then(|v| v.to_str().ok()) != Some(cast.server_id.as_str())
        || headers.get("x-amp-library").and_then(|v| v.to_str().ok()) != cast.library_id.as_deref()
    {
        return Err(FORBIDDEN);
    }
    let dir = config_dir(cast)?;
    if cast.devices.status(&dir, id) != Some(devices::Status::Paired) {
        return Err(FORBIDDEN);
    }
    playlist_sync::verify_library(cast).map_err(|_| UNAVAILABLE)?;
    Ok(id.to_owned())
}

fn change<T>(
    cast: &Cast,
    edit: impl FnOnce(&mut AccessBook) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let path = config_dir(cast)?.join("playlist-access.json");
    let _lock = coordination::Lock::acquire(&path).map_err(|_| UNAVAILABLE)?;
    let mut book = AccessBook::load(&path)?;
    let result = edit(&mut book)?;
    if serde_json::to_vec_pretty(&book)
        .map_err(|_| UNAVAILABLE)?
        .len() as u64
        > MAX_BYTES
    {
        return Err((
            StatusCode::INSUFFICIENT_STORAGE,
            "Playlist sharing storage is full",
        ));
    }
    coordination::atomic_write(&path, &book).map_err(|_| UNAVAILABLE)?;
    cast.library_events.publish("playlists");
    Ok(result)
}

fn target(cast: &Cast, id: &str, visibility: contract::Visibility) -> Result<Target, Failure> {
    target_record(cast, id, visibility).map(|(target, _)| target)
}

fn target_record(
    cast: &Cast,
    id: &str,
    visibility: contract::Visibility,
) -> Result<(Target, String), Failure> {
    let saved = playlist_sync::sharing_source(cast, id)
        .map_err(|_| UNAVAILABLE)?
        .ok_or(MISSING)?;
    if saved.get(contract::VISIBILITY) != Some(&json!(visibility))
        || contract::is_phone_source_document(&saved)
    {
        return Err(MISSING);
    }
    let target = Target::from_playlist(cast.library_id.as_deref().ok_or(UNAVAILABLE)?, id, &saved)
        .ok_or(MISSING)?;
    let name = saved["name"].as_str().ok_or(MISSING)?.to_owned();
    Ok((target, name))
}

fn digest(code: &str) -> String {
    format!("{:x}", Sha256::digest(code.as_bytes()))
}

async fn task(work: impl FnOnce() -> Result<Value, Failure> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err((status, message))) => (status, Json(json!({"error":message}))).into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/requests", get(requests).post(ask))
        .route("/api/requests/{id}/answer", post(answer))
        .route("/api/playlist-links", post(link))
        .route("/api/playlist-links/open", post(open_link))
        .layer(axum::extract::DefaultBodyLimit::max(4096))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaylistId {
    document_id: String,
}

async fn ask(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(request): Json<PlaylistId>,
) -> Response {
    task(move || {
        let sender = verify(&cast, &headers)?;
        let target = target(&cast, &request.document_id, contract::Visibility::Unlisted)?;
        if target.owner == sender
            || cast.devices.status(&config_dir(&cast)?, &target.owner)
                != Some(devices::Status::Paired)
        {
            return Err(MISSING);
        }
        let id = change(&cast, |book| {
            book.ask(
                &sender,
                target,
                coordination::now().map_err(|_| UNAVAILABLE)?,
            )
        })?;
        Ok(json!({"id":id}))
    })
    .await
}

async fn requests(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    task(move || {
        let viewer = verify(&cast, &headers)?;
        let dir = config_dir(&cast)?;
        let mut book = AccessBook::load(&dir.join("playlist-access.json"))?;
        book.prune_requests(coordination::now().map_err(|_| UNAVAILABLE)?);
        let devices = cast.devices.summary(&dir);
        let mut visible = Vec::new();
        let mut sources = HashMap::new();
        let requests = book.requests.into_iter().rev().filter(|request| {
            request.target.library == cast.library_id.as_deref().unwrap_or_default()
                && (request.from == viewer || request.target.owner == viewer)
        });
        for request in requests.take(MAX_LISTED) {
            let other = if request.from == viewer { &request.target.owner } else { &request.from };
            let Some((name, devices::Status::Paired)) = devices.get(other) else { continue };
            let current = sources.entry(request.target.playlist.clone()).or_insert_with(|| {
                target_record(&cast, &request.target.playlist, contract::Visibility::Unlisted).ok()
            });
            let Some((scope, playlist_name)) = current.as_ref() else { continue };
            if scope != &request.target { continue; }
            visible.push(json!({"id":request.id,"from":request.from,"to":request.target.owner,
                "other_name":name,"document_id":request.target.playlist,"playlist_name":playlist_name,"created":request.created,"accepted":request.accepted}));
        }
        Ok(json!({"requests":visible}))
    }).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    share: bool,
}

async fn answer(
    State(cast): State<Arc<Cast>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
    Json(answer): Json<Answer>,
) -> Response {
    task(move || {
        let viewer = verify(&cast, &headers)?;
        change(&cast, |book| {
            book.prune_requests(coordination::now().map_err(|_| UNAVAILABLE)?);
            let request = book
                .requests
                .iter_mut()
                .find(|r| r.id == id && r.target.owner == viewer)
                .ok_or(MISSING)?;
            if request
                .accepted
                .is_some_and(|previous| previous != answer.share)
                || cast.devices.status(&config_dir(&cast)?, &request.from)
                    != Some(devices::Status::Paired)
                || target(
                    &cast,
                    &request.target.playlist,
                    contract::Visibility::Unlisted,
                )? != request.target
            {
                return Err(MISSING);
            }
            request.accepted = Some(answer.share);
            if answer.share {
                let recipient = request.from.clone();
                let target = request.target.clone();
                book.grant(&recipient, target);
            }
            Ok(json!({"id":id,"shared":answer.share}))
        })
    })
    .await
}

async fn link(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(request): Json<PlaylistId>,
) -> Response {
    task(move || {
        let owner = verify(&cast, &headers)?;
        let target = target(&cast, &request.document_id, contract::Visibility::Private)?;
        if target.owner != owner {
            return Err(MISSING);
        }
        let code = coordination::token();
        change(&cast, |book| {
            book.links.push(Link {
                code_hash: digest(&code),
                target,
            });
            Ok(json!({"code":code}))
        })
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenLink {
    code: String,
}

async fn open_link(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(request): Json<OpenLink>,
) -> Response {
    task(move || {
        let recipient = verify(&cast, &headers)?;
        let hash = digest(&request.code);
        change(&cast, |book| {
            let link = book
                .links
                .iter()
                .find(|link| link.code_hash == hash)
                .ok_or(MISSING)?;
            let target = target(&cast, &link.target.playlist, contract::Visibility::Private)?;
            if target != link.target
                || cast.devices.status(&config_dir(&cast)?, &target.owner)
                    != Some(devices::Status::Paired)
            {
                return Err(MISSING);
            }
            let id = target.playlist.clone();
            book.grant(&recipient, target);
            Ok(json!({"document_id":id}))
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(n: usize) -> Target {
        Target {
            library: "library".into(),
            playlist: format!("normal_{n}"),
            owner: "owner".into(),
            generation: "generation".into(),
        }
    }

    #[test]
    fn request_limit_counts_distinct_pending_items_and_expired_requests_free_slots() {
        let mut book = AccessBook::default();
        let first = book.ask("phone", playlist(0), 10).unwrap();
        assert_eq!(book.ask("phone", playlist(0), 11).unwrap(), first);
        for n in 1..MAX_OPEN {
            book.ask("phone", playlist(n), 11).unwrap();
        }
        assert_eq!(
            book.ask("phone", playlist(MAX_OPEN), 12).unwrap_err().0,
            StatusCode::TOO_MANY_REQUESTS
        );
        assert!(book.ask("other", playlist(0), 12).is_ok());
        assert!(
            book.ask("phone", playlist(MAX_OPEN), 11 + REQUEST_TTL)
                .is_ok()
        );
    }
}
