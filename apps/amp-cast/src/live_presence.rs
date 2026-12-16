//! Presence belongs to a paired sender. Public updates carry only an invalidation counter.
use super::*;
use axum::{body::Bytes, extract::Query};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(120);
const FORBIDDEN: (StatusCode, &str) = (
    StatusCode::FORBIDDEN,
    "Pair this device to see live playback",
);

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Joinable {
    Anyone,
    Ask,
    #[default]
    Off,
}

#[derive(Clone, Deserialize, PartialEq, Eq, Serialize)]
struct NowPlaying {
    title: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    playlist: String,
}
impl NowPlaying {
    fn valid(&self) -> bool {
        !self.title.trim().is_empty()
            && [&self.title, &self.artist, &self.playlist]
                .into_iter()
                .all(|field| field.chars().count() <= 256 && !field.chars().any(char::is_control))
    }
}

#[derive(Deserialize)]
struct Update {
    now_playing: Option<NowPlaying>,
    #[serde(default)]
    joinable: Joinable,
}

struct Entry {
    now_playing: NowPlaying,
    joinable: Joinable,
    updated: Instant,
}

#[derive(Default)]
pub(super) struct Presence {
    entries: BTreeMap<String, Entry>,
    joins: BTreeMap<String, Join>,
}
impl Presence {
    fn retain_fresh(&mut self, now: Instant) {
        self.entries
            .retain(|_, value| now.duration_since(value.updated) < TTL);
        for request in self.joins.values_mut() {
            if request.ended.is_none()
                && !self
                    .entries
                    .get(&request.host)
                    .is_some_and(|host| host.joinable != Joinable::Off)
            {
                request.offer = None;
                request.ended = Some("left");
                request.changed = now;
            }
        }
        self.joins.retain(|_, request| {
            request.offer.is_some() || now.duration_since(request.changed) < TTL
        });
    }

    fn update(&mut self, id: String, update: Update, now: Instant) -> bool {
        self.retain_fresh(now);
        let Some(now_playing) = update.now_playing else {
            let removed = self.entries.remove(&id).is_some();
            self.retain_fresh(now);
            return removed;
        };
        let changed = self.entries.get(&id).is_none_or(|entry| {
            entry.now_playing != now_playing || entry.joinable != update.joinable
        });
        self.entries.insert(
            id,
            Entry {
                now_playing,
                joinable: update.joinable,
                updated: now,
            },
        );
        self.retain_fresh(now);
        changed
    }

    fn visible(
        &mut self,
        caller: &str,
        paired: &BTreeMap<String, (String, devices::Status)>,
        now: Instant,
    ) -> Vec<serde_json::Value> {
        self.retain_fresh(now);
        self.entries
            .iter()
            .filter_map(|(id, entry)| {
                let (name, devices::Status::Paired) = paired.get(id)? else {
                    return None;
                };
                if id == caller {
                    return None;
                }
                Some(serde_json::json!({
                    "device_id": id, "name": name, "now_playing": entry.now_playing,
                    "joinable": entry.joinable,
                    "expires_in_ms": (TTL - now.duration_since(entry.updated)).as_millis(),
                }))
            })
            .collect()
    }
}

pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/presence", get(list).put(update))
        .route("/api/join", get(joins).post(request_join))
        .route(
            "/api/join/{id}",
            axum::routing::put(answer_join).delete(leave_join),
        )
        .layer(axum::extract::DefaultBodyLimit::max(4096))
}

fn paired<'a>(
    cast: &Cast,
    headers: &'a HeaderMap,
) -> Result<(&'a str, PathBuf), (StatusCode, &'static str)> {
    let id = devices::verified(headers)
        .filter(|_| cast.can_read(headers))
        .ok_or(FORBIDDEN)?;
    if headers
        .get("x-amp-server")
        .and_then(|value| value.to_str().ok())
        != Some(cast.server_id.as_str())
    {
        return Err(FORBIDDEN);
    }
    let dir = cast
        .config_dir
        .lock()
        .ok()
        .and_then(|dir| dir.clone())
        .ok_or(FORBIDDEN)?;
    if cast.devices.status(&dir, id) != Some(devices::Status::Paired) {
        return Err(FORBIDDEN);
    }
    Ok((id, dir))
}

async fn list(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, &'static str)> {
    let (caller, dir) = paired(&cast, &headers)?;
    let peers = cast.devices.summary(&dir);
    let visible = cast
        .presence
        .lock()
        .await
        .visible(caller, &peers, Instant::now());
    Ok(Json(serde_json::json!({"devices": visible})))
}

async fn update(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Query(claim): Query<BodyClaim>,
    body: Bytes,
) -> Result<StatusCode, (StatusCode, &'static str)> {
    let (id, _) = paired(&cast, &headers)?;
    let update: Update = checked_body(claim, &body)?;
    if update
        .now_playing
        .as_ref()
        .is_some_and(|song| !song.valid())
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Use a song title and keep playback details under 256 characters",
        ));
    }
    if cast
        .presence
        .lock()
        .await
        .update(id.into(), update, Instant::now())
    {
        cast.status_events.publish(status_events::Topic::Presence);
    }
    Ok(StatusCode::NO_CONTENT)
}

// Device signatures bind the request path and its query. Keep the payload digest
// in that signed query so a Join recipient or offer cannot be changed in transit.
#[derive(Deserialize)]
struct BodyClaim {
    sha256: String,
}
fn checked_body<T: DeserializeOwned>(claim: BodyClaim, body: &[u8]) -> Result<T, Failure> {
    if claim.sha256 != format!("{:x}", Sha256::digest(body)) {
        return Err((
            StatusCode::BAD_REQUEST,
            "The signed request and playback details do not match",
        ));
    }
    serde_json::from_slice(body).map_err(|_| (StatusCode::BAD_REQUEST, "Invalid playback details"))
}
#[derive(Deserialize)]
struct JoinRequest {
    device_id: String,
}

#[derive(Deserialize)]
struct JoinAnswer {
    // The sender controls the opaque route. Its address is taken from its connection.
    port: Option<u16>,
    token: Option<String>,
}

struct Join {
    host: String,
    listener: String,
    changed: Instant,
    ended: Option<&'static str>,
    offer: Option<String>,
}

type Failure = (StatusCode, &'static str);
const MISSING: Failure = (
    StatusCode::NOT_FOUND,
    "This live playback is no longer available",
);
const BUSY: Failure = (
    StatusCode::TOO_MANY_REQUESTS,
    "Too many active Join requests",
);

impl Presence {
    fn request(
        &mut self,
        listener: &str,
        host: &str,
        now: Instant,
    ) -> Result<(String, bool), Failure> {
        self.retain_fresh(now);
        if listener == host
            || !self
                .entries
                .get(host)
                .is_some_and(|entry| entry.joinable != Joinable::Off)
        {
            return Err(MISSING);
        }
        if let Some((id, _)) = self.joins.iter().find(|(_, entry)| {
            entry.listener == listener && entry.host == host && entry.ended.is_none()
        }) {
            return Ok((id.clone(), false));
        }
        if self
            .joins
            .values()
            .filter(|entry| {
                entry.ended.is_none() && (entry.listener == listener || entry.host == host)
            })
            .count()
            >= 50
        {
            return Err(BUSY);
        }
        let id = amp_core::coordination::token();
        self.joins.insert(
            id.clone(),
            Join {
                host: host.into(),
                listener: listener.into(),
                changed: now,
                ended: None,
                offer: None,
            },
        );
        Ok((id, true))
    }
}

fn local_peer(address: std::net::IpAddr) -> bool {
    match address.to_canonical() {
        std::net::IpAddr::V4(ip) => {
            let [a, b, _, _] = ip.octets();
            ip.is_private()
                || ip.is_link_local()
                || ip.is_loopback()
                || (a == 100 && (64..128).contains(&b))
        }
        std::net::IpAddr::V6(ip) => {
            ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_loopback()
        }
    }
}
fn offer(peer: std::net::SocketAddr, response: JoinAnswer) -> Result<Option<String>, Failure> {
    match (response.port, response.token) {
        (None, None) => Ok(None),
        (Some(port), Some(token))
            if local_peer(peer.ip())
                && port != 0
                && token.len() == 36
                && token.bytes().enumerate().all(|(i, byte)| {
                    if [8, 13, 18, 23].contains(&i) {
                        byte == b'-'
                    } else {
                        byte.is_ascii_hexdigit()
                    }
                }) =>
        {
            Ok(Some(format!(
                "http://{}/live/{token}.mp3",
                std::net::SocketAddr::new(peer.ip(), port)
            )))
        }
        _ => Err((
            StatusCode::BAD_REQUEST,
            "The receiver needs a valid live stream address",
        )),
    }
}

async fn request_join(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Query(claim): Query<BodyClaim>,
    body: Bytes,
) -> Result<Json<serde_json::Value>, Failure> {
    let (caller, dir) = paired(&cast, &headers)?;
    let request: JoinRequest = checked_body(claim, &body)?;
    if cast.devices.status(&dir, &request.device_id) != Some(devices::Status::Paired) {
        return Err(MISSING);
    }
    let (id, created) =
        cast.presence
            .lock()
            .await
            .request(caller, &request.device_id, Instant::now())?;
    if created {
        cast.status_events.publish(status_events::Topic::Presence);
    }
    Ok(Json(serde_json::json!({"id":id})))
}

async fn joins(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, Failure> {
    let (caller, dir) = paired(&cast, &headers)?;
    let peers = cast.devices.summary(&dir);
    let mut presence = cast.presence.lock().await;
    presence.retain_fresh(Instant::now());
    let requests: Vec<_> = presence
        .joins
        .iter()
        .filter_map(|(id, request)| {
            let incoming = caller == request.host;
            if !incoming && caller != request.listener {
                return None;
            }
            let peer = if incoming {
                &request.listener
            } else {
                &request.host
            };
            let (name, devices::Status::Paired) = peers.get(peer)? else {
                return None;
            };
            let status = request.ended.unwrap_or(if request.offer.is_some() {
                "ready"
            } else {
                "pending"
            });
            let stream = if !incoming && status == "ready" {
                request.offer.as_deref()
            } else {
                None
            };
            Some(serde_json::json!({
                "id": id, "incoming": incoming, "peer_device": peer, "peer_name": name,
                "status": status, "stream": stream,
            }))
        })
        .collect();
    Ok(Json(serde_json::json!({"requests": requests})))
}

async fn answer_join(
    State(cast): State<Arc<Cast>>,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
    Query(claim): Query<BodyClaim>,
    body: Bytes,
) -> Result<StatusCode, Failure> {
    let (caller, dir) = paired(&cast, &headers)?;
    let response: JoinAnswer = checked_body(claim, &body)?;
    let now = Instant::now();
    let mut presence = cast.presence.lock().await;
    presence.retain_fresh(now);
    if !presence
        .entries
        .get(caller)
        .is_some_and(|entry| entry.joinable != Joinable::Off)
    {
        return Err(MISSING);
    }
    let request = presence
        .joins
        .get_mut(&id)
        .filter(|request| {
            request.host == caller && request.ended.is_none() && request.offer.is_none()
        })
        .ok_or(MISSING)?;
    if cast.devices.status(&dir, &request.listener) != Some(devices::Status::Paired) {
        return Err(MISSING);
    }
    request.offer = offer(peer, response)?;
    request.changed = now;
    if request.offer.is_none() {
        request.ended = Some("declined");
    }
    drop(presence);
    cast.status_events.publish(status_events::Topic::Presence);
    Ok(StatusCode::NO_CONTENT)
}

async fn leave_join(
    State(cast): State<Arc<Cast>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, Failure> {
    let (caller, _) = paired(&cast, &headers)?;
    let mut presence = cast.presence.lock().await;
    let request = presence
        .joins
        .get_mut(&id)
        .filter(|request| request.listener == caller || request.host == caller)
        .ok_or(MISSING)?;
    request.offer = None;
    request.ended = Some("left");
    request.changed = Instant::now();
    drop(presence);
    cast.status_events.publish(status_events::Topic::Presence);
    Ok(StatusCode::NO_CONTENT)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_is_ephemeral_and_visible_only_to_other_paired_devices() {
        let mut presence = Presence::default();
        let now = Instant::now();
        let mut paired = BTreeMap::from([
            (
                "first".into(),
                ("First device".into(), devices::Status::Paired),
            ),
            (
                "other".into(),
                ("Other device".into(), devices::Status::Paired),
            ),
        ]);
        let update = || Update {
            now_playing: Some(NowPlaying {
                title: "Fixture song".into(),
                artist: String::new(),
                playlist: String::new(),
            }),
            joinable: Joinable::Ask,
        };
        assert!(presence.update("first".into(), update(), now));
        assert!(!presence.update("first".into(), update(), now));
        assert!(presence.visible("first", &paired, now).is_empty());
        assert_eq!(
            presence.visible("other", &paired, now)[0]["name"],
            "First device"
        );
        paired.get_mut("first").unwrap().1 = devices::Status::Banned;
        assert!(presence.visible("other", &paired, now).is_empty());
        paired.get_mut("first").unwrap().1 = devices::Status::Paired;
        assert!(presence.visible("other", &paired, now + TTL).is_empty());
        assert!(presence.entries.is_empty());
    }
    #[test]
    fn requesting_a_live_join_is_idempotent_and_respects_host_mode() {
        let mut presence = Presence::default();
        let now = Instant::now();
        assert!(presence.request("guest", "host", now).is_err());
        presence.update(
            "host".into(),
            Update {
                now_playing: Some(NowPlaying {
                    title: "Song".into(),
                    artist: String::new(),
                    playlist: String::new(),
                }),
                joinable: Joinable::Ask,
            },
            now,
        );
        let (id, created) = presence.request("guest", "host", now).unwrap();
        assert!(created);
        assert_eq!(
            presence.request("guest", "host", now).unwrap(),
            (id.clone(), false)
        );
        assert_eq!(presence.joins[&id].listener, "guest");
        assert!(presence.request("guest", "host", now + TTL).is_err());
    }

    #[test]
    fn withdrawing_or_expiring_presence_revokes_existing_stream_offers() {
        for action in ["expire", "withdraw", "nobody"] {
            let mut presence = Presence::default();
            let now = Instant::now();
            presence.update(
                "host".into(),
                Update {
                    now_playing: Some(NowPlaying {
                        title: "Song".into(),
                        artist: String::new(),
                        playlist: String::new(),
                    }),
                    joinable: Joinable::Ask,
                },
                now,
            );
            let (id, _) = presence.request("guest", "host", now).unwrap();
            presence.joins.get_mut(&id).unwrap().offer = Some("fixture".into());

            let ended_at = if action != "expire" {
                presence.update(
                    "host".into(),
                    Update {
                        now_playing: (action == "nobody").then(|| NowPlaying {
                            title: "Still playing".into(),
                            artist: String::new(),
                            playlist: String::new(),
                        }),
                        joinable: Joinable::Off,
                    },
                    now,
                );
                now
            } else {
                presence.retain_fresh(now + TTL);
                now + TTL
            };

            assert_eq!(presence.joins[&id].ended, Some("left"));
            assert!(presence.joins[&id].offer.is_none());
            presence.retain_fresh(ended_at + TTL);
            assert!(presence.joins.is_empty());
        }
    }

    #[test]
    fn join_offers_bind_to_the_observed_sender_address_and_signed_body() {
        let token = "1513ccdf-8254-4411-936a-a556686785b2";
        let answer = || JoinAnswer {
            port: Some(9000),
            token: Some(token.into()),
        };
        assert_eq!(
            offer("192.168.1.51:49212".parse().unwrap(), answer())
                .unwrap()
                .unwrap(),
            format!("http://192.168.1.51:9000/live/{token}.mp3")
        );
        assert!(offer("192.0.2.20:49212".parse().unwrap(), answer()).is_err());
        let body = br#"{"device_id":"host"}"#;
        let signed = || BodyClaim {
            sha256: format!("{:x}", Sha256::digest(body)),
        };
        assert_eq!(
            checked_body::<JoinRequest>(signed(), body)
                .ok()
                .unwrap()
                .device_id,
            "host"
        );
        assert!(checked_body::<JoinRequest>(signed(), br#"{"device_id":"other"}"#).is_err());
    }
}
