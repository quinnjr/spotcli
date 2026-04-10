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
}
