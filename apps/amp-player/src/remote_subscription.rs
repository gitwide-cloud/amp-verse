//! One authenticated WebSocket subscription, cancelled by the owning view. Never polls/retries.
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_tungstenite::tungstenite::{
    client::IntoClientRequest,
    http::HeaderValue,
    protocol::{Message, WebSocketConfig},
};
pub struct Subscription {
    cancel: Option<oneshot::Sender<()>>,
}
impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }
}
pub fn supported(info: &Value) -> bool {
    info["capabilities"]["events"] == "websocket" && info["capabilities"]["state_events"] == 1
        || info["capabilities"].as_array().is_some_and(|v| {
            v.iter().any(|v| v == "state_events_v1") && v.iter().any(|v| v == "websocket")
        })
}
fn state(value: &str, session: &str) -> Result<Value, String> {
    let state: Value =
        serde_json::from_str(value).map_err(|_| "Unsupported source event snapshot")?;
    if state["control"]["session"] != session || !state["amp"].is_object() {
        return Err("Source event identity changed. Connect again.".into());
    }
    Ok(state)
}
impl Subscription {
    pub fn start(
        base: &str,
        password: &str,
        session: &str,
        deliver: impl Fn(Result<Value, String>) + Send + 'static,
    ) -> Result<Self, String> {
        let mut url = url::Url::parse(base).map_err(|_| "Invalid source origin")?;
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !matches!(url.path(), "" | "/")
        {
            return Err("Event subscription requires the selected origin".into());
        }
        let scheme = match url.scheme() {
            "http" => "ws",
            "https" => "wss",
            _ => return Err("Unsupported source transport".into()),
        };
        url.set_scheme(scheme)
            .map_err(|_| "Invalid source event transport")?;
        url.set_path("/api/v1/events");
        url.set_query(None);
        url.set_fragment(None);
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|_| "Invalid event subscription")?;
        request.headers_mut().insert(
            "x-amp-password",
            HeaderValue::from_str(password).map_err(|_| "Invalid source password")?,
        );
        request.headers_mut().insert(
            "x-amp-session",
            HeaderValue::from_str(session).map_err(|_| "Invalid source session")?,
        );
        let session = session.to_owned();
        let (cancel, mut stopped) = oneshot::channel();
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                for (name, value) in
                    crate::device_pairing::control_headers("GET", "/api/v1/events", &session, &[])
                {
                    request.headers_mut().insert(
                        name,
                        HeaderValue::from_str(&value).map_err(|_| "Invalid device credentials")?,
                    );
                }
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())?;
                runtime.block_on(async {
   let mut config=WebSocketConfig::default();config.max_message_size=Some(1024*1024);config.max_frame_size=Some(1024*1024);
   let connected=tokio::select!{_= &mut stopped=>return Ok(()),value=tokio::time::timeout(Duration::from_secs(4),tokio_tungstenite::connect_async_with_config(request,Some(config),true))=>value.map_err(|_|"Source subscription timed out")?};
   let(mut socket,_)=connected.map_err(|e|format!("Unsupported or disconnected source event stream: {e}"))?;
   let first_deadline=tokio::time::Instant::now()+Duration::from_secs(4);let mut initial=true;
   loop {let incoming=if initial{tokio::select!{_= &mut stopped=>return Ok(()),value=tokio::time::timeout_at(first_deadline,socket.next())=>value.map_err(|_|"Source did not provide an initial event snapshot")?}}else{tokio::select!{_= &mut stopped=>return Ok(()),value=socket.next()=>value}};
    match incoming{Some(Ok(Message::Text(value)))=>{let value=state(&value,&session)?;deliver(Ok(value));initial=false;},Some(Ok(Message::Ping(value)))=>{socket.send(Message::Pong(value)).await.map_err(|e|e.to_string())?;},Some(Ok(Message::Pong(_)))=>(),Some(Ok(Message::Close(_)))|None=>return Err("Disconnected: source event subscription closed. Connect explicitly to resume.".into()),Some(Err(error))=>return Err(format!("Disconnected: source event stream failed: {error}")),_=>return Err("Unsupported source event message".into())}
   }
  })
            })();
            if let Err(error) = result {
                deliver(Err(error));
            }
        });
        Ok(Self {
            cancel: Some(cancel),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_delivery_version_is_required_without_poll_fallback() {
        assert!(supported(
            &serde_json::json!({"capabilities":["websocket","state_events_v1"]})
        ));
        assert!(supported(
            &serde_json::json!({"capabilities":{"events":"websocket","state_events":1}})
        ));
        assert!(!supported(
            &serde_json::json!({"capabilities":["websocket"]})
        ));
        assert!(!supported(
            &serde_json::json!({"capabilities":{"events":"poll"}})
        ));
    }
    #[test]
    fn every_push_is_bound_to_the_selected_source() {
        let value = serde_json::json!({"control":{"session":"a"},"amp":{}}).to_string();
        assert!(state(&value, "a").is_ok());
        assert!(state(&value, "b").is_err());
    }
}
