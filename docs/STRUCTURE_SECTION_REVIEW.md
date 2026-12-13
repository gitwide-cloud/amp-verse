# Optional song-section suggestions

Library's preparation view offers **Suggest song sections**. This is an explicit
background job, separate from ordinary analysis. It requires a verified section
model pack, the native Live stems add-on, the installed ffmpeg/ffprobe tools,
current normalized energy analysis tied to the same audio fingerprint, and at
least 4 GiB available memory. Current input support is MP3 up to 327.68 seconds;
longer files fail clearly rather than being truncated. No automatic library
reanalysis or model download is triggered.

Windows uses the installed codecs beside the app executable. Linux uses the
system packages at `/usr/bin/ffmpeg` and `/usr/bin/ffprobe`. Missing tools produce
a clear error; analysis does not search for a different decoder.

The owned source job decodes, separates all overlapped windows, prepares features
and runs the eight-fold CPU ensemble. It checks the source again before handing
back suggestions. A distinct section-analysis lease and the existing guarded
proposal writer check revision, ownership and late cancellation. The lease covers
the bounded worker stages without a periodic renewal loop; network file IO does
not have a total deadline, and an expired lease cannot publish.

Functional boundaries are projected onto the existing normalized energy scale;
source durations must agree within one 11.025 kHz energy-analysis sample. Only
the final suggested boundary is aligned to the existing energy coverage; internal
boundaries and original decoder provenance stay unchanged. This accounts for
measured 11.025/44.1 kHz end-sample rounding, not a generic duration tolerance. A
larger disagreement is reported without changing the active profile. Reviewed variable downbeats supply snapping and observed bar
counts. Without them, counts stay unknown; a constant BPM is not proof of bar one.

Results are alternatives only. The view lists section names, times, confidence and
known bar counts. **Review this section suggestion** stages its boundaries against
the current preparation; **Use suggested energy profile** stages the existing
field-level review decision. **Save preparation** publishes the owner's choice.
Neither model execution nor opening the view changes the active sections, cues,
reviewed grid, tags or playlist membership. Old generated section-activity and
mix-plan maps are removed from the candidate because their old section IDs are
invalid; they never accompany the new map through review.

The host pipeline is operationally qualified on generated audio on Windows and
Linux. This UI/publication slice still needs its own platform checks. Full-length
capacity, real-song label accuracy, EDM build/drop annotations and owner listening
remain separate acceptance work. RC49 is unchanged.
