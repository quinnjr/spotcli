use anyhow::{Context, Result};
use crate::platform;
use crate::protocol::{Request, Response, ResponseData, StatusData, QueueData};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub async fn send_command(request: &Request) -> Result<Response> {
    let socket_path = platform::socket_path();

    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(&socket_path)
        .await
        .context("no player running — start one with `spotcli play <url>`")?;

    #[cfg(windows)]
    let stream = tokio::net::windows::named_pipe::ClientOptions::new()
        .open(&socket_path)
        .context("no player running — start one with `spotcli play <url>`")?;

    #[cfg(unix)]
    let (read_half, mut write_half) = stream.into_split();

    #[cfg(windows)]
    let (read_half, mut write_half) = tokio::io::split(stream);

    let mut req_line = serde_json::to_string(request)?;
    req_line.push('\n');
    write_half.write_all(req_line.as_bytes()).await?;
    write_half.flush().await?;

    let mut reader = BufReader::new(read_half);
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).await?;

    let response: Response = serde_json::from_str(resp_line.trim())?;
    Ok(response)
}

pub fn format_status(data: &StatusData) -> String {
    let pos_min = data.position as u64 / 60;
    let pos_sec = data.position as u64 % 60;
    let dur_min = data.duration as u64 / 60;
    let dur_sec = data.duration as u64 % 60;
    let shuffle_note = if data.shuffled { " (shuffled)" } else { "" };

    format!(
        "Track:    {} - {}\n\
         Album:    {}\n\
         Position: {}:{:02} / {}:{:02}\n\
         State:    {}\n\
         Queue:    {} of {}{}",
        data.track, data.artist, data.album,
        pos_min, pos_sec, dur_min, dur_sec,
        data.state,
        data.index + 1, data.total, shuffle_note,
    )
}

pub fn format_queue(data: &QueueData) -> String {
    let mut lines = Vec::new();
    let shuffle_note = if data.shuffled { " (shuffled)" } else { "" };
    lines.push(format!("Queue: {} tracks{}\n", data.total, shuffle_note));
    for entry in &data.tracks {
        let marker = if entry.current { ">" } else { " " };
        lines.push(format!(
            " {} {:>3}. {} - {}",
            marker,
            entry.index + 1,
            entry.name,
            entry.artist,
        ));
    }
    lines.join("\n")
}

pub fn print_response(response: &Response, json: bool) {
    if json {
        println!("{}", serde_json::to_string_pretty(response).unwrap());
        return;
    }

    if !response.ok {
        eprintln!("error: {}", response.error.as_deref().unwrap_or("unknown"));
        std::process::exit(1);
    }

    match &response.data {
        Some(ResponseData::Status(s)) => println!("{}", format_status(s)),
        Some(ResponseData::Queue(q)) => println!("{}", format_queue(q)),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::QueueEntry;

    #[test]
    fn format_status_output() {
        let data = StatusData {
            track: "Bohemian Rhapsody".into(),
            artist: "Queen".into(),
            album: "A Night at the Opera".into(),
            position: 154.0,
            duration: 355.0,
            state: "playing".into(),
            index: 2,
            total: 15,
            shuffled: true,
        };
        let output = format_status(&data);
        assert!(output.contains("Bohemian Rhapsody - Queen"));
        assert!(output.contains("2:34 / 5:55"));
        assert!(output.contains("playing"));
        assert!(output.contains("3 of 15 (shuffled)"));
    }

    #[test]
    fn format_status_no_shuffle() {
        let data = StatusData {
            track: "Test".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            position: 0.0,
            duration: 60.0,
            state: "paused".into(),
            index: 0,
            total: 5,
            shuffled: false,
        };
        let output = format_status(&data);
        assert!(output.contains("1 of 5"));
        assert!(!output.contains("shuffled"));
    }

    #[test]
    fn format_queue_output() {
        let data = QueueData {
            current: 1,
            total: 3,
            shuffled: false,
            tracks: vec![
                QueueEntry { index: 0, name: "A".into(), artist: "X".into(), current: false },
                QueueEntry { index: 1, name: "B".into(), artist: "Y".into(), current: true },
                QueueEntry { index: 2, name: "C".into(), artist: "Z".into(), current: false },
            ],
        };
        let output = format_queue(&data);
        assert!(output.contains("> "));
        assert!(output.contains("B - Y"));
    }

    #[test]
    fn format_status_zero_duration() {
        let data = StatusData {
            track: "Intro".into(),
            artist: "DJ".into(),
            album: "Mix".into(),
            position: 0.0,
            duration: 0.0,
            state: "playing".into(),
            index: 0,
            total: 1,
            shuffled: false,
        };
        let output = format_status(&data);
        assert!(output.contains("0:00 / 0:00"));
        assert!(output.contains("1 of 1"));
    }

    #[test]
    fn format_status_long_track() {
        let data = StatusData {
            track: "Long Song".into(),
            artist: "Band".into(),
            album: "Album".into(),
            position: 3661.0, // 61 minutes, 1 second
            duration: 7200.0, // 2 hours
            state: "playing".into(),
            index: 0,
            total: 1,
            shuffled: false,
        };
        let output = format_status(&data);
        assert!(output.contains("61:01 / 120:00"));
    }

    #[test]
    fn format_queue_empty_tracks() {
        let data = QueueData {
            current: 0,
            total: 0,
            shuffled: false,
            tracks: vec![],
        };
        let output = format_queue(&data);
        assert!(output.contains("0 tracks"));
    }

    #[test]
    fn format_queue_shuffled() {
        let data = QueueData {
            current: 0,
            total: 1,
            shuffled: true,
            tracks: vec![
                QueueEntry { index: 0, name: "Only".into(), artist: "One".into(), current: true },
            ],
        };
        let output = format_queue(&data);
        assert!(output.contains("(shuffled)"));
        assert!(output.contains(">"));
    }

    #[test]
    fn format_queue_non_current_tracks_have_space_marker() {
        let data = QueueData {
            current: 0,
            total: 2,
            shuffled: false,
            tracks: vec![
                QueueEntry { index: 0, name: "A".into(), artist: "X".into(), current: false },
                QueueEntry { index: 1, name: "B".into(), artist: "Y".into(), current: false },
            ],
        };
        let output = format_queue(&data);
        // No ">" marker for non-current tracks
        assert!(!output.contains(">"));
    }

    #[test]
    fn format_status_all_fields_present() {
        let data = StatusData {
            track: "T".into(),
            artist: "A".into(),
            album: "L".into(),
            position: 30.0,
            duration: 60.0,
            state: "paused".into(),
            index: 4,
            total: 20,
            shuffled: false,
        };
        let output = format_status(&data);
        assert!(output.contains("Track:"));
        assert!(output.contains("Album:"));
        assert!(output.contains("Position:"));
        assert!(output.contains("State:"));
        assert!(output.contains("Queue:"));
    }

    #[test]
    fn format_queue_track_numbering_is_one_indexed() {
        let data = QueueData {
            current: 0,
            total: 1,
            shuffled: false,
            tracks: vec![
                QueueEntry { index: 0, name: "First".into(), artist: "A".into(), current: true },
            ],
        };
        let output = format_queue(&data);
        assert!(output.contains("  1.")); // 1-indexed
    }
}
