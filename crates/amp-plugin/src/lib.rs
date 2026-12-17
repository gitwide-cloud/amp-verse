//! Open, host-independent contract for AMP Verse process modules.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Component, Path},
};
pub const HOST_API: u32 = 2;
pub const MAX_MESSAGE: usize = 1024 * 1024;
pub const MAX_MANIFEST: usize = 65536;
pub const MAX_NODES: usize = 1024;
pub const MAX_DEPTH: usize = 24;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: Publisher,
    pub host_api: HostApiRange,
    pub kind: Kind,
    pub entry: Entry,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    pub runtime: Runtime,
    pub state_schema: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publisher {
    pub name: String,
    pub key: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostApiRange {
    pub min: u32,
    pub max: u32,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Included,
    Companion,
    Optional,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub title: String,
    pub icon: Icon,
    pub order: u16,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Icon {
    Tuner,
    Music,
    Library,
    Tools,
    Puzzle,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Runtime {
    Process {
        exec: String,
        #[serde(default)]
        args: Vec<String>,
    },
    Wasm {
        module: String,
    },
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    #[serde(rename = "library.read")]
    LibraryRead,
    #[serde(rename = "lab.open")]
    LabOpen,
    #[serde(rename = "library.add_reference")]
    LibraryAddReference,
    #[serde(rename = "preview.play")]
    PreviewPlay,
    #[serde(rename = "player.play_file")]
    PlayerPlayFile,
    #[serde(rename = "player.control")]
    PlayerControl,
}
impl Capability {
    pub fn label(self) -> &'static str {
        match self {
            Self::LabOpen => "Open selected audio in Lab",
            Self::LibraryAddReference => {
                "Add selected audio references to Library and prepare them"
            }
            Self::LibraryRead => "Read the current library's track information",
            Self::PreviewPlay => "Play and stop short audio previews",
            Self::PlayerPlayFile => "Play a selected audio file in Player",
            Self::PlayerControl => "Control Player playback",
        }
    }
}
pub fn relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}
pub fn validate(bytes: &[u8]) -> Result<Manifest, String> {
    if bytes.len() > MAX_MANIFEST {
        return Err("Manifest exceeds 64 KiB".into());
    }
    let m: Manifest = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if m.id.len() > 80
        || !m.id.starts_with("amp-")
        || m.id.len() < 5
        || !m
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("Invalid module id".into());
    }
    if [
        "amp-podcasts",
        "amp-player",
        "amp-library",
        "amp-dj",
        "amp-cast",
        "amp-lab",
        "amp-engine",
        "amp-stems",
    ]
    .contains(&m.id.as_str())
    {
        return Err("Reserved built-in module id".into());
    }
    for s in [&m.name, &m.version, &m.publisher.name, &m.entry.title] {
        if s.trim().is_empty() || s.len() > 256 {
            return Err("Invalid module text".into());
        }
    }
    if m.host_api.min > HOST_API || m.host_api.max < HOST_API || m.host_api.min > m.host_api.max {
        return Err("Incompatible host API".into());
    }
    if m.capabilities
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .len()
        != m.capabilities.len()
    {
        return Err("Duplicate capability".into());
    }
    match &m.runtime {
        Runtime::Process { exec, args }
            if relative(exec) && args.len() <= 32 && args.iter().all(|a| a.len() <= 4096) => {}
        Runtime::Wasm { .. } => {
            return Err("WebAssembly modules are not supported by this host yet".into());
        }
        _ => return Err("Invalid executable path or arguments".into()),
    }
    Ok(m)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Action {
    pub name: String,
    #[serde(default)]
    pub args: Value,
}
/// Unknown presentation kinds remain visible placeholders. Authority fields are strict.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub children: Vec<Node>,
    #[serde(default)]
    pub action: Option<Action>,
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub min: f64,
    #[serde(default = "one")]
    pub max: f64,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
}
fn one() -> f64 {
    1.
}
pub fn validate_tree(node: &Node) -> Result<(), String> {
    fn visit(n: &Node, depth: usize, ids: &mut BTreeSet<String>) -> Result<(), String> {
        if depth > MAX_DEPTH
            || ids.len() >= MAX_NODES
            || n.id.is_empty()
            || n.id.len() > 128
            || !ids.insert(n.id.clone())
        {
            return Err("UI exceeds limits or has duplicate/empty node ids".into());
        }
        if n.text.len() > 16384
            || n.options.len() > 256
            || n.rows.len() > 1000
            || n.columns.len() > 32
            || !n.min.is_finite()
            || !n.max.is_finite()
            || n.min > n.max
        {
            return Err("Invalid UI values".into());
        }
        if let Some(a) = &n.action
            && (a.name.is_empty() || a.name.len() > 128)
        {
            return Err("Invalid action".into());
        }
        for c in &n.children {
            visit(c, depth + 1, ids)?;
        }
        Ok(())
    }
    visit(node, 0, &mut BTreeSet::new())
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub request_id: u64,
    pub deadline_ms: u64,
    pub host_api: u32,
    #[serde(flatten)]
    pub message: HostMessage,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostMessage {
    Render {
        state: Value,
        viewport: Viewport,
        grants: Vec<Capability>,
        context: Value,
    },
    Action {
        action: Action,
        state: Value,
        context: Value,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Viewport {
    pub w: f32,
    pub h: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub request_id: u64,
    pub tree: Node,
    #[serde(default)]
    pub state: Value,
    #[serde(default)]
    pub calls: Vec<Call>,
}
/// Track names supplied for a reviewable Library playlist import, never audio paths.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaylistImportName {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub url: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub version: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum Call {
    LabOpen {
        path: String,
    },
    LibraryAddReference {
        path: String,
    },
    LibraryAddReferences {
        paths: Vec<String>,
    },
    /// Opens the host destination chooser; does not write a playlist by itself.
    LibraryPlaylistImport {
        paths: Vec<String>,
        name: String,
    },
    /// Opens Library matching/review; does not start playback or fetch audio.
    LibraryPlaylistImportNames {
        #[serde(default)]
        import_id: String,
        #[serde(default)]
        source_url: String,
        name: String,
        tracks: Vec<PlaylistImportName>,
    },
    LibraryPlaylistFill {
        import_id: String,
        row_id: String,
        path: String,
    },
    LibraryPlaylistRead {
        url: String,
    },
    PreviewPlay {
        path: String,
    },
    PreviewStop,
    PlayerPlayFile {
        path: String,
    },
    PlayerPlay,
    PlayerPause,
    PlayerStop,
    PlayerNext,
}
impl Call {
    pub fn capability(&self) -> Capability {
        match self {
            Self::PreviewPlay { .. } | Self::PreviewStop => Capability::PreviewPlay,
            Self::PlayerPlayFile { .. } => Capability::PlayerPlayFile,
            Self::LabOpen { .. } => Capability::LabOpen,
            Self::LibraryAddReference { .. }
            | Self::LibraryAddReferences { .. }
            | Self::LibraryPlaylistImport { .. }
            | Self::LibraryPlaylistImportNames { .. }
            | Self::LibraryPlaylistFill { .. }
            | Self::LibraryPlaylistRead { .. } => Capability::LibraryAddReference,
            _ => Capability::PlayerControl,
        }
    }
}
pub fn validate_reply(reply: &Reply, id: u64, grants: &[Capability]) -> Result<(), String> {
    if reply.request_id != id {
        return Err("Reply does not match the pending request".into());
    }
    if reply.calls.len() > 1 {
        return Err("Only one transport operation per action is permitted".into());
    }
    if reply
        .calls
        .iter()
        .any(|c| !grants.contains(&c.capability()))
    {
        return Err("Module requested an ungranted capability".into());
    }
    for call in &reply.calls {
        if let Call::PreviewPlay { path } | Call::PlayerPlayFile { path } = call
            && (path.trim().is_empty() || path.len() > 16384 || path.contains('\0'))
        {
            return Err("Choose a valid audio file.".into());
        }
        if let Call::LibraryPlaylistRead { url } = call
            && (url.is_empty() || url.len() > 2048)
        {
            return Err("Invalid playlist source link.".into());
        }
        if let Call::LibraryPlaylistFill {
            import_id,
            row_id,
            path,
        } = call
            && (import_id.is_empty()
                || import_id.len() > 128
                || row_id.is_empty()
                || row_id.len() > 128
                || path.is_empty()
                || path.len() > 16384)
        {
            return Err("Invalid imported playlist completion.".into());
        }
        if let Call::LibraryPlaylistImportNames {
            name,
            tracks,
            import_id,
            source_url,
        } = call
            && (import_id.len() > 128
                || source_url.len() > 2048
                || name.trim().is_empty()
                || name.len() > 1000
                || tracks.is_empty()
                || tracks.len() > 1000
                || tracks.iter().any(|t| {
                    t.id.len() > 128
                        || t.url.len() > 2048
                        || t.title.trim().is_empty()
                        || t.title.len() > 2000
                        || t.artist.len() > 1000
                        || t.version.len() > 1000
                })
                || tracks
                    .iter()
                    .map(|t| {
                        t.title.len() + t.artist.len() + t.version.len() + t.url.len() + t.id.len()
                    })
                    .sum::<usize>()
                    > 250_000)
        {
            return Err("Invalid playlist song names".into());
        }
        if let Call::LibraryAddReferences { paths } | Call::LibraryPlaylistImport { paths, .. } =
            call
            && (paths.is_empty()
                || paths.len() > 1000
                || paths.iter().any(|p| p.is_empty() || p.len() > 16384)
                || paths.iter().map(String::len).sum::<usize>() > 250_000)
        {
            return Err("Invalid batch of audio references".into());
        }
    }
    if reply
        .calls
        .iter()
        .any(|c| matches!(c, Call::LibraryPlaylistImport { name, .. } if name.len()>1000))
    {
        return Err("Playlist name is too long".into());
    }
    validate_tree(&reply.tree)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_handoffs_have_separate_grants_and_bounded_paths() {
        let mut reply = Reply {
            request_id: 9,
            tree: serde_json::from_value(
                serde_json::json!({"kind":"label","id":"audio","text":"Ready"}),
            )
            .unwrap(),
            state: serde_json::json!({}),
            calls: vec![],
        };
        for (method, capability) in [
            ("preview_play", Capability::PreviewPlay),
            ("player_play_file", Capability::PlayerPlayFile),
        ] {
            for path in ["song.wav".to_string(), String::new(), "a".repeat(16385)] {
                reply.calls = vec![
                    serde_json::from_value(serde_json::json!({"method":method,"path":path}))
                        .unwrap(),
                ];
                assert_eq!(
                    validate_reply(&reply, 9, &[capability]).is_ok(),
                    path == "song.wav"
                );
                for other in [
                    Capability::PlayerControl,
                    Capability::PreviewPlay,
                    Capability::PlayerPlayFile,
                ] {
                    if other != capability {
                        assert!(validate_reply(&reply, 9, &[other]).is_err());
                    }
                }
            }
        }
        reply.calls = vec![Call::PreviewStop];
        assert!(validate_reply(&reply, 9, &[Capability::PreviewPlay]).is_ok());
        reply.calls = vec![Call::PlayerStop];
        assert!(validate_reply(&reply, 9, &[Capability::PreviewPlay]).is_err());
    }

    #[test]
    fn metadata_playlist_import_requires_grant_and_bounded_song_names() {
        let mut reply = Reply {
            request_id: 9,
            tree: serde_json::from_value(
                serde_json::json!({"kind":"label","id":"metadata-test","text":"Ready"}),
            )
            .unwrap(),
            state: serde_json::json!({}),
            calls: vec![Call::LibraryPlaylistImportNames {
                import_id: String::new(),
                source_url: String::new(),
                name: "Wanted".into(),
                tracks: vec![PlaylistImportName {
                    title: "Song".into(),
                    artist: "Artist".into(),
                    version: String::new(),
                    id: String::new(),
                    url: String::new(),
                }],
            }],
        };
        assert!(validate_reply(&reply, 9, &[]).is_err());
        assert!(validate_reply(&reply, 9, &[Capability::LibraryAddReference]).is_ok());
        if let Call::LibraryPlaylistImportNames { tracks, .. } = &mut reply.calls[0] {
            tracks[0].title.clear();
        }
        assert!(validate_reply(&reply, 9, &[Capability::LibraryAddReference]).is_err());
    }
    #[test]
    fn playlist_import_requires_reference_grant_and_bounded_paths() {
        let mut reply = Reply {
            request_id: 1,
            tree: serde_json::from_value(
                serde_json::json!({"kind":"label","id":"test","text":"Ready"}),
            )
            .unwrap(),
            state: serde_json::json!({}),
            calls: vec![Call::LibraryPlaylistImport {
                paths: vec!["song.mp3".into()],
                name: "Downloaded playlist".into(),
            }],
        };
        assert!(validate_reply(&reply, 1, &[]).is_err());
        assert!(validate_reply(&reply, 1, &[Capability::LibraryAddReference]).is_ok());
        reply.calls = vec![Call::LibraryPlaylistImport {
            paths: vec![],
            name: "Test".into(),
        }];
        assert!(validate_reply(&reply, 1, &[Capability::LibraryAddReference]).is_err());
    }

    fn manifest() -> Value {
        serde_json::json!({"id":"amp-community-tuner","name":"Tuner","version":"0.1.0","publisher":{"name":"Community"},"host_api":{"min":2,"max":2},"kind":"optional","entry":{"title":"Tuner","icon":"tuner","order":60},"capabilities":[],"runtime":{"type":"process","exec":"bin/tuner","args":[]},"state_schema":1})
    }
    #[test]
    fn file_handoffs_require_their_own_grants() {
        let tree: Node =
            serde_json::from_value(serde_json::json!({"kind":"label","id":"test","text":"Ready"}))
                .unwrap();
        let reply = Reply {
            request_id: 1,
            tree,
            state: Value::Null,
            calls: vec![Call::LabOpen {
                path: "audio.wav".into(),
            }],
        };
        assert!(validate_reply(&reply, 1, &[Capability::PlayerControl]).is_err());
        assert!(validate_reply(&reply, 1, &[Capability::LabOpen]).is_ok());
        let reply = Reply {
            calls: vec![Call::LibraryAddReference {
                path: "audio.wav".into(),
            }],
            ..reply
        };
        assert!(validate_reply(&reply, 1, &[Capability::LabOpen]).is_err());
        assert!(validate_reply(&reply, 1, &[Capability::LibraryAddReference]).is_ok());
    }
    #[test]
    fn batch_file_handoff_is_bounded_and_requires_the_library_grant() {
        let mut reply = Reply {
            request_id: 1,
            tree: serde_json::from_value(serde_json::json!({"kind":"label","id":"ready"})).unwrap(),
            state: Value::Null,
            calls: vec![Call::LibraryAddReferences {
                paths: vec!["/audio/one.mp3".into(), "/audio/two.mp3".into()],
            }],
        };
        assert!(validate_reply(&reply, 1, &[Capability::LabOpen]).is_err());
        assert!(validate_reply(&reply, 1, &[Capability::LibraryAddReference]).is_ok());
        reply.calls = vec![Call::LibraryAddReferences { paths: vec![] }];
        assert!(validate_reply(&reply, 1, &[Capability::LibraryAddReference]).is_err());
        reply.calls = vec![Call::LibraryAddReferences {
            paths: vec!["a".into(); 1001],
        }];
        assert!(validate_reply(&reply, 1, &[Capability::LibraryAddReference]).is_err());
    }
    #[test]
    fn manifest_contract_and_legacy_are_separate() {
        assert!(validate(&serde_json::to_vec(&manifest()).unwrap()).is_ok());
        assert!(validate(br#"{"id":"amp-podcasts","version":"1.0.17","host_api":1}"#).is_err());
        for path in ["../evil", "/evil", "C:/evil", "bin/../../evil", "bin\\evil"] {
            let mut m = manifest();
            m["runtime"]["exec"] = path.into();
            assert!(validate(&serde_json::to_vec(&m).unwrap()).is_err());
        }
        let mut m = manifest();
        m["capabilities"] = serde_json::json!(["unknown.access"]);
        assert!(validate(&serde_json::to_vec(&m).unwrap()).is_err());
        let mut m = manifest();
        m["host_api"]["min"] = 3.into();
        assert!(validate(&serde_json::to_vec(&m).unwrap()).is_err());
    }
    #[test]
    fn unknown_presentation_is_allowed_but_unauthorized_calls_are_not() {
        let mut reply:Reply=serde_json::from_value(serde_json::json!({"request_id":1,"tree":{"kind":"future_widget","id":"root"},"calls":[{"method":"player_pause"}]})).unwrap();
        assert!(validate_reply(&reply, 1, &[]).is_err());
        assert!(validate_reply(&reply, 1, &[Capability::PlayerControl]).is_ok());
        assert!(validate_reply(&reply, 2, &[Capability::PlayerControl]).is_err());
        reply.tree.children.push(reply.tree.clone());
        assert!(validate_tree(&reply.tree).is_err());
    }
}
