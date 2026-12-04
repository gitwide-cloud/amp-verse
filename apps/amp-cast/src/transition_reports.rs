//! Device-local station evidence. Audio never waits for history persistence.
use super::*;
use amp_core::transition_report::{End, ExportFormat, Phase, Reason, Store, Transition};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Mutex as StdMutex};

enum Pending {
    Record(Box<Transition>),
    End(String, End),
}
#[derive(Default)]
struct Inner {
    store: Option<Arc<Store>>,
    pending: VecDeque<Pending>,
    error: Option<String>,
}
pub(crate) struct Reports {
    config: Arc<StdMutex<Option<PathBuf>>>,
    hub: Arc<status_events::Hub>,
    inner: StdMutex<Inner>,
}
impl Reports {
    pub fn new(config: Arc<StdMutex<Option<PathBuf>>>, hub: Arc<status_events::Hub>) -> Arc<Self> {
        Arc::new(Self {
            config,
            hub,
            inner: Default::default(),
        })
    }
    fn store(self: &Arc<Self>) -> Result<Arc<Store>, String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| "Mix history is unavailable")?;
        if let Some(store) = &inner.store {
            return Ok(store.clone());
        }
        let directory = self
            .config
            .lock()
            .map_err(|_| "Mix history location is unavailable")?
            .clone()
            .ok_or("Configure device-local server storage before using mix history")?;
        let store = Arc::new(Store::at(directory.join("transition-reports.json")));
        inner.store = Some(store.clone());
        drop(inner);
        let weak = Arc::downgrade(self);
        store.set_wake(move || {
            if let Some(reports) = weak.upgrade() {
                reports.retry();
                reports.hub.publish(status_events::Topic::Status);
            }
        })?;
        Ok(store)
    }
    fn retry(&self) {
        // No disk work or callbacks run under this admission lock. Waiting for
        // its short queue operation prevents losing the worker's final wake.
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        let Some(store) = inner.store.clone() else {
            return;
        };
        for _ in 0..16 {
            let Some(event) = inner.pending.front() else {
                break;
            };
            let accepted = match event {
                Pending::Record(report) => store.record((**report).clone()),
                Pending::End(id, end) => store.end(id.clone(), end.clone()),
            };
            if accepted.is_err() {
                break;
            }
            inner.pending.pop_front();
        }
    }
    fn submit(self: &Arc<Self>, event: Pending) -> bool {
        if let Pending::Record(report) = &event
            && let Err(error) = report.validate()
        {
            if let Ok(mut inner) = self.inner.lock() {
                inner.error = Some(error);
            }
            self.hub.publish(status_events::Topic::Status);
            return false;
        }
        if let Err(error) = self.store() {
            if let Ok(mut inner) = self.inner.lock() {
                inner.error = Some(error);
            }
            self.hub.publish(status_events::Topic::Status);
            return false;
        }
        if let Ok(mut inner) = self.inner.lock() {
            if inner.pending.len() >= 1000 {
                inner.error =
                    Some("Mix history admission limit reached; playback is unchanged".into());
                return false;
            } else {
                inner.pending.push_back(event);
            }
        } else {
            return false;
        }
        self.retry();
        self.hub.publish(status_events::Topic::Status);
        true
    }
    pub fn snapshot(self: &Arc<Self>) -> Value {
        let store = match self.store() {
            Ok(store) => store,
            Err(error) => return json!({"ready":false,"error":error}),
        };
        let view = match store.view() {
            Ok(view) => view,
            Err(error) => return json!({"ready":false,"error":error}),
        };
        let (pending, error) = self
            .inner
            .lock()
            .map(|inner| (inner.pending.len(), inner.error.clone()))
            .unwrap_or((0, Some("Mix history admission is unavailable".into())));
        json!({"ready":view.ready,"count":view.count,"flagged_count":view.flagged_count,
            "last_id":view.last_id,"outgoing":view.outgoing,"incoming":view.incoming,
            "flagged":view.flagged,"pending":pending,"error":error.or(view.error)})
    }
}

pub(super) fn song(root: &std::path::Path, track: &Track) -> amp_core::transition_report::Song {
    amp_core::transition_report::Song {
        id: amp_core::show::song_id(track),
        title: track.title.clone(),
        artist: track
            .preparation
            .extensions
            .get("artist")
            .or_else(|| {
                track
                    .preparation
                    .extensions
                    .get("embedded_tags")?
                    .get("TrackArtist")
            })
            .and_then(|value| value.as_str())
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned),
        path: root.join(&track.path).to_string_lossy().into_owned(),
    }
}
pub(super) fn energy(preparation: &amp_core::Preparation, seconds: f64) -> Option<f64> {
    amp_core::energy_profile::mixing_profile(preparation)
        .and_then(|profile| profile.at(seconds))
        .map(|value| 1. + 9. * value)
        .or_else(|| amp_core::show::energy(preparation))
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            duration.as_millis().min(u64::MAX as u128) as u64
        })
}
pub(super) struct Rendered {
    reports: Arc<Reports>,
    record: Option<Transition>,
    active: Option<String>,
    exit: f64,
    energy: Option<f64>,
}
impl Rendered {
    pub fn new(reports: Arc<Reports>, mut record: Transition) -> Self {
        record.timestamp_ms = 0;
        Self {
            reports,
            record: Some(record),
            active: None,
            exit: 0.,
            energy: None,
        }
    }
    /// Only called after a mixed PCM block was successfully written.
    pub fn wrote(&mut self, exit: f64, energy: Option<f64>) {
        self.exit = exit;
        self.energy = energy;
        if let Some(mut record) = self.record.take() {
            record.timestamp_ms = now();
            let id = record.id.clone();
            if self.reports.submit(Pending::Record(Box::new(record))) {
                self.active = Some(id);
            }
        }
    }
    fn end(&mut self, phase: Phase) {
        if let Some(id) = self.active.take() {
            self.reports.submit(Pending::End(
                id,
                End {
                    phase,
                    exit_seconds: Some(self.exit),
                    outgoing_energy: self.energy,
                },
            ));
        }
    }
    pub fn complete(&mut self) {
        self.end(Phase::Completed);
    }
}
impl Drop for Rendered {
    fn drop(&mut self) {
        self.end(Phase::Cancelled);
    }
}

pub fn routes() -> Router<Arc<Cast>> {
    Router::new()
        .route("/api/mix-reports/flag", post(flag))
        .route("/api/mix-reports/export/{format}", get(export))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FlagRequest {
    id: String,
    reason: Option<Reason>,
}
async fn flag(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(request): Json<FlagRequest>,
) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if request.id.is_empty() || request.id.len() > 256 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match cast
        .reports
        .store()
        .and_then(|store| store.flag(request.id, request.reason, now()))
    {
        Ok(()) => Json(json!({"queued":true})).into_response(),
        Err(error) => (StatusCode::SERVICE_UNAVAILABLE, error).into_response(),
    }
}
async fn export(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    axum::extract::Path(format): axum::extract::Path<String>,
) -> Response {
    if !cast.authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let (kind, mime, name) = match format.as_str() {
        "json" => (ExportFormat::Json, "application/json", "flagged-mixes.json"),
        "csv" => (
            ExportFormat::Csv,
            "text/csv; charset=utf-8",
            "flagged-mixes.csv",
        ),
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    let store = match cast.reports.store() {
        Ok(store) => store,
        Err(error) => return (StatusCode::SERVICE_UNAVAILABLE, error).into_response(),
    };
    match tokio::task::spawn_blocking(move || store.flagged_bytes(kind)).await {
        Ok(Ok(bytes)) => (
            [
                ("content-type", mime),
                ("cache-control", "no-store"),
                (
                    "content-disposition",
                    &format!("attachment; filename=\"{name}\""),
                ),
            ],
            bytes,
        )
            .into_response(),
        Ok(Err(error)) => (StatusCode::SERVICE_UNAVAILABLE, error).into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "Mix report export stopped").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use amp_core::transition_report::{Journal, Song};
    use axum::http::Request;
    use tower::ServiceExt;

    fn fixture() -> (tempfile::TempDir, Arc<Cast>) {
        let directory = tempfile::tempdir().unwrap();
        let music = directory.path().join("music");
        std::fs::create_dir(&music).unwrap();
        let cast = Cast::new(
            music.clone(),
            amp_core::scan(&music).unwrap(),
            Some("test-code".into()),
        );
        *cast.config_dir.lock().unwrap() = Some(directory.path().join("settings"));
        (directory, cast)
    }
    fn record(index: usize) -> Transition {
        let song = Song {
            id: format!("song-{index}"),
            title: format!("Song {index}"),
            artist: Some("Artist".into()),
            path: format!("song-{index}.wav"),
        };
        Transition {
            id: format!("mix-{index}"),
            timestamp_ms: 0,
            phase: Phase::Active,
            outgoing: song.clone(),
            incoming: Song {
                id: format!("next-{index}"),
                ..song
            },
            style: "steady".into(),
            technique: Some("crossfade".into()),
            technique_reason: "Rendered crossfade".into(),
            skipped_techniques: vec![],
            target_energy: Some(6.),
            outgoing_energy: Some(6.),
            incoming_energy: Some(6.),
            exit_seconds: Some(100.),
            entry_seconds: 0.,
            outgoing_gain_db: Some(0.),
            incoming_gain_db: Some(0.),
            candidates: vec![],
            selection_reason: "Requested order".into(),
            flag: None,
        }
    }
    #[tokio::test]
    async fn rendered_ten_handoffs_two_flags_export_only_two_without_changing_playback() {
        let (directory, cast) = fixture();
        let protected = directory.path().join("music/manual-preparation.json");
        std::fs::write(&protected, b"manual preparation must stay unchanged").unwrap();
        // Scheduling and decoding alone must not create a history entry.
        drop(Rendered::new(cast.reports.clone(), record(100)));
        for index in 0..10 {
            let mut rendered = Rendered::new(cast.reports.clone(), record(index));
            rendered.wrote(110., Some(6.));
            if index != 9 {
                rendered.complete();
            }
        }
        let store = cast.reports.store().unwrap();
        store.flush().unwrap();
        assert_eq!(store.view().unwrap().count, 10);
        let app = super::super::router(cast.clone());
        for index in [2, 9] {
            let response = app
                .clone()
                .oneshot(
                    Request::post("/api/mix-reports/flag")
                        .header("content-type", "application/json")
                        .header("x-amp-password", "test-code")
                        .body(Body::from(format!(
                            r#"{{"id":"mix-{index}","reason":"beats_off"}}"#
                        )))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
        }
        let response = app
            .clone()
            .oneshot(
                Request::get("/api/mix-reports/export/json")
                    .header("x-amp-password", "test-code")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let bytes = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap();
        let flags: Vec<Transition> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            flags.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["mix-2", "mix-9"]
        );
        assert_eq!(flags[0].phase, Phase::Completed);
        assert_eq!(flags[1].phase, Phase::Cancelled);
        let response = app
            .oneshot(
                Request::get("/api/mix-reports/export/csv")
                    .header("x-amp-password", "test-code")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let csv = axum::body::to_bytes(response.into_body(), 8 * 1024 * 1024)
            .await
            .unwrap();
        assert_eq!(std::str::from_utf8(&csv).unwrap().lines().count(), 3);
        store.flush().unwrap();
        let persisted: Journal = serde_json::from_slice(
            &std::fs::read(directory.path().join("settings/transition-reports.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(persisted.records.len(), 10);
        assert_eq!(
            persisted
                .records
                .iter()
                .filter(|row| row.flag.is_some())
                .count(),
            2
        );
        assert!(!cast.station.lock().await.running);
        assert_eq!(
            std::fs::read(protected).unwrap(),
            b"manual preparation must stay unchanged"
        );
    }
    #[tokio::test]
    async fn report_routes_reject_wrong_credentials_cross_site_and_invalid_format() {
        let (_directory, cast) = fixture();
        let app = super::super::router(cast);
        for request in [
            Request::get("/api/mix-reports/export/json")
                .body(Body::empty())
                .unwrap(),
            Request::get("/api/mix-reports/export/json")
                .header("x-amp-password", "test-code")
                .header("sec-fetch-site", "cross-site")
                .body(Body::empty())
                .unwrap(),
        ] {
            assert_eq!(
                app.clone().oneshot(request).await.unwrap().status(),
                StatusCode::UNAUTHORIZED
            );
        }
        assert_eq!(
            app.oneshot(
                Request::get("/api/mix-reports/export/xml")
                    .header("x-amp-password", "test-code")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap()
            .status(),
            StatusCode::BAD_REQUEST
        );
    }
    #[tokio::test]
    async fn damaged_history_is_not_replaced_by_download() {
        let (directory, cast) = fixture();
        let settings = directory.path().join("settings");
        std::fs::create_dir(&settings).unwrap();
        let history = settings.join("transition-reports.json");
        std::fs::write(&history, b"damaged").unwrap();
        let response = super::super::router(cast)
            .oneshot(
                Request::get("/api/mix-reports/export/json")
                    .header("x-amp-password", "test-code")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(std::fs::read(history).unwrap(), b"damaged");
    }
}
