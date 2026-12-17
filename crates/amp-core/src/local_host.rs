//! Host-name guard for LAN-only HTTP services.
//!
//! AMP servers are meant for the home network and stay password-free by
//! default. A web page on the internet can still reach such a server through a
//! visitor's browser by pointing its own domain at a LAN address ("DNS
//! rebinding"). Browsers then send that public domain in the `Host` header, so
//! browser requests are accepted only for names that cannot belong to an
//! outside website.

/// Extra accepted host names, comma separated (for example a reverse proxy or
/// VPN name such as `music.example.net`).
pub const EXTRA_HOSTS_ENV: &str = "AMP_ALLOWED_HOSTS";

/// Preferred mDNS name for the server web interface.
pub const UI_HOST: &str = "ampverse.local";

/// True when a request carries markers that only browsers send.
pub fn from_browser(header: impl Fn(&str) -> Option<String>) -> bool {
    ["origin", "sec-fetch-site", "sec-fetch-mode", "cookie"]
        .iter()
        .any(|name| header(name).is_some())
        || header("user-agent").is_some_and(|agent| agent.starts_with("Mozilla/"))
}

/// True when `host` (a `Host` header value, port optional) names this machine
/// or the local network rather than an internet domain.
pub fn is_local(host: &str) -> bool {
    is_local_with(host, std::env::var(EXTRA_HOSTS_ENV).ok().as_deref())
}

pub fn is_local_with(host: &str, extra: Option<&str>) -> bool {
    let name = strip_port(host.trim())
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if name.is_empty() {
        return false;
    }
    if name.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    if extra.is_some_and(|list| {
        list.split(',')
            .map(|entry| entry.trim().trim_end_matches('.').to_ascii_lowercase())
            .any(|entry| !entry.is_empty() && entry == name)
    }) {
        return true;
    }
    if !name.contains('.') {
        // Single-label names (Windows computer names, router DHCP names) are
        // resolved by the local network and cannot be registered publicly.
        return valid_label_chars(&name);
    }
    [".local", ".lan", ".home.arpa", ".internal", ".localhost"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
        && valid_label_chars(&name)
}

fn strip_port(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[') {
        // Bracketed IPv6 literal, optionally followed by :port.
        return rest.split(']').next().unwrap_or("");
    }
    match host.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => {
            name
        }
        _ => host,
    }
}

fn valid_label_chars(name: &str) -> bool {
    name.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_lan_names_and_addresses() {
        for host in [
            "192.168.1.20:8787",
            "127.0.0.1",
            "[::1]:8787",
            "[fe80::1]",
            "localhost:8787",
            UI_HOST,
            "AMPVERSE-2.local.:8787",
            "MUSIC-PC:8787",
            "nas.local",
            "server.lan:8787",
            "box.home.arpa",
            "nas.local.",
        ] {
            assert!(is_local_with(host, None), "{host}");
        }
    }

    #[test]
    fn rejects_internet_domains() {
        for host in [
            "ampverse.ui",
            "ampverse.local.example.com",
            "evil.example.com:8787",
            "attacker.net",
            "192.168.1.20.nip.io",
            "",
            "localhost.evil.com",
            "a b",
        ] {
            assert!(!is_local_with(host, None), "{host}");
        }
    }

    #[test]
    fn extra_hosts_are_opt_in() {
        assert!(!is_local_with("music.example.net", None));
        assert!(is_local_with(
            "music.example.net:443",
            Some("other.test, Music.Example.net")
        ));
    }

    #[test]
    fn browser_markers() {
        let none = |_: &str| None;
        assert!(!from_browser(none));
        assert!(from_browser(
            |n: &str| (n == "sec-fetch-site").then(|| "none".into())
        ));
        assert!(from_browser(
            |n: &str| (n == "user-agent").then(|| "Mozilla/5.0".into())
        ));
        assert!(!from_browser(
            |n: &str| (n == "user-agent").then(|| "okhttp/4.12".into())
        ));
    }
}
