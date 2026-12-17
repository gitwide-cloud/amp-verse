use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use std::net::IpAddr;

/// Keep the responder alive only for the lifetime of the HTTP listener.
pub(super) struct Announcement(ServiceDaemon);

impl Announcement {
    pub(super) fn browse(&self, pages: amp_cast::web_directory::Directory) {
        if let Ok(events) = self.0.browse("_http._tcp.local.") {
            tokio::spawn(async move {
                while let Ok(event) = events.recv_async().await {
                    pages.update(event);
                }
            });
        }
    }
}

impl Drop for Announcement {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}

fn service(ips: &[IpAddr], port: u16) -> mdns_sd::Result<ServiceInfo> {
    // Leave conflict probing enabled. mdns-sd changes a contested hostname
    // to ampverse-2.local., ampverse-3.local., etc. on the affected link.
    ServiceInfo::new(
        "_http._tcp.local.",
        "AMP Verse",
        &format!("{}.", amp_core::local_host::UI_HOST),
        ips,
        port,
        &[("path", "/"), ("service", "amp-cast")][..],
    )
}

fn start(ips: &[IpAddr], port: u16) -> mdns_sd::Result<Announcement> {
    let info = service(ips, port)?;
    let responder = Announcement(ServiceDaemon::new()?);
    responder.0.disable_interface(IfKind::All)?;
    for ip in ips {
        responder.0.enable_interface(IfKind::Addr(*ip))?;
    }
    responder.0.register(info)?;
    Ok(responder)
}

pub(super) fn announce(ips: &[IpAddr], port: u16) -> Option<Announcement> {
    if ips.is_empty() {
        return None;
    }
    start(ips, port)
        .map_err(|error| {
            eprintln!("Local web name unavailable ({error}). Use the server IP address instead.");
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_service_uses_discovery_addresses_and_the_advertised_port() {
        let addresses = [
            IpAddr::from([192, 168, 1, 40]),
            IpAddr::from([10, 0, 0, 42]),
        ];
        let info = service(&addresses, 9187).unwrap();
        assert_eq!(info.get_hostname(), "ampverse.local.");
        assert_eq!(info.get_type(), "_http._tcp.local.");
        assert_eq!(info.get_port(), 9187);
        assert_eq!(info.get_addresses(), &addresses.into_iter().collect());
        assert!(info.requires_probe());
        assert_eq!(info.get_property_val_str("path"), Some("/"));
    }

    #[test]
    fn no_eligible_interface_means_no_announcement() {
        assert!(announce(&[], 8787).is_none());
        assert!(super::super::advertised_addresses("127.0.0.1:8787".parse().unwrap()).is_empty());
    }
}
