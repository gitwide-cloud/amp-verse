//! Public bounded routing identity. Controls use trusted discovery, never supplied URLs.
use super::{Cast, Station};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
pub(super) fn safe_label(value: &str, fallback: &str) -> String {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 160
        || value.chars().any(char::is_control)
        || value.contains("://")
        || value.contains('/')
        || value.contains(char::from(92))
        || value.contains('@')
        || value.contains('?')
        || value.contains('=')
        || value.split_whitespace().any(|part| {
            part.trim_matches(['[', ']', '(', ')', ',', ';'])
                .parse::<std::net::IpAddr>()
                .is_ok()
        })
        || value.split_whitespace().any(|part| {
            part.trim_matches(['(', ')', ',', ';'])
                .parse::<std::net::SocketAddr>()
                .is_ok()
        })
    {
        fallback.into()
    } else {
        value.into()
    }
}
pub(super) fn host_label() -> String {
    if let Ok(name) = std::env::var("AMP_CAST_SERVER_NAME")
        && let Some(name) = amp_core::device_auth::clean_name(&name)
    {
        return safe_label(&name, "AMP Verse host");
    }
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    safe_label(&host, "AMP Verse host")
}
pub(super) fn summary(cast: &Cast, station: &Station) -> Value {
    let mut outputs = cast.google_cast.public_outputs();
    outputs.extend(cast.dlna_cast.public_outputs());
    outputs.extend(cast.casting_leases.lock().unwrap().outputs(Instant::now()));
    let uploaded = station.source == "live_dj";
    let player = station.source == "player_queue";
    let source_label = if uploaded {
        "Live DJ master".into()
    } else if player {
        "Player".into()
    } else {
        let selection = cast.selection.lock().unwrap();
        safe_label(
            selection
                .as_ref()
                .and_then(|value| value["name"].as_str())
                .unwrap_or(""),
            "Server playlist",
        )
    };
    json!({
        "version":1,"owner_server_id":cast.server_id,"owner_station_id":cast.station_id,
        "host_label":host_label(),
        "station_label":safe_label(station.name.as_deref().unwrap_or(&cast.station_name), "AMP Verse server"),
        "source_kind":if player {"player"} else {station.source.as_str()},
        "source_label":source_label,"control_target":if player {"player"} else {"station"},
        "outputs":outputs
    })
}
const LEASE_TTL: Duration = Duration::from_secs(10);
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    protocol: String,
    #[serde(default)]
    generation: u64,
    sender_id: String,
    receiver_name: String,
    state: String,
    confirmed_active: bool,
}
struct Lease {
    report: Report,
    seen: Instant,
    expiry: Option<tokio::task::JoinHandle<()>>,
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(expiry) = self.expiry.take() {
            expiry.abort();
        }
    }
}

#[derive(Default)]
pub(super) struct Leases {
    senders: HashMap<String, Lease>,
}
impl Leases {
    fn prune(&mut self, now: Instant) {
        self.senders
            .retain(|_, lease| now.saturating_duration_since(lease.seen) < LEASE_TTL);
    }
    fn report(&mut self, report: Report, now: Instant) -> Result<(), StatusCode> {
        if report.protocol != "dlna"
            || report.sender_id.is_empty()
            || report.sender_id.len() > 80
            || !report
                .sender_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            || !["playing", "paused", "stopped", "unconfirmed"].contains(&report.state.as_str())
            || safe_label(&report.receiver_name, "") != report.receiver_name
            || report.receiver_name.is_empty()
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        self.prune(now);
        if self
            .senders
            .get(&report.sender_id)
            .is_some_and(|lease| report.generation < lease.report.generation)
        {
            return Err(StatusCode::CONFLICT);
        }
        if !self.senders.contains_key(&report.sender_id) && self.senders.len() >= 16 {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        self.senders.insert(
            report.sender_id.clone(),
            Lease {
                report,
                seen: now,
                expiry: None,
            },
        );
        Ok(())
    }
    fn outputs(&mut self, now: Instant) -> Vec<Value> {
        self.senders.values().filter(|lease|now.saturating_duration_since(lease.seen)<LEASE_TTL).map(|lease| json!({
            "protocol":"dlna","receiver_name":lease.report.receiver_name,
            "state":lease.report.state,
            "confirmed_active":lease.report.state == "playing" && lease.report.confirmed_active,
            "controller_active":true,"confirmation_origin":"sender"
        })).collect()
    }
}
pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/casting/receiver-state", post(receiver_state))
        .layer(DefaultBodyLimit::max(4096))
}
async fn receiver_state(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> StatusCode {
    if !cast.authorized(&headers)
        || headers.get("x-amp-server").and_then(|v| v.to_str().ok())
            != Some(cast.server_id.as_str())
        || headers.get("x-amp-station").and_then(|v| v.to_str().ok())
            != Some(cast.station_id.as_str())
        || headers
            .get("x-amp-library")
            .is_some_and(|v| v.to_str().ok() != cast.library_id.as_deref())
    {
        return StatusCode::UNAUTHORIZED;
    }
    let now = Instant::now();
    let sender = report.sender_id.clone();
    let mut leases = cast.casting_leases.lock().unwrap();
    let before = leases.outputs(now);
    if let Err(code) = leases.report(report, now) {
        return code;
    }
    let changed = before != leases.outputs(now);
    let weak_leases = Arc::downgrade(&cast.casting_leases);
    let weak_events = Arc::downgrade(&cast.status_events);
    let slot = sender.clone();
    let expiry = tokio::spawn(async move {
        // This is a real lease expiry deadline, not a repeated status probe.
        tokio::time::sleep_until(tokio::time::Instant::from_std(now + LEASE_TTL)).await;
        let Some(leases) = weak_leases.upgrade() else {
            return;
        };
        let mut leases = leases.lock().unwrap();
        if leases
            .senders
            .get(&sender)
            .is_some_and(|lease| lease.seen == now)
        {
            leases.senders.remove(&sender);
            drop(leases);
            if let Some(events) = weak_events.upgrade() {
                events.publish(super::status_events::Topic::Status);
            }
        }
    });
    // One deadline per bounded sender; replacing a report cancels its old deadline.
    leases.senders.get_mut(&slot).unwrap().expiry = Some(expiry);
    drop(leases);
    if changed {
        cast.status_events
            .publish(super::status_events::Topic::Status);
    }
    StatusCode::NO_CONTENT
}
#[cfg(test)]
mod tests {
    use super::*;
    fn report(sender: &str, state: &str, active: bool) -> Report {
        Report {
            protocol: "dlna".into(),
            generation: 0,
            sender_id: sender.into(),
            receiver_name: "Kitchen".into(),
            state: state.into(),
            confirmed_active: active,
        }
    }
    #[test]
    fn old_generation_cannot_replace_or_extend_new_route_lease() {
        let now = Instant::now();
        let mut leases = Leases::default();
        let mut current = report("desktop", "playing", true);
        current.generation = 2;
        current.receiver_name = "New speaker".into();
        leases.report(current, now).unwrap();
        for state in ["playing", "unconfirmed"] {
            let mut old = report("desktop", state, state == "playing");
            old.generation = 1;
            assert_eq!(
                leases.report(old, now + Duration::from_secs(9)),
                Err(StatusCode::CONFLICT)
            );
            let output = leases.outputs(now + Duration::from_secs(9));
            assert_eq!(output[0]["receiver_name"], "New speaker");
            assert_eq!(output[0]["confirmed_active"], true);
        }
        assert!(leases.outputs(now + LEASE_TTL).is_empty());

        let mut equal = report("desktop", "playing", true);
        equal.generation = 2;
        leases.report(equal, now).unwrap();
        let mut heartbeat = report("desktop", "paused", false);
        heartbeat.generation = 2;
        leases
            .report(heartbeat, now + Duration::from_secs(9))
            .unwrap();
        assert_eq!(leases.outputs(now + LEASE_TTL)[0]["state"], "paused");
        let mut newer = report("desktop", "playing", true);
        newer.generation = 3;
        newer.receiver_name = "Newest speaker".into();
        leases.report(newer, now + LEASE_TTL).unwrap();
        let output = leases.outputs(now + LEASE_TTL);
        assert_eq!(output[0]["receiver_name"], "Newest speaker");
        assert_eq!(output[0]["confirmed_active"], true);
        assert!(!output[0].to_string().contains("generation"));
    }
    #[test]
    fn sender_leases_are_bounded_expire_and_clear_on_nonplaying_states() {
        let mut leases = Leases::default();
        let now = Instant::now();
        leases
            .report(report("desktop", "playing", true), now)
            .unwrap();
        assert_eq!(leases.outputs(now)[0]["confirmed_active"], true);
        assert_eq!(leases.outputs(now)[0]["confirmation_origin"], "sender");
        assert!(!leases.outputs(now)[0].to_string().contains("desktop"));
        for state in ["paused", "stopped", "unconfirmed"] {
            leases.report(report("desktop", state, true), now).unwrap();
            assert_eq!(leases.outputs(now)[0]["confirmed_active"], false);
        }
        leases
            .report(report("desktop", "playing", false), now)
            .unwrap();
        assert_eq!(leases.outputs(now)[0]["confirmed_active"], false);
        assert!(leases.outputs(now + LEASE_TTL).is_empty());
        // Expiry observation must not rewind the simulated monotonic clock.
        let now = now + LEASE_TTL;
        for index in 0..16 {
            leases
                .report(report(&format!("sender-{index}"), "playing", true), now)
                .unwrap();
        }
        assert_eq!(
            leases.report(report("overflow", "playing", true), now),
            Err(StatusCode::TOO_MANY_REQUESTS)
        );
        leases
            .report(report("sender-0", "paused", false), now)
            .unwrap();
        assert_eq!(leases.outputs(now).len(), 16);
        leases
            .report(report("fresh", "playing", true), now + LEASE_TTL)
            .unwrap();
        assert_eq!(leases.outputs(now + LEASE_TTL).len(), 1);
        let mut unsafe_report = report("unsafe", "playing", true);
        unsafe_report.receiver_name = "http://speaker/?token=secret".into();
        assert_eq!(
            leases.report(unsafe_report, now),
            Err(StatusCode::BAD_REQUEST)
        );
    }
    #[tokio::test]
    async fn sender_publication_requires_auth_and_exact_station_identity() {
        use axum::{body::Body, http::Request};
        use tower::ServiceExt;
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::with_identity(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            Some("secret".into()),
            "server-a".into(),
            "station-a".into(),
            "Office".into(),
        );
        let app = super::super::router(cast.clone());
        let body = json!({"protocol":"dlna","sender_id":"private-sender-unique-abc123","receiver_name":"Kitchen",
            "state":"playing","confirmed_active":true});
        for (password, server, station, origin, expected) in [
            ("", "server-a", "station-a", "", 401),
            ("secret", "", "station-a", "", 401),
            ("secret", "server-b", "station-a", "", 401),
            ("secret", "server-a", "other-station", "", 401),
            ("secret", "server-a", "station-a", "http://attacker", 401),
            ("secret", "server-a", "station-a", "", 204),
        ] {
            let mut request = Request::post("/api/casting/receiver-state")
                .header("content-type", "application/json")
                .header("x-amp-password", password)
                .header("x-amp-server", server)
                .header("x-amp-station", station);
            if !origin.is_empty() {
                request = request.header("origin", origin);
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::from(body.to_string())).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), expected);
        }
        let mut illegal = body.clone();
        illegal["control_url"] = json!("http://attacker/private");
        let response = app
            .clone()
            .oneshot(
                Request::post("/api/casting/receiver-state")
                    .header("content-type", "application/json")
                    .header("x-amp-password", "secret")
                    .header("x-amp-server", "server-a")
                    .header("x-amp-station", "station-a")
                    .body(Body::from(illegal.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let response = app
            .oneshot(Request::get("/api/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let status: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(status["casting"]["outputs"][0]["protocol"], "dlna");
        assert_eq!(status["casting"]["outputs"][0]["confirmed_active"], true);
        let exposed = status["casting"].to_string();
        for private in [
            "secret",
            "private-sender-unique-abc123",
            "control_url",
            "http://attacker",
        ] {
            assert!(!exposed.contains(private));
        }
    }
    #[test]
    fn labels_exclude_network_locations_and_credentials() {
        for value in [
            "http://host/?token=secret",
            "192.168.1.2",
            "[::1]",
            "192.168.1.2:31337",
            "Kitchen (192.168.1.2)",
            "token=secret",
            "name\nsecret",
        ] {
            assert_eq!(safe_label(value, "Host"), "Host");
        }
        assert_eq!(safe_label(" OFFICECOMP ", "Host"), "OFFICECOMP");
        assert_eq!(
            safe_label("Living room speaker", "Speaker"),
            "Living room speaker"
        );
    }
}
