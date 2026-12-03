# Lab local audio import

Lab opens local audio for waveform editing, trim, fades, gain, normalization, preview and export. Importing or editing does not replace the original file.

The integrated web downloaders were removed under owner Task 15. Bring audio from a separate application into the library or open it directly in Lab. Third-party module support is unchanged.

Existing clips and previously imported audio remain in place. Android exposes **Previously imported audio** for MP3s already saved under its private Lab directory. Editing sessions retain their source links.

## Verification

`tools/verify_music_import_engine.py` generates a local MP3, exercises the real editor opening/waveform path, verifies original-file preservation, checks unsaved-edit protection, and runs a codec export. It does not contact music services. The Windows/Linux workflow runs these checks; Android navigation and editing-session checks remain part of the device suite.
