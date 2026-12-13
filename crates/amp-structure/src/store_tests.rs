use super::*;
use serde_json::Value;
#[test]
fn typed_slots_share_storage_and_lock_without_rewriting_legacy_selection() {
    // Exercise common transaction mechanics with the existing licensed fixture.
    // This is not a fake section-model qualification; public section readers reject it.
    let root = tempfile::tempdir().unwrap();
    let one = root.path().join("one.zip");
    let two = root.path().join("two.zip");
    let sha1 = archive(root.path(), &one, false);
    let sha2 = archive(root.path(), &two, true);
    let storage = root.path().join("models");
    let store = Store::open(&storage).unwrap();
    assert!(store.selected_sections().unwrap().is_none());
    store.install(&one, &sha1).unwrap();
    let legacy = fs::read(storage.join("selected.json")).unwrap();
    assert!(store.install_sections(&two, &sha2).is_err());
    assert!(!storage.join("sections-selected.json").exists());
    store
        .install_with(&one, &sha1, Kind::Sections, bundle::inspect)
        .unwrap();
    store
        .install_with(&two, &sha2, Kind::Sections, bundle::inspect)
        .unwrap();
    let sections = fs::read(storage.join("sections-selected.json")).unwrap();
    assert_eq!(fs::read(storage.join("selected.json")).unwrap(), legacy);
    assert!(
        store
            .install_with(&two, &"0".repeat(64), Kind::Sections, bundle::inspect)
            .is_err()
    );
    assert_eq!(
        fs::read(storage.join("sections-selected.json")).unwrap(),
        sections
    );
    assert!(store.selected_sections().is_err());
    drop(store);
    let store = Store::open(&storage).unwrap();
    assert_eq!(store.selected().unwrap().unwrap().version(), "0.1.0");
    assert_eq!(
        store
            .selected_with(Kind::Sections, bundle::inspect)
            .unwrap()
            .unwrap()
            .version(),
        "0.1.1"
    );
    assert_eq!(
        store
            .rollback_with(Kind::Sections, bundle::inspect)
            .unwrap()
            .version(),
        "0.1.0"
    );
    assert_eq!(
        store
            .rollback_with(Kind::Sections, bundle::inspect)
            .unwrap()
            .version(),
        "0.1.1"
    );
    assert_eq!(fs::read(storage.join("selected.json")).unwrap(), legacy);
    let _held = store.lock().unwrap();
    assert!(store.rollback_sections().is_err());
    assert!(store.rollback().is_err());
}
fn archive(folder: &Path, target: &Path, changed: bool) -> String {
    let (_fixture, header, _) = bundle::tests::fixture();
    let source = header.parent().unwrap();
    let mut manifest: Value = serde_json::from_slice(&fs::read(&header).unwrap()).unwrap();
    if changed {
        manifest["version"] = "0.1.1".into();
    }
    fs::write(&header, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let file = fs::File::create(target).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    for name in std::iter::once(bundle::HEADER).chain(
        manifest["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["file"].as_str().unwrap()),
    ) {
        zip.start_file(name, options).unwrap();
        zip.write_all(&fs::read(source.join(name)).unwrap())
            .unwrap();
    }
    zip.finish().unwrap();
    assert!(target.starts_with(folder));
    hash(&fs::read(target).unwrap())
}
#[test]
fn installs_survive_restart_and_rollback_retains_both_versions() {
    let root = tempfile::tempdir().unwrap();
    let one = root.path().join("one.zip");
    let two = root.path().join("two.zip");
    let sha1 = archive(root.path(), &one, false);
    let sha2 = archive(root.path(), &two, true);
    let storage = root.path().join("models");
    let store = Store::open(&storage).unwrap();
    assert!(store.selected().unwrap().is_none());
    assert_eq!(store.install(&one, &sha1).unwrap().version(), "0.1.0");
    assert_eq!(store.install(&two, &sha2).unwrap().version(), "0.1.1");
    drop(store);
    let store = Store::open(&storage).unwrap();
    assert_eq!(store.selected().unwrap().unwrap().version(), "0.1.1");
    assert_eq!(store.rollback().unwrap().version(), "0.1.0");
    assert_eq!(store.rollback().unwrap().version(), "0.1.1");
    assert_eq!(fs::read_dir(storage.join("versions")).unwrap().count(), 2);
}
#[test]
fn checksum_and_malformed_zip_failures_preserve_active_selection() {
    let root = tempfile::tempdir().unwrap();
    let one = root.path().join("one.zip");
    let sha = archive(root.path(), &one, false);
    let store = Store::open(&root.path().join("models")).unwrap();
    store.install(&one, &sha).unwrap();
    let before = fs::read(store.root.join("selected.json")).unwrap();
    assert!(store.install(&one, &"0".repeat(64)).is_err());
    fs::write(&one, b"not a zip").unwrap();
    assert!(store.install(&one, &hash(b"not a zip")).is_err());
    assert_eq!(fs::read(store.root.join("selected.json")).unwrap(), before);
    assert_eq!(store.selected().unwrap().unwrap().version(), "0.1.0");
}
#[test]
fn changed_previous_pack_cannot_replace_working_selection() {
    let root = tempfile::tempdir().unwrap();
    let one = root.path().join("one.zip");
    let two = root.path().join("two.zip");
    let sha1 = archive(root.path(), &one, false);
    let sha2 = archive(root.path(), &two, true);
    let store = Store::open(&root.path().join("models")).unwrap();
    store.install(&one, &sha1).unwrap();
    let previous = store.state(Kind::Beats).unwrap().active.unwrap();
    store.install(&two, &sha2).unwrap();
    fs::write(
        store
            .root
            .join("versions")
            .join(previous.header_sha256)
            .join("worker/model.onnx"),
        b"broken",
    )
    .unwrap();
    assert!(store.rollback().is_err());
    assert_eq!(store.selected().unwrap().unwrap().version(), "0.1.1");
}
#[test]
fn duplicate_case_paths_and_parent_escape_are_rejected() {
    for names in [["file", "FILE"], ["../outside", "other"]] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("bad.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for name in names {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"bad").unwrap();
        }
        zip.finish().unwrap();
        let store = Store::open(&root.path().join("models")).unwrap();
        assert!(
            store
                .install(&path, &hash(&fs::read(&path).unwrap()))
                .is_err()
        );
        assert!(store.selected().unwrap().is_none());
        assert!(!root.path().join("outside").exists());
    }
}
#[test]
fn another_writer_is_reported_without_changing_selection() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(&root.path().join("models")).unwrap();
    let _held = store.lock().unwrap();
    assert!(store.rollback().is_err());
    assert!(store.selected().unwrap().is_none());
}

#[test]
fn repacked_same_version_keeps_the_actual_previous_version() {
    let root = tempfile::tempdir().unwrap();
    let one = root.path().join("one.zip");
    let two = root.path().join("two.zip");
    let sha1 = archive(root.path(), &one, false);
    let sha2 = archive(root.path(), &two, true);
    let store = Store::open(&root.path().join("models")).unwrap();
    store.install(&one, &sha1).unwrap();
    store.install(&two, &sha2).unwrap();
    // A harmless ZIP comment changes transport identity, not the installed model.
    let mut writer = zip::ZipWriter::new_append(
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&two)
            .unwrap(),
    )
    .unwrap();
    writer.set_comment("repacked transport");
    writer.finish().unwrap();
    let repacked = hash(&fs::read(&two).unwrap());
    assert_ne!(repacked, sha2);
    store.install(&two, &repacked).unwrap();
    assert_eq!(store.rollback().unwrap().version(), "0.1.0");
}

#[test]
fn oversized_zip_directory_is_rejected_before_parser_allocation() {
    for (field, bytes) in [(10, vec![255, 255]), (12, vec![255, 255, 255, 255])] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("bad.zip");
        archive(root.path(), &path, false);
        let mut data = fs::read(&path).unwrap();
        let end = data.windows(4).rposition(|v| v == b"PK\x05\x06").unwrap();
        data[end + field..end + field + bytes.len()].copy_from_slice(&bytes);
        fs::write(&path, &data).unwrap();
        let mut file = fs::File::open(&path).unwrap();
        assert!(preflight(&mut file).is_err());
        let store = Store::open(&root.path().join("models")).unwrap();
        assert!(store.install(&path, &hash(&data)).is_err());
        assert!(store.selected().unwrap().is_none());
    }
}
#[test]
fn nonregular_archive_is_rejected() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(&root.path().join("models")).unwrap();
    assert!(
        store
            .install(root.path(), &"0".repeat(64))
            .err()
            .unwrap()
            .to_string()
            .contains("regular file")
    );
}
