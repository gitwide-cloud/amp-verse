# Manual constant-grid approval after a variable grid

Task6 prerequisite: a constant-grid review must replace the active variable
timeline when the owner explicitly saves the gold grid. Editing a draft or
auditioning a suggestion must leave the active record unchanged.

Approval archives the complete previous `reviewed_beat_timeline` record in
`superseded_beat_timelines`, then removes the active field and saves the reviewed
constant tempo/phase/anchors. Preserve unknown/future records verbatim. Repeated
approval without an active variable record must not duplicate history. Malformed
existing history blocks approval instead of being overwritten.

The Library button must state that it saves a constant grid. Its tooltip explains
that the variable grid is replaced and retained in history. Ordinary no-variable
grid review keeps its existing label and behavior. No automatic approval or
reanalysis is introduced.

The grid publication transaction treats the active timeline and its history as
part of the grid revision. Concurrent timeline/history changes require reload;
unrelated cue edits still merge through the existing transaction. Cues, regions,
source identity, proposals, tags, playlists and audio remain unchanged.

Qualification must exercise draft vs approval, repeated saves, malformed/future
records, conflicting revisions and the actual file publication path. Use temporary
fixtures only. No owner library changes or musical-accuracy claims.

## Source qualification checkpoint

The new approval regression ran and failed before the fix: the active variable
record remained present. Retained evidence:
`V:/AMPVerse/Build/desktop-variable-timing-r1/manual-precedence-red.log`.
The first green run could not launch rustc (Windows OS193), before compilation;
retain `manual-precedence-green-r1.log`. No passing green test is claimed here.
Independent final-source native/Android CI and final review are pending.

Spec review also found that the editor re-approved a stale catalog snapshot
after publishing. The runtime refresh now adopts the committed timeline/history,
preserving runtime-only tags, rather than archiving stale records again. An actual
editor-save fixture covers a newer disk record and malformed stale catalog history.
Other manual-edit entry points still need the same precedence audit; this change
covers explicit constant-grid review only. Model-grid approval remains disabled.
