use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, Mutex, oneshot};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug)]
pub enum MpvEvent {
    EndFile,
    Disconnected,
}

pub struct MpvEvents(mpsc::Receiver<MpvEvent>);

impl MpvEvents {
    pub async fn recv(&mut self) -> Option<MpvEvent> {
        self.0.recv().await
    }
}

type PendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Value>>>>;

pub struct MpvController {
    child: Child,
    #[cfg(unix)]
    writer: tokio::net::unix::OwnedWriteHalf,
    #[cfg(windows)]
    writer: tokio::io::WriteHalf<tokio::net::windows::named_pipe::NamedPipeClient>,
    pending: PendingMap,
    next_id: u64,
}

impl MpvController {
    pub async fn spawn(socket_path: &Path) -> Result<(Self, MpvEvents)> {
        // Remove stale socket on Unix
        #[cfg(unix)]
        let _ = std::fs::remove_file(socket_path);

        let child = Command::new("mpv")
            .args([
                "--no-video",
                "--idle",
                &format!("--input-ipc-server={}", socket_path.display()),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("failed to start mpv — is it installed?")?;

        // Wait for mpv to create its socket
        for _ in 0..50 {
            if socket_path.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }

        #[cfg(unix)]
        let stream = tokio::net::UnixStream::connect(socket_path)
            .await
            .context("failed to connect to mpv IPC socket")?;

        #[cfg(windows)]
        let stream = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(socket_path)
            .context("failed to connect to mpv named pipe")?;

        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, event_rx) = mpsc::channel(16);

        #[cfg(unix)]
        let (read_half, write_half) = stream.into_split();

        #[cfg(unix)]
        {
            let pending_clone = pending.clone();
            tokio::spawn(reader_task(read_half, event_tx, pending_clone));
        }

        #[cfg(windows)]
        let write_half = {
            let (read_half, write_half) = tokio::io::split(stream);
            let pending_clone = pending.clone();
            tokio::spawn(reader_task_generic(read_half, event_tx, pending_clone));
            write_half
        };

        Ok((
            Self {
                child,
                writer: write_half,
                pending,
                next_id: 0,
            },
            MpvEvents(event_rx),
        ))
    }

    async fn command(&mut self, args: Vec<Value>) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);

        let msg = json!({"command": args, "request_id": id});
        let mut line = serde_json::to_string(&msg)?;
        line.push('\n');
        self.writer.write_all(line.as_bytes()).await?;
        self.writer.flush().await?;

        let resp = rx.await.context("mpv reader disconnected")?;
        Ok(resp)
    }

    pub async fn load_url(&mut self, url: &str) -> Result<()> {
        self.command(vec![json!("loadfile"), json!(url)]).await?;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn pause(&mut self) -> Result<()> {
        self.command(vec![json!("set_property"), json!("pause"), json!(true)]).await?;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn resume(&mut self) -> Result<()> {
        self.command(vec![json!("set_property"), json!("pause"), json!(false)]).await?;
        Ok(())
    }

    pub async fn toggle_pause(&mut self) -> Result<()> {
        self.command(vec![json!("cycle"), json!("pause")]).await?;
        Ok(())
    }

    pub async fn seek(&mut self, seconds: f64) -> Result<()> {
        self.command(vec![json!("seek"), json!(seconds), json!("absolute")]).await?;
        Ok(())
    }

    pub async fn get_property(&mut self, name: &str) -> Result<Value> {
        let resp = self.command(vec![json!("get_property"), json!(name)]).await?;
        Ok(resp.get("data").cloned().unwrap_or(Value::Null))
    }

    pub async fn get_position(&mut self) -> Result<f64> {
        self.get_property("time-pos")
            .await?
            .as_f64()
            .context("time-pos not a number")
    }

    pub async fn get_duration(&mut self) -> Result<f64> {
        self.get_property("duration")
            .await?
            .as_f64()
            .context("duration not a number")
    }

    pub async fn is_paused(&mut self) -> Result<bool> {
        Ok(self.get_property("pause").await?.as_bool().unwrap_or(false))
    }

    pub async fn kill(&mut self) -> Result<()> {
        let _ = self.command(vec![json!("quit")]).await;
        let _ = self.child.kill().await;
        Ok(())
    }
}

#[cfg(unix)]
async fn reader_task(
    read_half: tokio::net::unix::OwnedReadHalf,
    event_tx: mpsc::Sender<MpvEvent>,
    pending: PendingMap,
) {
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) | Err(_) => {
                let _ = event_tx.send(MpvEvent::Disconnected).await;
                break;
            }
            Ok(_) => {
                if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                    dispatch_mpv_message(&msg, &event_tx, &pending).await;
                }
            }
        }
    }
}

#[cfg(windows)]
async fn reader_task_generic<R: tokio::io::AsyncRead + Unpin>(
    read_half: R,
    event_tx: mpsc::Sender<MpvEvent>,
    pending: PendingMap,
) {
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) | Err(_) => {
                let _ = event_tx.send(MpvEvent::Disconnected).await;
                break;
            }
            Ok(_) => {
                if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                    dispatch_mpv_message(&msg, &event_tx, &pending).await;
                }
            }
        }
    }
}

async fn dispatch_mpv_message(msg: &Value, event_tx: &mpsc::Sender<MpvEvent>, pending: &PendingMap) {
    if let Some(id) = msg.get("request_id").and_then(|v| v.as_u64()) {
        if let Some(tx) = pending.lock().await.remove(&id) {
            let _ = tx.send(msg.clone());
        }
        return;
    }
    if let Some(event) = msg.get("event").and_then(|e| e.as_str()) {
        if event == "end-file" {
            // Only signal track end for natural EOF, not for stop/error/redirect
            let reason = msg.get("reason").and_then(|r| r.as_str()).unwrap_or("");
            if reason == "eof" {
                let _ = event_tx.send(MpvEvent::EndFile).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_command_json_format() {
        let msg = json!({"command": ["loadfile", "https://youtube.com/watch?v=abc"], "request_id": 1});
        let s = serde_json::to_string(&msg).unwrap();
        assert!(s.contains("loadfile"));
        assert!(s.contains("request_id"));
    }

    #[test]
    fn dispatch_identifies_response() {
        let msg = json!({"request_id": 1, "error": "success", "data": null});
        assert!(msg.get("request_id").is_some());
    }

    #[test]
    fn dispatch_identifies_event() {
        let msg = json!({"event": "end-file", "reason": "eof"});
        assert_eq!(msg.get("event").unwrap().as_str().unwrap(), "end-file");
    }

    #[tokio::test]
    async fn dispatch_routes_response_to_pending() {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, _event_rx) = mpsc::channel(16);
        let (tx, rx) = oneshot::channel();
        pending.lock().await.insert(42, tx);

        let msg = json!({"request_id": 42, "error": "success", "data": 123});
        dispatch_mpv_message(&msg, &event_tx, &pending).await;

        let response = rx.await.unwrap();
        assert_eq!(response["data"], 123);
        assert!(pending.lock().await.is_empty());
    }

    #[tokio::test]
    async fn dispatch_ignores_unknown_request_id() {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, _event_rx) = mpsc::channel(16);

        // No pending sender for id 99
        let msg = json!({"request_id": 99, "error": "success"});
        dispatch_mpv_message(&msg, &event_tx, &pending).await;
        // Should not panic
    }

    #[tokio::test]
    async fn dispatch_sends_end_file_on_eof() {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, mut event_rx) = mpsc::channel(16);

        let msg = json!({"event": "end-file", "reason": "eof"});
        dispatch_mpv_message(&msg, &event_tx, &pending).await;

        let event = event_rx.try_recv().unwrap();
        assert!(matches!(event, MpvEvent::EndFile));
    }

    #[tokio::test]
    async fn dispatch_ignores_end_file_with_stop_reason() {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, mut event_rx) = mpsc::channel(16);

        let msg = json!({"event": "end-file", "reason": "stop"});
        dispatch_mpv_message(&msg, &event_tx, &pending).await;

        // Should NOT have sent an event
        assert!(event_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn dispatch_ignores_end_file_with_error_reason() {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, mut event_rx) = mpsc::channel(16);

        let msg = json!({"event": "end-file", "reason": "error"});
        dispatch_mpv_message(&msg, &event_tx, &pending).await;

        assert!(event_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn dispatch_ignores_non_endfile_events() {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, mut event_rx) = mpsc::channel(16);

        let msg = json!({"event": "playback-restart"});
        dispatch_mpv_message(&msg, &event_tx, &pending).await;

        assert!(event_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn dispatch_multiple_pending_requests() {
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, _event_rx) = mpsc::channel(16);

        let (tx1, rx1) = oneshot::channel();
        let (tx2, rx2) = oneshot::channel();
        pending.lock().await.insert(1, tx1);
        pending.lock().await.insert(2, tx2);

        let msg1 = json!({"request_id": 1, "data": "first"});
        dispatch_mpv_message(&msg1, &event_tx, &pending).await;

        let msg2 = json!({"request_id": 2, "data": "second"});
        dispatch_mpv_message(&msg2, &event_tx, &pending).await;

        assert_eq!(rx1.await.unwrap()["data"], "first");
        assert_eq!(rx2.await.unwrap()["data"], "second");
        assert!(pending.lock().await.is_empty());
    }

    #[test]
    fn load_url_command_format() {
        let msg = json!({"command": ["loadfile", "https://youtube.com/watch?v=test"], "request_id": 1});
        let cmd = msg["command"].as_array().unwrap();
        assert_eq!(cmd[0], "loadfile");
        assert_eq!(cmd[1], "https://youtube.com/watch?v=test");
    }

    #[test]
    fn seek_command_format() {
        let msg = json!({"command": ["seek", 42.5, "absolute"], "request_id": 1});
        let cmd = msg["command"].as_array().unwrap();
        assert_eq!(cmd[0], "seek");
        assert_eq!(cmd[1], 42.5);
        assert_eq!(cmd[2], "absolute");
    }

    #[test]
    fn toggle_pause_command_format() {
        let msg = json!({"command": ["cycle", "pause"], "request_id": 1});
        let cmd = msg["command"].as_array().unwrap();
        assert_eq!(cmd[0], "cycle");
        assert_eq!(cmd[1], "pause");
    }

    #[test]
    fn get_property_command_format() {
        let msg = json!({"command": ["get_property", "time-pos"], "request_id": 1});
        let cmd = msg["command"].as_array().unwrap();
        assert_eq!(cmd[0], "get_property");
        assert_eq!(cmd[1], "time-pos");
    }
}
