//! Repeat identity is separate from stable, path-based library IDs.
use crate::{Preparation, Track};

fn normalized(value: &str) -> String {
    let mut plain = String::new();
    let mut bracket = String::new();
    let mut inside = false;
    for c in value.to_lowercase().chars() {
        match c {
            '(' | '[' if !inside => {
                inside = true;
                bracket.clear();
            }
            ')' | ']' if inside => {
                if !bracket
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|s| matches!(s, "mix" | "remix" | "edit"))
                {
                    plain.push_str(&bracket);
                }
                plain.push(' ');
                inside = false;
            }
            _ if inside => bracket.push(c),
            _ => plain.push(c),
        }
    }
    if inside {
        plain.push_str(&bracket);
    }
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .take_while(|s| !matches!(*s, "feat" | "ft" | "featuring"))
        .collect::<Vec<_>>()
        .join(" ")
}
fn tag<'a>(p: &'a Preparation, manual: &str, embedded: &str) -> Option<&'a str> {
    p.extensions
        .get(manual)
        .or_else(|| p.extensions.get("embedded_tags")?.get(embedded))?
        .as_str()
}
fn hash<'a>(p: &'a Preparation, key: &str) -> Option<&'a str> {
    p.extensions
        .get(key)?
        .as_str()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn metadata(p: &Preparation, title: Option<&str>) -> Option<(String, String)> {
    let artist = normalized(tag(p, "artist", "TrackArtist")?);
    let title = normalized(tag(p, "title", "TrackTitle").or(title)?);
    if artist.is_empty()
        || title.is_empty()
        || matches!(artist.as_str(), "unknown" | "unknown artist")
    {
        None
    } else {
        Some((artist, title))
    }
}
pub fn same_preparation(a: &Preparation, b: &Preparation) -> bool {
    same(a, None, b, None)
}
fn same(a: &Preparation, at: Option<&str>, b: &Preparation, bt: Option<&str>) -> bool {
    let a = preparation_keys(a, at);
    preparation_keys(b, bt).iter().any(|key| a.contains(key))
}
pub fn matches_preparation(track: &Track, p: &Preparation) -> bool {
    same(&track.preparation, Some(&track.title), p, None)
}
pub fn same_song(a: &Track, b: &Track) -> bool {
    a.path == b.path
        || same(
            &a.preparation,
            Some(&a.title),
            &b.preparation,
            Some(&b.title),
        )
}
/// A song has several aliases: matching any one excludes the same recording or edit.
pub fn keys(track: &Track) -> Vec<String> {
    let mut keys = preparation_keys(&track.preparation, Some(&track.title));
    keys.push(format!(
        "path:{}",
        track.path.to_string_lossy().replace('\\', "/")
    ));
    keys
}
pub fn preparation_keys(p: &Preparation, title: Option<&str>) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(hash) = hash(p, "audio_sha256") {
        keys.push(format!("audio:{}", hash.to_ascii_lowercase()));
    }
    if let Some(hash) = &p.source_sha256
        && hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        keys.push(format!("file:{}", hash.to_ascii_lowercase()));
    }
    if let Some((artist, title)) = metadata(p, title) {
        keys.push(format!("name:{artist}\0{title}"));
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_keep_meaningful_parentheses_and_ignore_mix_and_feature_credits() {
        assert_eq!(normalized("Song (Extended Mix) feat. Guest"), "song");
        assert_eq!(normalized("Song (Part Two)"), "song part two");
        assert_eq!(normalized("ARTIST ft. Guest"), "artist");
    }
    #[test]
    fn empty_preparation_does_not_make_unrelated_songs_equal() {
        assert!(!same_preparation(
            &Preparation::default(),
            &Preparation::default()
        ));
    }
}
