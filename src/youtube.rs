use anyhow::{bail, Context, Result};
use crate::types::Track;
use std::process::Stdio;
use tokio::process::Command;

/// Resolve a Track to a YouTube URL using yt-dlp search.
pub async fn resolve_track(track: &Track) -> Result<String> {
    let query = format!("{} - {}", track.artists, track.name);
    let output = Command::new("yt-dlp")
        .args([
            "--dump-json",
            "--no-playlist",
            "--default-search", "ytsearch",
            &query,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .context("failed to run yt-dlp — is it installed?")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("yt-dlp failed for '{query}': {stderr}");
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout)
        .context("failed to parse yt-dlp JSON output")?;

    let url = json
        .get("webpage_url")
        .or_else(|| json.get("url"))
        .and_then(|v| v.as_str())
        .context("yt-dlp returned no URL")?;

    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_query_format() {
        use crate::types::Track;
        let track = Track {
            name: "Bohemian Rhapsody".into(),
            artists: "Queen".into(),
            album: "A Night at the Opera".into(),
            duration_ms: 354000,
        };
        let query = format!("{} - {}", track.artists, track.name);
        assert_eq!(query, "Queen - Bohemian Rhapsody");
    }

    #[test]
    fn search_query_with_special_chars() {
        use crate::types::Track;
        let track = Track {
            name: "Don't Stop Me Now".into(),
            artists: "Queen".into(),
            album: "Jazz".into(),
            duration_ms: 209000,
        };
        let query = format!("{} - {}", track.artists, track.name);
        assert_eq!(query, "Queen - Don't Stop Me Now");
    }

    #[test]
    fn search_query_multi_artist() {
        use crate::types::Track;
        let track = Track {
            name: "Collab".into(),
            artists: "Alice, Bob".into(),
            album: "".into(),
            duration_ms: 0,
        };
        let query = format!("{} - {}", track.artists, track.name);
        assert_eq!(query, "Alice, Bob - Collab");
    }

    #[test]
    fn search_query_unicode() {
        use crate::types::Track;
        let track = Track {
            name: "日本語".into(),
            artists: "アーティスト".into(),
            album: "".into(),
            duration_ms: 0,
        };
        let query = format!("{} - {}", track.artists, track.name);
        assert_eq!(query, "アーティスト - 日本語");
    }
}
