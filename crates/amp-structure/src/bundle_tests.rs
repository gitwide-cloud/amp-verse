use super::*;
use std::{collections::BTreeMap, fs};
#[test]
fn metadata_is_parsed_only_from_the_exact_pinned_snapshot() {
    let root = tempfile::tempdir().unwrap();
    let original = br#"{"status":"passed"}"#;
    let changed = br#"{"status":"failed"}"#;
    assert_eq!(original.len(), changed.len());
    let entry = pack::Asset {
        file: "qualification.json".into(),
        bytes: original.len(),
        sha256: hash(original),
    };
    let path = root.path().join(&entry.file);
    fs::write(&path, original).unwrap();
    let value: Value = read_metadata(root.path(), &entry).unwrap();
    assert_eq!(value["status"], "passed");
    fs::write(&path, changed).unwrap();
    assert!(read_metadata::<Value>(root.path(), &entry).is_err());
    assert_eq!(fs::read(&path).unwrap(), changed);
}
fn asset(name: &str, bytes: &[u8]) -> Value {
    json!({"file":name,"bytes":bytes.len(),"sha256":hash(bytes)})
}
pub(crate) fn fixture() -> (tempfile::TempDir, PathBuf, String) {
    let root = tempfile::tempdir().unwrap();
    let mut data = BTreeMap::<String, Vec<u8>>::new();
    for (name, bytes) in [
        ("worker/worker.bin", b"worker".as_slice()),
        ("worker/model.onnx", b"model"),
        ("worker/runtime.bin", b"runtime"),
        ("worker/LICENSE", b"notice"),
    ] {
        data.insert(name.into(), bytes.into());
    }
    let worker = json!({"protocol":1,"provider":"cpu","os":std::env::consts::OS,"arch":std::env::consts::ARCH,"checkpoint_sha256":pack::CHECKPOINT,"runtime_version":"1.22.1",
        "worker":asset("worker.bin",b"worker"),"model":asset("model.onnx",b"model"),"runtime":asset("runtime.bin",b"runtime"),"notices":[asset("LICENSE",b"notice")]});
    let worker = serde_json::to_vec(&worker).unwrap();
    let worker_sha = hash(&worker);
    data.insert("worker/manifest.json".into(), worker);
    let native = if cfg!(windows) {
        "preprocess/soxr.dll"
    } else {
        "preprocess/libsoxr.so.0"
    };
    data.insert(native.into(), b"native".to_vec());
    for name in [
        "sources/soxr-0.1.3.zip",
        "sources/soxr_abi_probe.c",
        "licenses/soxr-LICENCE",
        "licenses/soxr-COPYING.LGPL",
        "licenses/soxr-AUTHORS",
        "licenses/AMP-Verse-MIT.txt",
        "REBUILD.md",
    ] {
        data.insert(name.into(), b"fixture".to_vec());
    }
    let abi = json!({"io_size":32,"io_align":8,"io_offsets":[0,4,8,16,24],"quality_size":48,"quality_align":8,"quality_offsets":[0,8,16,24,32,40],"enum_size":4,"ulong_size":if cfg!(windows){4}else{8},"float64_split":5,"hq":4,"version":"libsoxr-0.1.3"});
    let attestation = json!({"schema":1,"library_sha256":hash(b"native"),"source_archive_sha256":hash(b"fixture"),"source_commit":"a".repeat(40),
        "abi_receipt_sha256":"b".repeat(64),"source_build_receipt_sha256":"c".repeat(64),"probe_source_sha256":hash(b"fixture"),"header_sha256":"d".repeat(64),"compiler_sha256":"e".repeat(64),"probe_sha256":"f".repeat(64),"abi":abi});
    data.insert(
        "preprocess/attestation.json".into(),
        serde_json::to_vec(&attestation).unwrap(),
    );
    let build = json!({"status":"passed","source_commit":"a".repeat(40),"source_archive_sha256":hash(b"fixture"),"library_sha256":hash(b"native"),"compiler_sha256":"e".repeat(64),"probe_sha256":"f".repeat(64),"probe_source_sha256":hash(b"fixture"),"unmodified_source":true,"tests_passed":9,"tests_failed":0,"configuration":{"shared":true,"openmp":false,"lsr_bindings":false,"avfft":false,"dev_trace":false,"build_type":"Release"}});
    data.insert(
        "preprocess/source-build.json".into(),
        serde_json::to_vec(&build).unwrap(),
    );
    data.insert("qualification.json".into(),serde_json::to_vec(&json!({"cases":9,"max_event_error_ms":0,"audio_unchanged":true,"active_preparation_unchanged":true,"owner_media_touched":false,"host_report_sha256":"0".repeat(64)})).unwrap());
    let files: Vec<_> = data
        .iter()
        .map(|(name, bytes)| asset(name, bytes))
        .collect();
    for (name, bytes) in data {
        let p = root.path().join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
    let header = root.path().join(HEADER);
    let bytes=serde_json::to_vec(&json!({"schema":1,"component":"amp-structure","version":"0.1.0","source_revision":"a".repeat(40),"os":std::env::consts::OS,"arch":"x86_64","worker_manifest":"worker/manifest.json","worker_manifest_sha256":worker_sha,"preprocessing":{"recipe":RECIPE,"library":native,"attestation":"preprocess/attestation.json"},"files":files})).unwrap();
    fs::write(&header, &bytes).unwrap();
    (root, header, hash(&bytes))
}
fn rewrite(root: &Path, header: &Path, name: &str, edit: impl FnOnce(&mut Value)) -> String {
    let path = root.join(name);
    let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    edit(&mut value);
    let bytes = serde_json::to_vec(&value).unwrap();
    fs::write(path, &bytes).unwrap();
    let mut manifest: Value = serde_json::from_slice(&fs::read(header).unwrap()).unwrap();
    let entry = manifest["files"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["file"] == name)
        .unwrap();
    *entry = asset(name, &bytes);
    let bytes = serde_json::to_vec(&manifest).unwrap();
    fs::write(header, &bytes).unwrap();
    hash(&bytes)
}
#[test]
fn inspection_is_metadata_only_and_keeps_selected_identities() {
    let (_root, header, sha) = fixture();
    let before = fs::read(&header).unwrap();
    let bundle = inspect(&header, &sha).unwrap();
    assert_eq!(bundle.version(), "0.1.0");
    assert_eq!(bundle.worker().manifest().worker.sha256, hash(b"worker"));
    assert_eq!(bundle.native().sha256(), hash(b"native"));
    assert_eq!(fs::read(header).unwrap(), before);
}
#[test]
fn wrong_pin_changed_model_and_extra_members_are_rejected() {
    let (root, header, sha) = fixture();
    assert!(inspect(&header, &"0".repeat(64)).is_err());
    fs::write(root.path().join("extra"), b"unexpected").unwrap();
    assert!(inspect(&header, &sha).is_err());
    fs::remove_file(root.path().join("extra")).unwrap();
    fs::write(root.path().join("worker/model.onnx"), b"changed").unwrap();
    assert!(inspect(&header, &sha).is_err());
}
#[test]
fn invalid_build_is_rejected_even_with_updated_checksums() {
    let (root, header, _) = fixture();
    let sha = rewrite(root.path(), &header, "preprocess/source-build.json", |v| {
        v["tests_failed"] = json!(1)
    });
    assert!(inspect(&header, &sha).is_err());
}
#[test]
fn wrong_native_abi_is_rejected_even_with_updated_checksums() {
    let (root, header, _) = fixture();
    let sha = rewrite(root.path(), &header, "preprocess/attestation.json", |v| {
        v["abi"]["io_size"] = json!(1)
    });
    assert!(inspect(&header, &sha).is_err());
}
#[test]
fn qualification_must_preserve_preparation() {
    let (root, header, _) = fixture();
    let sha = rewrite(root.path(), &header, "qualification.json", |v| {
        v["active_preparation_unchanged"] = json!(false)
    });
    assert!(inspect(&header, &sha).is_err());
}
#[test]
fn duplicate_payload_paths_are_rejected() {
    let (_root, header, _) = fixture();
    let mut value: Value = serde_json::from_slice(&fs::read(&header).unwrap()).unwrap();
    let item = value["files"][0].clone();
    value["files"].as_array_mut().unwrap().push(item);
    let bytes = serde_json::to_vec(&value).unwrap();
    fs::write(&header, &bytes).unwrap();
    assert!(inspect(&header, &hash(&bytes)).is_err());
}
