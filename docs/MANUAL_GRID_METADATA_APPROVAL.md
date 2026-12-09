# Manual grid changes in metadata editors

Task6 consumer follow-up to PR146: both inline and full preparation saves now
use the same explicit Core approval operation. A changed tempo, phase or
bar/phrase anchor supersedes the complete active variable record only on save.
Cue/tag-only saves preserve it, including opaque future records.

The core operation selects the grouped grid revision guard for timing changes;
ordinary saves and automatic analysis/proposal publication remain unchanged.
Offline approval uses the same operation. Its preview shows the archival and
reports conflicting shared grid changes before publication; reconnection alone
still publishes nothing. Failed online publication leaves the editable draft
unchanged, so reverting a failed tempo edit and saving a cue cannot accidentally
delete the active timeline. This failure case was found in Spec review and fixed
before publication. Malformed history refuses correction while retaining disk data.

Seven new file-backed regressions cover full/inline edits, cue-only preservation,
failed-save reversion, history damage, offline archival and independent grid
conflicts. They use private generated fixtures; no owner's music is read/written.
Final local/platform test execution is pending. The initial local app build is
not final-source evidence because the review correction landed during that build.
Standards review clear; final Spec recheck pending. Model approval stays disabled.
