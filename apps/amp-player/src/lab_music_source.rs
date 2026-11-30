//! Explicit provider selection for the Lab download engine. No generic extractor fallback.
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Provider {
    YouTube,
    Suno,
    SoundCloud,
    Bandcamp,
}
impl Provider {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube",
            Self::Suno => "Suno",
            Self::SoundCloud => "SoundCloud",
            Self::Bandcamp => "Bandcamp",
        }
    }
    pub(super) fn extractor(self) -> &'static str {
        match self {
            Self::YouTube => "Youtube",
            Self::SoundCloud => "Soundcloud",
            Self::Bandcamp => "Bandcamp",
            Self::Suno => "",
        }
    }
}
pub(super) fn provider(input: &str) -> Result<Provider, String> {
    let u = url::Url::parse(input.trim()).map_err(|_| "Paste a complete music link.")?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return Err("Use a secure music link without a username or custom port.".into());
    }
    let host = u.host_str().unwrap_or("");
    if super::suno::recognizes(input) {
        return Ok(Provider::Suno);
    }
    match host {
        "youtu.be" | "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => Ok(Provider::YouTube),
        "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com" => Ok(Provider::SoundCloud),
        "pandora.com" | "www.pandora.com" => Err("Pandora offline music stays in Pandora. It cannot be imported as an MP3 into AMP Verse.".into()),
        _ if host.ends_with(".bandcamp.com") && host.split('.').count() == 3 && !host.starts_with("www.") => Ok(Provider::Bandcamp),
        _ => Err("This source is not supported. Use a YouTube, Suno, SoundCloud or Bandcamp song link, or open a downloaded audio file.".into()),
    }
}
pub(super) fn normalize(input: &str) -> Result<String, String> {
    let source = provider(input)?;
    match source {
        Provider::YouTube => super::video_url(input),
        Provider::Suno => super::suno::canonical_url(input),
        Provider::SoundCloud | Provider::Bandcamp => {
            let u = url::Url::parse(input.trim()).map_err(|_| "Invalid music link.")?;
            let path = u.path().trim_end_matches('/');
            let parts: Vec<_> = path.trim_start_matches('/').split('/').collect();
            if parts.len() != 2
                || parts.iter().any(|p| {
                    p.is_empty()
                        || !p
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                })
            {
                return Err("Choose one song, not a profile, album or playlist.".into());
            }
            if source == Provider::Bandcamp && parts[0] != "track"
                || source == Provider::SoundCloud
                    && ["discover", "charts", "search", "you", "sets", "stations"]
                        .contains(&parts[0])
            {
                return Err("Choose one song, not a profile, album or playlist.".into());
            }
            let host = if source == Provider::SoundCloud {
                "soundcloud.com"
            } else {
                u.host_str().unwrap_or("")
            };
            Ok(format!("https://{host}{path}"))
        }
    }
}
pub(super) fn validate_info(input: &str, info: &Value) -> Result<(), String> {
    let source = provider(input)?;
    if info.get("entries").is_some()
        || info["is_live"] == true
        || info["has_drm"] == true
        || matches!(
            info["live_status"].as_str(),
            Some("is_live" | "is_upcoming")
        )
    {
        return Err("Choose one completed, downloadable song; playlists, live broadcasts and protected audio are not imported.".into());
    }
    let duration = info["duration"]
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0. && *n <= 14400.);
    if duration.is_none() {
        return Err("Choose audio up to four hours long with a known duration.".into());
    }
    let identity_matches = if source == Provider::YouTube {
        info["id"]
            .as_str()
            .is_some_and(|id| input.ends_with(&format!("v={id}")))
    } else {
        info["webpage_url"]
            .as_str()
            .and_then(|s| normalize(s).ok())
            .as_deref()
            == Some(input)
    };
    if !identity_matches {
        return Err("The source returned a different song. No audio was imported.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_provider_contract() {
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../../crates/amp-core/tests/fixtures/music-import-sources.json"
        ))
        .unwrap();
        for case in fixtures.as_array().unwrap() {
            let input = case["input"].as_str().unwrap();
            match case["url"].as_str() {
                Some(expected) => {
                    assert_eq!(normalize(input).unwrap(), expected, "{input}");
                    assert_eq!(
                        provider(input).unwrap().label(),
                        case["provider"].as_str().unwrap()
                    );
                }
                None => assert!(normalize(input).is_err(), "{input}"),
            }
        }
    }
    #[test]
    fn metadata_cannot_switch_song_or_expand_a_collection() {
        let url = "https://artist.bandcamp.com/track/example";
        let mut info = serde_json::json!({"id":"123", "webpage_url":url,"duration":180});
        assert!(validate_info(url, &info).is_ok());
        info["webpage_url"] = Value::String("https://artist.bandcamp.com/track/another".into());
        assert!(validate_info(url, &info).is_err());
        info["webpage_url"] = Value::String(url.into());
        info["entries"] = serde_json::json!([]);
        assert!(validate_info(url, &info).is_err());
        info.as_object_mut().unwrap().remove("entries");
        info["has_drm"] = Value::Bool(true);
        assert!(validate_info(url, &info).is_err());
    }
}
