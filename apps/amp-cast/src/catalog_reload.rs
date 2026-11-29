//! Explicit recovery for an unavailable cold Library. Never changes a ready catalog or audio.
use super::*;
pub(super) fn routes(host: Arc<catalog::Catalog>) -> Router {
    Router::new()
        .route("/api/library/reload", post(reload))
        .with_state(host)
}
async fn reload(State(host): State<Arc<catalog::Catalog>>, headers: HeaderMap) -> Response {
    let cast = host.current();
    // Before a library is mounted its ID cannot be known. Bind to the advertised server
    // identity and existing password/origin rules, without weakening normal Library APIs.
    if headers.get("x-amp-server").and_then(|h| h.to_str().ok()) != Some(cast.server_id.as_str())
        || !cast.password.as_ref().is_none_or(|p| !p.is_empty())
        || !cast.authorized(&headers)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if cast.catalog_ready {
        return (StatusCode::CONFLICT,Json(serde_json::json!({"error":"Library is already available; existing playback was kept"}))).into_response();
    }
    host.reload.notify_one();
    (
        StatusCode::ACCEPTED,
        Json(serde_json::json!({"server_id":cast.server_id,"catalog_state":"loading"})),
    )
        .into_response()
}
#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;
    #[tokio::test]
    async fn cold_reload_requires_server_identity_password_and_trusted_origin() {
        let root = tempfile::tempdir().unwrap();
        let host = catalog::Catalog::loading(
            root.path().into(),
            Some("secret".into()),
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        let request = |server: &str, password: &str, origin: bool| {
            let mut request = axum::http::Request::builder()
                .method("POST")
                .uri("/api/library/reload")
                .header("x-amp-server", server)
                .header("x-amp-password", password);
            if origin {
                request = request
                    .header("origin", "http://other")
                    .header("host", "local");
            }
            request.body(Body::empty()).unwrap()
        };
        for request in [
            request("other", "secret", false),
            request("server", "wrong", false),
            request("server", "secret", true),
            request("", "secret", false),
        ] {
            assert_eq!(
                host.router().oneshot(request).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
        assert_eq!(
            host.router()
                .oneshot(request("server", "secret", false))
                .await
                .unwrap()
                .status(),
            StatusCode::ACCEPTED
        );
        assert!(host.current().library_id.is_none());
        assert!(!host.current().station.lock().await.running);
    }
}
