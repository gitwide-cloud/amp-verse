# Third-party notices

AMP Verse original code is MIT licensed. It is not affiliated with Winamp.

Android source-event timing uses jni 0.22.4 (MIT OR Apache-2.0; Prevoty, Inc.
and jni-rs contributors), with JVM invocation/default features disabled. Upstream:
https://github.com/jni-rs/jni-rs/tree/v0.22.4. Its license texts are retained in
licenses/jni and android/app/src/main/assets/licenses/jni. Timing decisions and
the application adapter are AMP Verse code; no model or codec is added by JNI.

Desktop MIDI input uses midir 0.11.1 (MIT, Patrick Reisert and RtMidi contributors), and mapping XML parsing uses roxmltree 0.21.2 (MIT OR Apache-2.0). Their license texts are in licenses/midir and licenses/roxmltree. Mixxx's mapping collection and JavaScript runtime are not bundled; the independently written importer implements a limited subset of its documented XML input format.

Desktop Google Cast control uses rust_cast 0.21.0 (MIT) and mdns-sd 0.21.7 (Apache-2.0 OR MIT), with Rustls and their Cargo.lock dependencies. Android Google Cast uses Google Play services Cast Framework 22.3.0 under Google's SDK terms, and AndroidX AppCompat/MediaRouter under Apache-2.0. No Google SDK code is copied into the Rust implementation. See the upstream packages and Google Cast documentation for their respective license terms.

Rust dependencies are resolved in `Cargo.lock` and retain their respective licenses. Key direct dependencies include CPAL (Apache-2.0), rtrb (MIT OR Apache-2.0), eframe/egui (MIT OR Apache-2.0), rfd (MIT), serde/serde_json (MIT OR Apache-2.0), RustCrypto sha2 (MIT OR Apache-2.0), UUID/getrandom (MIT OR Apache-2.0), Tokio (MIT), Axum (MIT), tokio-tungstenite/tungstenite (MIT), bytes (MIT), async-stream (MIT), ureq (MIT OR Apache-2.0), and test-only tempfile/tower (MIT). Consult each dependency's source license for the complete terms, including transitive dependencies and embedded fonts. Before public binary distribution, generate and review a complete dependency license bundle.

Desktop FFmpeg, FFprobe and FFplay are separately installed tools for RC39 portable/update packages; their build-specific licenses remain their own. RC39 does not redistribute a Windows codec runtime or the previous codec-bearing full installer bundles. Existing externally installed tools are preserved by app updates. Fresh Windows portable installations require compatible audio tools on PATH or beside the application; see https://ffmpeg.org/download.html#build-windows .

Historical correction: the RC38 Windows desktop/server installer bundles included the static Gyan9.1 essentials build (GPLv3), despite the earlier statement that no desktop runtime was bundled. Its supplied LICENSE/README/provenance are retained in those immutable assets. A complete matching static-dependency source/build bundle has not been verified; historical MP3 Lab8.1.3 source materials do not cover that9.1 build. This correction does not relabel that binary as MIT/LGPL or claim the provenance gap is resolved. Those published payloads are not rebuilt by RC39.

Android AMP Lab includes the dynamically linked FFmpegKit audio runtime inherited from MP3 Lab, with its separate matching notices/source materials below. Any future redistributed desktop runtime requires its own exact matching license and source/rebuild materials.

Android AMP Lab reuses the four MP3 Lab Android editor source files under MIT, retaining `Copyright (c) 2026 MP3 Lab contributors`. See `third-party/mp3-lab/` for the original MIT license, provenance/source hashes, runtime notices and the preserved corresponding-source bundle. The separate MP3 Lab repository is unchanged.

Android preview additionally uses AndroidX Media3 (Apache-2.0), AndroidX Test (Apache-2.0) and their transitive dependencies, including Guava (Apache-2.0). The supplied user icon is copied unchanged. AMP Lab includes the pinned `dev.ffmpegkit-maintained:ffmpeg-kit-audio:8.1.9` dynamically linked runtime (LGPL-3.0); its bundled dependencies retain their own notices in APK assets/licenses. Corresponding source and rebuild/replacement instructions accompany Android artifacts in `third-party/mp3-lab/`.

Desktop AMP Lab also adapts MP3 Lab's MIT-licensed desktop editor foundation (trim/fades, processing chain, preview lifecycle and waveform decoder). Copyright (c) 2026 MP3 Lab contributors. The original MIT license and integration provenance ship in `licenses/mp3-lab/` in desktop distributions and remain in `third-party/mp3-lab/` in source. The original MP3 Lab repository is not modified.


The optional desktop stem add-on installs Demucs 4.0.1 (MIT, Meta Platforms, Inc. and affiliates; https://github.com/facebookresearch/demucs), its official htdemucs pretrained checkpoint, CPU PyTorch/Torchaudio 2.6.0 (BSD-style upstream licenses), NumPy and their dependencies into a separate user-installed Python environment. Their package license files remain in that environment. These packages and model weights are not linked into or redistributed inside the base player executable. The worker adapter in this repository is AMP Verse code. Consult the upstream model/data documentation before redistributing weights or separated datasets.
The local catalog and stem archives use rusqlite 0.37 (MIT) and bundled SQLite (public domain), with their upstream license notices retained by the dependency packages. They are embedded file databases and require no separate database server. https://github.com/rusqlite/rusqlite and https://sqlite.org/copyright.html
Android Remote uses OkHttp 4.12.0 (Apache-2.0, Square and contributors) for authenticated WebSocket state updates. See https://github.com/square/okhttp/tree/parent-4.12.0 and its Apache license. The Cast server also uses tempfile (MIT OR Apache-2.0) at runtime for bounded device-local decoded-audio caches; no source audio or shared preparation documents are modified by those caches.

## Signalsmith Stretch (Key Lock)

The optional pitch-preserving playback backend uses Signalsmith Stretch and Signalsmith Linear (MIT), through the pinned signalsmith-stretch-rs 0.1.3 wrapper (MIT). Sources, provenance and original licenses are in `apps/amp-player/vendor/signalsmith` and are included in desktop distributions. Windows requires the accompanying `amp-keylock.dll`; if absent, Key Lock is unavailable and ordinary playback remains supported.

Genre-tag reading uses Lofty 0.25.5 (MIT OR Apache-2.0), https://github.com/Serial-ATA/lofty-rs. Its licenses are retained in licenses/lofty. Genre reading disables cover-art and audio-property parsing and does not modify source audio.

## Process and URL utilities

Process-tree management uses process-wrap 10.0.1 (MIT OR Apache-2.0), with original license texts in licenses/process-wrap. On Windows it creates a Job Object before the process runs; on Unix it owns a process group. URL parsing uses the existing url 2.x dependency (MIT OR Apache-2.0).

## Library metadata, artwork and podcast sources

Metadata lookup uses the public MusicBrainz API with an identifying User-Agent and serialized requests spaced at least 1.1 seconds apart. The lookup uses recording/release/artist fields and, when missing locally, community genre tags; see https://musicbrainz.org/doc/About/Data_License. Results retain MusicBrainz recording and release IDs. Album covers are obtained through Cover Art Archive, https://musicbrainz.org/doc/Cover_Art_Archive/API, with the source release URL stored alongside each selected cover. Cover images retain their individual copyrights; availability through the archive does not make an image public domain.

Podcast search calls the public gPodder directory API, https://gpodder.net/search.json. AMP does not incorporate or redistribute the gPodder server implementation. Publisher RSS/Atom enclosures are fetched directly for personal playback/offline listening; feed/audio ownership remains with the publisher. No publisher content is bundled with the application.

JPEG/PNG artwork decoding uses image 0.25.10 (MIT OR Apache-2.0), https://github.com/image-rs/image, and zune-jpeg 0.5.15 / zune-core 0.5.3 (MIT OR Apache-2.0 OR Zlib), https://github.com/etemesi254/zune-image. Original notices are included under licenses/image-0.25.10, licenses/zune-jpeg-0.5.15 and licenses/zune-core-0.5.3. DLNA output implements SSDP and UPnP AVTransport using the existing HTTP/XML libraries; no MediaMonkey code or artwork is included.

Verified portable updates use zip 4.6.1 (MIT); its license is included in licenses/zip/LICENSE. SHA-256 uses the existing RustCrypto sha2 dependency. Android update installation uses Android PackageManager and FileProvider; no third-party installer is bundled.
Update ZIP compression dependencies include Zopfli (Apache-2.0) and bumpalo (MIT OR Apache-2.0); license copies are in licenses/zopfli and licenses/bumpalo.

## Optional local speech transcription

Library's Transcribe tool downloads faster-whisper 1.2.1 (MIT) from the official PyPI index into an isolated optional Python environment. It uses CTranslate2 (MIT), Hugging Face Hub (Apache-2.0), NumPy (BSD-3-Clause), and PyAV (BSD-3-Clause, with its separately licensed FFmpeg libraries). Their installed package metadata and license files remain with the optional environment. No speech runtime is linked into the base player. Python itself remains a separately installed runtime, under its PSF license. Preserve the environment's license notices if redistributing it.

The optional model is Systran/faster-whisper-base, pinned revision ebe41f70d5b6dfa9166e2c581c45c9c0cfc57b66, downloaded from Hugging Face. It is a CTranslate2 conversion of OpenAI Whisper base, under MIT. Upstream sources: https://github.com/SYSTRAN/faster-whisper, https://github.com/OpenNMT/CTranslate2, https://huggingface.co/Systran/faster-whisper-base, https://github.com/openai/whisper. Audio is processed locally, not uploaded. Existing optional Demucs stem-separation terms continue to apply when vocals are prepared for speech recognition.

## Barlow fonts

The native desktop card interface embeds Barlow Regular and SemiBold
by Jeremy Tribby. The fonts are distributed under the SIL Open Font License 1.1.
Source: https://github.com/google/fonts/tree/main/ofl/barlow
The complete license is included at `licenses/Barlow/OFL.txt` in desktop
packages and `apps/amp-player/assets/fonts/OFL.txt` in the source tree.

Portable catalog free-space checks use fs2 0.4.3 (MIT OR Apache-2.0); original notices are in licenses/fs2. Creating RAR volumes requires a separately installed WinRAR/RAR. No proprietary RAR binary is bundled.

## Beat This developer experiment

The optional developer export experiment imports CPJKU Beat This source at
`b95c8ab0c58c2d9fcfd40508ae8dffbc05ac4f5c` and its published final0 weights,
under MIT. Source/license: https://github.com/CPJKU/beat_this . Its rotary
transformer credits Phil Wang's MIT BS-RoFormer. No upstream implementation
or model weights are embedded in the base player or distributed by the
experiment workflow. Its isolated Python/ONNX dependency environment is
recorded separately; this is not a license qualification for a future packaged
worker/model pack. See `docs/BEAT_THIS_EXPORT_EXPERIMENT.md`.


The independent Rust minimal event decoder in the isolated developer checker
adapts Beat This postprocessor behavior from that same pinned MIT source.
Copyright (c)2024 Institute of Computational Perception, JKU Linz, Austria.
The full upstream copyright/permission notice is retained in
`licenses/beat-this/LICENSE`. This does not qualify distribution rights for
checkpoint weights or any future production model pack.

The isolated Rust whole-piece chunk planner/merger follows the same pinned MIT
`beat_this/inference.py` split/keep-first aggregation contract, with the upstream
copyright/permission notice retained in `licenses/beat-this/LICENSE`.

The developer-only Python oracle imports those upstream helpers directly. Their
module import requires `soxr==0.5.0.post1` (python-soxr, LGPL-2.1-or-later;
https://github.com/dofuuz/python-soxr/blob/v0.5.0.post1/LICENSE.txt). This package
is installed only in the isolated export-proof environment; no python-soxr or
libsoxr implementation/binary is copied into the base player, workers or release
assets by this experiment. Its runtime import is not a production resampler
implementation. The package includes libsoxr (LGPL2.1+) and PFFFT notices.

The isolated developer checker uses wait-timeout0.2.1 (Alex Crichton,
MIT OR Apache-2.0, https://github.com/alexcrichton/wait-timeout/tree/0.2.1)
for bounded native decoder waits. It is not linked into the base player or
optional release workers by this experiment. MP3 oracle generation/decoding
invokes the explicitly provisioned external FFmpeg6; its version/build flags
are recorded, no FFmpeg implementation or binary is copied into the crate
or release assets by this proof. Generated signals contain no owner music.

The isolated resampling proof directly uses the existing libloading0.8.9
(ISC, https://github.com/nagisa/rust_libloading/tree/0.8.9) dependency to load
an explicitly provisioned developer libsoxr. No libloading implementation is
copied into AMP source. The adapter calls the public libsoxr C API; native
libsoxr remains LGPL2.1-or-later and is not copied into base-player/workers or
release assets by this experiment. C header ABI inspection and developer-only
system linkage do not qualify any future optional runtime redistribution.

The isolated local-pack integration worker (`tools/beat_this_worker`) reuses
those independent frontend/chunk/event modules and the bounded PCM16 decoder.
It loads only explicitly selected, checksum-verified local model/runtime files;
no neural dependency or weights are added to the base player. Its process
qualification uses generated audio and publishes reports only. This does not
claim production model-pack installation or musical accuracy.

Physical file identity checks use same-file1.0.6 and its Windows adapter
winapi-util0.1.11 (Andrew Gallant, Unlicense OR MIT; the MIT option is used).
Full notices are retained in `licenses/same-file/LICENSE-MIT` and
`licenses/winapi-util/LICENSE-MIT`. Sources: https://github.com/BurntSushi/same-file
and https://github.com/BurntSushi/winapi-util .

The isolated developer-only All-In-One frontend proof adapts ClubCraft's Rust
and NumPy filterbank/spectrogram code under MIT (copyright2026 The ClubCraft
contributors), pinned at9672620d024ff7010e2a043b81b1c49341cdcb12.
Its full notice is retained in
`tools/allinone_frontend_check/LICENSE-CLUBCRAFT-MIT`. References:
https://github.com/beneaze/ClubCraft/blob/9672620d024ff7010e2a043b81b1c49341cdcb12/crates/analysis/src/allinone.rs
and tools/model-export/export_allin1.py at that same revision. This proof ships
no model, inference runtime, stem separator or madmom dependency in AMP's base.

The isolated developer attention-index proof imports that same hash-verified
ClubCraft MIT exporter and compiles original NATTEN v0.14.6 index helpers
(copyright2023 Ali Hassani, MIT), source3b54c76185904f3cb59a49fff7bc044e4513d106.
Complete source/header and MIT notices are fetched at fixed byte hashes into
developer output. No NATTEN implementation, trained checkpoint or resulting
probe is linked into or distributed with the base player by this experiment.
References: https://github.com/SHI-Labs/NATTEN/tree/3b54c76185904f3cb59a49fff7bc044e4513d106
and the pinned ClubCraft exporter cited above.

The developer-only native-activation experiment also compiles the complete,
unchanged four CPU QK/AV kernels from that same MIT NATTEN revision and compares
their outputs with that same unchanged MIT ClubCraft exporter. The source and
notices are downloaded at pinned hashes into experiment output. No kernels,
model or compiled extension are shipped in the base application.

The developer-only original-package gate additionally builds and imports the
complete, unchanged MIT NATTEN0.14.6 source archive at that same revision, using
its own CPU setup.py. The pinned archive retains upstream source and notices in
developer output. Neither this dependency nor its compiled package is shipped
in AMP's base application.

The developer-only dynamic-padding export candidate adapts the pinned ClubCraft
MIT model classes (copyright2026 The ClubCraft contributors), derived from the
MIT All-In-One architecture (copyright2023 Taejun Kim). Full ClubCraft notice is
in tools/allinone_frontend_check/LICENSE-CLUBCRAFT-MIT. Both complete MIT notices
are hash-pinned and retained beside developer model artifacts. Original reference
modules remain unchanged; no exported model is automatically installed or added
to AMP's base player.
