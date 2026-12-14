//! Review-first metadata-only playlist handoff from Downloader.
use crate::organized_library::TextImport;

pub(crate) fn preview(
    library: &amp_core::Library,
    name: &str,
    rows: &[amp_plugin::PlaylistImportName],
    generation: u64,
) -> TextImport {
    let wanted: Vec<_> = rows
        .iter()
        .map(|r| amp_core::playlist_text_import::Wanted {
            artist: r.artist.clone(),
            title: if r.version.trim().is_empty()
                || r.title.to_lowercase().contains(&r.version.to_lowercase())
            {
                r.title.clone()
            } else {
                format!("{} ({})", r.title, r.version)
            },
        })
        .collect();
    TextImport {
        name:name.into(),
        strict_recordings:true,
        library_generation:Some(generation),
        text:wanted.iter().map(|w|w.label()).collect::<Vec<_>>().join("\n"),
        results:Some(amp_core::playlist_text_import::match_recordings(library,&wanted)),
        message:"Imported song names from Downloader. Review matches before creating a new playlist. Missing songs remain visible here; no audio was downloaded.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opens_ordered_review_with_missing_songs_without_writing_a_playlist() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("First - Owned.mp3"), b"unchanged audio").unwrap();
        let lib = amp_core::scan(dir.path()).unwrap();
        let before = amp_core::catalog_db::playlist_paths(dir.path()).unwrap();
        let state = preview(
            &lib,
            "Imported",
            &[
                amp_plugin::PlaylistImportName {
                    artist: "Missing artist".into(),
                    title: "Not here".into(),
                    version: String::new(),
                },
                amp_plugin::PlaylistImportName {
                    artist: "First".into(),
                    title: "Owned".into(),
                    version: String::new(),
                },
            ],
            1,
        );
        let rows = state.results.unwrap();
        assert!(rows[0].track.is_none());
        assert!(rows[1].track.is_some());
        assert_eq!(
            before,
            amp_core::catalog_db::playlist_paths(dir.path()).unwrap()
        );
        assert_eq!(
            std::fs::read(dir.path().join("First - Owned.mp3")).unwrap(),
            b"unchanged audio"
        );
    }
}
