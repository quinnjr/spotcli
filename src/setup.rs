use anyhow::{bail, Context, Result};
use crate::platform;
use std::process::Command;

pub async fn run_setup() -> Result<()> {
    let mut installed_something = false;

    if platform::find_in_path("yt-dlp").is_none() {
        eprintln!("Installing yt-dlp...");
        install_ytdlp().await?;
        installed_something = true;
        eprintln!("yt-dlp installed successfully.");
    } else {
        eprintln!("yt-dlp: already installed");
    }

    if platform::find_in_path("mpv").is_none() {
        eprintln!("Installing mpv...");
        install_mpv()?;
        installed_something = true;
        eprintln!("mpv installed successfully.");
    } else {
        eprintln!("mpv: already installed");
    }

    if !installed_something {
        eprintln!("All dependencies satisfied.");
    }

    Ok(())
}

async fn install_ytdlp() -> Result<()> {
    let (url, dest) = ytdlp_download_info()?;

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    eprintln!("  Downloading from {url}");
    let client = reqwest::Client::new();
    let resp = client.get(&url).send().await?;
    if !resp.status().is_success() {
        bail!("failed to download yt-dlp: HTTP {}", resp.status());
    }
    let bytes = resp.bytes().await?;
    std::fs::write(&dest, &bytes)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755))?;
    }

    eprintln!("  Installed to {}", dest.display());

    let dir = dest.parent().unwrap();
    let in_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d == dir))
        .unwrap_or(false);

    if !in_path {
        eprintln!(
            "  Note: {} is not in your PATH. Add it to use yt-dlp.",
            dir.display()
        );
    }

    Ok(())
}

fn ytdlp_download_info() -> Result<(String, std::path::PathBuf)> {
    let base = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let dest = dirs::home_dir()
            .context("cannot determine home directory")?
            .join(".local/bin/yt-dlp");
        Ok((format!("{base}/yt-dlp"), dest))
    }

    #[cfg(target_os = "macos")]
    {
        let dest = std::path::PathBuf::from("/usr/local/bin/yt-dlp");
        Ok((format!("{base}/yt-dlp_macos"), dest))
    }

    #[cfg(target_os = "windows")]
    {
        let dest = dirs::data_local_dir()
            .context("cannot determine local app data directory")?
            .join("yt-dlp")
            .join("yt-dlp.exe");
        Ok((format!("{base}/yt-dlp.exe"), dest))
    }

    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        target_os = "macos",
        target_os = "windows"
    )))]
    {
        bail!("unsupported platform for automatic yt-dlp installation");
    }
}

fn install_mpv() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        run_install_command("brew", &["install", "mpv"])?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        run_install_command("winget", &["install", "--accept-package-agreements", "--accept-source-agreements", "-e", "--id", "mpv.net"])?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        match platform::detect_distro().as_deref() {
            Some("arch" | "manjaro" | "endeavouros") => {
                run_install_command("sudo", &["pacman", "-S", "--noconfirm", "mpv"])?;
            }
            Some("ubuntu" | "debian" | "linuxmint" | "pop") => {
                run_install_command("sudo", &["apt", "install", "-y", "mpv"])?;
            }
            Some("fedora" | "rhel" | "centos") => {
                run_install_command("sudo", &["dnf", "install", "-y", "mpv"])?;
            }
            Some(distro) => {
                bail!(
                    "don't know how to install mpv on '{distro}'. \
                     Please install mpv manually with your package manager."
                );
            }
            None => {
                bail!(
                    "could not detect Linux distribution. \
                     Please install mpv manually with your package manager."
                );
            }
        }
        return Ok(());
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    bail!("unsupported platform for automatic mpv installation");
}

fn run_install_command(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .with_context(|| format!("failed to run {program}"))?;

    if !status.success() {
        bail!("{program} exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ytdlp_download_info_returns_valid_url_and_path() {
        let (url, dest) = ytdlp_download_info().unwrap();
        assert!(url.starts_with("https://github.com/yt-dlp/yt-dlp/releases/"));
        assert!(dest.is_absolute() || dest.to_str().unwrap().contains("yt-dlp"));
    }

    #[test]
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn ytdlp_linux_downloads_correct_binary() {
        let (url, dest) = ytdlp_download_info().unwrap();
        assert!(url.ends_with("/yt-dlp"), "expected Linux binary URL, got {url}");
        assert!(dest.ends_with(".local/bin/yt-dlp"), "expected ~/.local/bin path, got {}", dest.display());
    }

    #[test]
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn ytdlp_dest_parent_is_local_bin() {
        let (_, dest) = ytdlp_download_info().unwrap();
        let parent = dest.parent().unwrap();
        assert!(parent.ends_with(".local/bin"));
    }
}
