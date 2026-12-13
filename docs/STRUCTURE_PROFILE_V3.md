# Functional section profile compatibility

Energy Profile version3 keeps the normalized0..1 energy scale of version2 and
adds optional section label, bars, start_bar, confidence and source fields. The
source is model, heuristic or manual. Missing downbeat information leaves bar
counts unknown; odd counts are retained. These fields are omitted when absent,
so serializing an existing version1/2 profile does not add empty metadata.

Version3 requires complete contiguous section coverage, valid labels/source and
finite confidence. Version1 still loads for viewing and stays incomparable with
normalized energy. Version2 retains its current behavior. Desktop/server shared
readers and Android's normalized section reader accept version3; unknown versions
are rejected rather than treated as a known scale.
Rust scale compatibility is centralized in `Profile::normalized`, shared by
mixing, main-section loudness, atomic preparation review and waveform curves.

`energy_profile::with_sections` builds a separate candidate from an existing
complete normalized profile and functional suggestions of the same duration.
It integrates the original normalized section energies over the new boundaries,
preserving the duration-weighted whole-track mean. When the original profile has
only complete curve coverage, it uses that same curve measurement. It never
replaces normalized energy with model probability or a raw loudness scale.
An existing partial nonempty section map is rejected for review rather than
silently discarding its overrides in favor of the curve.

The helper does not change its input or any preparation. It rejects legacy raw
energy, mismatched duration, incomplete sections or malformed metadata. App
proposal/review integration is separate; adding the format does not trigger
library reanalysis, approve results or rewrite cues/grids/playlists.

Qualification checks cover unchanged version2 serialization, version3 roundtrip,
odd/unknown bar counts, normalized mean preservation, shared mixing-reader access,
malformed proposal rejection and Android version/energy parity. These new checks
are pending CI. Label colors, EDM build/drop annotation and app review controls
remain separate work.
