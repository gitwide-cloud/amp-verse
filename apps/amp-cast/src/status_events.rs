//! Public same-origin status invalidation. Private task payloads never enter this
//! stream; only actual mutation counters are published. There are no timer events.
use super::*;
use serde_json::Value;
use std::{
    ops::{Deref, DerefMut},
    sync::{Mutex as StdMutex, Weak},
};
use tokio::sync::watch;
#[derive(Clone, Copy)]
pub(crate) enum Topic {
    Status,
    Tasks,
    Update,
    Presence,
}
#[derive(Clone, Default, Serialize)]
pub(crate) struct Changes {
    status: u64,
    tasks: u64,
    update: u64,
    presence: u64,
}
#[derive(Clone, Serialize)]
pub(crate) struct Revision {
    version: u8,
    epoch: String,
    revision: u64,
    changes: Changes,
}
pub(crate) struct Hub {
    tx: watch::Sender<Revision>,
    current: StdMutex<Weak<Cast>>,
}
impl Hub {
    pub fn new() -> Arc<Self> {
        let (tx, _) = watch::channel(Revision {
            version: 1,
            epoch: amp_core::coordination::token(),
            revision: 0,
            changes: Changes::default(),
        });
        Arc::new(Self {
            tx,
            current: Default::default(),
        })
    }
    pub fn follow(&self, cast: &Arc<Cast>) {
        *self.current.lock().unwrap() = Arc::downgrade(cast);
    }
    pub fn publish(&self, topic: Topic) {
        self.tx.send_modify(|r| {
            r.revision = r.revision.saturating_add(1);
            let count = match topic {
                Topic::Status => &mut r.changes.status,
                Topic::Tasks => &mut r.changes.tasks,
                Topic::Update => &mut r.changes.update,
                Topic::Presence => &mut r.changes.presence,
            };
            *count = count.saturating_add(1);
        });
    }
    pub(crate) fn subscribe(&self) -> watch::Receiver<Revision> {
        self.tx.subscribe()
    }
    fn current(&self) -> Option<Arc<Cast>> {
        self.current.lock().unwrap().upgrade()
    }
}
/// A mutable guard records a value only on its first actual mutable access. Read
/// locks and private/skipped bookkeeping cannot produce public invalidations.
pub(crate) struct Tracked<T: Serialize> {
    inner: StdMutex<T>,
    hub: StdMutex<Weak<Hub>>,
    topic: Topic,
}
impl<T: Serialize> Tracked<T> {
    pub fn new(value: T, hub: &Arc<Hub>, topic: Topic) -> Self {
        Self {
            inner: StdMutex::new(value),
            hub: StdMutex::new(Arc::downgrade(hub)),
            topic,
        }
    }
    pub fn detached(value: T, topic: Topic) -> Self {
        Self {
            inner: StdMutex::new(value),
            hub: StdMutex::new(Weak::new()),
            topic,
        }
    }
    pub fn attach(&self, hub: &Arc<Hub>) {
        *self.hub.lock().unwrap() = Arc::downgrade(hub);
    }
    pub fn lock(&self) -> std::sync::LockResult<TrackedGuard<'_, T>> {
        let make = |inner| TrackedGuard {
            inner,
            hub: self.hub.lock().unwrap().upgrade(),
            topic: self.topic,
            before: None,
        };
        match self.inner.lock() {
            Ok(inner) => Ok(make(inner)),
            Err(error) => Err(std::sync::PoisonError::new(make(error.into_inner()))),
        }
    }
}
pub(crate) struct TrackedGuard<'a, T: Serialize> {
    inner: std::sync::MutexGuard<'a, T>,
    hub: Option<Arc<Hub>>,
    topic: Topic,
    before: Option<Value>,
}
impl<T: Serialize> Deref for TrackedGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.inner
    }
}
impl<T: Serialize> DerefMut for TrackedGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        if self.before.is_none() {
            self.before = serde_json::to_value(&*self.inner).ok();
        }
        &mut self.inner
    }
}
impl<T: Serialize> Drop for TrackedGuard<'_, T> {
    fn drop(&mut self) {
        if let Some(before) = &self.before
            && serde_json::to_value(&*self.inner).ok().as_ref() != Some(before)
            && let Some(hub) = &self.hub
        {
            hub.publish(self.topic);
        }
    }
}
pub(crate) struct StationState {
    inner: Mutex<Station>,
    hub: Weak<Hub>,
    activity: watch::Sender<u64>,
}
impl StationState {
    pub fn new(hub: &Arc<Hub>) -> Self {
        Self {
            inner: Mutex::new(Station::default()),
            hub: Arc::downgrade(hub),
            activity: watch::channel(0).0,
        }
    }
    pub fn activity(&self) -> watch::Receiver<u64> {
        self.activity.subscribe()
    }
    pub async fn lock(&self) -> StationGuard<'_> {
        StationGuard {
            inner: self.inner.lock().await,
            hub: &self.hub,
            activity: &self.activity,
            before: None,
        }
    }
    pub fn blocking_lock(&self) -> StationGuard<'_> {
        StationGuard {
            inner: self.inner.blocking_lock(),
            hub: &self.hub,
            activity: &self.activity,
            before: None,
        }
    }
}
pub(crate) struct StationGuard<'a> {
    inner: tokio::sync::MutexGuard<'a, Station>,
    hub: &'a Weak<Hub>,
    activity: &'a watch::Sender<u64>,
    before: Option<Value>,
}
impl Deref for StationGuard<'_> {
    type Target = Station;
    fn deref(&self) -> &Station {
        &self.inner
    }
}
impl DerefMut for StationGuard<'_> {
    fn deref_mut(&mut self) -> &mut Station {
        if self.before.is_none() {
            self.before = serde_json::to_value(&*self.inner).ok();
        }
        &mut self.inner
    }
}
impl Drop for StationGuard<'_> {
    fn drop(&mut self) {
        if self.before.is_some() {
            self.activity.send_modify(|n| *n = n.wrapping_add(1));
        }
        if let Some(before) = &self.before
            && serde_json::to_value(&*self.inner).ok().as_ref() != Some(before)
            && let Some(hub) = self.hub.upgrade()
        {
            hub.publish(Topic::Status);
        }
    }
}
pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/status/events", get(stream))
        .route("/status-stream.js", get(script))
}
async fn script() -> impl IntoResponse {
    (
        [(
            axum::http::header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        include_str!("../web/status-stream.js"),
    )
}
async fn stream(State(initial): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    let hub = initial.status_events.clone();
    let Some(current) = hub.current() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    // Preserve existing origin and identity guards while retaining the public
    // status contract. An access code is neither required nor placed in events.
    let mut public = (*current).clone();
    public.password = None;
    if !public.authorized(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut changes = hub.tx.subscribe();
    let revision = changes.borrow_and_update().clone();
    let server_id = current.server_id.clone();
    let station_id = current.station_id.clone();
    let Json(snapshot) = super::status(State(current)).await;
    let stream = async_stream::stream! {
        let mut first=Some((revision,snapshot));
        let mut sent_status=0;
        loop{
            let (revision,mut snapshot,initial)=if let Some((revision,snapshot))=first.take(){(revision,Some(snapshot),true)}
                else {(changes.borrow_and_update().clone(),None,false)};
            if !initial && revision.changes.status != sent_status {
                let Some(current)=hub.current() else {break};
                let Json(status)=super::status(State(current)).await;
                snapshot=Some(status);
            }
            let mut value=serde_json::to_value(&revision).expect("revision serialization");
            value["server_id"]=serde_json::json!(server_id);
            value["station_id"]=serde_json::json!(station_id);
            if let Some(snapshot)=snapshot{value["status"]=snapshot;}
            yield axum::response::sse::Event::default().event(if initial{"ready"}else{"changed"})
                .id(format!("{}:{}",revision.epoch,revision.revision)).json_data(value).map_err(std::io::Error::other);
            sent_status=revision.changes.status;
            if changes.changed().await.is_err(){break;}
            if hub.current().is_none(){break;}
        }
    };
    axum::response::sse::Sse::new(stream).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    fn fixture() -> (tempfile::TempDir, Arc<Cast>, Router) {
        let root = tempfile::tempdir().unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            Some("private-code".into()),
        );
        let app = super::super::router(cast.clone());
        (root, cast, app)
    }
    async fn frame(body: &mut Body) -> Value {
        let frame = tokio::time::timeout(std::time::Duration::from_secs(5), body.frame())
            .await
            .expect("actual mutation did not reach SSE")
            .unwrap()
            .unwrap()
            .into_data()
            .unwrap();
        let text = std::str::from_utf8(&frame).unwrap();
        let data = text
            .lines()
            .find_map(|line| line.strip_prefix("data:"))
            .unwrap()
            .trim();
        serde_json::from_str(data).unwrap()
    }
    #[tokio::test]
    async fn public_stream_rejects_cross_site_and_wrong_identity_but_needs_no_access_code() {
        let (_root, cast, app) = fixture();
        for request in [
            axum::http::Request::builder()
                .uri("/api/status/events")
                .header("host", "amp.local")
                .header("origin", "https://attacker.invalid")
                .body(Body::empty())
                .unwrap(),
            axum::http::Request::builder()
                .uri("/api/status/events")
                .header("sec-fetch-site", "cross-site")
                .body(Body::empty())
                .unwrap(),
            axum::http::Request::builder()
                .uri("/api/status/events")
                .header("x-amp-server", "replacement")
                .body(Body::empty())
                .unwrap(),
        ] {
            assert_eq!(
                app.clone().oneshot(request).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
        let response = app
            .oneshot(
                axum::http::Request::get("/api/status/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let initial = frame(&mut response.into_body()).await;
        assert_eq!(initial["server_id"], cast.server_id);
        assert_eq!(initial["station_id"], cast.station_id);
        assert_eq!(initial["status"]["capabilities"]["status_events"], 1);
        assert!(!initial.to_string().contains("private-code"));
        assert!(!cast.station.lock().await.running);
    }
    #[tokio::test]
    async fn public_station_mutations_push_snapshot_private_bookkeeping_and_reads_do_not() {
        let (_root, cast, app) = fixture();
        let response = app
            .clone()
            .oneshot(
                axum::http::Request::get("/api/status/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let mut body = response.into_body();
        let initial = frame(&mut body).await;
        let mut observed = cast.status_events.tx.subscribe();
        observed.borrow_and_update();
        {
            let _read = cast.station.lock().await;
        }
        {
            let mut station = cast.station.lock().await;
            station.live_seen = Some(std::time::Instant::now());
            station.live_token = Some("private-live-owner".into());
            station.live_next_sequence += 1;
        }
        assert!(
            !observed.has_changed().unwrap(),
            "private heartbeat bookkeeping is not a public status mutation"
        );
        cast.station.lock().await.name = Some("Renamed station".into());
        let changed = frame(&mut body).await;
        assert!(
            changed["changes"]["status"].as_u64().unwrap()
                > initial["changes"]["status"].as_u64().unwrap()
        );
        assert_eq!(changed["status"]["station_name"], "Renamed station");
        assert!(!changed.to_string().contains("private-live-owner"));
        assert!(!cast.station.lock().await.running);
    }
    #[tokio::test]
    async fn private_update_and_task_invalidations_expose_no_payload_and_coalesce_all_kinds() {
        let (_root, cast, app) = fixture();
        let response = app
            .clone()
            .oneshot(
                axum::http::Request::get("/api/status/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let mut body = response.into_body();
        frame(&mut body).await;
        let response = app
            .oneshot(
                axum::http::Request::post("/api/update/cancel")
                    .header("x-amp-password", "private-code")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        cast.status_events.publish(Topic::Tasks);
        cast.status_events.publish(Topic::Presence);
        let changed = frame(&mut body).await;
        assert_eq!(changed["changes"]["tasks"], 1);
        assert_eq!(changed["changes"]["update"], 1);
        assert_eq!(changed["changes"]["presence"], 1);
        assert!(
            changed.get("status").is_none(),
            "private job/update invalidation must not fabricate a status mutation"
        );
        assert!(changed.get("job_id").is_none());
        assert!(changed.get("update").is_none());
    }
    #[tokio::test]
    async fn active_stream_resolves_new_catalog_snapshot_while_old_snapshot_remains_alive() {
        let root = tempfile::tempdir().unwrap();
        let identity = amp_core::coordination::library_id(root.path()).unwrap();
        let host = catalog::Catalog::loading(
            root.path().into(),
            None,
            "server".into(),
            "station".into(),
            "Station".into(),
        );
        host.publish_initial(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            identity.clone(),
        )
        .await;
        let old = host.current();
        let app = host.router();
        let response = app
            .oneshot(
                axum::http::Request::get("/api/status/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let mut body = response.into_body();
        assert_eq!(frame(&mut body).await["status"]["tracks"], 0);
        std::fs::write(root.path().join("new-song.wav"), b"fixture source").unwrap();
        assert_eq!(
            host.append(root.path(), amp_core::scan(root.path()).unwrap(), &identity)
                .await
                .unwrap(),
            1
        );
        let changed = frame(&mut body).await;
        assert_eq!(
            old.tracks.len(),
            0,
            "old requests keep their immutable snapshot"
        );
        assert_eq!(
            changed["status"]["tracks"], 1,
            "SSE resolves the current published catalog"
        );
        assert!(!host.current().station.lock().await.running);
    }
    #[test]
    fn tracked_guards_publish_only_changed_serialized_values() {
        let hub = Hub::new();
        let value = Tracked::new(serde_json::json!({"state":"pending"}), &hub, Topic::Tasks);
        let mut observed = hub.tx.subscribe();
        observed.borrow_and_update();
        assert_eq!(value.lock().unwrap()["state"], "pending");
        assert!(!observed.has_changed().unwrap());
        value.lock().unwrap()["state"] = serde_json::json!("pending");
        assert!(!observed.has_changed().unwrap());
        value.lock().unwrap()["state"] = serde_json::json!("ready");
        assert_eq!(observed.borrow_and_update().changes.tasks, 1);
    }
    #[tokio::test]
    async fn actual_waveform_worker_announces_terminal_state_without_private_payload_or_polling() {
        let root = tempfile::tempdir().unwrap();
        let count = 8000u32;
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + count * 2).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16000u32.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((count * 2).to_le_bytes());
        for index in 0..count {
            let sample =
                (12000.0 * (std::f64::consts::TAU * 440.0 * index as f64 / 8000.0).sin()) as i16;
            wav.extend(sample.to_le_bytes());
        }
        std::fs::write(root.path().join("wave.wav"), wav).unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            Some("private-code".into()),
        );
        let app = super::super::router(cast.clone());
        let response = app
            .clone()
            .oneshot(
                axum::http::Request::get("/api/status/events")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let mut body = response.into_body();
        frame(&mut body).await;
        let request = || {
            axum::http::Request::get("/api/studio/tracks/0/waveform")
                .header("x-amp-password", "private-code")
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(
            app.clone().oneshot(request()).await.unwrap().status(),
            StatusCode::ACCEPTED
        );
        loop {
            let changed = frame(&mut body).await;
            assert!(changed.get("peaks").is_none());
            assert!(changed.get("job_id").is_none());
            if changed["changes"]["tasks"].as_u64().unwrap() >= 2 {
                break;
            }
        }
        // One known authorized payload read follows its actual terminal event.
        let result = app.oneshot(request()).await.unwrap();
        assert_eq!(result.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(result.into_body(), 65536)
            .await
            .unwrap();
        let result: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            result["state"], "ready",
            "FFmpeg is required by the existing waveform engine test"
        );
        assert!(!result["peaks"].as_array().unwrap().is_empty());
        assert!(!cast.station.lock().await.running);
    }
}
