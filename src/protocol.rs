use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    Play,
    Pause,
    Next,
    Prev,
    Stop,
    Status,
    Queue,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<ResponseData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ResponseData {
    Status(StatusData),
    Queue(QueueData),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatusData {
    pub track: String,
    pub artist: String,
    pub album: String,
    pub position: f64,
    pub duration: f64,
    pub state: String,
    pub index: usize,
    pub total: usize,
    pub shuffled: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct QueueData {
    pub current: usize,
    pub total: usize,
    pub shuffled: bool,
    pub tracks: Vec<QueueEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct QueueEntry {
    pub index: usize,
    pub name: String,
    pub artist: String,
    pub current: bool,
}

impl Response {
    pub fn ok(data: ResponseData) -> Self {
        Self { ok: true, data: Some(data), error: None }
    }

    pub fn ok_empty() -> Self {
        Self { ok: true, data: None, error: None }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self { ok: false, data: None, error: Some(msg.into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_roundtrip() {
        let req = Request::Next;
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(json, r#"{"command":"next"}"#);
        let back: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Request::Next);
    }

    #[test]
    fn response_ok_serializes() {
        let resp = Response::ok_empty();
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains(r#""ok":true"#));
        assert!(!json.contains("error"));
    }

    #[test]
    fn response_err_serializes() {
        let resp = Response::err("not running");
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains(r#""ok":false"#));
        assert!(json.contains("not running"));
    }

    #[test]
    fn all_request_variants_roundtrip() {
        let variants = [
            (Request::Play, "play"),
            (Request::Pause, "pause"),
            (Request::Next, "next"),
            (Request::Prev, "prev"),
            (Request::Stop, "stop"),
            (Request::Status, "status"),
            (Request::Queue, "queue"),
        ];
        for (req, expected_cmd) in variants {
            let json = serde_json::to_string(&req).unwrap();
            assert!(json.contains(expected_cmd), "missing {expected_cmd} in {json}");
            let back: Request = serde_json::from_str(&json).unwrap();
            assert_eq!(back, req);
        }
    }

    #[test]
    fn response_with_status_data_roundtrip() {
        let resp = Response::ok(ResponseData::Status(StatusData {
            track: "Song".into(),
            artist: "Band".into(),
            album: "LP".into(),
            position: 90.5,
            duration: 200.0,
            state: "playing".into(),
            index: 3,
            total: 10,
            shuffled: false,
        }));
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("Song"));
        assert!(json.contains("Band"));
        assert!(json.contains("90.5"));
        let back: Response = serde_json::from_str(&json).unwrap();
        assert!(back.ok);
        assert!(back.data.is_some());
    }

    #[test]
    fn response_with_queue_data_roundtrip() {
        let resp = Response::ok(ResponseData::Queue(QueueData {
            current: 0,
            total: 2,
            shuffled: true,
            tracks: vec![
                QueueEntry { index: 0, name: "A".into(), artist: "X".into(), current: true },
                QueueEntry { index: 1, name: "B".into(), artist: "Y".into(), current: false },
            ],
        }));
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("shuffled"));
        assert!(json.contains(r#""current":true"#));
        let back: Response = serde_json::from_str(&json).unwrap();
        assert!(back.ok);
    }

    #[test]
    fn response_ok_empty_has_no_data() {
        let resp = Response::ok_empty();
        assert!(resp.ok);
        assert!(resp.data.is_none());
        assert!(resp.error.is_none());
    }

    #[test]
    fn response_err_has_no_data() {
        let resp = Response::err("fail");
        assert!(!resp.ok);
        assert!(resp.data.is_none());
        assert_eq!(resp.error.as_deref(), Some("fail"));
    }

    #[test]
    fn request_deserialize_unknown_fails() {
        let result = serde_json::from_str::<Request>(r#"{"command":"unknown"}"#);
        assert!(result.is_err());
    }
}
