# AMP Verse third-party module contract

Added 2026-11-30 from the user-supplied design.

**Design status:** supplied as decided. **Implementation status:** the first Windows/Linux process host is implemented in source, with local package installation, reviewed grants, declarative UI, module navigation, bounded replies and separate persisted state. See [the implemented protocol and limits](PLUGIN_DEVELOPMENT.md). WebAssembly, Android loading, independent docking nodes and the wider broker capability vocabulary remain unimplemented. The original sketches below remain design history, not a complete SDK reference.

The supplied contract follows. Its target architecture supersedes the older catalog-only design; it does not describe capabilities already shipped in the application. The implementation review at the end records issues that must be resolved before treating its security and compatibility claims as guarantees.

Status: decided. This supersedes the "built-in add-on catalog; no remote code loading" model. The .ampplugin file becomes a module contract instead of a presence flag.

The constraint that survives from ARCHITECTURE.md is unchanged: no arbitrary native code inside the host process. Plugins reach the host through a versioned message contract and a small declarative UI vocabulary. The host owns widgets, theming, input, and layout; the plugin owns content and behavior.

## Model
A plugin contributes a module — a tab — described by data, not by code the host links.

Two runtimes implement one contract:

process — the plugin is an executable speaking JSON Lines on stdio. The host spawns it when the tab is first opened and kills it on close, following the discipline already in receiver_process.rs (kill-on-drop, bounded reads, no shell).
wasm — the same messages over a component boundary, sandboxed. Lands after process; the contract is identical, so process plugins keep working.
A plugin never draws. It returns a node tree; the host renders it.

## Contract crate
New workspace member crates/amp-plugin. Both the host and plugin SDKs depend on it. It holds no host types and no egui dependency.

```rust
pub const HOST_API: u32 = 2;

#[derive(Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: Publisher,
    pub host_api: HostApiRange,
    pub kind: Kind,
    pub entry: Option<Entry>,
    pub capabilities: Vec<Capability>,
    pub runtime: Runtime,
    pub state_schema: u32,
}

#[derive(Serialize, Deserialize)]
pub struct HostApiRange { pub min: u32, pub max: u32 }

#[derive(Serialize, Deserialize)]
pub struct Publisher { pub name: String, pub key: Option<String> }

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind { Included, Companion, Optional }

#[derive(Serialize, Deserialize)]
pub struct Entry { pub title: String, pub icon: Icon, pub order: u16 }

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Icon { /* closed set, see below */ }

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runtime {
    Process { exec: String, args: Vec<String> },
    Wasm { module: String },
}

pub fn validate(bytes: &[u8]) -> Result<Manifest, ManifestError>;
pub fn compatible(m: &Manifest, host: u32) -> bool {
    host >= m.host_api.min && host <= m.host_api.max
}
```
host_api is a range from the first commit. A single integer is a breaking change the first time the vocabulary grows.

entry: Option<Entry> carries the migration. A manifest with entry is a module. A manifest without one is a presence flag — today's amp-podcasts file stays valid byte-for-byte and keeps meaning what it means.

## Manifest on disk
plugin.json at package root.

```json
{
  "id": "amp-community-tuner",
  "name": "Tuner",
  "version": "0.1.0",
  "publisher": { "name": "…", "key": "ed25519:…" },
  "host_api": { "min": 2, "max": 2 },
  "kind": "optional",
  "entry": { "title": "Tuner", "icon": "tuner", "order": 60 },
  "capabilities": ["library.read", "player.control"],
  "runtime": { "type": "process", "exec": "bin/tuner", "args": [] },
  "state_schema": 1
}
```
Validation is the existing podcast_plugin::validate shape: size cap, strict deserialize, id and range check. publisher.key is nullable now and enforced later, so adding signature verification is not a format break.

## Capabilities
Declared in the manifest, granted by the user on the install card, default deny. ModuleCtx exposes only what was granted.

```rust
pub enum Capability {
    LibraryRead,
    PlaylistWrite,
    PlayerControl,
    PreparationRead,
    NetHttps,
    FilesRead(PathScope),
    FilesWrite(PathScope),
    ProcessSpawn,
}
```
A plugin without player.control cannot call transport. A plugin without net.https gets no client. Capability grants are recorded per plugin id and re-checked at load, not only at install.

## UI vocabulary
Closed set, chosen to match what icons.rs and the existing module surfaces already draw. Every node carries id.

column, row, grid, separator, spacer, label, heading, button, toggle, slider, text_input, select, list, table, progress, image.

```rust
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Node {
    Column { id: Id, children: Vec<Node> },
    Row { id: Id, children: Vec<Node> },
    Label { id: Id, text: String },
    Button { id: Id, text: String, on_click: Action },
    Toggle { id: Id, label: String, value: Binding, on_change: Action },
    Slider { id: Id, label: String, value: Binding, min: f32, max: f32, on_change: Action },
    Table { id: Id, columns: Vec<String>, rows: Vec<Vec<String>>, on_select: Option<Action> },
    // …
}
```
Action is { "name": String, "args": Value }. Binding is a JSON pointer into plugin state.

Unknown node kinds render as a placeholder with the node id and do not fail the tab. Unknown fields are ignored. A plugin built against API 2 renders in a host at 2 forever.

Icons resolve against the host's painter-geometry set; icon: "custom" with an icon_png path in the manifest lands after the enum set is exhausted. Plugins ship no fonts.

## Message protocol
JSON Lines on stdio, one object per line, bounded to 1 MiB, every request carrying a deadline.

Host to plugin:

```json
{"type":"render","state":{},"viewport":{"w":640,"h":480}}
{"type":"action","action":"play","args":{"track":"a/b.mp3"}}
{"type":"event","event":"track_changed","payload":{}}
```
Plugin to host:

```json
{"type":"ui","tree":{"kind":"column","id":"root","children":[]}}
{"type":"state","patch":{"query":"dub"}}
{"type":"toast","level":"error","text":"…"}
```
A render is answered by exactly one ui. Missing, malformed, or oversized responses mark the tab unavailable with a retry affordance and leave the rest of the shell running.

## Navigation and the shell
The fixed-slot arrays go. ENTRIES: [Entry; 8], [Option<Release>; 8], [Local; 8], for i in [0, 1, 2, 4], and index >= 5 all collapse into a Vec and a kind match.

```rust
fn entries(&self) -> &[Entry];        // built-ins, then installed manifests, sorted by order
fn filter_matches(kind: Kind, f: Filter) -> bool;
A Kind::Optional entry is the "Optional" filter; no index arithmetic remains.

```
Registration points:

organized_library.rs — nav renders entries carrying entry; built-ins and plugin tabs are the same list.
workspace.rs — active tab state keyed by entry id.
module_runtime.rs — spawn on first open only, matching the existing on-demand runtime rule.
window_layout.rs — a plugin tab is a leaf in the module-to-host graph, so it cannot introduce a cycle.
icons.rs — enum lookup; unresolved icon falls back to a generic glyph.
A plugin tab composes, docks, and snaps exactly like a built-in module.

## Failure and limits
Plugin exit marks the tab unavailable. Host stays up.
Per-request deadline; overrun kills and restarts the runtime once, then marks unavailable.
Message size cap, node depth cap, node count cap per ui.
One runtime instance per tab, no sharing.
Uninstall removes the runtime and preserves state_schema-tagged state, matching podcast_plugin::uninstall.
## Security posture
Tier 1 runs at user privilege as a child process. Tier 2 is sandboxed. Neither is a dylib, so the "no arbitrary native DLL" rule holds in both. Capability grants are the only ambient authority a plugin has, and the install card states them in plain language before the user accepts.

## Conformance and fixtures
tools/plugin-conformance — validates a package against the schema and the API range; run in CI.
plugins/amp-community-tuner — in-tree sample exercising a tab, state, one capability, and an action.
Host tests use a fixture runtime, in the style of engine_download's stage-by-stage failure tests: malformed manifest, out-of-range API, undeclared capability use, missing ui reply, oversized ui, runtime death mid-render.
amp-podcasts stays as the flag-only fixture proving entry is optional.
## Landing order
crates/amp-plugin: types, validate, compatible.
addons.rs / catalog.rs: Vec, Kind, filter by kind.
Runtime spawn, protocol, node renderer, ModuleCtx.
Nav, workspace, layout, icons wiring.
Conformance tool, sample plugin, CI gate.
wasm runtime behind the same contract.
ARCHITECTURE.md: replace the "no remote code loading" and offline-catalog paragraphs.
Steps 1–2 are the point at which the catalog stops being eight hardcoded things. Everything after is additive, and step 6 changes no contract.


## Implementation review and unresolved guarantees

1. **Process authority:** an ordinary child executable runs with its user's OS access. Withholding a `ModuleCtx` client only restricts host-mediated calls; it does not prevent that executable from creating its own network client, reading files, or spawning processes. Until an OS sandbox enforces those restrictions, label the process runtime as trusted, unsandboxed code. Do not claim declared capabilities are its only ambient authority. Keeping code outside the host process provides crash isolation, not an OS security sandbox.
2. **Legacy package migration:** making `entry` optional is insufficient to deserialize today's `{id, version, host_api: 1}` package into the shown struct. It also lacks `name`, `publisher`, `kind`, `runtime`, `capabilities`, and `state_schema`, and uses a scalar API version. Specify a separate legacy decoder/versioned envelope and normalize it explicitly. Preserve the legacy file unchanged; never interpret it as permission to spawn a process.
3. **Wire representation:** the example runtime object uses a `type` discriminator, so its Rust representation needs matching tagged-enum serialization. The closed icon vocabulary, `Id`, `Action`, `Binding`, viewport, deadlines, and request/response correlation must be defined before calling the contract complete.
4. **Unknown UI kinds:** an ordinary closed Serde enum rejects unknown variants. Implement and test an explicit unknown-node representation that retains the node id if placeholder rendering is required. Distinguish optional presentation fields from authority-bearing fields; ignoring an unknown capability must never grant it.
5. **Restart policy:** the supplied automatic restart-on-deadline rule changes the prior fail-closed behavior. Specify which operations, if any, may safely be replayed. Transport, playlist writes, downloads, and other side effects must not be repeated merely because their response was lost. Record the final policy explicitly before runtime implementation.
6. **Paths, limits, and state:** executable/module paths must stay within their validated installed package; state must remain separate from replaceable package files. Define concrete message, tree, string, image, process, and state bounds, cancellation ownership, and state migration behavior. Carry over exact release/asset binding, duplicate rejection, and preservation of the installed version on failed updates.
7. **Catalog versus execution:** a dynamic collection removes the eight-slot ceiling but does not by itself provide runtime loading, capabilities, navigation registration, or a plugin SDK. Land and verify those independently; do not mark later steps complete when only the catalog storage changes.

These notes qualify the supplied design's implementation claims. They do not silently implement automatic restarts, capability grants, or executable loading.
