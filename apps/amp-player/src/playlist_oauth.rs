//! Spotify PKCE sign-in on a loopback callback. No client secret is embedded.
use super::playlist_service::{Access, Http, save_access, spotify_tokens};
use axum::{
    Router,
    extract::{Query, State},
    response::IntoResponse,
    routing::get,
};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex, mpsc};
use tokio::sync::oneshot;
const REDIRECT: &str = "http://127.0.0.1:43871/callback";
struct Callback {
    state: String,
    send: Mutex<Option<oneshot::Sender<Result<String, String>>>>,
}
async fn callback(
    State(state): State<Arc<Callback>>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    if query.get("state") != Some(&state.state) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            "This sign-in request did not match AMP Verse.",
        );
    }
    let result = if query.contains_key("error") {
        Err("Spotify sign-in was canceled or denied.".into())
    } else {
        query
            .get("code")
            .filter(|c| !c.is_empty() && c.len() <= 4096)
            .cloned()
            .ok_or_else(|| "Spotify did not return an authorization code.".into())
    };
    if let Ok(mut send) = state.send.lock() {
        if let Some(send) = send.take() {
            let _ = send.send(result);
        }
    }
    (
        axum::http::StatusCode::OK,
        "Account response received. Return to AMP Verse; you may close this tab.",
    )
}
fn authorize(client: &str, state: &str, verifier: &str) -> Result<String, String> {
    if client.is_empty()
        || client.len() > 256
        || !client
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err("Enter the Spotify application's client ID first.".into());
    }
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    let mut url = url::Url::parse("https://accounts.spotify.com/authorize")
        .map_err(|_| "Invalid account endpoint")?;
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"),
        ("client_id", client),
        ("redirect_uri", REDIRECT),
        ("scope", "playlist-read-private playlist-read-collaborative"),
        ("state", state),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ]);
    Ok(url.to_string())
}
pub enum Event {
    Browser(String),
    Connected(Result<Access, String>),
}
pub fn connect(
    access: Access,
    send: mpsc::Sender<Event>,
    ctx: eframe::egui::Context,
    cancel: oneshot::Receiver<()>,
) {
    std::thread::spawn(move || {
        let result = (|| {
            let verifier = format!(
                "{}{}",
                amp_core::playlist_source::new_id().replace('-', ""),
                amp_core::playlist_source::new_id().replace('-', "")
            );
            let state = amp_core::playlist_source::new_id();
            let url = authorize(&access.spotify_client, &state, &verifier)?;
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|_| "Cannot start the sign-in callback.")?;
            let code=runtime.block_on(async{
                let listener=tokio::net::TcpListener::bind("127.0.0.1:43871").await.map_err(|_|"The local sign-in port is busy. Close another sign-in attempt and retry.")?;
                let (code_tx,code_rx)=oneshot::channel();let state=Arc::new(Callback{state,send:Mutex::new(Some(code_tx))});
                let app=Router::new().route("/callback",get(callback)).with_state(state);
                let (stop_tx,stop_rx)=oneshot::channel::<()>();
                let mut server=tokio::spawn(async move{axum::serve(listener,app).with_graceful_shutdown(async{let _=stop_rx.await;}).await});
                if send.send(Event::Browser(url)).is_err(){server.abort();return Err("Sign-in window closed.".into());}ctx.request_repaint();
                let result=tokio::select!{code=code_rx=>code.map_err(|_|"Sign-in callback stopped.".to_string())?,_ =tokio::time::sleep(std::time::Duration::from_secs(180))=>Err("Spotify sign-in timed out. Try connecting again.".into()),_ =cancel=>Err("Spotify sign-in canceled.".into())};
                let _=stop_tx.send(());if tokio::time::timeout(std::time::Duration::from_secs(1),&mut server).await.is_err(){server.abort();}
                result
            })?;
            let token = Http::new().form(
                "https://accounts.spotify.com/api/token",
                &[
                    ("grant_type", "authorization_code"),
                    ("code", &code),
                    ("redirect_uri", REDIRECT),
                    ("client_id", &access.spotify_client),
                    ("code_verifier", &verifier),
                ],
            )?;
            let mut connected = access;
            spotify_tokens(&mut connected, &token)?;
            save_access(&connected)?;
            Ok(connected)
        })();
        let _ = send.send(Event::Connected(result));
        ctx.request_repaint();
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_url_uses_expected_origin_loopback_state_and_hash_without_verifier() {
        let url = authorize("client123", "opaque-state", "private-verifier").unwrap();
        assert!(!url.contains("private-verifier"));
        let parsed = url::Url::parse(&url).unwrap();
        assert_eq!(parsed.host_str(), Some("accounts.spotify.com"));
        let q: std::collections::HashMap<_, _> = parsed.query_pairs().collect();
        assert_eq!(q["redirect_uri"], REDIRECT);
        assert_eq!(q["state"], "opaque-state");
        assert_eq!(q["code_challenge_method"], "S256");
    }
}
