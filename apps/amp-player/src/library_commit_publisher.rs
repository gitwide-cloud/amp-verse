//! One-shot publication of actual local metadata commits. No timer, user password, or audio API.
use crate::library_assets::{Authority, Http, Source};
use amp_core::library_commits::{Changes, Commit};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
};
#[derive(Clone, Serialize, Deserialize)]
struct Target {
    base: String,
    server: String,
    library: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    root: PathBuf,
    library: String,
    epoch: String,
    sequence: u64,
    changes: Changes,
}
#[derive(Default, Serialize, Deserialize)]
struct Outbox {
    #[serde(default)]
    pending: Vec<Pending>,
    #[serde(default)]
    targets: Vec<(PathBuf, Target)>,
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn identity(root: &Path) -> Result<String, String> {
    let file = std::fs::File::open(root.join("ampdj/library.json")).map_err(error)?;
    if file.metadata().map_err(error)?.len() > 4096 {
        return Err("Library identity exceeds limit".into());
    }
    let value: Value = serde_json::from_reader(file).map_err(error)?;
    value["id"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .map(str::to_owned)
        .ok_or("Library identity unavailable".into())
}
fn private_base(base: &str) -> Result<(), String> {
    let url = url::Url::parse(base).map_err(error)?;
    let private = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Some(url::Host::Ipv6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        _ => false,
    };
    if !private
        || !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("Choose a private Library server address explicitly".into());
    }
    Ok(())
}
fn pin_named_base_with(
    base: &str,
    resolve: impl FnOnce(&str, u16) -> Result<Vec<std::net::SocketAddr>, String>,
) -> Result<String, String> {
    let mut url = url::Url::parse(base).map_err(error)?;
    let Some(url::Host::Domain(host)) = url.host() else {
        private_base(base)?;
        return Ok(base.into());
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path() != "/"
    {
        return Err("Library connection is not a plain private server origin".into());
    }
    let port = url
        .port_or_known_default()
        .ok_or("Library server port unavailable")?;
    let mut addresses = resolve(host, port)?;
    addresses.sort();
    addresses.dedup();
    if addresses.is_empty()
        || addresses
            .iter()
            .any(|a| a.port() != port || private_base(&format!("{}://{a}", url.scheme())).is_err())
    {
        return Err(
            "Library server name does not resolve exclusively to this private network".into(),
        );
    }
    // Pin one route for this selected authority. A failed request never tries
    // another address or server. Identity is verified before signing a commit.
    url.set_ip_host(addresses[0].ip())
        .map_err(|_| "Library server address could not be pinned".to_owned())?;
    Ok(url.as_str().trim_end_matches('/').into())
}
fn pin_named_target(target: &Target) -> Result<Target, String> {
    use std::net::ToSocketAddrs;
    Ok(Target {
        base: pin_named_base_with(&target.base, |host, port| {
            (host, port)
                .to_socket_addrs()
                .map(|a| a.collect())
                .map_err(error)
        })?,
        server: target.server.clone(),
        library: target.library.clone(),
    })
}
fn verify(http: &Http, target: &Target) -> Result<(), String> {
    private_base(&target.base)?;
    let authority = Authority {
        base: target.base.clone(),
        server: String::new(),
        library: String::new(),
        password: String::new(),
    };
    let value = http.json(&authority, "/api/status", false)?;
    if value["server_id"] != target.server
        || value["library_id"] != target.library
        || value["capabilities"]["library_events"] != 1
    {
        return Err("Library server identity or live-update capability changed".into());
    }
    Ok(())
}
fn discover(http: &Http, library: &str) -> Result<Target, String> {
    let mut candidates = amp_core::discovery::discover()?;
    candidates.sort_by(|a, b| a.info.server_id.cmp(&b.info.server_id));
    for found in candidates {
        let target = Target {
            base: format!("http://{}", found.address),
            server: found.info.server_id,
            library: library.into(),
        };
        if verify(http, &target).is_ok() {
            return Ok(target);
        }
    }
    Err("No matching Library server found. Pending updates were saved; choose a Library server or send again explicitly.".into())
}
fn key(root: &Path, library: &str) -> Result<String, String> {
    let file = std::fs::File::open(root.join("ampdj/library-events.key"))
        .map_err(|_| "Library event key unavailable; pending updates retained")?;
    if file.metadata().map_err(error)?.len() > 1024 {
        return Err("Library event key exceeds limit".into());
    }
    let value: Value = serde_json::from_reader(file).map_err(error)?;
    if value["library_id"] != library {
        return Err("Library event key belongs to another collection".into());
    }
    value["key"]
        .as_str()
        .filter(|s| s.len() == 72 && s.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'))
        .map(str::to_owned)
        .ok_or("Library event key invalid".into())
}
fn body(pending: &Pending) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&json!({"version":1,"process_epoch":pending.epoch,"sequence":pending.sequence,"changes":pending.changes})).map_err(error)
}
fn proof(
    key: &str,
    target: &str,
    sender: &str,
    library: &str,
    nonce: &str,
    time: u64,
    body: &[u8],
) -> String {
    let digest = format!("{:x}", Sha256::digest(body));
    let text =
        format!("AMP_LIBRARY_CHANGE_V1\n{target}\n{sender}\n{library}\n{nonce}\n{time}\n{digest}");
    let mut mac =
        Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC accepts arbitrary key size");
    mac.update(text.as_bytes());
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn verify_ack(key: &str, text: &str, encoded: &str) -> bool {
    if encoded.len() != 64 {
        return false;
    }
    let mut bytes = [0u8; 32];
    for (index, part) in encoded.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let Some(high) = (part[0] as char).to_digit(16) else {
            return false;
        };
        let Some(low) = (part[1] as char).to_digit(16) else {
            return false;
        };
        bytes[index] = ((high << 4) | low) as u8;
    }
    let mut mac =
        Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC accepts arbitrary key size");
    mac.update(text.as_bytes());
    mac.verify_slice(&bytes).is_ok()
}
fn publish(
    agent: &ureq::Agent,
    http: &Http,
    target: &Target,
    pending: &Pending,
) -> Result<(), String> {
    if target.library != pending.library {
        return Err("Library update target belongs to another collection".into());
    }
    if identity(&pending.root)? != pending.library {
        return Err("Mounted Library identity changed; pending update was not retargeted".into());
    }
    verify(http, target)?;
    let secret = key(&pending.root, &pending.library)?;
    let sender = amp_core::coordination::device_id()?;
    let nonce = amp_core::coordination::token();
    let time = amp_core::coordination::now()?;
    let bytes = body(pending)?;
    let signature = proof(
        &secret,
        &target.server,
        &sender,
        &pending.library,
        &nonce,
        time,
        &bytes,
    );
    let mut response = agent
        .post(format!(
            "{}/api/library/peer-change",
            target.base.trim_end_matches('/')
        ))
        .header("content-type", "application/json")
        .header("x-amp-peer-target", &target.server)
        .header("x-amp-peer-server", &sender)
        .header("x-amp-peer-library", &pending.library)
        .header("x-amp-peer-nonce", &nonce)
        .header("x-amp-peer-time", time.to_string())
        .header("x-amp-peer-signature", signature)
        .send(&bytes)
        .map_err(error)?;
    let reply: Value = response
        .body_mut()
        .with_config()
        .limit(4096)
        .read_json()
        .map_err(error)?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let ack_text = format!(
        "AMP_LIBRARY_CHANGE_ACK_V1\n{}\n{sender}\n{}\n{nonce}\n{time}\n{digest}\n{}\n{}",
        target.server, pending.library, pending.epoch, pending.sequence
    );
    if !verify_ack(
        &secret,
        &ack_text,
        reply["ack_signature"].as_str().unwrap_or(""),
    ) {
        return Err(
            "Library update acknowledgment was not authenticated; pending update retained".into(),
        );
    }
    if reply["accepted"] != true
        || reply["server_id"] != target.server
        || reply["library_id"] != pending.library
        || reply["process_epoch"] != pending.epoch
        || reply["sequence"].as_u64() != Some(pending.sequence)
    {
        return Err("Library update acknowledgment did not match; pending update retained".into());
    }
    Ok(())
}
impl Outbox {
    fn stage(&mut self, commit: Commit) -> Result<(), String> {
        let library = identity(&commit.root)?;
        if let Some(p) = self
            .pending
            .iter_mut()
            .find(|p| p.root == commit.root && p.library == library && p.epoch == commit.epoch)
        {
            if commit.sequence >= p.sequence {
                p.sequence = commit.sequence;
                p.changes = commit.changes;
            }
        } else {
            if self.pending.len() >= 128 {
                return Err(
                    "Pending Library update limit reached; send saved updates explicitly".into(),
                );
            }
            self.pending.push(Pending {
                root: commit.root,
                library,
                epoch: commit.epoch,
                sequence: commit.sequence,
                changes: commit.changes,
            });
        }
        Ok(())
    }
    fn invalidate(&mut self, root: &Path) -> Result<(), String> {
        // Explicit reconnect/retry repairs the asynchronous commit-to-outbox crash window.
        if self.pending.len() >= 128 {
            return Err("Pending Library update limit reached".into());
        }
        self.pending.push(Pending {
            root: root.into(),
            library: identity(root)?,
            epoch: amp_core::coordination::token(),
            sequence: 1,
            changes: Changes {
                library: 1,
                ..Default::default()
            },
        });
        Ok(())
    }
    fn save(&self, path: &Path) -> Result<(), String> {
        std::fs::create_dir_all(path.parent().ok_or("Library outbox folder unavailable")?)
            .map_err(error)?;
        amp_core::coordination::atomic_write(path, self)
    }
    fn load(path: &Path) -> Result<Self, String> {
        match std::fs::File::open(path) {
            Ok(file) => {
                if file.metadata().map_err(error)?.len() > 1024 * 1024 {
                    return Err("Library outbox exceeds limit".into());
                }
                serde_json::from_reader(file).map_err(error)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(error(e)),
        }
    }
}
enum Command {
    Commit(Commit),
    Roots,
    Target(Target),
    Retry,
    Stop,
}
pub struct Publisher {
    receiver: amp_core::library_commits::Receiver,
    roots: Arc<Mutex<BTreeSet<PathBuf>>>,
    tx: Option<mpsc::Sender<Command>>,
    forward: Option<std::thread::JoinHandle<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
    agent: ureq::Agent,
    status: Arc<Mutex<String>>,
    target: Option<(String, String, String)>,
}
impl Default for Publisher {
    fn default() -> Self {
        Self {
            receiver: amp_core::library_commits::subscribe(),
            roots: Default::default(),
            tx: None,
            forward: None,
            worker: None,
            agent: ureq::Agent::config_builder()
                .max_redirects(0)
                .proxy(None)
                .timeout_global(Some(std::time::Duration::from_secs(10)))
                .build()
                .into(),
            status: Default::default(),
            target: None,
        }
    }
}
impl Publisher {
    pub fn roots(&mut self, roots: impl IntoIterator<Item = PathBuf>) {
        let next = roots
            .into_iter()
            .filter(|p| !p.as_os_str().is_empty())
            .collect::<BTreeSet<_>>();
        let changed = {
            let mut current = self.roots.lock().unwrap();
            if *current == next {
                false
            } else {
                *current = next;
                true
            }
        };
        if !changed {
            return;
        }
        if self.tx.is_none() {
            self.start();
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::Roots);
        }
    }
    pub fn target(&mut self, authority: Option<Authority>) {
        let Some(a) = authority else {
            self.target = None;
            return;
        };
        let next = (a.base.clone(), a.server.clone(), a.library.clone());
        if self.target.as_ref() == Some(&next) {
            return;
        }
        self.target = Some(next);
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::Target(Target {
                base: a.base,
                server: a.server,
                library: a.library,
            }));
        }
    }
    pub fn show(&self, ui: &mut eframe::egui::Ui) {
        let status = self.status.lock().unwrap().clone();
        if status.is_empty() {
            return;
        }
        ui.label(status);
        if ui.button("Send pending Library updates").clicked()
            && let Some(tx) = &self.tx
            && tx.send(Command::Retry).is_err()
        {
            *self.status.lock().unwrap() =
                "Library update service stopped. Restart AMP Verse to send saved updates.".into();
        }
    }
    fn start(&mut self) {
        self.start_with_outbox(
            amp_core::coordination::device_config_dir()
                .map(|directory| directory.join("library-change-outbox.json")),
        );
    }
    fn start_with_outbox(&mut self, path: Result<PathBuf, String>) {
        let (tx, rx) = mpsc::channel();
        self.tx = Some(tx.clone());
        let receiver = self.receiver.clone();
        let allowed = self.roots.clone();
        self.forward = Some(std::thread::spawn(move || {
            while let Some(commit) = receiver.recv() {
                let admitted = allowed.lock().unwrap().contains(&commit.root);
                if admitted
                    && commit.root.join("ampdj/library-events.key").is_file()
                    && tx.send(Command::Commit(commit)).is_err()
                {
                    return;
                }
            }
        }));
        let allowed = self.roots.clone();
        let status = self.status.clone();
        let agent = self.agent.clone();
        self.worker = Some(std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let path = path?;
                let mut outbox = Outbox::load(&path)?;
                let http = Http::with_agent(agent.clone());
                while let Ok(command) = rx.recv() {
                    let mut batch = vec![command];
                    while let Ok(command) = rx.try_recv() {
                        batch.push(command);
                    }
                    let mut failure = None;
                    let mut stopped = false;
                    for command in batch {
                        match command {
                            Command::Stop => stopped = true,
                            Command::Commit(commit) => {
                                if let Err(e) = outbox.stage(commit) {
                                    failure = Some(e);
                                }
                            }
                            Command::Target(target) => {
                                let roots = allowed.lock().unwrap().clone();
                                for root in &roots {
                                    if identity(root).ok().as_deref()
                                        == Some(target.library.as_str())
                                    {
                                        outbox.targets.retain(|(r, _)| r != root);
                                        outbox.targets.push((root.clone(), target.clone()));
                                        if let Err(e) = outbox.invalidate(root) {
                                            failure = Some(e);
                                        }
                                    }
                                }
                            }
                            Command::Retry => {
                                let roots = allowed.lock().unwrap().clone();
                                for root in &roots {
                                    if !root.join("ampdj/library-events.key").is_file() {
                                        continue;
                                    }
                                    if let Err(e) = outbox.invalidate(root) {
                                        failure = Some(e);
                                    }
                                }
                            }
                            Command::Roots => {
                                // One source/startup edge also repairs a crash before the
                                // asynchronous commit notification reached its local journal.
                                let roots = allowed.lock().unwrap().clone();
                                for root in &roots {
                                    if root.join("ampdj/library-events.key").is_file()
                                        && let Err(error) = outbox.invalidate(root)
                                    {
                                        failure = Some(error);
                                    }
                                }
                            }
                        }
                    }
                    // One durable latest counter set covers all coalesced actual commits before any POST.
                    if let Err(e) = outbox.save(&path) {
                        *status.lock().unwrap() = format!(
                            "Library updates could not be saved: {e}. Send again explicitly."
                        );
                        if stopped {
                            return Err(e);
                        }
                        continue;
                    }
                    if stopped {
                        return Ok(());
                    }
                    let roots = allowed.lock().unwrap().clone();
                    let mut i = 0;
                    while i < outbox.pending.len() {
                        let pending = outbox.pending[i].clone();
                        if !roots.contains(&pending.root) {
                            i += 1;
                            continue;
                        }
                        let attempt = (|| {
                            if identity(&pending.root)? != pending.library {
                                return Err("Mounted Library changed; pending updates kept with their original collection".into());
                            }
                            let target = match outbox
                                .targets
                                .iter()
                                .find(|(root, t)| {
                                    root == &pending.root && t.library == pending.library
                                })
                                .map(|(_, t)| t.clone())
                            {
                                Some(target) => target,
                                None => {
                                    let target = discover(&http, &pending.library)?;
                                    outbox.targets.retain(|(root, _)| root != &pending.root);
                                    outbox.targets.push((pending.root.clone(), target.clone()));
                                    outbox.save(&path)?;
                                    target
                                }
                            };
                            let pinned = pin_named_target(&target)?;
                            if pinned.base != target.base {
                                outbox.targets.retain(|(root, _)| root != &pending.root);
                                outbox.targets.push((pending.root.clone(), pinned.clone()));
                                outbox.save(&path)?;
                            }
                            publish(&agent, &http, &pinned, &pending)
                        })();
                        match attempt {
                            Ok(()) => {
                                outbox.pending.remove(i);
                                if let Err(e) = outbox.save(&path) {
                                    failure = Some(e);
                                }
                            }
                            Err(e) => {
                                failure = Some(e);
                                i += 1;
                            }
                        }
                    }
                    *status.lock().unwrap() = if let Some(error) = failure {
                        format!("Library updates pending · {error}")
                    } else if outbox.pending.is_empty() {
                        String::new()
                    } else {
                        "Library updates saved for their original music source.".into()
                    };
                }
                Ok(())
            })();
            if let Err(e) = result {
                *status.lock().unwrap() =
                    format!("Library update publication stopped: {e}. Saved music was kept.");
            }
        }));
    }
}
impl Drop for Publisher {
    fn drop(&mut self) {
        self.agent.clone().shutdown();
        let pending = self.receiver.close_and_drain();
        if let Some(tx) = &self.tx {
            let allowed = self.roots.lock().unwrap();
            for commit in pending {
                if allowed.contains(&commit.root) {
                    let _ = tx.send(Command::Commit(commit));
                }
            }
        }
        // The forwarder only copies local messages; closing the mailbox wakes it immediately.
        if let Some(forward) = self.forward.take() {
            let _ = forward.join();
        }
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Command::Stop);
        }
        // Shutdown cancels the dedicated HTTP pool first, so this waits only for
        // local outbox publication rather than a remote server or a timer.
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stop_finishes_after_outbox_publication_fails() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("outbox.json");
        let mut publisher = Publisher::default();
        publisher.start_with_outbox(Ok(path.clone()));
        publisher.tx.as_ref().unwrap().send(Command::Roots).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !path.is_file() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            path.is_file(),
            "worker must load and publish before injecting a save failure"
        );
        std::fs::rename(&path, directory.path().join("saved-outbox.json")).unwrap();
        std::fs::create_dir(&path).unwrap();
        let status = publisher.status.clone();
        let (done, finished) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            drop(publisher);
            let _ = done.send(());
        });
        finished
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("outbox failure must not consume Stop and block shutdown");
        worker.join().unwrap();
        assert!(status.lock().unwrap().contains("publication stopped"));
        assert!(path.is_dir());
        assert!(directory.path().join("saved-outbox.json").is_file());
    }
    #[test]
    fn selected_private_hostname_is_pinned_without_asking_for_an_ip() {
        let base = pin_named_base_with("http://OFFICECOMP:8787", |host, port| {
            assert_eq!(host, "officecomp");
            assert_eq!(port, 8787);
            Ok(vec!["192.168.1.25:8787".parse().unwrap()])
        })
        .unwrap();
        assert_eq!(base, "http://192.168.1.25:8787");
        assert!(private_base(&base).is_ok());
    }
    #[test]
    fn named_authority_rejects_public_mixed_and_changed_port_routes() {
        for routes in [
            vec!["203.0.113.9:8787"],
            vec!["192.168.1.25:8787", "203.0.113.9:8787"],
            vec!["192.168.1.25:80"],
            vec![],
        ] {
            assert!(
                pin_named_base_with("http://officecomp:8787", |_, _| Ok(routes
                    .into_iter()
                    .map(|a| a.parse().unwrap())
                    .collect()))
                .is_err()
            );
        }
        for base in [
            "http://user:secret@officecomp:8787",
            "http://officecomp:8787/music",
            "http://officecomp:8787/?token=secret",
        ] {
            assert!(
                pin_named_base_with(base, |_, _| panic!("Invalid origins must never resolve"))
                    .is_err()
            );
        }
    }

    fn pending() -> Pending {
        Pending {
            root: "/music".into(),
            library: "l".into(),
            epoch: "e".into(),
            sequence: 7,
            changes: Changes {
                playlists: 3,
                ..Default::default()
            },
        }
    }
    #[test]
    fn mismatched_public_identity_never_receives_signed_post_or_user_password() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            r#"{"version":1,"id":"l"}"#,
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = listener.try_clone().unwrap();
        let target = Target {
            base: format!("http://{}", listener.local_addr().unwrap()),
            server: "expected".into(),
            library: "l".into(),
        };
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut bytes = Vec::new();
            let mut byte = [0; 1];
            while !bytes.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                bytes.push(byte[0]);
            }
            let request = String::from_utf8(bytes).unwrap().to_lowercase();
            assert!(request.starts_with("get /api/status "));
            assert!(!request.contains("x-amp-password"));
            assert!(!request.contains("x-amp-peer-signature"));
            let body =
                r#"{"server_id":"unrelated","library_id":"l","capabilities":{"library_events":1}}"#;
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
        });
        let mut pending = pending();
        pending.root = root.path().into();
        let saved_path = root.path().join("outbox.json");
        let outbox = Outbox {
            pending: vec![pending.clone()],
            targets: vec![],
        };
        outbox.save(&saved_path).unwrap();
        let agent = ureq::Agent::new_with_defaults();
        let http = Http::with_agent(agent.clone());
        assert!(publish(&agent, &http, &target, &pending).is_err());
        assert_eq!(
            Outbox::load(&saved_path).unwrap().pending[0].sequence,
            pending.sequence
        );
        worker.join().unwrap();
        listener.set_nonblocking(true).unwrap();
        assert!(matches!(listener.accept(),Err(e)if e.kind()==std::io::ErrorKind::WouldBlock));
    }
    #[test]
    fn reconnect_invalidation_repairs_missing_outbox_without_metadata_change() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        let identity = root.path().join("ampdj/library.json");
        std::fs::write(&identity, r#"{"version":1,"id":"l"}"#).unwrap();
        let before = std::fs::read(&identity).unwrap();
        let mut outbox = Outbox::default();
        outbox.invalidate(root.path()).unwrap();
        assert_eq!(outbox.pending[0].changes.library, 1);
        assert_eq!(outbox.pending[0].sequence, 1);
        assert_eq!(std::fs::read(identity).unwrap(), before);
    }
    #[test]
    fn coalesced_outbox_retains_all_counters_and_rejects_old_local_delivery() {
        use amp_core::library_commits::Kind;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("ampdj")).unwrap();
        std::fs::write(
            root.path().join("ampdj/library.json"),
            r#"{"version":1,"id":"l"}"#,
        )
        .unwrap();
        let mut outbox = Outbox::default();
        let mut commit = Commit {
            root: root.path().into(),
            epoch: "epoch".into(),
            sequence: 8,
            kinds: BTreeSet::from([Kind::Playlists, Kind::Preparation]),
            changes: Changes {
                playlists: 3,
                preparation: 4,
                ..Default::default()
            },
        };
        outbox.stage(commit.clone()).unwrap();
        commit.sequence = 7;
        commit.changes.playlists = 1;
        outbox.stage(commit).unwrap();
        assert_eq!(outbox.pending.len(), 1);
        assert_eq!(outbox.pending[0].sequence, 8);
        assert_eq!(outbox.pending[0].changes.playlists, 3);
        assert_eq!(outbox.pending[0].changes.preparation, 4);
    }
    #[test]
    fn acknowledgment_rejects_forged_or_wrong_context_receipt() {
        let key = "shared-key";
        let text = "bound-acknowledgment";
        let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
        mac.update(text.as_bytes());
        let encoded = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert!(verify_ack(key, text, &encoded));
        assert!(!verify_ack(key, "other receipt", &encoded));
        assert!(!verify_ack("wrong", text, &encoded));
        assert!(!verify_ack(key, text, ""));
    }
    #[test]
    fn proof_binds_destination_identity_and_exact_body() {
        let p = pending();
        let bytes = body(&p).unwrap();
        let signed = proof("key", "target", "sender", "l", "n", 3, &bytes);
        assert_ne!(signed, proof("key", "other", "sender", "l", "n", 3, &bytes));
        assert_ne!(
            signed,
            proof("key", "target", "sender", "l", "n", 3, b"altered")
        );
    }
    #[test]
    fn outbox_roundtrip_preserves_unsent_authority_and_process_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pending.json");
        let mut outbox = Outbox::default();
        outbox.pending.push(pending());
        outbox.save(&path).unwrap();
        let loaded = Outbox::load(&path).unwrap();
        assert_eq!(loaded.pending[0].sequence, 7);
        assert_eq!(loaded.pending[0].library, "l");
        assert_eq!(loaded.pending[0].changes.playlists, 3);
    }
    #[test]
    fn destination_rejects_url_secrets_and_nonprivate_hosts() {
        for url in [
            "https://example.com",
            "http://user:secret@192.168.1.2",
            "http://192.168.1.2/?password=x",
            "http://8.8.8.8",
        ] {
            assert!(private_base(url).is_err());
        }
        assert!(private_base("http://192.168.1.2:8787").is_ok());
    }
}
