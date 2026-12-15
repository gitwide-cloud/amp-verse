//! Read-only playlist membership for editors, separate from playable queues.
use super::*;

const MAX_TRACKS: usize = 20_000;
const MAX_BYTES: usize = 16 * 1024 * 1024;

#[derive(Deserialize)]
pub(super) struct Request {
    library_id: String,
    playlist_id: String,
}

pub(super) async fn read(
    State(cast): State<Arc<Cast>>,
    headers: HeaderMap,
    axum::extract::Query(request): axum::extract::Query<Request>,
) -> Response {
    if !readable(&cast, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if cast.library_id.as_deref() != Some(request.library_id.as_str()) {
        return error(
            StatusCode::CONFLICT,
            "Selected library changed; reopen the playlist",
        );
    }
    let source = cast.clone();
    let device = devices::verified(&headers).map(str::to_owned);
    let result = tokio::task::spawn_blocking(move || -> Result<Value, (StatusCode, String)> {
        super::super::playlist_sync::verify_library(&source).map_err(|_| {
            (
                StatusCode::CONFLICT,
                "Selected library changed; reopen the playlist".into(),
            )
        })?;
        let list = sharing::contents_source(&source, &request.playlist_id, device.as_deref())
            .map_err(|_| {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Playlist details are unavailable; saved edits were kept".into(),
                )
            })?
            .ok_or((
                StatusCode::NOT_FOUND,
                "This playlist is no longer saved".into(),
            ))?;
        contents(&source, &request.playlist_id, &list)
            .map_err(|message| (StatusCode::PAYLOAD_TOO_LARGE, message))
    })
    .await;
    match result {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err((status, message))) => error(status, &message),
        Err(_) => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Playlist details are unavailable; saved edits were kept",
        ),
    }
}

fn contents(cast: &Cast, id: &str, list: &Value) -> Result<Value, String> {
    let smart = list["kind"] == "smart";
    let rules = if smart {
        Some(
            serde_json::from_value::<amp_core::show::SmartPlaylist>(list["rules"].clone())
                .map_err(|error| error.to_string())?,
        )
    } else {
        None
    };
    let mut candidates = rules.clone();
    if let Some(rules) = &mut candidates {
        rules.excluded.clear();
    }
    let selected: Vec<(usize, bool)> = if let Some(candidates) = &candidates {
        cast.tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| amp_core::show::eligible(candidates, track))
            .map(|(index, track)| {
                (
                    index,
                    rules
                        .as_ref()
                        .is_some_and(|rules| amp_core::show::eligible(rules, track)),
                )
            })
            .take(MAX_TRACKS + 1)
            .collect()
    } else {
        list["tracks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(|index| (index as usize, true))
            .take(MAX_TRACKS + 1)
            .collect()
    };
    if selected.len() > MAX_TRACKS {
        return Err("This song list exceeds the phone playlist limit".into());
    }
    let mut rows = Vec::with_capacity(selected.len());
    let mut bytes = 4096usize;
    for (index, included) in selected {
        let track = cast
            .tracks
            .get(index)
            .ok_or("Playlist changed; reopen its song list")?;
        let tags = sharing::basic_tags(track);
        let duration = track
            .preparation
            .analysis
            .as_ref()
            .map(|analysis| analysis.duration)
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.);
        let reference = json!({"library_id":cast.library_id,"track_key":amp_core::show::song_id(track),
            "relative_path":portable_path(&track.path)});
        let row = json!({"reference":reference,"title":track.title,"artist":tags.get("artist"),
            "duration":duration,"included":included});
        bytes = bytes
            .checked_add(
                serde_json::to_vec(&row)
                    .map_err(|error| error.to_string())?
                    .len()
                    + 1,
            )
            .ok_or("Playlist details exceed the phone limit")?;
        if bytes > MAX_BYTES {
            return Err("Playlist details exceed the phone limit".into());
        }
        rows.push(row);
    }
    Ok(
        json!({"contents_version":1,"selection_mode":"playlist_contents","server_id":cast.server_id,
        "library_id":cast.library_id,"playlist_id":id,"kind":if smart {"smart"} else {"normal"},
        "unavailable":list["unavailable"].as_u64().unwrap_or(0),"tracks":rows}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    fn fixture(root: &std::path::Path) -> Arc<Cast> {
        let mut library = amp_core::scan(root).unwrap();
        for (name, genre) in [("A", "EDM"), ("B", "EDM"), ("Other", "Jazz")] {
            let mut preparation = amp_core::Preparation::default();
            preparation.extensions.insert("genre".into(), json!(genre));
            preparation
                .extensions
                .insert("artist".into(), json!("Fixture artist"));
            library.tracks.push(amp_core::Track {
                path: format!("{name}.mp3").into(),
                title: name.into(),
                preparation,
            });
        }
        Cast::new(root.into(), library, Some("fixture-only".into()))
    }
    fn rules(cast: &Cast) -> amp_core::show::SmartPlaylist {
        serde_json::from_value(json!({"id":"fixture","name":"EDM","style":"steady",
            "companion_available":true,"genres":["EDM"],
            "excluded":[amp_core::show::song_id(&cast.tracks[1])]}))
        .unwrap()
    }
    #[test]
    fn smart_contents_keeps_excluded_matches_without_admitting_other_genres() {
        let root = tempfile::tempdir().unwrap();
        let cast = fixture(root.path());
        let profile = rules(&cast);
        let selected = json!({"kind":"smart","rules":profile});
        let before = selected.clone();
        let value = contents(&cast, "smart_fixture", &selected).unwrap();
        assert_eq!(value["selection_mode"], "playlist_contents");
        let rows = value["tracks"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["included"], true);
        assert_eq!(rows[1]["included"], false);
        assert_eq!(rows[1]["title"], "B");
        assert_eq!(rows[1]["artist"], "Fixture artist");
        assert_eq!(selected, before);
    }
    #[test]
    fn normal_contents_retains_order_and_deliberate_repeated_entries() {
        let root = tempfile::tempdir().unwrap();
        let cast = fixture(root.path());
        let value = contents(
            &cast,
            "normal_fixture",
            &json!({"kind":"playlist","tracks":[1,0,1],"unavailable":1}),
        )
        .unwrap();
        let rows = value["tracks"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["title"], "B");
        assert_eq!(rows[1]["title"], "A");
        assert_eq!(rows[2]["title"], "B");
        assert_eq!(value["unavailable"], 1);
    }
    #[test]
    fn oversized_membership_is_rejected_before_building_response_rows() {
        let root = tempfile::tempdir().unwrap();
        let seed = fixture(root.path());
        let mut library = amp_core::scan(root.path()).unwrap();
        library.tracks = vec![seed.tracks[0].clone(); MAX_TRACKS + 1];
        let cast = Cast::new(root.path().into(), library, None);
        let profile = rules(&seed);
        assert!(
            contents(
                &cast,
                "smart_fixture",
                &json!({"kind":"smart","rules":profile})
            )
            .unwrap_err()
            .contains("limit")
        );
    }
    #[tokio::test]
    async fn contents_read_does_not_change_saved_rules_or_start_audio() {
        let root = tempfile::tempdir().unwrap();
        let cast = fixture(root.path());
        let settings = amp_core::show::Settings {
            playlists: vec![rules(&cast)],
            ..Default::default()
        };
        settings.save(root.path()).unwrap();
        let before = amp_core::show::Settings::load(root.path()).unwrap();
        let library = cast.library_id.clone().unwrap();
        let app = router(cast.clone());
        let response = app
            .clone()
            .oneshot(
                Request::get(format!(
                    "/api/player/playlist/contents?library_id={library}&playlist_id=smart_fixture"
                ))
                .body(Body::empty())
                .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let data: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), MAX_BYTES).await.unwrap())
                .unwrap();
        assert_eq!(data["tracks"].as_array().unwrap().len(), 2);
        assert!(!cast.station.lock().await.running);
        assert!(cast.selection.lock().unwrap().is_none());
        assert_eq!(
            serde_json::to_value(amp_core::show::Settings::load(root.path()).unwrap()).unwrap(),
            serde_json::to_value(before).unwrap()
        );
        let response = app
            .oneshot(
                Request::get(format!(
                    "/api/player/playlist?library_id={library}&playlist_id=smart_fixture"
                ))
                .body(Body::empty())
                .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let data: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), MAX_BYTES).await.unwrap())
                .unwrap();
        assert_eq!(
            data["tracks"].as_array().unwrap().len(),
            1,
            "playback still excludes the unchecked song"
        );
    }
}
