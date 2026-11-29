//! Small LAN-only Cast discovery. Replies do not authorize station commands.
use serde::{Deserialize, Serialize};
use std::{
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};
pub const PORT: u16 = 18787;
pub const QUERY: &[u8] = b"AMPVERSE_CAST_DISCOVER_V1";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Advertisement {
    pub protocol: u32,
    pub service: String,
    pub server_id: String,
    pub station_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub host_label: String,
    /// Optional role hint; clients must verify capabilities and identity over HTTP.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server_role: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
}
impl Advertisement {
    pub fn valid(&self) -> bool {
        self.protocol == 1
            && self.service == "amp-cast"
            && !self.server_id.is_empty()
            && !self.station_id.is_empty()
            && self.port > 0
            && self.name.len() <= 256
            && self.host_label.len() <= 256
            && !self.host_label.chars().any(char::is_control)
            && !self.host_label.contains("://")
            && !self.host_label.contains('/')
            && !self.host_label.contains(char::from(92))
            && !self.host_label.contains('@')
            && !self.host_label.contains('?')
            && !self.host_label.contains('=')
            && !self.host_label.split_whitespace().any(|part| {
                part.trim_matches(['[', ']', '(', ')', ',', ';']).parse::<std::net::IpAddr>().is_ok()
                    || part.trim_matches(['(', ')', ',', ';']).parse::<SocketAddr>().is_ok()
            })
            && self.paths.len() <= 8
            && self.paths.iter().all(|path| {
                path.strip_prefix("http://")
                    .and_then(|value| value.parse::<SocketAddr>().ok())
                    .is_some_and(|address| address.port() == self.port
                        && matches!(address.ip(), std::net::IpAddr::V4(ip) if ip.is_private() && !ip.is_loopback()))
            })
    }
}
#[derive(Clone, Debug)]
pub struct Found {
    pub address: String,
    pub info: Advertisement,
}
pub fn discover() -> Result<Vec<Found>, String> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    socket
        .set_read_timeout(Some(Duration::from_millis(150)))
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut found = Vec::<Found>::new();
    let mut next_send = Instant::now();
    let mut packet = [0; 2048];
    while Instant::now() < deadline {
        if Instant::now() >= next_send {
            for host in ["255.255.255.255", "127.0.0.1"] {
                let _ = socket.send_to(QUERY, format!("{host}:{PORT}"));
            }
            next_send = Instant::now() + Duration::from_secs(1);
        }
        match socket.recv_from(&mut packet) {
            Ok((len, peer)) => {
                if let Some(info) = parse_reply(&packet[..len], peer)
                    && !found.iter().any(|f| {
                        f.info.server_id == info.info.server_id
                            && f.info.station_id == info.info.station_id
                    })
                {
                    found.push(info);
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(found)
}
pub fn parse_reply(bytes: &[u8], peer: SocketAddr) -> Option<Found> {
    let info: Advertisement = serde_json::from_slice(bytes).ok()?;
    if !info.valid() {
        return None;
    }
    Some(Found {
        address: SocketAddr::new(peer.ip(), info.port).to_string(),
        info,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_replies_and_optional_private_paths_are_compatible() {
        let bytes=br#"{"protocol":1,"service":"amp-cast","server_id":"s","station_id":"t","name":"Home","port":8787}"#;
        let legacy = parse_reply(bytes, "192.168.1.227:18787".parse().unwrap()).unwrap();
        assert!(legacy.info.paths.is_empty());
        assert!(legacy.info.host_label.is_empty());
        assert!(
            !serde_json::to_value(&legacy.info)
                .unwrap()
                .as_object()
                .unwrap()
                .contains_key("host_label")
        );
        let mut info = legacy.info;
        info.paths = vec!["http://192.168.1.93:8787".into()];
        let parsed = parse_reply(
            &serde_json::to_vec(&info).unwrap(),
            "192.168.1.227:18787".parse().unwrap(),
        )
        .unwrap();
        assert_eq!(parsed.address, "192.168.1.227:8787");
        assert_eq!(parsed.info.paths, ["http://192.168.1.93:8787"]);
        for invalid in [
            "http://127.0.0.1:8787",
            "http://0.0.0.0:8787",
            "http://8.8.8.8:8787",
            "http://user:pw@192.168.1.93:8787",
            "http://192.168.1.93:80",
            "http://192.168.1.93:8787/path",
        ] {
            info.paths = vec![invalid.into()];
            assert!(!info.valid(), "accepted {invalid}");
        }
    }
    #[test]
    fn host_identity_is_additive_bounded_and_display_only() {
        let peer = "192.168.1.50:18787".parse().unwrap();
        let legacy = br#"{"protocol":1,"service":"amp-cast","server_id":"s","station_id":"t","name":"AMP Radio","port":8787}"#;
        let mut info = parse_reply(legacy, peer).unwrap().info;
        for host in ["OFFICECOMP", "Sager", &"x".repeat(256)] {
            info.host_label = host.into();
            let found = parse_reply(&serde_json::to_vec(&info).unwrap(), peer).unwrap();
            assert_eq!(found.info.host_label, host);
            assert_eq!(found.info.name, "AMP Radio");
            assert_eq!(found.address, "192.168.1.50:8787");
        }
        for host in [
            "http://other/private",
            "192.168.1.2",
            "Office (192.168.1.2)",
            "192.168.1.2:8787",
            "[::1]",
            "user@example.com",
            "bad\nname",
            &"x".repeat(257),
        ] {
            info.host_label = host.into();
            assert!(
                parse_reply(&serde_json::to_vec(&info).unwrap(), peer).is_none(),
                "{host}"
            );
        }
        info.host_label = "OFFICECOMP".into();
        let mut with_unknown = serde_json::to_value(info).unwrap();
        with_unknown["future_optional_field"] = serde_json::json!(true);
        assert!(parse_reply(&serde_json::to_vec(&with_unknown).unwrap(), peer).is_some());
    }
    #[test]
    fn discovery_uses_reply_peer_not_an_advertised_url() {
        let reply = Advertisement {
            protocol: 1,
            service: "amp-cast".into(),
            server_id: "server-a".into(),
            station_id: "station-a".into(),
            name: "Home radio".into(),
            host_label: "OFFICECOMP".into(),
            server_role: "library_server".into(),
            port: 8787,
            paths: vec!["http://192.168.1.93:8787".into()],
        };
        let bytes = serde_json::to_vec(&reply).unwrap();
        assert_eq!(
            parse_reply(&bytes, "192.168.1.50:18787".parse().unwrap())
                .unwrap()
                .address,
            "192.168.1.50:8787"
        );
        let mut bad = reply;
        bad.protocol = 2;
        assert!(
            parse_reply(
                &serde_json::to_vec(&bad).unwrap(),
                "127.0.0.1:1".parse().unwrap()
            )
            .is_none()
        );
    }
}
