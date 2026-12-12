# Constant-grid review preview

Independent engine follow-up; excluded from the deferred RC47 candidate.
Normal shared waveforms keep drawing the
saved reviewed event coordinates. The constant-grid review editor explicitly
previews its editable BPM/offset grid instead, with a “constant grid preview”
label and hover explanation. Its existing metronome already uses that scalar
draft; the preview must agree with the click while a correction is staged.

The editor opts in for both its overview and zoomed lanes. Other Player, DJ and
Library lanes retain their default active view. The display flag does not remove,
archive or alter any preparation field. Explicit guarded approval remains the
only operation replacing saved timing. Future/invalid records remain unavailable
in active view; previewing a deliberate constant correction does not approve them.

A rendered regression switches valid and future-version records into constant
preview and back. It checks scalar tick positions against the existing click
function, restores actual-event/unavailable behavior, preserves preparation
byte values and starts no decoder. The older branch passed Windows/Linux
workflow48256767010 and Android build48256767042. Qualification on the current
main integration is pending; those older results are not transferred. No audio,
device, library, music, cue, playlist or analysis writes. Model approval remains
disabled; this does not finish the remaining Android scheduling/accuracy work.

Local checks use NAS tools only. The standalone formatter component was fetched
and hash-verified from the exact official Rust1.100.1 manifest, but cannot execute
without its compiler DLL; no card/local-tool fallback is used. GitHub CI supplies
the complete toolchain for qualification.

## Acceptance criteria for the current integration

- A draft90BPM/offset grid draws the same beat coordinates used by the existing editor metronome.
- Leaving preview restores saved actual-event timing; unsupported event records remain unavailable in normal view.
- The preparation value is identical before/after preview, including cues and saved event metadata; no decoder starts.
- Only the grid editor's overview and zoomed lanes opt into preview. Normal Player/DJ/Library waveforms retain saved timing.

The existing rendered regression exercises valid and future-version event records, both directions of the preview toggle, metronome tick positions and preparation preservation. Current Windows/Linux workspace tests, strict lint and generated UI capture will qualify the refreshed source. No owner music or installed application is used. Owner listening and model accuracy are separate tasks.

Review follow-up: the rendered regression now covers nonzero bar-one anchor1.2s at90BPM, all six visible beats and both gold downbeats, accented/non-accented metronome samples, overview/zoom at300/800px, saved manual cue3 and in/out points, plus valid/future timing restoration. Current execution remains pending.
