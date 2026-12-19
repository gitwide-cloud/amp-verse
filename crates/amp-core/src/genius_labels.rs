//! Genius labels: naming imported songs from public music data (MusicBrainz).
//! Genius is AMP Verse's own engine; it does not use the Genius.com service.
//! Pure parts only: building the search, choosing a match and filling in
//! missing labels. Fetching is done by the server.
//!
//! Your own edits always win: a label is only filled when the song has none,
//! or when it was filled by this labeller before. Audio files are never
//! rewritten.

use crate::{Preparation, import_organize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub recording: String,
    pub release: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub date: String,
    pub score: u64,
    pub length: Option<f64>,
    /// Album, Single, EP… from the release group.
    pub release_type: String,
    /// Compilation, soundtrack, live or DJ-mix releases: last choice for an album name.
    #[serde(default)]
    pub secondary: bool,
}

fn quoted(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "\"\\".contains(c) { ' ' } else { c })
        .collect();
    format!("\"{}\"", cleaned.trim())
}

/// A MusicBrainz recording search for this song, or None without a title.
pub fn query(artist: &str, title: &str) -> Option<String> {
    let (title, _) = import_organize::clean_title(title);
    if title.trim().is_empty() {
        return None;
    }
    let mut q = format!("recording:{}", quoted(&title));
    let artist = artist.split([';', ',']).next().unwrap_or("").trim();
    if !artist.is_empty() {
        q.push_str(&format!(" AND artist:{}", quoted(artist)));
    }
    Some(q)
}

fn is_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
}

pub fn parse(value: &serde_json::Value) -> Vec<Candidate> {
    let text = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut out = Vec::new();
    for r in value["recordings"]
        .as_array()
        .into_iter()
        .flatten()
        .take(20)
    {
        if !is_id(r["id"].as_str().unwrap_or("")) {
            continue;
        }
        let artist: String = r["artist-credit"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| {
                format!(
                    "{}{}",
                    a["name"]
                        .as_str()
                        .or(a["artist"]["name"].as_str())
                        .unwrap_or(""),
                    a["joinphrase"].as_str().unwrap_or("")
                )
            })
            .collect();
        for release in r["releases"].as_array().into_iter().flatten().take(5) {
            let id = text(release, "id");
            if !is_id(&id) {
                continue;
            }
            out.push(Candidate {
                recording: text(r, "id"),
                release: id,
                title: text(r, "title"),
                artist: artist.clone(),
                album: text(release, "title"),
                date: text(release, "date"),
                score: r["score"].as_u64().unwrap_or(0),
                length: r["length"].as_f64().map(|n| n / 1000.),
                release_type: release["release-group"]["primary-type"]
                    .as_str()
                    .unwrap_or("")
                    .to_string(),
                secondary: release["release-group"]["secondary-types"]
                    .as_array()
                    .is_some_and(|t| !t.is_empty()),
            });
        }
    }
    out
}

fn normalized(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// The match to trust, if any: a confident score, the same title, the same
/// first artist when we know one, and a length within a few seconds. Among
/// those, the earliest original album or single beats compilations.
pub fn choose<'a>(
    artist: &str,
    title: &str,
    duration: Option<f64>,
    candidates: &'a [Candidate],
) -> Option<&'a Candidate> {
    let (title, _) = import_organize::clean_title(title);
    let want_title = normalized(&title);
    let want_artist = normalized(artist.split([';', ',', '&']).next().unwrap_or(""));
    candidates
        .iter()
        .filter(|c| c.score >= 90)
        .filter(|c| normalized(&import_organize::clean_title(&c.title).0) == want_title)
        .filter(|c| want_artist.is_empty() || normalized(&c.artist).starts_with(&want_artist))
        .filter(|c| match (duration, c.length) {
            (Some(a), Some(b)) => (a - b).abs() <= 4.,
            (Some(_), None) => false,
            _ => true,
        })
        .min_by_key(|c| {
            let kind = match c.release_type.as_str() {
                _ if c.secondary => 3,
                "Album" => 0,
                "Single" | "EP" => 1,
                _ => 2,
            };
            let year = c
                .date
                .get(..4)
                .and_then(|y| y.parse::<u32>().ok())
                .unwrap_or(9999);
            (kind, year)
        })
}

fn empty(v: Option<&serde_json::Value>) -> bool {
    match v {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::String(s)) => s.trim().is_empty(),
        Some(serde_json::Value::Array(a)) => a.iter().all(|v| empty(Some(v))),
        _ => false,
    }
}

/// Fills labels the song is missing (or that this labeller filled before)
/// and records what was used. Returns the keys it filled.
pub fn apply(p: &mut Preparation, found: Option<&Candidate>, genres: &[String]) -> Vec<String> {
    let mine: Vec<String> = p
        .extensions
        .get("genius_labels")
        .and_then(|v| v["filled"].as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut filled = Vec::new();
    if let Some(m) = found {
        let year = m.date.get(..4).and_then(|y| y.parse::<u32>().ok());
        let values = [
            ("title", serde_json::json!(m.title)),
            ("artist", serde_json::json!(m.artist)),
            ("album", serde_json::json!(m.album)),
            (
                "year",
                year.map_or(serde_json::Value::Null, |y| serde_json::json!(y)),
            ),
            (
                "genres",
                if genres.is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::json!(genres)
                },
            ),
        ];
        for (key, value) in values {
            if empty(Some(&value)) {
                continue;
            }
            if empty(p.extensions.get(key)) || mine.iter().any(|k| k == key) {
                p.extensions.insert(key.into(), value);
                filled.push(key.to_string());
            }
        }
    }
    p.extensions.insert(
        "genius_labels".into(),
        serde_json::json!({
            "engine": "Genius",
            "source": "MusicBrainz",
            "recording": found.map(|m| m.recording.clone()),
            "release": found.map(|m| m.release.clone()),
            "score": found.map(|m| m.score),
            "filled": filled,
        }),
    );
    filled
}

/// Already looked at by the labeller (match or not).
pub fn checked(p: &Preparation) -> bool {
    p.extensions.contains_key("genius_labels")
}

pub fn parse_genres(value: &serde_json::Value) -> Vec<String> {
    let mut genres: Vec<(u64, String)> = value["genres"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some((
                v["count"].as_u64().unwrap_or(0),
                v["name"].as_str()?.trim().to_string(),
            ))
        })
        .filter(|(_, s)| !s.is_empty())
        .collect();
    genres.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    genres.into_iter().take(5).map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response() -> serde_json::Value {
        let id = |n: u8| format!("{:08x}-0000-0000-0000-{:012x}", n, n);
        serde_json::json!({"recordings":[
            {"id":id(1),"score":100,"title":"One More Time","length":320000,
             "artist-credit":[{"name":"Daft Punk"}],
             "releases":[
                {"id":id(2),"title":"Now That's Hits 2001","date":"2001-05-01","release-group":{"primary-type":"Album","secondary-types":["Compilation"]}},
                {"id":id(3),"title":"Discovery","date":"2001-03-12","release-group":{"primary-type":"Album"}},
                {"id":id(4),"title":"One More Time","date":"2000-11-13","release-group":{"primary-type":"Single"}}
             ]},
            {"id":id(5),"score":95,"title":"One More Time (Live)","length":400000,
             "artist-credit":[{"name":"Daft Punk"}],
             "releases":[{"id":id(6),"title":"Alive 2007","date":"2007-11-19","release-group":{"primary-type":"Album"}}]},
            {"id":id(7),"score":60,"title":"One More Time","length":320000,
             "artist-credit":[{"name":"Someone Else"}],"releases":[{"id":id(8),"title":"Cover","date":"2010"}]}
        ]})
    }

    #[test]
    fn query_uses_the_clean_title_and_first_artist() {
        assert_eq!(
            query("Daft Punk; Romanthony", "One More Time (Official Audio)").unwrap(),
            "recording:\"One More Time\" AND artist:\"Daft Punk\""
        );
        assert_eq!(query("A", "  "), None);
        assert_eq!(query("", "Say \"Hi\"").unwrap(), "recording:\"Say  Hi\"");
    }

    #[test]
    fn chooses_the_same_recording_on_its_album() {
        let all = parse(&response());
        assert_eq!(all.len(), 5);
        let pick = choose(
            "Daft Punk",
            "One More Time (Official Audio)",
            Some(321.),
            &all,
        )
        .unwrap();
        assert_eq!(
            pick.album, "Discovery",
            "album before single; the live take and covers are out"
        );
        assert!(
            choose("Daft Punk", "One More Time", Some(200.), &all).is_none(),
            "wrong length"
        );
        assert!(
            choose("Justice", "One More Time", Some(320.), &all).is_none(),
            "wrong artist"
        );
    }

    #[test]
    fn apply_fills_only_missing_labels_and_remembers_its_own() {
        let all = parse(&response());
        let pick = choose("Daft Punk", "One More Time", Some(320.), &all);
        let mut p = Preparation::default();
        p.extensions
            .insert("album".into(), serde_json::json!("My Mix CD"));
        let filled = apply(&mut p, pick, &["house".into(), "french house".into()]);
        assert_eq!(filled, ["title", "artist", "year", "genres"]);
        assert_eq!(
            p.extensions["album"], "My Mix CD",
            "the owner's album stays"
        );
        assert_eq!(p.extensions["year"], 2001);
        assert!(checked(&p));
        // A later run may update what it filled itself, never the owner's.
        p.extensions
            .insert("title".into(), serde_json::json!("One More Time"));
        let again = apply(&mut p, pick, &[]);
        assert!(again.contains(&"title".to_string()));
        assert!(!again.contains(&"album".to_string()));
        // No match is remembered so the song isn't searched again.
        let mut none = Preparation::default();
        assert!(apply(&mut none, None, &[]).is_empty());
        assert!(checked(&none));
    }
}
