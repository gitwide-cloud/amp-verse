//! Import a playlist from pasted text, a CSV export or an M3U file, and match
//! each line to a song already in the Library by artist and title.
//!
//! This is a simple stopgap for Task 41: it matches on tags and file names
//! only, never downloads, and never changes any song.
use crate::Library;

/// One song the imported list asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub artist: String,
    pub title: String,
}
impl Wanted {
    /// "Artist - Title", or just the title when no artist was given.
    pub fn label(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} - {}", self.artist, self.title)
        }
    }
}

/// The result for one imported line: the Library track index when found.
#[derive(Debug, Clone)]
pub struct Matched {
    pub wanted: Wanted,
    pub track: Option<usize>,
}

/// Reads one song per line ("Artist - Title", "Title by Artist", M3U
/// entries), or a CSV with title and artist columns (Exportify, TuneMyMusic,
/// Soundiiz and similar exports all use such headers).
pub fn parse(text: &str) -> Vec<Wanted> {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().filter(|l| !l.trim().is_empty()).peekable();
    if let Some(first) = lines.peek()
        && let Some((title_col, artist_col)) = csv_columns(first)
    {
        lines.next();
        return lines
            .filter_map(|line| {
                let cells = csv_cells(line);
                let title = cells.get(title_col)?.trim().to_string();
                if title.is_empty() {
                    return None;
                }
                let artist = artist_col
                    .and_then(|c| cells.get(c))
                    .map(|a| a.trim().to_string())
                    .unwrap_or_default();
                Some(Wanted { artist, title })
            })
            .collect();
    }
    let mut out = Vec::new();
    let mut extinf: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.eq_ignore_ascii_case("#EXTM3U") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            extinf = rest
                .split_once(',')
                .map(|(_, label)| label.trim().to_string());
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        // An M3U path line: prefer the #EXTINF label, else the file name.
        let looks_like_path = line.contains('/') || line.contains('\\') || has_audio_ext(line);
        let label = if looks_like_path {
            extinf.take().unwrap_or_else(|| file_stem(line))
        } else {
            extinf = None;
            line.to_string()
        };
        if let Some(wanted) = split_label(&strip_numbering(&label)) {
            out.push(wanted);
        }
    }
    out
}

/// Matches every wanted song against the Library, in the original order.
pub fn match_library(library: &Library, wanted: &[Wanted]) -> Vec<Matched> {
    use std::collections::HashMap;
    let mut by_pair: HashMap<(String, String), usize> = HashMap::new();
    let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, track) in library.tracks.iter().enumerate() {
        let (artist, title) = track_artist_title(track);
        let title = norm_title(&title);
        if title.is_empty() {
            continue;
        }
        for name in artists(&artist) {
            by_pair.entry((name, title.clone())).or_insert(index);
        }
        by_title.entry(title).or_default().push(index);
    }
    wanted
        .iter()
        .map(|w| {
            let title = norm_title(&w.title);
            let names = artists(&w.artist);
            let track = names
                .iter()
                .find_map(|a| by_pair.get(&(a.clone(), title.clone())).copied())
                .or_else(|| {
                    // Same title and only one song with it: accept it when no
                    // artist was given, or when the track has no artist tag.
                    let hits = by_title.get(&title)?;
                    if hits.len() != 1 {
                        return None;
                    }
                    let (artist, _) = track_artist_title(&library.tracks[hits[0]]);
                    (names.is_empty() || artist.trim().is_empty()).then_some(hits[0])
                });
            Matched {
                wanted: w.clone(),
                track,
            }
        })
        .collect()
}

/// The artist and title a Library track is known by: tags when present,
/// otherwise an "Artist - Title" file name.
fn track_artist_title(track: &crate::Track) -> (String, String) {
    let tagged = track
        .preparation
        .extensions
        .get("artist")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !tagged.trim().is_empty() {
        return (tagged, track.title.clone());
    }
    let title = if track.title.trim().is_empty() {
        file_stem(&track.path.to_string_lossy())
    } else {
        track.title.clone()
    };
    match split_label(&strip_numbering(&title)) {
        Some(w) => (w.artist, w.title),
        None => (String::new(), title),
    }
}

fn split_label(label: &str) -> Option<Wanted> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    for sep in [" - ", " – ", " — "] {
        if let Some((artist, title)) = label.split_once(sep) {
            return Some(Wanted {
                artist: artist.trim().into(),
                title: title.trim().into(),
            });
        }
    }
    if let Some((title, artist)) = label.rsplit_once(" by ") {
        return Some(Wanted {
            artist: artist.trim().into(),
            title: title.trim().into(),
        });
    }
    Some(Wanted {
        artist: String::new(),
        title: label.into(),
    })
}

/// Drops "1. ", "01 - ", "12) " style numbering at the start of a line.
fn strip_numbering(line: &str) -> String {
    let trimmed = line.trim_start();
    let digits = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return trimmed.into();
    }
    let rest = &trimmed[digits..];
    for sep in [". ", ") ", " - ", " – ", "- ", " "] {
        if let Some(after) = rest.strip_prefix(sep) {
            return after.trim_start().into();
        }
    }
    trimmed.into()
}

fn has_audio_ext(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    [
        ".mp3", ".flac", ".m4a", ".aac", ".wav", ".ogg", ".opus", ".aiff",
    ]
    .iter()
    .any(|e| lower.ends_with(e))
}

fn file_stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.into(),
        _ => name.into(),
    }
}

/// Lower case, without brackets, "feat." credits, punctuation or a leading
/// "the", so small spelling differences between services still match.
fn norm_title(title: &str) -> String {
    let mut text = String::new();
    let mut depth = 0;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    let lower = text.to_lowercase();
    let cut = [" feat.", " feat ", " ft.", " ft ", " featuring "]
        .iter()
        .filter_map(|m| lower.find(m))
        .min()
        .unwrap_or(lower.len());
    let lower = &lower[..cut];
    let lower = lower.split(" - ").next().unwrap_or(lower);
    words(lower)
}

/// Every artist named in a credit, normalised: "A feat. B & C" gives a, b, c.
fn artists(credit: &str) -> Vec<String> {
    let lower = credit.to_lowercase();
    let mut parts = vec![lower.clone()];
    for sep in [
        ",",
        ";",
        " & ",
        " and ",
        " x ",
        " feat. ",
        " feat ",
        " ft. ",
        " featuring ",
        " with ",
    ] {
        parts = parts
            .iter()
            .flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>())
            .collect();
    }
    let mut names: Vec<String> = std::iter::once(words(&lower))
        .chain(parts.iter().map(|p| words(p)))
        .filter(|n| !n.is_empty())
        .collect();
    names.dedup();
    names
}

fn words(text: &str) -> String {
    let cleaned: String = text
        .replace('&', " and ")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut out: Vec<&str> = cleaned.split_whitespace().collect();
    if out.first() == Some(&"the") && out.len() > 1 {
        out.remove(0);
    }
    out.join(" ")
}

fn csv_columns(header: &str) -> Option<(usize, Option<usize>)> {
    if !header.contains(',') && !header.contains(';') {
        return None;
    }
    let cells: Vec<String> = csv_cells(header)
        .into_iter()
        .map(|c| c.trim().to_lowercase())
        .collect();
    let find = |names: &[&str]| cells.iter().position(|c| names.contains(&c.as_str()));
    let title = find(&[
        "track name",
        "title",
        "track",
        "name",
        "song",
        "song name",
        "track title",
    ])?;
    let artist = find(&[
        "artist name(s)",
        "artist name",
        "artist",
        "artists",
        "artist(s)",
    ]);
    Some((title, artist))
}

/// Splits one CSV row, honouring double-quoted cells. Accepts , or ;.
fn csv_cells(line: &str) -> Vec<String> {
    let sep = if line.contains(',') { ',' } else { ';' };
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => cells.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    cells.push(cell);
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn library(songs: &[(&str, &str, &str)]) -> Library {
        let tracks = songs
            .iter()
            .map(|(path, artist, title)| {
                let mut track = crate::Track {
                    path: PathBuf::from(path),
                    title: (*title).into(),
                    preparation: Default::default(),
                };
                if !artist.is_empty() {
                    track
                        .preparation
                        .extensions
                        .insert("artist".into(), serde_json::json!(artist));
                }
                track
            })
            .collect();
        Library {
            tracks,
            tree: crate::Folder {
                name: String::new(),
                folders: vec![],
                tracks: vec![],
            },
        }
    }

    #[test]
    fn reads_plain_lines_in_common_shapes() {
        let got = parse(
            "1. Daft Punk - One More Time\n02 - Queen – Bohemian Rhapsody\nLevitating by Dua Lipa\n\nJust A Title\n",
        );
        assert_eq!(
            got.iter().map(Wanted::label).collect::<Vec<_>>(),
            [
                "Daft Punk - One More Time",
                "Queen - Bohemian Rhapsody",
                "Dua Lipa - Levitating",
                "Just A Title"
            ]
        );
    }

    #[test]
    fn reads_exportify_style_csv_with_quoted_commas() {
        let csv = "\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"Album Name\"\n\"spotify:1\",\"Hello, Goodbye\",\"The Beatles\",\"Magical\"\n\"spotify:2\",\"Shake It Off\",\"Taylor Swift\",\"1989\"\n";
        let got = parse(csv);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].title, "Hello, Goodbye");
        assert_eq!(got[0].artist, "The Beatles");
    }

    #[test]
    fn reads_m3u_labels_and_file_names() {
        let got = parse(
            "#EXTM3U\n#EXTINF:215,Toto - Africa\nC:\\Music\\x.mp3\nD:/Music/Earth Wind & Fire - September.flac\n",
        );
        assert_eq!(got[0].label(), "Toto - Africa");
        assert_eq!(got[1].label(), "Earth Wind & Fire - September");
    }

    #[test]
    fn matches_despite_feat_credits_brackets_and_the() {
        let lib = library(&[
            ("a.mp3", "The Weeknd", "Blinding Lights"),
            ("b.mp3", "Calvin Harris & Dua Lipa", "One Kiss"),
            ("c.mp3", "", "Toto - Africa"),
            ("d.mp3", "Queen", "Bohemian Rhapsody (Remastered 2011)"),
        ]);
        let wanted = parse(
            "Weeknd - Blinding Lights\nDua Lipa - One Kiss (feat. nobody)\nToto - Africa\nQueen - Bohemian Rhapsody\nSomeone - Missing Song\n",
        );
        let got: Vec<_> = match_library(&lib, &wanted)
            .iter()
            .map(|m| m.track)
            .collect();
        assert_eq!(got, [Some(0), Some(1), Some(2), Some(3), None]);
    }

    #[test]
    fn a_different_artist_with_the_same_title_is_not_a_match() {
        let lib = library(&[("a.mp3", "Adele", "Hello")]);
        let got = match_library(&lib, &parse("Lionel Richie - Hello\nHello\n"));
        assert_eq!(got[0].track, None);
        assert_eq!(got[1].track, Some(0), "title alone matches a single song");
    }
}
