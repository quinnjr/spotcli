mod cli;
mod client;
mod mpv;
mod platform;
mod player;
mod protocol;
mod queue;
mod server;
mod setup;
mod spotify;
mod types;
mod youtube;

use clap::Parser;
use cli::{Cli, Command};
use protocol::Request;

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Command::Setup => setup::run_setup().await,
        Command::Play { url, shuffle, start_track, start_time } => {
            let config = player::PlayerConfig {
                url,
                shuffle,
                start_track,
                random_start_time: start_time,
            };
            run_player_with_signals(config).await
        }
        Command::Pause => send_control(Request::Pause, false).await,
        Command::Next => send_control(Request::Next, false).await,
        Command::Prev => send_control(Request::Prev, false).await,
        Command::Stop => send_control(Request::Stop, false).await,
        Command::Status { json } => send_control(Request::Status, json).await,
        Command::Queue { json } => send_control(Request::Queue, json).await,
    };

    if let Err(e) = result {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

async fn run_player_with_signals(config: player::PlayerConfig) -> anyhow::Result<()> {
    tokio::select! {
        result = player::run(config) => result,
        _ = shutdown_signal() => {
            eprintln!("\nInterrupted. Cleaning up...");
            cleanup();
            Ok(())
        }
    }
}

#[cfg(unix)]
async fn shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut sigterm = signal(SignalKind::terminate()).unwrap();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = sigterm.recv() => {}
    }
}

#[cfg(not(unix))]
async fn shutdown_signal() {
    tokio::signal::ctrl_c().await.ok();
}

async fn send_control(request: Request, json: bool) -> anyhow::Result<()> {
    let response = client::send_command(&request).await?;
    client::print_response(&response, json);
    Ok(())
}

fn cleanup() {
    #[cfg(unix)]
    {
        let _ = std::fs::remove_file(platform::socket_path());
        let _ = std::fs::remove_file(platform::mpv_socket_path());
    }
}
