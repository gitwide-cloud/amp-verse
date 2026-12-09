# Constant-grid review preview

Follow-up after the frozen RC45 cut. Normal shared waveforms keep drawing the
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
byte values and starts no decoder. Execution and CI are pending. No audio,
device, library, music, cue, playlist or analysis writes. Model approval remains
disabled; this does not finish the remaining Android scheduling/accuracy work.

Local checks use NAS tools only. The standalone formatter component was fetched
and hash-verified from the exact official Rust1.100.1 manifest, but cannot execute
without its compiler DLL; no card/local-tool fallback is used. GitHub CI supplies
the complete toolchain for qualification.
