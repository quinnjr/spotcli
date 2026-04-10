use anyhow::{bail, Result};
use crate::platform;
use crate::protocol::{Request, Response};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use std::path::PathBuf;

pub type CommandEnvelope = (Request, oneshot::Sender<Response>);

pub struct Server {
    cmd_tx: mpsc::Sender<CommandEnvelope>,
    socket_path: PathBuf,
}

impl Server {
    pub fn new(cmd_tx: mpsc::Sender<CommandEnvelope>) -> Self {
        Self {
            cmd_tx,
            socket_path: platform::socket_path(),
        }
    }

    pub async fn run(&self) -> Result<()> {
        #[cfg(unix)]
        {
            // Check for an already-running player before claiming the socket
            if self.socket_path.exists() {
                if let Ok(_stream) = tokio::net::UnixStream::connect(&self.socket_path).await {
                    bail!("another spotcli player is already running");
                }
                // Stale socket — remove it
                let _ = std::fs::remove_file(&self.socket_path);
            }
        }

        #[cfg(unix)]
        let listener = tokio::net::UnixListener::bind(&self.socket_path)?;

        #[cfg(windows)]
        let mut first = true;

        loop {
            #[cfg(unix)]
            let (stream, _) = listener.accept().await?;

            #[cfg(windows)]
            let stream = {
                let server = tokio::net::windows::named_pipe::ServerOptions::new()
                    .first_pipe_instance(first)
                    .create(&self.socket_path)?;
                first = false;
                server.connect().await?;
                server
            };

            let cmd_tx = self.cmd_tx.clone();
            tokio::spawn(async move {
                if let Err(e) = handle_connection(stream, cmd_tx).await {
                    eprintln!("client error: {e}");
                }
            });
        }
    }

    #[allow(dead_code)]
    pub fn socket_path(&self) -> &PathBuf {
        &self.socket_path
    }
}

#[cfg(unix)]
async fn handle_connection(
    stream: tokio::net::UnixStream,
    cmd_tx: mpsc::Sender<CommandEnvelope>,
) -> Result<()> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    reader.read_line(&mut line).await?;

    let request: Request = serde_json::from_str(line.trim())?;
    let (resp_tx, resp_rx) = oneshot::channel();
    cmd_tx.send((request, resp_tx)).await?;
    let response = resp_rx.await?;

    let mut resp_line = serde_json::to_string(&response)?;
    resp_line.push('\n');
    write_half.write_all(resp_line.as_bytes()).await?;
    write_half.flush().await?;
    Ok(())
}

#[cfg(windows)]
async fn handle_connection(
    stream: tokio::net::windows::named_pipe::NamedPipeServer,
    cmd_tx: mpsc::Sender<CommandEnvelope>,
) -> Result<()> {
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    reader.read_line(&mut line).await?;

    let request: Request = serde_json::from_str(line.trim())?;
    let (resp_tx, resp_rx) = oneshot::channel();
    cmd_tx.send((request, resp_tx)).await?;
    let response = resp_rx.await?;

    let mut resp_line = serde_json::to_string(&response)?;
    resp_line.push('\n');
    write_half.write_all(resp_line.as_bytes()).await?;
    write_half.flush().await?;
    Ok(())
}
