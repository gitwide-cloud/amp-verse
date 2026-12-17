//! Advertised links only. Never contact a discovered device on the visitor's behalf.
use super::{Cast, HeaderMap, IntoResponse, Json, Response, State, StatusCode};
use mdns_sd::ServiceEvent;
use std::{
    collections::BTreeMap,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
pub struct Directory(Arc<Mutex<BTreeMap<String, Page>>>);

#[derive(Clone, serde::Serialize)]
struct Page {
    name: String,
    url: String,
    role: &'static str,
}

fn page(full: &str, ip: Ipv4Addr, port: u16, path: &str, service: Option<&str>) -> Option<Page> {
    if !ip.is_private() || port == 0 || ip.octets()[3] == 255 {
        return None;
    }
    let name = full.strip_suffix("._http._tcp.local.")?.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return None;
    }
    let path = if path.starts_with('/')
        && !path.starts_with("//")
        && path.len() <= 512
        && !path.contains(['\\', '?', '#'])
        && !path.chars().any(char::is_control)
    {
        path
    } else {
        "/"
    };
    Some(Page {
        name: name.chars().take(80).collect(),
        url: format!("http://{ip}:{port}{path}"),
        role: match service {
            Some("amp-cast") => "AMP server",
            Some("amp-player") => "AMP desktop",
            Some("amp-phone") => "AMP phone",
            _ => "Network device",
        },
    })
}

impl Directory {
    pub fn update(&self, event: ServiceEvent) {
        let mut entries = self.0.lock().unwrap();
        match event {
            ServiceEvent::ServiceResolved(info) => {
                let key = info.get_fullname();
                entries.remove(key);
                if entries.len() < 256
                    && let Some(item) = info
                        .get_addresses_v4()
                        .into_iter()
                        .filter_map(|ip| {
                            page(
                                key,
                                ip,
                                info.get_port(),
                                info.get_property_val_str("path").unwrap_or("/"),
                                info.get_property_val_str("service"),
                            )
                        })
                        .min_by_key(|p| p.url.clone())
                {
                    entries.insert(key.to_owned(), item);
                }
            }
            ServiceEvent::ServiceRemoved(_, key) => {
                entries.remove(&key);
            }
            _ => {}
        }
    }
}

pub(super) async fn pages(State(cast): State<Arc<Cast>>, headers: HeaderMap) -> Response {
    if !cast.device_write_allowed(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let entries = cast.web_pages.0.lock().unwrap();
    Json(entries.values().cloned().collect::<Vec<_>>()).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_private_http_links_and_no_url_override() {
        let name = "Printer._http._tcp.local.";
        for ip in [
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::new(8, 8, 8, 8),
        ] {
            assert!(page(name, ip, 80, "/", None).is_none());
        }
        let ip = Ipv4Addr::new(10, 0, 0, 10);
        for bad in [
            "//example.org",
            "javascript:alert(1)",
            "/a?secret=1",
            "/\\other",
        ] {
            assert_eq!(
                page(name, ip, 80, bad, None).unwrap().url,
                "http://10.0.0.10:80/"
            );
        }
        let p = page(name, ip, 8080, "/admin", None).unwrap();
        assert_eq!(p.url, "http://10.0.0.10:8080/admin");
        let pages = Directory::default();
        pages.0.lock().unwrap().insert(name.into(), p);
        pages.update(ServiceEvent::ServiceRemoved(
            "_http._tcp.local.".into(),
            name.into(),
        ));
        assert!(pages.0.lock().unwrap().is_empty());
    }
}
