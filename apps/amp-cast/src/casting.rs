//! Public bounded routing identity. Controls use trusted discovery, never supplied URLs.
use super::{Cast, Station};
use serde_json::{Value, json};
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
            part.trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok()
        })
        || value
            .split_whitespace()
            .any(|part| part.parse::<std::net::SocketAddr>().is_ok())
    {
        fallback.into()
    } else {
        value.into()
    }
}
fn host_label() -> String {
    let host = std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    safe_label(&host, "AMP Verse host")
}
pub(super) fn summary(cast: &Cast, station: &Station) -> Value {
    let uploaded = station.source == "live_dj" && station.live_token.is_some();
    let player = station.source == "live_dj" && !uploaded;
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
            "Station",
        )
    };
    json!({
        "version":1,"owner_server_id":cast.server_id,"owner_station_id":cast.station_id,
        "host_label":host_label(),
        "station_label":safe_label(station.name.as_deref().unwrap_or(&cast.station_name), "AMP Radio"),
        "source_kind":if player {"player"} else {station.source.as_str()},
        "source_label":source_label,"control_target":if player {"player"} else {"station"},
        "outputs":cast.google_cast.public_output().into_iter().collect::<Vec<_>>()
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels_exclude_network_locations_and_credentials() {
        for value in [
            "http://host/?token=secret",
            "192.168.1.2",
            "[::1]",
            "192.168.1.2:31337",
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
