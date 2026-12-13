//! Library reads are independent of the optional control password.
use axum::http::Method;
pub(super) fn route(method: &Method, path: &str) -> bool {
    if *method != Method::GET && *method != Method::HEAD {
        return false;
    }
    if matches!(
        path,
        "/api/sync/v1/playlists"
            | "/api/player/audio"
            | "/api/player/metadata"
            | "/api/player/playlist"
            | "/api/player/playlist/contents"
            | "/api/library/playback"
            | "/api/library/content"
            | "/api/smart/manifest"
            | "/api/station/playlists"
            | "/api/station/requests"
    ) {
        return true;
    }
    let Some((id, action)) = path
        .strip_prefix("/api/smart/tracks/")
        .and_then(|tail| tail.split_once('/'))
    else {
        return false;
    };
    !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && matches!(action, "audio" | "basic" | "metadata" | "preparation")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_library_reads_use_the_read_permission() {
        for path in [
            "/api/player/audio",
            "/api/player/metadata",
            "/api/player/playlist",
            "/api/player/playlist/contents",
            "/api/sync/v1/playlists",
            "/api/library/playback",
            "/api/library/content",
            "/api/smart/manifest",
            "/api/smart/tracks/42/preparation",
            "/api/station/playlists",
        ] {
            assert!(route(&Method::GET, path));
            assert!(route(&Method::HEAD, path));
            assert!(!route(&Method::POST, path));
        }
        for path in [
            "/api/studio/tracks",
            "/api/player/play",
            "/api/update",
            "/api/unknown",
        ] {
            assert!(!route(&Method::GET, path));
        }
    }
}
