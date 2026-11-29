//! Device-local playback snapshot: a NAS refresh must not delay live ingest.
use amp_core::{Folder, Library};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufWriter, Read, Write},
    path::{Component, Path, PathBuf},
};

/// Production bootstrap, called only on the blocking pool after HTTP is bound.
pub fn load_initial(
    host: &std::sync::Arc<crate::catalog::Catalog>,
    runtime: &tokio::runtime::Handle,
    root: &Path,
    catalog_file: &Path,
) -> Result<(PathBuf, Library, String), String> {
    load_initial_using(
        host,
        runtime,
        root,
        catalog_file,
        |root| {
            amp_core::coordination::device_id()?;
            amp_core::coordination::library_id(root)
        },
        |root| amp_core::scan(root).map_err(|error| error.to_string()),
    )
}

fn load_initial_using(
    host: &std::sync::Arc<crate::catalog::Catalog>,
    runtime: &tokio::runtime::Handle,
    root: &Path,
    catalog_file: &Path,
    identify: impl FnOnce(&Path) -> Result<String, String>,
    scan: impl FnOnce(&Path) -> Result<Library, String>,
) -> Result<(PathBuf, Library, String), String> {
    let root = root.canonicalize().map_err(|error| error.to_string())?;
    let identity = identify(&root)?;
    if let Some(cached) = load(catalog_file, &root) {
        // This is the same blocking-pool -> runtime publication used by the
        // executable, not an alternate fixture-only bootstrap path.
        runtime.block_on(host.publish_initial(root.clone(), cached, identity.clone()));
    }
    let library = scan(&root)?;
    if let Err(error) = save(catalog_file, &root, &library) {
        eprintln!("Catalog refresh could not be saved: {error}");
    }
    Ok((root, library, identity))
}

#[derive(Serialize, Deserialize)]
struct Snapshot<T = Library> {
    version: u32,
    root: std::path::PathBuf,
    library: T,
}

// Match the desktop catalog budget: complete client snapshots can bootstrap this server.
const MAX_SNAPSHOT_BYTES: u64 = 256 * 1024 * 1024;

struct LimitedWriter<W> {
    inner: W,
    remaining: u64,
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            return Err(io::Error::other(
                "Startup catalog exceeds the cache size limit",
            ));
        }
        let written = self.inner.write(bytes)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
fn valid_folder(folder: &Folder, count: usize) -> bool {
    folder.tracks.iter().all(|&i| i < count)
        && folder.folders.iter().all(|f| valid_folder(f, count))
}
pub fn load(file: &Path, root: &Path) -> Option<Library> {
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(MAX_SNAPSHOT_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
        return None;
    }
    let snapshot: Snapshot = match serde_json::from_slice(&bytes) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("Startup catalog unreadable: {error}");
            return None;
        }
    };
    if snapshot.root != root && snapshot.root.canonicalize().ok().as_deref() != Some(root) {
        eprintln!(
            "Startup catalog belongs to another root: {:?} / {:?}",
            snapshot.root, root
        );
    }
    for track in &snapshot.library.tracks {
        if let Err(error) = track.preparation.validate() {
            eprintln!("Startup catalog preparation rejected: {error}");
            break;
        }
    }
    (snapshot.version == 1
        && (snapshot.root == root || snapshot.root.canonicalize().ok().as_deref() == Some(root))
        && valid_folder(&snapshot.library.tree, snapshot.library.tracks.len())
        && snapshot.library.tracks.iter().all(|t| {
            !t.path.as_os_str().is_empty()
                && t.path
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
                && t.preparation.validate().is_ok()
        }))
    .then_some(snapshot.library)
}
pub fn save(file: &Path, root: &Path, library: &Library) -> Result<(), String> {
    save_with_limit(file, root, library, MAX_SNAPSHOT_BYTES)
}

fn save_with_limit(file: &Path, root: &Path, library: &Library, limit: u64) -> Result<(), String> {
    let parent = file.parent().ok_or("Missing startup catalog directory")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    let mut writer = LimitedWriter {
        inner: BufWriter::new(temporary.as_file_mut()),
        remaining: limit,
    };
    serde_json::to_writer(
        &mut writer,
        &Snapshot {
            version: 1,
            root: root.into(),
            library,
        },
    )
    .map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;
    drop(writer);
    let output = temporary.as_file();
    output.sync_all().map_err(|e| e.to_string())?;
    temporary.persist(file).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_writer_rejects_overflow_without_replacing_the_snapshot() {
        let mut bounded = LimitedWriter {
            inner: Vec::new(),
            remaining: 3,
        };
        bounded.write_all(b"abc").unwrap();
        assert!(bounded.write_all(b"x").is_err());
        assert_eq!(bounded.inner.as_slice(), b"abc");

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("catalog.json");
        let library = Library {
            tracks: vec![],
            tree: Folder {
                name: "Music".into(),
                folders: vec![],
                tracks: vec![],
            },
        };
        save(&file, dir.path(), &library).unwrap();
        let previous = std::fs::read(&file).unwrap();
        let limit = previous.len() as u64;
        save_with_limit(&file, dir.path(), &library, limit).unwrap();
        assert!(save_with_limit(&file, dir.path(), &library, limit - 1).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), previous);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    #[test]
    #[ignore = "requires an explicit local catalog fixture"]
    fn configured_catalog_import() {
        let file = std::path::PathBuf::from(std::env::var_os("AMP_TEST_CATALOG").unwrap());
        let root = std::path::PathBuf::from(std::env::var_os("AMP_TEST_ROOT").unwrap())
            .canonicalize()
            .unwrap();
        assert!(load(&file, &root).is_some());
    }
    #[test]
    fn complete_desktop_snapshot_larger_than_old_server_limit_is_usable() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("catalog.json");
        let mut preparation = amp_core::Preparation::default();
        preparation
            .extensions
            .insert("preserved".into(), serde_json::json!("complete metadata"));
        let library = Library {
            tracks: vec![amp_core::Track {
                path: "song.mp3".into(),
                title: "Kept song".into(),
                preparation,
            }],
            tree: Folder {
                name: "Music".into(),
                tracks: vec![0],
                folders: vec![],
            },
        };
        let mut writer = BufWriter::new(std::fs::File::create(&file).unwrap());
        // Legal JSON whitespace models a large complete desktop snapshot without
        // weakening validation or constructing millions of invented track records.
        let block = vec![b' '; 1024 * 1024];
        for _ in 0..129 {
            writer.write_all(&block).unwrap();
        }
        serde_json::to_writer(&mut writer, &serde_json::json!({"version":1,"root":dir.path(),"library":library,"sources":[],"settings":null,"playlists":[]})).unwrap();
        writer.flush().unwrap();
        drop(writer);
        let restored =
            load(&file, dir.path()).expect("A complete desktop-sized snapshot must be accepted");
        assert_eq!(restored.tracks[0].title, "Kept song");
        assert_eq!(
            restored.tracks[0].preparation.extensions["preserved"],
            "complete metadata"
        );
    }
    #[test]
    fn snapshots_are_root_bound_and_reject_unsafe_tracks() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("catalog.json");
        let mut library = Library {
            tracks: vec![],
            tree: Folder {
                name: "Music".into(),
                tracks: vec![],
                folders: vec![],
            },
        };
        save(&file, dir.path(), &library).unwrap();
        let compact = std::fs::read(&file).unwrap();
        assert!(!compact.contains(&b'\n'));
        assert!(load(&file, dir.path()).is_some());
        assert!(load(&file, &dir.path().join("other")).is_none());
        library.tracks.push(amp_core::Track {
            path: "../outside.mp3".into(),
            title: "Unsafe".into(),
            preparation: Default::default(),
        });
        save(&file, dir.path(), &library).unwrap();
        assert!(load(&file, dir.path()).is_none());
        std::fs::write(&file, b"interrupted").unwrap();
        assert!(load(&file, dir.path()).is_none());
    }
    fn fixture_library(names: &[&str]) -> Library {
        Library {
            tracks: names
                .iter()
                .map(|name| amp_core::Track {
                    path: format!("{name}.wav").into(),
                    title: (*name).into(),
                    preparation: Default::default(),
                })
                .collect(),
            tree: Folder {
                name: "Music".into(),
                folders: vec![],
                tracks: (0..names.len()).collect(),
            },
        }
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn production_cached_loader_publishes_before_scan_and_preserves_ready_on_success_or_failure()
     {
        use std::sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        };
        use tower::ServiceExt;
        for scan_fails in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("music");
            std::fs::create_dir(&root).unwrap();
            let file = dir.path().join("startup.json");
            save(&file, &root, &fixture_library(&["A", "B"])).unwrap();
            let host = crate::catalog::Catalog::loading(
                root.clone(),
                None,
                "server".into(),
                "station".into(),
                "Radio".into(),
            );
            let initial = host.current();
            let loader_host = host.clone();
            let runtime = tokio::runtime::Handle::current();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let (entered, scanning) = tokio::sync::oneshot::channel();
            let entered = Mutex::new(Some(entered));
            let (release, blocked) = std::sync::mpsc::channel();
            let blocked = Mutex::new(blocked);
            let attempts = Arc::new(AtomicUsize::new(0));
            let observed = attempts.clone();
            // The closure's lifetime proves the bootstrap exited after the warm
            // result, rather than retaining a loader and waiting to retry later.
            let lifetime = Arc::new(());
            let retained = lifetime.clone();
            let scan_root = root.clone();
            let scan_file = file.clone();
            let server = tokio::spawn(crate::catalog::serve(listener, host.clone(), move || {
                let _retained = &retained;
                observed.fetch_add(1, Ordering::SeqCst);
                load_initial_using(
                    &loader_host,
                    &runtime,
                    &scan_root,
                    &scan_file,
                    // Keep identity writes in the temporary music root. The
                    // executable wrapper also checks the real device profile.
                    amp_core::coordination::library_id,
                    |_| {
                        entered.lock().unwrap().take().unwrap().send(()).unwrap();
                        blocked.lock().unwrap().recv().unwrap();
                        if scan_fails {
                            Err("injected warm scan failure".into())
                        } else {
                            Ok(fixture_library(&["B", "A", "C"]))
                        }
                    },
                )
            }));
            scanning.await.unwrap();
            let cached = host.current();
            assert!(cached.catalog_ready);
            assert_eq!(cached.tracks[0].title, "A");
            assert_eq!(
                cached.library_id.as_deref(),
                Some(amp_core::coordination::library_id(&root).unwrap().as_str())
            );
            assert!(Arc::ptr_eq(&initial.google_cast, &cached.google_cast));
            release.send(()).unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                while Arc::strong_count(&lifetime) > 1 {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("warm result must finish bootstrap without retry");
            assert_eq!(attempts.load(Ordering::SeqCst), 1);
            assert!(Arc::ptr_eq(&cached, &host.current()));
            // Production reads with the canonical root. Windows temporary roots
            // may start as an 8.3 alias and save back with their full path.
            let stored = load(&file, &root.canonicalize().unwrap()).unwrap();
            assert_eq!(stored.tracks.len(), if scan_fails { 2 } else { 3 });
            assert_eq!(stored.tracks[0].title, if scan_fails { "A" } else { "B" });
            let app = host.router();
            let response = app
                .oneshot(
                    axum::http::Request::get("/api/status")
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            let body: serde_json::Value = serde_json::from_slice(
                &axum::body::to_bytes(response.into_body(), 1024 * 1024)
                    .await
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(body["catalog_state"], "ready");
            assert_eq!(body["tracks"], 2);
            assert_eq!(body["server_id"], "server");
            assert_eq!(body["station_id"], "station");
            initial.updater.exit.notify_one();
            tokio::time::timeout(std::time::Duration::from_secs(2), server)
                .await
                .unwrap()
                .unwrap()
                .unwrap();
        }
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn production_uncached_loader_scans_and_saves_real_empty_library() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        std::fs::create_dir(&root).unwrap();
        let file = dir.path().join("startup.json");
        let host = crate::catalog::Catalog::loading(
            root.clone(),
            None,
            "server".into(),
            "station".into(),
            "Radio".into(),
        );
        let loader_host = host.clone();
        let scan_root = root.clone();
        let scan_file = file.clone();
        let runtime = tokio::runtime::Handle::current();
        let (actual_root, library, identity) = tokio::task::spawn_blocking(move || {
            load_initial_using(
                &loader_host,
                &runtime,
                &scan_root,
                &scan_file,
                amp_core::coordination::library_id,
                |root| amp_core::scan(root).map_err(|error| error.to_string()),
            )
        })
        .await
        .unwrap()
        .unwrap();
        assert_eq!(actual_root, root.canonicalize().unwrap());
        assert!(library.tracks.is_empty());
        assert_eq!(identity, amp_core::coordination::library_id(&root).unwrap());
        assert!(load(&file, &actual_root).unwrap().tracks.is_empty());
        assert!(!host.current().catalog_ready);
        host.publish_initial(actual_root, library, identity.clone())
            .await;
        assert_eq!(
            host.current().library_id.as_deref(),
            Some(identity.as_str())
        );
        assert!(host.current().catalog_ready);
    }
}
