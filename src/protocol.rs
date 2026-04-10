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
}
