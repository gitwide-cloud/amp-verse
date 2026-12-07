# Default deck control space

Owner follow-up: faders must scale with available space and cue/sampler pads
stay on the same deck. RC37 captures show the default faders consuming enough
height to clip cues5–8 even at1920x1080. This patch reserves measured bank
height before growing faders, in compact and full card layouts. It replaces
fixed116/140pixel and70percent reservations with actual pad/fader measurements.

Each deck/cue-or-sampler/layout mode owns one transient geometry record
for its last measured width.
Minimum readable fader travel is retained; insufficient height remains
scrollable. Resizing grows/shrinks the faders. A bank switch never records the
new bank's size under the old mode. No audio or saved preferences/data change.

Qualification: new regression covers365x400,560x440 and560x700 allocations,
initial cue rows and the full sampler bank. Existing tiny-card scroll, actual
bank toggle, default/scaled workspace, divider, fader action and all other
layout checks must pass. Inspect real loaded720/1080/1440 captures after CI.
Local root-app test launch failsWindows193; do not call that a passing or
reproducing test. Initial73b9b07CI failed formatting before tests; formatted
redsource871b28b is the actual pending reproduction run.

Formatted redsource871b28b reproduced on Linux run47916272990:647passed,
1failed (the new test),76ignored. Cue1 at365x400 extended to391.8 while the
visible card clip ended376.0. Receipt: Build/deck-pad-budget-formatted-red-
linux.log. The implementation now awaits green qualification. A separate actual
resize400→440→400 test requires fader travel to grow then shrink while gains,
crossfader and stopped audio ownership stay unchanged.

First correctionda3c2d4 passed the cue and resize checks but the expanded bank
check found the nine-pad sampler cannot fit beside minimum faders in365x400:
bank height182.5 plus the minimum fader rows exceeds the229pixel viewport.
Linux47917302678 recorded648pass/1newfail/76ignored. The shortest-card sampler
case now verifies actual in-place wheel scrolling to reveal the complete bank;
440/700height cases must still fit initially. No pad is shrunk or removed.

Source d6371f0 passed workspace tests on Windows/Linux and Linux strictClippy/
fullbuild;132actual captures were verified.1080p now shows both cue rows.
Visual inspection found1440p still gave too much height to the platter,
leaving faders at minimum travel. Follow-up shares card height proportionally
with the platter (while keeping readable minimums and width bounds); a new
800x700 regression requires at least64points of visible fader travel and a
fully visible cue bank. New qualification/captures are required after this
visual correction. Small/scaled cards still scroll to full platter/details.

Balanced sourceb8664c7 passed Linux qualification and Android beta;132new
captures at Build/deck-pad-budget-balanced-ui were verified.1440p exposes
pitch clipping inside track-info's separate platter-height viewport. Remove
that viewport: details take their natural height before the remaining fader
budget is calculated; the enclosing deck scroll preserves short-card access.
A loaded metadata/energy regression covers800x600/700. Initial regression
sourceee089dd failed UTF-8 parsing before running, so is not a red-test claim;
its single invalid tooltip byte and formatting were corrected before rerun.
Fresh independent Spec/Standards reviews found no blocking geometry/ownership
issue; their tooltip observation was resolved. New CI/captures still required.
