use anyhow::{Context, Result};
use rand::Rng;
use std::collections::HashMap;
use tokio::sync::mpsc;

use crate::cli::StartTrack;
use crate::mpv::{MpvController, MpvEvent};
use crate::platform;
use crate::protocol::*;
use crate::queue::PlaybackQueue;
use crate::server::{CommandEnvelope, Server};
use crate::spotify;
use crate::youtube;

pub struct PlayerConfig {
    pub url: String,
    pub shuffle: bool,
    pub start_track: StartTrack,
    pub random_start_time: bool,
}

pub async fn run(config: PlayerConfig) -> Result<()> {
    platform::check_dependencies()?;

    eprintln!("Fetching playlist...");
    let tracks = spotify::fetch_playlist(&config.url).await?;
    eprintln!("Found {} tracks", tracks.len());

    if tracks.is_empty() {
        anyhow::bail!("playlist is empty");
    }

    let mut queue = PlaybackQueue::new(tracks);

    if config.shuffle {
        queue.shuffle();
    }

    match config.start_track {
        StartTrack::Random => queue.set_random_position(),
        StartTrack::Index(n) => {
            if n == 0 || n > queue.len() {
                anyhow::bail!("--start-track {n} is out of range (1-{})", queue.len());
            }
            queue.set_position(n - 1);
        }
    }

    let mpv_socket = platform::mpv_socket_path();
    eprintln!("Starting mpv...");
    let (mut mpv, mut mpv_events) = MpvController::spawn(&mpv_socket).await?;

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<CommandEnvelope>(32);
    let server = Server::new(cmd_tx);

    tokio::spawn(async move {
        if let Err(e) = server.run().await {
            eprintln!("server error: {e}");
        }
    });

    let mut resolved: HashMap<usize, String> = HashMap::new();
    let (resolve_tx, mut resolve_rx) = mpsc::channel::<(usize, String)>(8);
    let random_start_time = config.random_start_time;

    // Play the first track, skipping failures
    loop {
        match play_track(&mut mpv, &queue, &mut resolved, random_start_time).await {
            Ok(_) => break,
            Err(e) => {
                eprintln!("warn: skipping track: {e}");
                if !queue.advance() {
                    anyhow::bail!("no playable tracks found in playlist");
                }
            }
        }
    }
    prefetch_next(&queue, &resolved, &resolve_tx);

    loop {
        tokio::select! {
            event = mpv_events.recv() => {
                match event {
                    Some(MpvEvent::EndFile) => {
                        if !queue.advance() {
                            eprintln!("Playlist finished.");
                            break;
                        }
                        if let Err(e) = play_track(&mut mpv, &queue, &mut resolved, random_start_time).await {
                            eprintln!("warn: skipping track: {e}");
                            // Try to advance to next track
                            while queue.advance() {
                                if play_track(&mut mpv, &queue, &mut resolved, random_start_time).await.is_ok() {
                                    break;
                                }
                                eprintln!("warn: skipping track");
                            }
                        }
                        prefetch_next(&queue, &resolved, &resolve_tx);
                    }
                    Some(MpvEvent::Disconnected) | None => {
                        eprintln!("mpv disconnected");
                        break;
                    }
                }
            }
            cmd = cmd_rx.recv() => {
                match cmd {
                    Some((request, resp_tx)) => {
                        let is_stop = matches!(request, Request::Stop);
                        let resp = handle_command(
                            request, &mut mpv, &mut queue, &mut resolved,
                            random_start_time, &resolve_tx,
                        ).await;
                        let _ = resp_tx.send(resp);
                        if is_stop { break; }
                    }
                    None => break,
                }
            }
            resolved_result = resolve_rx.recv() => {
                if let Some((idx, url)) = resolved_result {
                    resolved.insert(idx, url);
                }
            }
        }
    }

    let _ = mpv.kill().await;
    #[cfg(unix)]
    let _ = std::fs::remove_file(platform::socket_path());
    #[cfg(unix)]
    let _ = std::fs::remove_file(platform::mpv_socket_path());

    Ok(())
}

async fn play_track(
    mpv: &mut MpvController,
    queue: &PlaybackQueue,
    resolved: &mut HashMap<usize, String>,
    random_start_time: bool,
) -> Result<()> {
    let track = queue.current().context("no current track")?;
    let idx = queue.current_index();
    eprintln!("Playing: {} - {}", track.name, track.artists);

    let url = if let Some(url) = resolved.remove(&idx) {
        url
    } else {
        youtube::resolve_track(track).await?
    };

    mpv.load_url(&url).await?;

    if random_start_time && track.duration_ms > 30_000 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let max_start_secs = (track.duration_ms - 30_000) as f64 / 1000.0;
        let start = rand::rng().random_range(0.0..=max_start_secs);
        let _ = mpv.seek(start).await;
    }

    Ok(())
}

fn prefetch_next(
    queue: &PlaybackQueue,
    resolved: &HashMap<usize, String>,
    resolve_tx: &mpsc::Sender<(usize, String)>,
) {
    let next_pos = queue.current_index() + 1;
    if next_pos < queue.len() && !resolved.contains_key(&next_pos) {
        let tracks = queue.tracks_in_order();
        if let Some(track) = tracks.get(next_pos) {
            let track = (*track).clone();
            let tx = resolve_tx.clone();
            let pos = next_pos;
            tokio::spawn(async move {
                match youtube::resolve_track(&track).await {
                    Ok(url) => {
                        let _ = tx.send((pos, url)).await;
                    }
                    Err(e) => {
                        eprintln!("warn: failed to prefetch {}: {e}", track.name);
                    }
                }
            });
        }
    }
}

async fn handle_command(
    request: Request,
    mpv: &mut MpvController,
    queue: &mut PlaybackQueue,
    resolved: &mut HashMap<usize, String>,
    random_start_time: bool,
    resolve_tx: &mpsc::Sender<(usize, String)>,
) -> Response {
    match request {
        Request::Pause | Request::Play => {
            match mpv.toggle_pause().await {
                Ok(_) => Response::ok_empty(),
                Err(e) => Response::err(e.to_string()),
            }
        }
        Request::Next => {
            if !queue.advance() {
                return Response::err("already at last track");
            }
            match play_track(mpv, queue, resolved, random_start_time).await {
                Ok(_) => {
                    prefetch_next(queue, resolved, resolve_tx);
                    Response::ok_empty()
                }
                Err(e) => Response::err(e.to_string()),
            }
        }
        Request::Prev => {
            if !queue.go_back() {
                return Response::err("already at first track");
            }
            match play_track(mpv, queue, resolved, random_start_time).await {
                Ok(_) => Response::ok_empty(),
                Err(e) => Response::err(e.to_string()),
            }
        }
        Request::Stop => {
            let _ = mpv.kill().await;
            Response::ok_empty()
        }
        Request::Status => {
            build_status(mpv, queue).await
        }
        Request::Queue => {
            build_queue(queue)
        }
    }
}

async fn build_status(mpv: &mut MpvController, queue: &PlaybackQueue) -> Response {
    let track = match queue.current() {
        Some(t) => t,
        None => return Response::err("no track playing"),
    };

    let position = mpv.get_position().await.unwrap_or(0.0);
    let duration = mpv.get_duration().await.unwrap_or(0.0);
    let paused = mpv.is_paused().await.unwrap_or(false);

    Response::ok(ResponseData::Status(StatusData {
        track: track.name.clone(),
        artist: track.artists.clone(),
        album: track.album.clone(),
        position,
        duration,
        state: if paused { "paused" } else { "playing" }.into(),
        index: queue.current_index(),
        total: queue.len(),
        shuffled: queue.is_shuffled(),
    }))
}

fn build_queue(queue: &PlaybackQueue) -> Response {
    let tracks: Vec<QueueEntry> = queue
        .tracks_in_order()
        .iter()
        .enumerate()
        .map(|(i, t)| QueueEntry {
            index: i,
            name: t.name.clone(),
            artist: t.artists.clone(),
            current: i == queue.current_index(),
        })
        .collect();

    Response::ok(ResponseData::Queue(QueueData {
        current: queue.current_index(),
        total: queue.len(),
        shuffled: queue.is_shuffled(),
        tracks,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Track;

    fn sample_tracks(n: usize) -> Vec<Track> {
        (0..n)
            .map(|i| Track {
                name: format!("Track {i}"),
                artists: format!("Artist {i}"),
                album: format!("Album {i}"),
                duration_ms: 200_000,
            })
            .collect()
    }

    #[test]
    fn build_queue_returns_all_tracks() {
        let queue = PlaybackQueue::new(sample_tracks(3));
        let resp = build_queue(&queue);
        assert!(resp.ok);
        if let Some(ResponseData::Queue(data)) = resp.data {
            assert_eq!(data.total, 3);
            assert_eq!(data.tracks.len(), 3);
            assert_eq!(data.tracks[0].name, "Track 0");
            assert_eq!(data.tracks[1].name, "Track 1");
            assert_eq!(data.tracks[2].name, "Track 2");
        } else {
            panic!("expected Queue data");
        }
    }

    #[test]
    fn build_queue_marks_current_track() {
        let mut queue = PlaybackQueue::new(sample_tracks(3));
        queue.advance(); // position 1
        let resp = build_queue(&queue);
        if let Some(ResponseData::Queue(data)) = resp.data {
            assert!(!data.tracks[0].current);
            assert!(data.tracks[1].current);
            assert!(!data.tracks[2].current);
            assert_eq!(data.current, 1);
        } else {
            panic!("expected Queue data");
        }
    }

    #[test]
    fn build_queue_with_shuffle() {
        let mut queue = PlaybackQueue::new(sample_tracks(5));
        queue.shuffle();
        let resp = build_queue(&queue);
        if let Some(ResponseData::Queue(data)) = resp.data {
            assert!(data.shuffled);
            assert_eq!(data.total, 5);
            assert_eq!(data.tracks.len(), 5);
            // Current should be at position 0 after shuffle
            assert!(data.tracks[0].current);
        } else {
            panic!("expected Queue data");
        }
    }

    #[test]
    fn build_queue_empty() {
        let queue = PlaybackQueue::new(vec![]);
        let resp = build_queue(&queue);
        if let Some(ResponseData::Queue(data)) = resp.data {
            assert_eq!(data.total, 0);
            assert!(data.tracks.is_empty());
        } else {
            panic!("expected Queue data");
        }
    }

    #[test]
    fn build_queue_tracks_have_correct_indices() {
        let queue = PlaybackQueue::new(sample_tracks(3));
        let resp = build_queue(&queue);
        if let Some(ResponseData::Queue(data)) = resp.data {
            assert_eq!(data.tracks[0].index, 0);
            assert_eq!(data.tracks[1].index, 1);
            assert_eq!(data.tracks[2].index, 2);
        } else {
            panic!("expected Queue data");
        }
    }

    #[test]
    fn build_queue_tracks_have_artist_info() {
        let queue = PlaybackQueue::new(sample_tracks(2));
        let resp = build_queue(&queue);
        if let Some(ResponseData::Queue(data)) = resp.data {
            assert_eq!(data.tracks[0].artist, "Artist 0");
            assert_eq!(data.tracks[1].artist, "Artist 1");
        } else {
            panic!("expected Queue data");
        }
    }
}
