//! Display-only casting ownership. Navigation never starts or redirects audio.
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
pub(super) struct Casting {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub owner_server_id: String,
    #[serde(default)]
    pub owner_station_id: String,
    #[serde(default)]
    pub host_label: String,
    #[serde(default)]
    pub source_label: String,
    #[serde(default)]
    pub control_target: String,
    #[serde(default)]
    pub outputs: Vec<Output>,
}
#[derive(Clone, Debug, Default, Deserialize)]
pub(super) struct Output {
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub receiver_name: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub confirmed_active: bool,
    #[serde(default)]
    pub controller_active: bool,
}
impl Casting {
    pub fn bound_to(&self, server: &str, station: &str) -> bool {
        self.version == 1
            && !server.is_empty()
            && !station.is_empty()
            && self.owner_server_id == server
            && self.owner_station_id == station
    }
    pub fn control_url(&self, address: &str, server: &str, station: &str) -> Option<String> {
        if !self.bound_to(server, station)
            || address
                .chars()
                .any(|c| c.is_whitespace() || "/\\@?#".contains(c))
        {
            return None;
        }
        let (host, port) = address.rsplit_once(':')?;
        if host.is_empty() || port.parse::<u16>().ok()? == 0 {
            return None;
        }
        let target = match self.control_target.as_str() {
            "player" => "player",
            "station" => "cast",
            _ => return None,
        };
        Some(format!("http://{address}/#{target}"))
    }
}
impl Output {
    pub fn label(&self) -> Option<&'static str> {
        match self.protocol.as_str() {
            "google_cast" => Some("Google"),
            "dlna" => Some("DLNA"),
            _ => None,
        }
    }
    pub fn active(&self) -> bool {
        self.label().is_some()
            && !self.receiver_name.trim().is_empty()
            && self.confirmed_active
            && self.controller_active
            && self.state == "playing"
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn route() -> Casting {
        serde_json::from_str(r#"{"version":1,"owner_server_id":"s","owner_station_id":"t","host_label":"Office","source_label":"R&B","control_target":"station","outputs":[{"protocol":"google_cast","receiver_name":"Bigo","state":"playing","controller_active":true,"confirmed_active":true}]}"#).unwrap()
    }
    #[test]
    fn source_controls_are_bound_to_identity_and_trusted_authority() {
        let mut value = route();
        assert_eq!(
            value.control_url("officecomp:8787", "s", "t").as_deref(),
            Some("http://officecomp:8787/#cast")
        );
        assert!(value.control_url("officecomp:8787", "other", "t").is_none());
        for authority in [
            "evil/a:8787",
            "user@office:8787",
            "office:8787?next=evil",
            "office:0",
            "office:abc",
        ] {
            assert!(value.control_url(authority, "s", "t").is_none());
        }
        value.control_target = "https://untrusted.invalid".into();
        assert!(value.control_url("officecomp:8787", "s", "t").is_none());
        value.control_target = "player".into();
        assert_eq!(
            value.control_url("officecomp:8787", "s", "t").as_deref(),
            Some("http://officecomp:8787/#player")
        );
    }
    #[test]
    fn paused_stale_failed_and_unknown_protocols_cannot_show_active_badges() {
        let mut value = route().outputs.remove(0);
        assert!(value.active());
        for state in ["paused", "connecting", "unconfirmed", "error", "buffering"] {
            value.state = state.into();
            assert!(!value.active());
        }
        value.state = "playing".into();
        value.confirmed_active = false;
        assert!(!value.active());
        value.confirmed_active = true;
        value.controller_active = false;
        assert!(!value.active());
        value.controller_active = true;
        value.protocol = "unknown".into();
        assert!(!value.active());
        value.protocol = "dlna".into();
        assert!(value.active());
    }
}
