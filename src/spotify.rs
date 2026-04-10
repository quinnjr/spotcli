use anyhow::{bail, Context, Result};
use crate::types::Track;

pub fn parse_playlist_id(input: &str) -> Result<String> {
    if let Some(id) = input.strip_prefix("spotify:playlist:") {
        return validate_id(id);
    }
    let url = input.split('?').next().unwrap_or(input);
    let id = url
        .strip_prefix("https://open.spotify.com/playlist/")
        .or_else(|| url.strip_prefix("http://open.spotify.com/playlist/"))
        .context("not a valid Spotify playlist URL or URI")?;
    validate_id(id)
}

fn validate_id(id: &str) -> Result<String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        bail!("invalid playlist ID: '{id}'");
    }
    Ok(id.to_string())
}

fn extract_next_data(html: &str) -> Option<&str> {
    let marker = r#"<script id="__NEXT_DATA__" type="application/json">"#;
    let start = html.find(marker)? + marker.len();
    let end = html[start..].find("</script>")? + start;
    Some(&html[start..end])
}

fn try_parse_track(value: &serde_json::Value) -> Option<Track> {
    let obj = value.as_object()?;

    // Strategy 1: {name, artists: [{name}], album: {name}, duration_ms}
    if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
        if let Some(artists_arr) = obj.get("artists").and_then(|v| v.as_array()) {
            let artists: Vec<&str> = artists_arr
                .iter()
                .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                .collect();
            if !artists.is_empty() {
                let album = obj
                    .get("album")
                    .and_then(|a| a.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string();
                let duration_ms = obj
                    .get("duration_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                return Some(Track {
                    name: name.to_string(),
                    artists: artists.join(", "),
                    album,
                    duration_ms,
                });
            }
        }
    }

    // Strategy 2: {title, subtitle, duration} (Spotify embed format)
    if let Some(title) = obj.get("title").and_then(|v| v.as_str()) {
        if let Some(subtitle) = obj.get("subtitle").and_then(|v| v.as_str()) {
            let duration_ms = obj
                .get("duration")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            return Some(Track {
                name: title.to_string(),
                artists: subtitle.to_string(),
                album: String::new(),
                duration_ms,
            });
        }
    }

    None
}

fn find_tracks_recursive(value: &serde_json::Value) -> Option<Vec<Track>> {
    match value {
        serde_json::Value::Array(arr) if !arr.is_empty() => {
            let tracks: Vec<Track> = arr.iter().filter_map(|v| {
                try_parse_track(v)
                    .or_else(|| v.get("track").and_then(try_parse_track))
            }).collect();
            if tracks.len() >= arr.len() / 2 && !tracks.is_empty() {
                return Some(tracks);
            }
            for item in arr {
                if let Some(tracks) = find_tracks_recursive(item) {
                    return Some(tracks);
                }
            }
            None
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                if let Some(tracks) = find_tracks_recursive(v) {
                    return Some(tracks);
                }
            }
            None
        }
        _ => None,
    }
}

pub fn extract_tracks_from_html(html: &str) -> Result<Vec<Track>> {
    let json_str = extract_next_data(html)
        .context("could not find __NEXT_DATA__ in page — Spotify may have changed their page structure")?;
    let json: serde_json::Value = serde_json::from_str(json_str)
        .context("failed to parse __NEXT_DATA__ JSON")?;
    find_tracks_recursive(&json)
        .filter(|t| !t.is_empty())
        .context("no tracks found in playlist data — the playlist may be empty or private")
}

pub async fn fetch_playlist(url: &str) -> Result<Vec<Track>> {
    let playlist_id = parse_playlist_id(url)?;
    let page_url = format!("https://open.spotify.com/playlist/{playlist_id}");

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0")
        .build()?;

    let resp = client.get(&page_url).send().await?;

    if !resp.status().is_success() {
        bail!(
            "Spotify returned HTTP {} — the playlist may not exist or may be private",
            resp.status()
        );
    }

    let html = resp.text().await?;
    extract_tracks_from_html(&html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_https_url() {
        let id = parse_playlist_id(
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"
        ).unwrap();
        assert_eq!(id, "37i9dQZF1DXcBWIGoYBM5M");
    }

    #[test]
    fn parse_url_with_query() {
        let id = parse_playlist_id(
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc123"
        ).unwrap();
        assert_eq!(id, "37i9dQZF1DXcBWIGoYBM5M");
    }

    #[test]
    fn parse_spotify_uri() {
        let id = parse_playlist_id("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M").unwrap();
        assert_eq!(id, "37i9dQZF1DXcBWIGoYBM5M");
    }

    #[test]
    fn reject_invalid_url() {
        assert!(parse_playlist_id("https://example.com/foo").is_err());
    }

    #[test]
    fn reject_empty_id() {
        assert!(parse_playlist_id("https://open.spotify.com/playlist/").is_err());
    }

    #[test]
    fn extract_next_data_from_html() {
        let html = r#"
            <html><head>
            <script id="__NEXT_DATA__" type="application/json">{"foo":"bar"}</script>
            </head></html>
        "#;
        let data = extract_next_data(html).unwrap();
        assert_eq!(data, r#"{"foo":"bar"}"#);
    }

    #[test]
    fn extract_next_data_missing() {
        assert!(extract_next_data("<html><body>no data</body></html>").is_none());
    }

    #[test]
    fn parse_tracks_standard_format() {
        let json = serde_json::json!({
            "props": {
                "pageProps": {
                    "state": {
                        "data": {
                            "entity": {
                                "trackList": [
                                    {
                                        "track": {
                                            "name": "Bohemian Rhapsody",
                                            "artists": [{"name": "Queen"}],
                                            "album": {"name": "A Night at the Opera"},
                                            "duration_ms": 354000
                                        }
                                    },
                                    {
                                        "track": {
                                            "name": "Stairway to Heaven",
                                            "artists": [{"name": "Led Zeppelin"}],
                                            "album": {"name": "Led Zeppelin IV"},
                                            "duration_ms": 482000
                                        }
                                    }
                                ]
                            }
                        }
                    }
                }
            }
        });
        let tracks = find_tracks_recursive(&json).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].name, "Bohemian Rhapsody");
        assert_eq!(tracks[0].artists, "Queen");
        assert_eq!(tracks[1].name, "Stairway to Heaven");
    }

    #[test]
    fn parse_tracks_embed_format() {
        let json = serde_json::json!({
            "data": {
                "items": [
                    {"title": "Track A", "subtitle": "Artist A", "duration": 200000},
                    {"title": "Track B", "subtitle": "Artist B", "duration": 300000}
                ]
            }
        });
        let tracks = find_tracks_recursive(&json).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].name, "Track A");
        assert_eq!(tracks[0].artists, "Artist A");
    }

    #[test]
    fn extract_tracks_full_html() {
        let html = format!(
            r#"<html><head>
            <script id="__NEXT_DATA__" type="application/json">{}</script>
            </head></html>"#,
            serde_json::json!({
                "props": {"pageProps": {"data": {"tracks": [
                    {"name": "Song", "artists": [{"name": "Band"}], "album": {"name": "LP"}, "duration_ms": 180000}
                ]}}}
            })
        );
        let tracks = extract_tracks_from_html(&html).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "Song");
    }
}
