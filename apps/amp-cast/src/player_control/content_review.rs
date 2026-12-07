//! Field-only reviews reuse fresh preparation and never issue playback commands.
use super::*;
use amp_core::content_advisory::{self, Classification};
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    source_sha256: String,
    // An empty map means absent; a present null remains distinguishable.
    extensions: serde_json::Map<String, Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    library_id: String,
    path: String,
    expected: Expected,
    next: Classification,
}
pub(super) fn routes() -> Router<Arc<Cast>> {
    Router::new().route(
        "/api/library/content",
        post(review).layer(axum::extract::DefaultBodyLimit::max(8192)),
    )
}
async fn review(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    Json(edit): Json<Review>,
) -> Response {
    if !allowed(&cast, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if cast.library_id.as_deref() != Some(edit.library_id.as_str()) {
        return error(StatusCode::CONFLICT, "Selected library changed");
    }
    if edit.path.len() > 4096
        || edit.expected.source_sha256.len() != 64
        || !edit
            .expected
            .source_sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || edit
            .expected
            .extensions
            .keys()
            .any(|key| key != "content_advisory")
    {
        return error(
            StatusCode::BAD_REQUEST,
            "Content review accepts only audio identity and the previous content marking",
        );
    }
    // Do not queue unbounded hashing/disk jobs from repeated taps.
    static REVIEWS: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    let Ok(permit) = REVIEWS
        .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(1)))
        .clone()
        .try_acquire_owned()
    else {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "Another content marking is being saved",
        );
    };
    match tokio::task::spawn_blocking(move || -> Result<Option<Value>, String> {
        let _permit = permit;
        super::super::playlist_sync::verify_library(&cast)?;
        let Some(index) = track_index(&cast, &edit.path) else {
            return Ok(None);
        };
        let track = cast.tracks.get(index).ok_or("Song left the catalog")?;
        let mut baseline = amp_core::Preparation {
            source_sha256: Some(edit.expected.source_sha256),
            ..Default::default()
        };
        baseline.extensions.extend(edit.expected.extensions);
        let saved = content_advisory::review(
            &cast.root,
            &cast.root.join(&track.path),
            &baseline,
            edit.next,
        )?;
        let preparation = serde_json::to_value(saved).map_err(|e| e.to_string())?;
        Ok(Some(
            json!({"version":1,"server_id":cast.server_id,"library_id":cast.library_id,
            "path":portable_path(&track.path),"preparation":preparation,
            "revision":amp_core::coordination::revision(&preparation)}),
        ))
    })
    .await
    {
        Ok(Ok(Some(value))) => Json(value).into_response(),
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Err(message)) => error(StatusCode::CONFLICT, &message),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use tower::ServiceExt;
    async fn submit(app: &Router, password: &str, body: &Value) -> Response {
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/library/content")
                    .header("content-type", "application/json")
                    .header("x-amp-password", password)
                    .body(Body::from(serde_json::to_vec(body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }
    #[tokio::test]
    async fn field_review_preserves_fresh_preparation_and_rejects_stale_or_unidentified_sources() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("song.mp3");
        std::fs::write(&path, b"original audio").unwrap();
        let unanalysed = root.path().join("unanalysed.mp3");
        std::fs::write(&unanalysed, b"unprepared audio").unwrap();
        let prepared = amp_core::Preparation {
            source_sha256: Some(amp_core::preparation::fingerprint(&path).unwrap()),
            cue_in: 4.,
            manual_override: true,
            ..Default::default()
        };
        amp_core::preparation::save(root.path(), std::path::Path::new("song.mp3"), &prepared)
            .unwrap();
        let cast = Cast::new(
            root.path().into(),
            amp_core::scan(root.path()).unwrap(),
            Some("secret".into()),
        );
        let generation = cast.station.lock().await.generation;
        let body = json!({"library_id":cast.library_id,"path":"song.mp3","expected":{"source_sha256":prepared.source_sha256,"extensions":{}},"next":"Explicit"});
        let app = routes().with_state(cast.clone());
        let mut unidentified = body.clone();
        unidentified["path"] = json!("unanalysed.mp3");
        unidentified["expected"]["source_sha256"] =
            json!(amp_core::preparation::fingerprint(&unanalysed).unwrap());
        assert_eq!(
            submit(&app, "secret", &unidentified).await.status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            content_advisory::classification(&amp_core::preparation::load(&unanalysed).unwrap()),
            Classification::Unknown
        );
        assert_eq!(
            submit(&app, "wrong", &body).await.status(),
            StatusCode::UNAUTHORIZED
        );
        for (field, value, status) in [
            ("library_id", json!("other"), StatusCode::CONFLICT),
            ("path", json!("../song.mp3"), StatusCode::NOT_FOUND),
        ] {
            let mut invalid = body.clone();
            invalid[field] = value;
            assert_eq!(submit(&app, "secret", &invalid).await.status(), status);
        }
        let mut invalid = body.clone();
        invalid["expected"]["extensions"]["bpm"] = json!(140);
        assert_eq!(
            submit(&app, "secret", &invalid).await.status(),
            StatusCode::BAD_REQUEST
        );
        let mut invalid = body.clone();
        invalid["preparation"] = json!({"cue_in":0});
        assert_eq!(
            submit(&app, "secret", &invalid).await.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        let mut invalid = body.clone();
        invalid["path"] = json!("x".repeat(9000));
        assert_eq!(
            submit(&app, "secret", &invalid).await.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        // A concurrent cue editor uses a fresh, revision-guarded snapshot.
        let (mut prepared, revision) = amp_core::preparation::load_with_revision(&path).unwrap();
        prepared.cue_in = 8.;
        prepared.bpm = Some(127.);
        amp_core::preparation::save_if_unchanged(
            root.path(),
            std::path::Path::new("song.mp3"),
            &prepared,
            revision.as_deref(),
        )
        .unwrap();
        let response = submit(&app, "secret", &body).await;
        assert_eq!(response.status(), StatusCode::OK);
        let receipt: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(receipt["preparation"]["content_advisory"], "Explicit");
        let saved = amp_core::preparation::load(&path).unwrap();
        assert_eq!(saved.cue_in, 8.);
        assert_eq!(saved.bpm, Some(127.));
        assert!(saved.manual_override);
        assert_eq!(std::fs::read(&path).unwrap(), b"original audio");
        assert_eq!(
            submit(&app, "secret", &body).await.status(),
            StatusCode::CONFLICT
        );
        let mut current = body.clone();
        current["expected"]["extensions"]["content_advisory"] = json!("Explicit");
        current["next"] = json!("Clean");
        std::fs::write(&path, b"replacement audio").unwrap();
        assert_eq!(
            submit(&app, "secret", &current).await.status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            content_advisory::classification(&amp_core::preparation::load(&path).unwrap()),
            Classification::Explicit
        );
        // A present malformed/null override is distinct from an absent field.
        std::fs::write(&path, b"original audio").unwrap();
        let (mut nullable, revision) = amp_core::preparation::load_with_revision(&path).unwrap();
        nullable
            .extensions
            .insert("content_advisory".into(), Value::Null);
        amp_core::preparation::save_if_unchanged(
            root.path(),
            std::path::Path::new("song.mp3"),
            &nullable,
            revision.as_deref(),
        )
        .unwrap();
        assert_eq!(
            submit(&app, "secret", &body).await.status(),
            StatusCode::CONFLICT
        );
        let mut repair = body.clone();
        repair["expected"]["extensions"]["content_advisory"] = Value::Null;
        repair["next"] = json!("Unknown");
        assert_eq!(
            submit(&app, "secret", &repair).await.status(),
            StatusCode::OK
        );
        assert_eq!(
            content_advisory::classification(&amp_core::preparation::load(&path).unwrap()),
            Classification::Unknown
        );
        assert_eq!(cast.station.lock().await.generation, generation);
        assert!(cast.selection.lock().unwrap().is_none());
    }
}
