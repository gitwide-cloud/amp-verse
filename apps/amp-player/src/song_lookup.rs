//! Request-driven song information. Cached separately from audio and preparation.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
const MAX: u64 = lrc::MAX_BYTES as u64;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Query {
    pub identity: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lyrics {
    #[serde(default)]
    pub edited: bool,
    pub id: Option<u64>,
    pub artist: String,
    pub title: String,
    pub duration: f64,
    #[serde(rename = "plainLyrics")]
    pub plain: Option<String>,
    #[serde(rename = "syncedLyrics")]
    pub synced: Option<String>,
    #[serde(default)]
    pub instrumental: bool,
}
#[path = "song_lookup/lrc.rs"]
mod lrc;
pub use lrc::{Line, checked_lines, lines};
pub fn active_line(lines: &[Line], seconds: f64) -> Option<usize> {
    if !seconds.is_finite() {
        return None;
    }
    lines
        .partition_point(|line| line.seconds <= seconds)
        .checked_sub(1)
}
#[derive(Clone, Debug)]
pub struct Evidence {
    pub word: String,
    pub byte_start: usize,
    pub line_seconds: Option<f64>,
}
/// Exact token matches are explicit-content evidence only. No matches never proves Clean.
pub fn evidence(lyrics: &Lyrics) -> Vec<Evidence> {
    let synced = lyrics.synced.as_deref().map(lines).unwrap_or_default();
    let inputs: Vec<_> = if synced.is_empty() {
        vec![(
            None,
            lyrics
                .plain
                .as_deref()
                .filter(|text| text.len() <= lrc::MAX_BYTES)
                .unwrap_or("")
                .to_owned(),
        )]
    } else {
        synced
            .into_iter()
            .map(|l| (Some(l.seconds), l.text))
            .collect()
    };
    let mut result = Vec::new();
    let mut offset = 0;
    for (time, text) in inputs {
        let mut start = None;
        for (i, c) in text
            .char_indices()
            .chain(std::iter::once((text.len(), ' ')))
        {
            if c.is_alphabetic() {
                start.get_or_insert(i);
            } else if let Some(begin) = start.take() {
                let word = &text[begin..i];
                if [
                    "fuck",
                    "fucking",
                    "fucker",
                    "motherfucker",
                    "shit",
                    "bullshit",
                    "bitch",
                    "cunt",
                ]
                .contains(&word.to_lowercase().as_str())
                {
                    result.push(Evidence {
                        word: word.into(),
                        byte_start: offset + begin,
                        line_seconds: time,
                    });
                }
            }
        }
        offset += text.len() + 1;
    }
    result
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Hit {
    pub id: u64,
    pub title: String,
    pub artist: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Details {
    pub id: u64,
    pub url: String,
    pub fields: BTreeMap<String, Value>,
}
fn directory() -> Result<PathBuf, String> {
    Ok(crate::theme::settings_path()
        .ok_or("Settings folder unavailable")?
        .parent()
        .ok_or("Settings folder unavailable")?
        .join("song-lookups"))
}
fn cache_path(query: &Query, kind: &str) -> Result<PathBuf, String> {
    let bytes = serde_json::to_vec(query).map_err(|e| e.to_string())?;
    Ok(directory()?.join(format!("{:x}-{kind}.json", Sha256::digest(bytes))))
}
#[derive(Serialize, Deserialize)]
struct Cached<T> {
    query: Query,
    result: T,
}
fn cached<T: serde::de::DeserializeOwned>(query: &Query, kind: &str) -> Result<Option<T>, String> {
    if query.identity.is_empty() {
        return Ok(None);
    }
    let path = cache_path(query, kind)?;
    cached_at(&path, query)
}
fn cached_at<T: serde::de::DeserializeOwned>(
    path: &std::path::Path,
    query: &Query,
) -> Result<Option<T>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = crate::addon_root::bounded_read(path, MAX)?;
    let record: Cached<T> = serde_json::from_slice(&bytes)
        .map_err(|_| "Saved lookup is damaged; use Refresh to replace it")?;
    if record.query != *query {
        return Err("Saved lookup belongs to another recording".into());
    }
    Ok(Some(record.result))
}
fn save<T: Serialize>(query: &Query, kind: &str, result: &T) -> Result<(), String> {
    if query.identity.is_empty() {
        return Ok(());
    }
    let bytes = serde_json::to_vec(&Cached {
        query: query.clone(),
        result,
    })
    .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        return Err("Lookup exceeds cache limit".into());
    }
    crate::addon_root::atomic_write(&cache_path(query, kind)?, &bytes)
}
fn request(url: &str, token: Option<&str>) -> Result<Value, String> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().map_err(|_| "Lookup rate limiter unavailable")?;
        if let Some(at) = *last {
            let delay = Duration::from_secs(1).saturating_sub(at.elapsed());
            std::thread::sleep(delay);
        }
        *last = Some(Instant::now());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(25)))
        .build()
        .into();
    let mut request = agent
        .get(url)
        .header("User-Agent", crate::media_lookup::USER_AGENT);
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let mut response = request.call().map_err(|e| match e {
        ureq::Error::StatusCode(401 | 403) => {
            "Provider refused access. Check the API token or access permissions.".to_owned()
        }
        ureq::Error::StatusCode(404) => {
            "No matching lyrics or song details were found for this recording.".into()
        }
        ureq::Error::StatusCode(429) => {
            "Provider rate limit reached. Try again later; cached results remain available.".into()
        }
        _ => {
            "Song lookup failed. Check the network and try again; cached results were kept.".into()
        }
    })?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read song lookup response")?;
    if bytes.len() as u64 > MAX {
        return Err("Provider response exceeds lookup limit".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "Provider returned an invalid song response".into())
}
fn normalized(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn parse_lyrics(query: &Query, value: Value) -> Result<Lyrics, String> {
    let lyrics = Lyrics {
        edited: false,
        id: value["id"].as_u64(),
        artist: value["artistName"].as_str().unwrap_or("").into(),
        title: value["trackName"].as_str().unwrap_or("").into(),
        duration: value["duration"]
            .as_f64()
            .ok_or("Lyrics response has no recording duration")?,
        plain: value["plainLyrics"].as_str().map(str::to_owned),
        synced: value["syncedLyrics"].as_str().map(str::to_owned),
        instrumental: value["instrumental"].as_bool().unwrap_or(false),
    };
    if normalized(&lyrics.artist) != normalized(&query.artist)
        || normalized(&lyrics.title) != normalized(&query.title)
        || !lyrics.duration.is_finite()
        || query
            .duration
            .is_some_and(|d| (lyrics.duration - d).abs() > 2.)
    {
        return Err("Lyrics describe a different recording/version. No lyrics were adopted; check title, artist and duration.".into());
    }
    Ok(lyrics)
}
pub fn lyrics(query: &Query, refresh: bool) -> Result<Lyrics, String> {
    resolve_lyrics(
        refresh,
        |kind| cached(query, kind),
        || fetch_lyrics(query),
        |result| save(query, "lyrics", result),
    )
}
fn resolve_lyrics(
    refresh: bool,
    mut cache: impl FnMut(&str) -> Result<Option<Lyrics>, String>,
    mut fetch: impl FnMut() -> Result<Lyrics, String>,
    mut store: impl FnMut(&Lyrics) -> Result<(), String>,
) -> Result<Lyrics, String> {
    if let Some(edited) = cache("lyrics-manual")? {
        return Ok(edited);
    }
    if !refresh && let Some(lyrics) = cache("lyrics")? {
        return Ok(lyrics);
    }
    let result = fetch()?;
    validate_lyrics(&result)?;
    store(&result)?;
    Ok(cache("lyrics-manual")?.unwrap_or(result))
}
fn fetch_lyrics(query: &Query) -> Result<Lyrics, String> {
    if query.artist.trim().is_empty() || query.title.trim().is_empty() {
        return Err("Artist and title are required for lyrics lookup".into());
    }
    let mut url = url::Url::parse("https://lrclib.net/api/get").map_err(|e| e.to_string())?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("artist_name", &query.artist)
            .append_pair("track_name", &query.title);
        if !query.album.is_empty() {
            q.append_pair("album_name", &query.album);
        }
        if let Some(d) = query
            .duration
            .filter(|d| d.is_finite() && (1. ..=3600.).contains(d))
        {
            q.append_pair("duration", &d.to_string());
        }
    }
    parse_lyrics(query, request(url.as_str(), None)?)
}
fn validate_lyrics(lyrics: &Lyrics) -> Result<(), String> {
    if lyrics
        .plain
        .as_ref()
        .is_some_and(|text| text.len() > lrc::MAX_BYTES)
    {
        return Err("Lyrics are too large. Keep them under 1 MiB.".into());
    }
    if let Some(synced) = &lyrics.synced {
        checked_lines(synced)?;
    }
    Ok(())
}
pub fn save_lyrics(query: &Query, lyrics: &Lyrics) -> Result<(), String> {
    if query.identity.is_empty() {
        return Err("Analyze this recording before saving durable lyric edits".into());
    }
    validate_lyrics(lyrics)?;
    let mut edited = lyrics.clone();
    edited.edited = true;
    save(query, "lyrics-manual", &edited)
}
pub fn clear_lyrics_edit(query: &Query) -> Result<(), String> {
    if query.identity.is_empty() {
        return Ok(());
    }
    match std::fs::remove_file(cache_path(query, "lyrics-manual")?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
pub fn queue_proposals(
    query: &Query,
    details: &Details,
    old: &BTreeMap<String, String>,
) -> Result<(), String> {
    if query.identity.is_empty() {
        return Err("Analyze this recording before attaching durable metadata proposals".into());
    }
    let path = directory()?.join("review-inbox").join(format!(
        "genius-{}-{:x}.json",
        details.id,
        Sha256::digest(serde_json::to_vec(query).map_err(|e| e.to_string())?)
    ));
    let proposal = serde_json::json!({"schema":1,"recording":query,"source":"Genius official API","source_url":details.url,"confidence":"unreviewed provider result","old":old,"proposed":details.fields,"approved":false});
    crate::addon_root::atomic_write(
        &path,
        &serde_json::to_vec_pretty(&proposal).map_err(|e| e.to_string())?,
    )
}
pub fn save_token(token: &str) -> Result<(), String> {
    if token.len() > 4096 || token.chars().any(char::is_whitespace) {
        return Err("Enter a single API token, without spaces".into());
    }
    let bytes = crate::playlist_sync_secret::seal(token.as_bytes())?;
    crate::playlist_sync::save(&directory()?.join("genius-token.json"), &bytes)
}
fn token() -> Result<String, String> {
    let path = directory()?.join("genius-token.json");
    let bytes = crate::addon_root::bounded_read(&path, 16384)
        .map_err(|_| "Set the optional Genius API token in Genius settings first")?;
    let protected: Vec<u8> =
        serde_json::from_slice(&bytes).map_err(|_| "Saved Genius token is unreadable")?;
    String::from_utf8(crate::playlist_sync_secret::open(&protected)?)
        .map_err(|_| "Saved Genius token is unreadable".into())
}
pub fn search(query: &Query, refresh: bool) -> Result<Vec<Hit>, String> {
    if !refresh && let Some(results) = cached(query, "genius-search")? {
        return Ok(results);
    }
    let token = token()?;
    let mut url = url::Url::parse("https://api.genius.com/search").map_err(|e| e.to_string())?;
    url.query_pairs_mut()
        .append_pair("q", &format!("{} {}", query.artist, query.title));
    let response = request(url.as_str(), Some(&token))?;
    let hits = response["response"]["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|hit| {
            let r = &hit["result"];
            Some(Hit {
                id: r["id"].as_u64()?,
                title: r["title"].as_str()?.into(),
                artist: r["primary_artist"]["name"].as_str()?.into(),
            })
        })
        .take(20)
        .collect::<Vec<_>>();
    save(query, "genius-search", &hits)?;
    Ok(hits)
}
pub fn details(query: &Query, id: u64, refresh: bool) -> Result<Details, String> {
    let kind = format!("genius-{id}");
    if !refresh && let Some(result) = cached(query, &kind)? {
        return Ok(result);
    }
    let token = token()?;
    let response = request(&format!("https://api.genius.com/songs/{id}"), Some(&token))?;
    let result = parse_details(id, response)?;
    save(query, &kind, &result)?;
    Ok(result)
}
fn parse_details(id: u64, response: Value) -> Result<Details, String> {
    let song = &response["response"]["song"];
    if song["id"].as_u64() != Some(id) {
        return Err("Genius returned another song; no details were adopted".into());
    }
    let fields = [
        "title",
        "release_date",
        "album",
        "primary_artist",
        "featured_artists",
        "producer_artists",
        "writer_artists",
        "song_relationships",
    ]
    .into_iter()
    .filter_map(|key| {
        song.get(key)
            .filter(|v| !v.is_null())
            .map(|v| (key.into(), v.clone()))
    })
    .collect();
    let result = Details {
        id,
        url: format!("https://genius.com/songs/{id}"),
        fields,
    };
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn query() -> Query {
        Query {
            identity: "fixture".into(),
            artist: "Artist".into(),
            title: "Song".into(),
            album: String::new(),
            duration: Some(10.),
        }
    }
    #[test]
    fn rejected_timed_text_never_reaches_the_cache_writer() {
        let oversized = Lyrics {
            edited: false,
            id: None,
            artist: "Artist".into(),
            title: "Song".into(),
            duration: 10.,
            plain: None,
            synced: Some(format!("{}{}", "[00:01]".repeat(300), "x".repeat(5000))),
            instrumental: false,
        };
        let stored = std::cell::Cell::new(false);
        let result = resolve_lyrics(
            true,
            |_| Ok(None),
            || Ok(oversized.clone()),
            |_| {
                stored.set(true);
                Ok(())
            },
        );
        assert!(result.unwrap_err().contains("repeat too much"));
        assert!(!stored.get());
        assert!(validate_lyrics(&oversized).is_err());
    }
    #[test]
    fn unidentified_replacements_never_reuse_a_path_cache() {
        let mut q = query();
        q.identity.clear();
        assert!(cached::<Lyrics>(&q, "lyrics").unwrap().is_none());
    }
    #[test]
    fn manual_edits_saved_during_a_refresh_win() {
        let provider=parse_lyrics(&query(),serde_json::json!({"artistName":"Artist","trackName":"Song","duration":10,"plainLyrics":"provider"})).unwrap();
        let manual = std::cell::RefCell::new(None::<Lyrics>);
        let stored = std::cell::RefCell::new(None::<Lyrics>);
        let got = resolve_lyrics(
            true,
            |kind| {
                Ok(if kind == "lyrics-manual" {
                    manual.borrow().clone()
                } else {
                    None
                })
            },
            || {
                let mut edit = provider.clone();
                edit.edited = true;
                edit.plain = Some("my reviewed edit".into());
                *manual.borrow_mut() = Some(edit);
                Ok(provider.clone())
            },
            |data| {
                *stored.borrow_mut() = Some(data.clone());
                Ok(())
            },
        )
        .unwrap();
        assert!(got.edited);
        assert_eq!(got.plain.as_deref(), Some("my reviewed edit"));
        assert_eq!(
            stored.borrow().as_ref().unwrap().plain.as_deref(),
            Some("provider")
        );
        assert!(manual.borrow().as_ref().unwrap().edited);
    }
    #[test]
    fn offline_cache_stays_bound_to_the_recording() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lyrics.json");
        let q = query();
        let lyrics=parse_lyrics(&q,serde_json::json!({"id":1,"artistName":"Artist","trackName":"Song","duration":10,"syncedLyrics":"[00:01]Test line"})).unwrap();
        std::fs::write(
            &path,
            serde_json::to_vec(&Cached {
                query: q.clone(),
                result: lyrics,
            })
            .unwrap(),
        )
        .unwrap();
        let loaded: Lyrics = cached_at(&path, &q).unwrap().unwrap();
        assert_eq!(lines(loaded.synced.as_deref().unwrap())[0].seconds, 1.);
        let mut wrong = q;
        wrong.identity = "other audio".into();
        assert!(cached_at::<Lyrics>(&path, &wrong).is_err());
    }
    #[test]
    fn genius_details_are_only_proposals_and_reject_another_song() {
        let response = serde_json::json!({"response":{"song":{"id":42,"title":"Song","album":{"name":"Album"},"writer_artists":[{"name":"Writer"}],"lyrics":"must not be collected"}}});
        let details = parse_details(42, response.clone()).unwrap();
        assert!(details.fields.contains_key("album"));
        assert!(!details.fields.contains_key("lyrics"));
        assert!(parse_details(43, response).is_err());
    }
    #[test]
    #[ignore = "Live provider smoke test; no cache or owner data writes"]
    fn live_lrclib_exact_recording() {
        let query = Query {
            identity: "provider-smoke".into(),
            artist: "Borislav Slavov".into(),
            title: "I Want to Live".into(),
            album: String::new(),
            duration: Some(233.),
        };
        let value=request("https://lrclib.net/api/get?artist_name=Borislav%20Slavov&track_name=I%20Want%20to%20Live&duration=233",None).unwrap();
        let got = parse_lyrics(&query, value).unwrap();
        assert!(!lines(got.synced.as_deref().unwrap_or("")).is_empty());
    }
    #[test]
    fn lrc_preserves_line_timing_and_does_not_invent_word_times() {
        let got = lines("[offset:100]\n[00:01.00][00:03.00]Hello\n[00:02.50]World\n[00:99]Invalid");
        assert_eq!(got.len(), 3);
        assert_eq!(active_line(&got, 0.5), None);
        assert_eq!(active_line(&got, 2.7), Some(1));
        assert!((got[2].seconds - 3.1).abs() < 0.001);
    }
    #[test]
    fn profanity_is_evidence_not_a_clean_rewrite() {
        let l = Lyrics {
            edited: false,
            id: None,
            artist: String::new(),
            title: String::new(),
            duration: 10.,
            plain: Some("The shitake is fine".into()),
            synced: Some("[00:02]Oh shit".into()),
            instrumental: false,
        };
        let e = evidence(&l);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].byte_start, 3);
        assert_eq!(e[0].line_seconds, Some(2.));
        let mut clean = l;
        clean.synced = None;
        assert!(evidence(&clean).is_empty());
    }
    #[test]
    fn rejects_other_versions_instead_of_guessing() {
        let q = Query {
            identity: "fixture".into(),
            artist: "Artist".into(),
            title: "Song (Remix)".into(),
            album: String::new(),
            duration: Some(100.),
        };
        let v = serde_json::json!({"artistName":"Artist","trackName":"Song","duration":100,"plainLyrics":"wrong"});
        assert!(parse_lyrics(&q, v).is_err());
    }
}
