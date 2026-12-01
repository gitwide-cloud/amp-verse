# Third-party plug-ins

AMP Verse is MIT-licensed open-source software. The `amp-plugin` crate, example,
protocol and packaging tool are part of this repository under the same license.
Developers may write a module in any language that speaks this protocol.

## Install and use

On Windows or Linux, open **Add-ons & Updates → Third-party plug-ins → Install
plug-in package**. Select a ZIP-format `.ampplugin` containing `plugin.json` and
its executable. Review the developer, permissions and trust notice, then install.
Installation never runs the program. Open its named tab to start it. Its entry
also appears in the module menu and workspace navigation. Closing the plug-in or
changing modules stops its process. Opening it again restores its saved state.

Process plug-ins are **trusted programs, not sandboxed programs**. They have the
same operating-system access as your user account. Declared permissions limit
requests to AMP Verse, not the program's own filesystem or network access. A
publisher key is metadata, not a verified signature. Updates require another
explicit local installation and permission review; no remote executable catalog
or automatic third-party updater is enabled.

## Build the example

```sh
cargo build -p amp-plugin --example community-tuner --release
cargo run -p amp-plugin --bin amp-plugin-conformance -- plugins/amp-community-tuner/plugin.json
python tools/package_module.py --manifest plugins/amp-community-tuner/plugin.json --executable target/release/examples/community-tuner --output community-tuner.ampplugin
```

On Windows, add `.exe` to the example executable path. The packaging tool writes
the correct executable name into the manifest. Packages target their executable's
operating system and architecture; a Windows binary does not run on Linux.

## Protocol, API 2

UTF-8 JSON Lines over stdin/stdout. Send logs to stderr. Each host request has
`request_id`, `deadline_ms` (currently 5000), `host_api` and `type`. Reply with
exactly one object containing the same `request_id`, `tree`, optional `state`,
and optional `calls`. No other stdout output is permitted.

Render request:

```json
{"request_id":1,"deadline_ms":5000,"host_api":2,"type":"render","state":{},"viewport":{"w":640,"h":480},"grants":[],"context":{}}
```

Reply:

```json
{"request_id":1,"tree":{"kind":"button","id":"hello","text":"Hello","action":{"name":"hello","args":{}}},"state":{"visits":1},"calls":[]}
```

A button produces an `action` request with an `action` object, the last complete
`state`, and permitted `context`. Reply with a complete updated tree and state.
Input changes supply `args: {"args": <declared args>, "value": <new value>}`.
Slider changes commit on release or keyboard adjustment; text inputs retain local edits across redraws and commit when focus leaves them. A button first commits any edited fields, then runs with their updated state. Up to 32 explicit user actions can wait in order; failures cancel the remaining actions without replay.
There is no timer-based rendering, status polling, automatic restart or replay.
Timeout, malformed/oversized reply, wrong correlation, crash or denied host call
marks the module unavailable. **Retry opening plug-in** is an explicit user action.
Render replies cannot change playback.

Supported presentation kinds: column, row, grid, list, heading, label, button,
toggle, slider, text_input, select, table, progress, separator and spacer. Every
node needs a unique `id`. Unknown presentation kinds, including images in this
first implementation, show a placeholder. Fonts, styles and widgets belong to
the host. Select uses `options`; table uses `columns` and `rows`. Slider uses
`min`, `max` and numeric `value`. State is a complete JSON value, not an implicit
patch or binding resolver.

Supported host permissions are `library.read` (a snapshot of up to 500 current
track titles/artists in `context.tracks`) and `player.control` (one of
`player_play`, `player_pause`, `player_stop`, `player_next` in `calls` per action).
Permissions default to off. Unknown permissions are rejected. This first version
does not expose playlist writes, file brokers, downloader-provider registration,
events, automatic state migrations or host-mediated HTTP.

## Storage and limits

64 KiB manifest; 64 MiB compressed and expanded package; 128 archive entries;
64 installed module registrations; 1 MiB messages and state; 1024 UI nodes;
24 nested levels; one active third-party process per Add-ons host. Only relative
package paths are accepted; duplicate paths, symlinks and escaping paths are
rejected. Installed files are checked against their installation hashes before
opening. The registry is switched only after the staged package is verified.
Failed updates retain the prior registered version. Settings live separately,
with `state_schema`; incompatible saved state is retained and reported, not reset.

The legacy API-1 podcast activation file retains its separate decoder and never
authorizes execution. Android and WebAssembly process loading are not implemented.
Plug-in tabs currently share the existing dockable Add-ons window; they do not
introduce additional independent docking nodes.

The supplied [module design](THIRD_PARTY_MODULE_CONTRACT.md) remains the longer-term
target. This document and the Rust types describe the implemented first version.
