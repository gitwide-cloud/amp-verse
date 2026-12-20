use amp_cast::startup_catalog;
use std::{net::SocketAddr, path::PathBuf};
#[cfg(target_os = "linux")]
mod managed_password;
mod web_address;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(run());
    // A background catalogue refresh must not hold a verified restart indefinitely.
    runtime.shutdown_timeout(std::time::Duration::from_secs(3));
    result
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Usage: amp-cast <music-folder>; AMP_CAST_BIND=0.0.0.0:8787 enables LAN")?,
    );
    let root = if root.is_absolute() {
        root
    } else {
        std::env::current_dir()?.join(root)
    };
    let address: SocketAddr = std::env::var("AMP_CAST_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8787".into())
        .parse()?;
    let password = std::env::var("AMP_CAST_PASSWORD")
        .ok()
        .filter(|s| !s.is_empty());
    #[cfg(windows)]
    let layout_password = password.clone();
    let config_dir = std::env::var_os("AMP_CAST_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or(amp_core::coordination::device_config_dir()?.join("cast"));
    #[cfg(target_os = "linux")]
    let password = if std::env::var("AMP_CAST_MANAGED_PASSWORD").as_deref() == Ok("1") {
        managed_password::for_service(&config_dir, password)?
    } else {
        password
    };
    let first_start = !config_dir.join("server.json").exists();
    let config = amp_cast::config::Config::load(&config_dir)?;
    let catalog_file = config_dir.join("startup-catalog.json");
    let host = amp_cast::catalog::Catalog::loading(
        root.clone(),
        password,
        config.server_id.clone(),
        config.station_id.clone(),
        config.station_name.clone(),
    );
    let cast = host.current();
    cast.sharing.store(
        std::env::var("AMP_CAST_SMART_SHARING").as_deref() == Ok("1") || config.sharing_enabled,
        std::sync::atomic::Ordering::Relaxed,
    );
    if let Err(error) = cast.load_pairing_link(&config_dir) {
        eprintln!("Could not load the server pairing link: {error}");
    }
    #[cfg(windows)]
    let layout_profile = config_dir.clone();
    *cast.config_dir.lock().unwrap() = Some(config_dir);
    let enabled = if first_start {
        std::env::var("AMP_ANALYSIS_ENABLED")
            .map_or(config.analysis_enabled, |v| v == "true" || v == "1")
    } else {
        config.analysis_enabled
    };
    if first_start {
        amp_cast::config::Config::set_analysis(
            cast.config_dir.lock().unwrap().as_ref().unwrap(),
            enabled,
        )?;
    }
    let workers = std::env::var("AMP_ANALYSIS_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(config.analysis_workers);
    cast.analysis
        .enabled
        .store(enabled, std::sync::atomic::Ordering::Relaxed);
    host.configure_analysis(
        workers,
        config.scan_interval_seconds,
        config.pause_analysis_during_radio,
    );
    let listener = tokio::net::TcpListener::bind(address).await?;
    *cast.listen_address.lock().unwrap() = Some(listener.local_addr()?);
    // Old installs and core-only updates take on the one installed layout:
    // shortcuts, start with Windows and the tray. Never delays or stops the server.
    #[cfg(windows)]
    {
        let facts = amp_cast::windows_layout::Facts {
            app_dir: std::env::current_exe()?
                .parent()
                .ok_or("Server application folder unavailable")?
                .to_path_buf(),
            music: root.clone(),
            profile: layout_profile,
            device: amp_core::coordination::device_config_dir()?,
            bind: listener.local_addr()?,
            password: layout_password,
            from_launcher: std::env::var(amp_cast::windows_layout::LAUNCHED_BY).as_deref()
                == Ok("1"),
        };
        std::thread::spawn(move || {
            if let Err(error) =
                amp_cast::updater::complete_layout(&facts.app_dir, &facts.profile.join("updates"))
            {
                eprintln!("The server launcher and tray could not be downloaded: {error}");
            }
            if let Err(error) = amp_cast::windows_layout::settle(&facts) {
                eprintln!("Windows shortcuts and tray were not set up: {error}");
            }
        });
    }
    // Loopback-only HTTP stays private and is intentionally not advertised on LAN.
    let discovery_port = std::env::var("AMP_CAST_DISCOVERY_PORT")
        .ok()
        .map(|p| p.parse::<u16>())
        .transpose()?
        .unwrap_or(amp_core::discovery::PORT);
    let _web_address;
    if !address.ip().is_loopback() && address.is_ipv4() && discovery_port != 0 {
        let advertised_port = std::env::var("AMP_CAST_ADVERTISE_PORT")
            .ok()
            .map(|p| p.parse::<u16>())
            .transpose()?
            .filter(|p| *p != 0)
            .unwrap_or(listener.local_addr()?.port());
        let ips = advertised_addresses(address);
        _web_address = web_address::announce(&ips, advertised_port);
        if let Some(address) = &_web_address {
            address.browse(cast.web_pages.clone());
        }
        match tokio::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, discovery_port)).await {
            Ok(socket) => {
                let reply = serde_json::to_vec(&amp_core::discovery::Advertisement {
                    protocol: 1,
                    service: "amp-cast".into(),
                    server_id: config.server_id.clone(),
                    station_id: config.station_id.clone(),
                    name: config.station_name.chars().take(64).collect(),
                    host_label: amp_cast::host_label(),
                    server_role: "library_server".into(),
                    port: advertised_port,
                    paths: ips
                        .iter()
                        .map(|ip| format!("http://{ip}:{advertised_port}"))
                        .collect(),
                })?;
                tokio::spawn(async move {
                    let mut packet = [0; 256];
                    let mut window = std::time::Instant::now();
                    let mut replies = 0u32;
                    while let Ok((len, peer)) = socket.recv_from(&mut packet).await {
                        let local = match peer.ip() {
                            std::net::IpAddr::V4(ip) => {
                                ip.is_private() || ip.is_loopback() || ip.is_link_local()
                            }
                            _ => false,
                        };
                        if window.elapsed() >= std::time::Duration::from_secs(1) {
                            window = std::time::Instant::now();
                            replies = 0;
                        }
                        if local && &packet[..len] == amp_core::discovery::QUERY && replies < 20 {
                            replies += 1;
                            let _ = socket.send_to(&reply, peer).await;
                        }
                    }
                });
            }
            Err(error) => eprintln!(
                "LAN discovery unavailable ({error}); manual server connection remains available"
            ),
        }
    }
    println!(
        "AMP Cast {} listening on http://{}",
        env!("CARGO_PKG_VERSION"),
        listener.local_addr()?
    );
    let runtime = tokio::runtime::Handle::current();
    let loader_host = host.clone();
    amp_cast::catalog::serve(listener, host, move || {
        startup_catalog::load_initial(&loader_host, &runtime, &root, &catalog_file)
    })
    .await?;
    Ok(())
}

// Candidate paths are reachability hints, never authorization. Receivers verify station IDs.
fn advertised_addresses(bind: SocketAddr) -> Vec<std::net::IpAddr> {
    let mut paths = std::collections::BTreeSet::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            let name = interface.name.to_ascii_lowercase();
            if [
                "loopback",
                "tun",
                "tap",
                "wg",
                "wireguard",
                "windscribe",
                "tailscale",
                "zerotier",
                "utun",
                "ppp",
                "vpn",
                "docker",
                "veth",
                "br-",
            ]
            .iter()
            .any(|prefix| name.starts_with(prefix))
            {
                continue;
            }
            if let std::net::IpAddr::V4(ip) = interface.ip()
                && ip.is_private()
                && !ip.is_loopback()
                && (bind.ip().is_unspecified() || bind.ip() == std::net::IpAddr::V4(ip))
            {
                paths.insert(std::net::IpAddr::V4(ip));
            }
        }
    }
    paths.into_iter().take(8).collect()
}
