use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub name: String,
    pub artists: String,
    pub album: String,
    pub duration_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_roundtrip() {
        let track = Track {
            name: "Bohemian Rhapsody".into(),
            artists: "Queen".into(),
            album: "A Night at the Opera".into(),
            duration_ms: 354000,
        };
        let json = serde_json::to_string(&track).unwrap();
        let back: Track = serde_json::from_str(&json).unwrap();
        assert_eq!(track, back);
    }

    #[test]
    fn track_clone() {
        let track = Track {
            name: "Test".into(),
            artists: "Artist".into(),
            album: "Album".into(),
            duration_ms: 100,
        };
        let cloned = track.clone();
        assert_eq!(track, cloned);
    }

    #[test]
    fn track_debug_format() {
        let track = Track {
            name: "Test".into(),
            artists: "Artist".into(),
            album: "Album".into(),
            duration_ms: 100,
        };
        let debug = format!("{:?}", track);
        assert!(debug.contains("Test"));
        assert!(debug.contains("Artist"));
    }

    #[test]
    fn track_empty_fields() {
        let track = Track {
            name: String::new(),
            artists: String::new(),
            album: String::new(),
            duration_ms: 0,
        };
        let json = serde_json::to_string(&track).unwrap();
        let back: Track = serde_json::from_str(&json).unwrap();
        assert_eq!(back.name, "");
        assert_eq!(back.duration_ms, 0);
    }

    #[test]
    fn track_unicode_fields() {
        let track = Track {
            name: "日本語の曲".into(),
            artists: "アーティスト".into(),
            album: "アルバム".into(),
            duration_ms: 300000,
        };
        let json = serde_json::to_string(&track).unwrap();
        let back: Track = serde_json::from_str(&json).unwrap();
        assert_eq!(track, back);
    }

    #[test]
    fn track_special_chars_in_json() {
        let track = Track {
            name: r#"She said "hello""#.into(),
            artists: "O'Brien & Co.".into(),
            album: "Back\\slash".into(),
            duration_ms: 180000,
        };
        let json = serde_json::to_string(&track).unwrap();
        let back: Track = serde_json::from_str(&json).unwrap();
        assert_eq!(track, back);
    }
}
