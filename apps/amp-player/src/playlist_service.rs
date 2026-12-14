//! Official, metadata-only playlist readers. Never fetches service audio.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Access {
    pub youtube_key: String,
    pub spotify_client: String,
    pub spotify_access: String,
    pub spotify_refresh: String,
    pub spotify_expires: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Youtube(String),
    Spotify(String),
}
pub fn source(link: &str) -> Result<Source, String> {
    let url = url::Url::parse(link.trim()).map_err(|_| "Paste a full playlist link.")?;
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Use a normal service playlist link.".into());
    }
    let id=match url.host_str().unwrap_or("") {
        "youtube.com"|"www.youtube.com"|"music.youtube.com"|"m.youtube.com"|"youtu.be"=>url.query_pairs().find(|(k,_)|k=="list").map(|(_,v)|Source::Youtube(v.into_owned())),
        "open.spotify.com"=>url.path_segments().and_then(|parts|{let p:Vec<_>=parts.collect();p.windows(2).find(|p|p[0]=="playlist").map(|p|Source::Spotify(p[1].into()))}),
        _=>return Err("This service reader supports YouTube, YouTube Music and Spotify playlists. Choose Installed provider for another source.".into()),
    }.ok_or("That link does not identify a playlist.")?;
    let value = match &id {
        Source::Youtube(v) | Source::Spotify(v) => v,
    };
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err("Playlist link contains an invalid ID.".into());
    }
    Ok(id)
}
fn access_path() -> Result<PathBuf, String> {
    Ok(crate::theme::settings_path()
        .ok_or("Settings folder unavailable")?
        .with_file_name("playlist-service-access.bin"))
}
pub fn load_access() -> Result<Access, String> {
    let p = access_path()?;
    let file = match std::fs::File::open(p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Access::default()),
        Err(_) => return Err("Cannot read saved playlist-service access.".into()),
    };
    let mut b = Vec::new();
    file.take(32769)
        .read_to_end(&mut b)
        .map_err(|_| "Cannot read playlist-service access.")?;
    if b.len() > 32768 {
        return Err("Saved playlist-service access is too large.".into());
    }
    let opened = crate::playlist_sync_secret::open(&b)?;
    serde_json::from_slice(&opened)
        .map_err(|_| "Saved playlist-service access is invalid; reconnect the service.".into())
}
pub fn save_access(access: &Access) -> Result<(), String> {
    let data = serde_json::to_vec(access).map_err(|e| e.to_string())?;
    if data.len() > 16384 {
        return Err("Service access exceeds its limit.".into());
    }
    let sealed = crate::playlist_sync_secret::seal(&data)?;
    let path = access_path()?;
    let folder = path.parent().ok_or("Settings folder unavailable")?;
    std::fs::create_dir_all(folder).map_err(|_| "Cannot create playlist-service settings.")?;
    let mut file = tempfile::NamedTempFile::new_in(folder)
        .map_err(|_| "Cannot stage playlist-service access.")?;
    file.write_all(&sealed)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| "Cannot save playlist-service access.")?;
    file.persist(path)
        .map_err(|_| "Cannot publish playlist-service access.")?;
    Ok(())
}
pub struct Http {
    deadline: Instant,
}
impl Http {
    pub fn new() -> Self {
        Self {
            deadline: Instant::now() + Duration::from_secs(120),
        }
    }
    fn agent(&self) -> Result<ureq::Agent, String> {
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .ok_or("Playlist request timed out.")?;
        Ok(ureq::Agent::config_builder()
            .max_redirects(0)
            .timeout_global(Some(left))
            .timeout_connect(Some(left.min(Duration::from_secs(15))))
            .timeout_per_read(Some(left.min(Duration::from_secs(20))))
            .build()
            .into())
    }
    fn failure(e: ureq::Error) -> String {
        match e {ureq::Error::StatusCode(401)=>"Service access expired. Reconnect the account.".into(),ureq::Error::StatusCode(403)=>"The service denied access. Check the API setup and playlist visibility; some service-owned lists are unavailable to new apps.".into(),ureq::Error::StatusCode(404)=>"The service could not find an accessible playlist at that link.".into(),ureq::Error::StatusCode(429)=>"The service rate limit was reached. Wait before trying again.".into(),_=>"Playlist request failed. Check the network and service setup.".into()}
    }
    fn value(mut response: ureq::http::Response<ureq::Body>) -> Result<Value, String> {
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(2 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read service response.")?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("Service response exceeds its size limit.".into());
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| "Service returned invalid playlist details.".into())
    }
    pub fn get(
        &self,
        endpoint: &str,
        query: &[(&str, &str)],
        bearer: Option<&str>,
    ) -> Result<Value, String> {
        let mut url = url::Url::parse(endpoint).map_err(|_| "Invalid service endpoint")?;
        url.query_pairs_mut().extend_pairs(query.iter().copied());
        let agent = self.agent()?;
        let mut request = agent
            .get(url.as_str())
            .header("User-Agent", "AMPVerse-PlaylistImporter");
        if let Some(token) = bearer {
            request = request.header("Authorization", &format!("Bearer {token}"));
        }
        Self::value(request.call().map_err(Self::failure)?)
    }
    pub fn form(&self, endpoint: &str, values: &[(&str, &str)]) -> Result<Value, String> {
        let agent = self.agent()?;
        Self::value(
            agent
                .post(endpoint)
                .send_form(values.iter().copied())
                .map_err(Self::failure)?,
        )
    }
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
pub fn spotify_tokens(access: &mut Access, value: &Value) -> Result<(), String> {
    let token = value["access_token"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 8192)
        .ok_or("Spotify did not return valid account access.")?;
    access.spotify_access = token.into();
    if let Some(refresh) = value["refresh_token"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 8192)
    {
        access.spotify_refresh = refresh.into();
    }
    access.spotify_expires = now() + value["expires_in"].as_u64().unwrap_or(3600).min(86400);
    Ok(())
}
fn clean_youtube(label: &str, channel: &str) -> (String, String) {
    let mut text = label.to_string();
    for marker in [
        "(Official Video)",
        "(Official Audio)",
        "[Official Video]",
        "[Official Audio]",
        "(Official Music Video)",
        "(Lyrics)",
        "[Lyrics]",
    ] {
        text = text.replace(marker, "");
    }
    if let Some((artist, title)) = text.split_once(" - ") {
        (artist.trim().into(), title.trim().into())
    } else {
        (
            channel.strip_suffix(" - Topic").unwrap_or("").trim().into(),
            text.trim().into(),
        )
    }
}
fn youtube_page(value: &Value, out: &mut Vec<Value>) -> Result<(), String> {
    for row in value["items"]
        .as_array()
        .ok_or("YouTube returned no playlist item list.")?
    {
        if out.len() >= 1000 {
            return Err("Playlist exceeds 1000 entries. Split it before importing.".into());
        }
        let snippet = &row["snippet"];
        let label = snippet["title"].as_str().unwrap_or("Unavailable video");
        let video = snippet["resourceId"]["videoId"].as_str().unwrap_or("");
        let (artist, title) = clean_youtube(
            label,
            snippet["videoOwnerChannelTitle"].as_str().unwrap_or(""),
        );
        let available = !video.is_empty()
            && !matches!(
                label,
                "Private video" | "Deleted video" | "Unavailable video"
            );
        out.push(json!({"id":out.len().to_string(),"artist":artist,"title":title,"version":"","url":if available{format!("https://www.youtube.com/watch?v={video}")}else{String::new()},"available":available}));
    }
    Ok(())
}
fn spotify_page(value: &Value, out: &mut Vec<Value>) -> Result<(), String> {
    for row in value["items"]
        .as_array()
        .ok_or("Spotify returned no playlist item list.")?
    {
        if out.len() >= 1000 {
            return Err("Playlist exceeds 1000 entries. Split it before importing.".into());
        }
        // Current API uses item; older account tiers may still use track.
        let track = row
            .get("item")
            .or_else(|| row.get("track"))
            .ok_or("Spotify returned an invalid playlist entry.")?;
        let title = track["name"].as_str().unwrap_or("Unavailable track");
        let artists = track["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(" & ");
        out.push(json!({"id":out.len().to_string(),"artist":artists,"title":title,"version":"","duration":track["duration_ms"].as_f64().map(|n|n/1000.),"isrc":track["external_ids"]["isrc"],"url":track["external_urls"]["spotify"],"available":false}));
    }
    Ok(())
}
pub fn read(link: &str, access: &mut Access) -> Result<Value, String> {
    let http = Http::new();
    let mut items = Vec::new();
    let name;
    match source(link)? {
        Source::Youtube(id) => {
            if access.youtube_key.is_empty() {
                return Err("Add a YouTube Data API key to read public or unlisted playlists. Private lists need a service export or a provider with account access.".into());
            }
            let info = http.get(
                "https://www.googleapis.com/youtube/v3/playlists",
                &[
                    ("part", "snippet"),
                    ("id", &id),
                    ("key", &access.youtube_key),
                ],
                None,
            )?;
            name = info["items"]
                .get(0)
                .and_then(|v| v["snippet"]["title"].as_str())
                .ok_or("YouTube did not return an accessible playlist.")?
                .chars()
                .take(180)
                .collect::<String>();
            let mut token = String::new();
            let mut seen = std::collections::BTreeSet::new();
            loop {
                let value = http.get(
                    "https://www.googleapis.com/youtube/v3/playlistItems",
                    &[
                        ("part", "snippet,contentDetails"),
                        ("playlistId", &id),
                        ("maxResults", "50"),
                        ("pageToken", &token),
                        ("key", &access.youtube_key),
                    ],
                    None,
                )?;
                youtube_page(&value, &mut items)?;
                let next = value["nextPageToken"].as_str().unwrap_or("");
                if next.is_empty() {
                    break;
                }
                if next.len() > 512 || !seen.insert(next.to_owned()) {
                    return Err("YouTube returned inconsistent pagination.".into());
                }
                token = next.into();
            }
        }
        Source::Spotify(id) => {
            if access.spotify_access.is_empty() {
                return Err("Connect your Spotify account before reading this playlist.".into());
            }
            if access.spotify_expires <= now() + 60 {
                if access.spotify_refresh.is_empty() {
                    return Err("Reconnect Spotify to renew playlist access.".into());
                }
                let token = http.form(
                    "https://accounts.spotify.com/api/token",
                    &[
                        ("grant_type", "refresh_token"),
                        ("refresh_token", &access.spotify_refresh),
                        ("client_id", &access.spotify_client),
                    ],
                )?;
                spotify_tokens(access, &token)?;
                save_access(access)?;
            }
            let info = http.get(
                &format!("https://api.spotify.com/v1/playlists/{id}"),
                &[("fields", "name")],
                Some(&access.spotify_access),
            )?;
            name = info["name"]
                .as_str()
                .ok_or("Spotify returned no playlist name.")?
                .chars()
                .take(180)
                .collect();
            let mut offset = 0;
            loop {
                let position = offset.to_string();
                let value = http.get(
                    &format!("https://api.spotify.com/v1/playlists/{id}/items"),
                    &[("limit", "50"), ("offset", &position)],
                    Some(&access.spotify_access),
                )?;
                let before = items.len();
                spotify_page(&value, &mut items)?;
                if value["next"].is_null() {
                    break;
                }
                if items.len() == before {
                    return Err("Spotify returned inconsistent pagination.".into());
                }
                offset = items.len();
            }
        }
    }
    if items.is_empty() {
        return Err("This playlist has no accessible entries.".into());
    }
    let result = json!({"kind":"playlist","source":link,"title":name,"items":items});
    if serde_json::to_vec(&result)
        .map_err(|e| e.to_string())?
        .len()
        > 250_000
    {
        return Err(
            "Playlist details exceed the import size limit. Use a smaller playlist.".into(),
        );
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_links_are_exact_and_do_not_accept_lookalike_hosts() {
        assert_eq!(
            source("https://music.youtube.com/playlist?list=PL123").unwrap(),
            Source::Youtube("PL123".into())
        );
        assert_eq!(
            source("https://open.spotify.com/playlist/abc").unwrap(),
            Source::Spotify("abc".into())
        );
        assert!(source("https://youtube.com.evil.invalid/playlist?list=x").is_err());
    }
    #[test]
    fn page_parsers_keep_order_private_slots_and_repeats_without_audio() {
        let mut out = Vec::new();
        youtube_page(&json!({"items":[{"snippet":{"title":"Artist - Song (Official Video)","resourceId":{"videoId":"a"}}},{"snippet":{"title":"Private video"}},{"snippet":{"title":"Artist - Song (Official Video)","resourceId":{"videoId":"a"}}}]}),&mut out).unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["artist"], "Artist");
        assert_eq!(out[0]["title"], out[2]["title"]);
        assert_eq!(out[1]["available"], false);
        assert_eq!(
            clean_youtube("Song (Clean)", "Uploader"),
            (String::new(), "Song (Clean)".into())
        );
    }
    #[test]
    fn spotify_metadata_is_not_an_audio_download_permission() {
        let mut out = Vec::new();
        spotify_page(&json!({"items":[{"item":{"name":"Song","artists":[{"name":"Artist"}],"external_ids":{"isrc":"XXABC1234567"},"duration_ms":180000}}]}),&mut out).unwrap();
        assert_eq!(out[0]["available"], false);
        assert_eq!(out[0]["duration"], 180.);
    }
}
