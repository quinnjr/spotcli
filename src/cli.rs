use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "spotcli", about = "Play Spotify playlists via YouTube")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Install yt-dlp and mpv
    Setup,
    /// Start playing a Spotify playlist
    Play {
        /// Spotify playlist URL or URI
        url: String,
        /// Shuffle the playlist
        #[arg(long)]
        shuffle: bool,
        /// Start at track N (1-indexed) or "random"
        #[arg(long, default_value = "1")]
        start_track: StartTrack,
        /// Start each track at a random timestamp
        #[arg(long)]
        start_time: bool,
    },
    /// Toggle pause/resume
    Pause,
    /// Skip to next track
    Next,
    /// Go to previous track
    Prev,
    /// Stop playback and exit the player
    Stop,
    /// Show current playback status
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Show the current queue
    Queue {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Debug)]
pub enum StartTrack {
    Index(usize),
    Random,
}

impl std::str::FromStr for StartTrack {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.eq_ignore_ascii_case("random") {
            Ok(Self::Random)
        } else {
            s.parse::<usize>()
                .map(Self::Index)
                .map_err(|_| format!("expected a number or 'random', got '{s}'"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_play_command() {
        let cli = Cli::parse_from([
            "spotcli", "play", "https://open.spotify.com/playlist/abc123",
            "--shuffle", "--start-track", "random", "--start-time",
        ]);
        match cli.command {
            Command::Play { url, shuffle, start_track, start_time } => {
                assert_eq!(url, "https://open.spotify.com/playlist/abc123");
                assert!(shuffle);
                assert!(matches!(start_track, StartTrack::Random));
                assert!(start_time);
            }
            _ => panic!("expected Play command"),
        }
    }

    #[test]
    fn parse_play_defaults() {
        let cli = Cli::parse_from([
            "spotcli", "play", "https://open.spotify.com/playlist/abc123",
        ]);
        match cli.command {
            Command::Play { shuffle, start_track, start_time, .. } => {
                assert!(!shuffle);
                assert!(matches!(start_track, StartTrack::Index(1)));
                assert!(!start_time);
            }
            _ => panic!("expected Play command"),
        }
    }

    #[test]
    fn parse_status_json() {
        let cli = Cli::parse_from(["spotcli", "status", "--json"]);
        match cli.command {
            Command::Status { json } => assert!(json),
            _ => panic!("expected Status command"),
        }
    }

    #[test]
    fn parse_control_commands() {
        for cmd in ["pause", "next", "prev", "stop", "setup"] {
            let cli = Cli::parse_from(["spotcli", cmd]);
            match (cmd, &cli.command) {
                ("pause", Command::Pause) => {}
                ("next", Command::Next) => {}
                ("prev", Command::Prev) => {}
                ("stop", Command::Stop) => {}
                ("setup", Command::Setup) => {}
                _ => panic!("mismatch for {cmd}"),
            }
        }
    }

    #[test]
    fn start_track_from_str() {
        assert!(matches!("5".parse::<StartTrack>(), Ok(StartTrack::Index(5))));
        assert!(matches!("random".parse::<StartTrack>(), Ok(StartTrack::Random)));
        assert!(matches!("Random".parse::<StartTrack>(), Ok(StartTrack::Random)));
        assert!("abc".parse::<StartTrack>().is_err());
    }

    #[test]
    fn start_track_index_zero() {
        // 0 is a valid parse (validation happens elsewhere)
        assert!(matches!("0".parse::<StartTrack>(), Ok(StartTrack::Index(0))));
    }

    #[test]
    fn start_track_large_number() {
        assert!(matches!("999".parse::<StartTrack>(), Ok(StartTrack::Index(999))));
    }

    #[test]
    fn start_track_negative_fails() {
        assert!("-1".parse::<StartTrack>().is_err());
    }

    #[test]
    fn start_track_random_case_insensitive() {
        assert!(matches!("RANDOM".parse::<StartTrack>(), Ok(StartTrack::Random)));
        assert!(matches!("rAnDoM".parse::<StartTrack>(), Ok(StartTrack::Random)));
    }

    #[test]
    fn start_track_empty_fails() {
        assert!("".parse::<StartTrack>().is_err());
    }

    #[test]
    fn parse_queue_json() {
        let cli = Cli::parse_from(["spotcli", "queue", "--json"]);
        match cli.command {
            Command::Queue { json } => assert!(json),
            _ => panic!("expected Queue command"),
        }
    }

    #[test]
    fn parse_queue_no_json() {
        let cli = Cli::parse_from(["spotcli", "queue"]);
        match cli.command {
            Command::Queue { json } => assert!(!json),
            _ => panic!("expected Queue command"),
        }
    }

    #[test]
    fn parse_play_start_track_number() {
        let cli = Cli::parse_from(["spotcli", "play", "url", "--start-track", "5"]);
        match cli.command {
            Command::Play { start_track, .. } => {
                assert!(matches!(start_track, StartTrack::Index(5)));
            }
            _ => panic!("expected Play"),
        }
    }

    #[test]
    fn parse_status_no_json() {
        let cli = Cli::parse_from(["spotcli", "status"]);
        match cli.command {
            Command::Status { json } => assert!(!json),
            _ => panic!("expected Status"),
        }
    }
}
