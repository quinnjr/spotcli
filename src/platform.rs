use anyhow::{bail, Result};
use std::path::PathBuf;

/// Returns the path for spotcli's IPC socket.
#[cfg(unix)]
pub fn socket_path() -> PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("spotcli.sock")
}

#[cfg(windows)]
pub fn socket_path() -> PathBuf {
    PathBuf::from(r"\\.\pipe\spotcli")
}

#[cfg(unix)]
pub fn mpv_socket_path() -> PathBuf {
    dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("spotcli-mpv.sock")
}

#[cfg(windows)]
pub fn mpv_socket_path() -> PathBuf {
    PathBuf::from(r"\\.\pipe\spotcli-mpv")
}

/// Check if a binary exists in PATH.
pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let with_exe = dir.join(format!("{name}.exe"));
            if with_exe.is_file() {
                return Some(with_exe);
            }
        }
    }
    None
}

/// Check that yt-dlp and mpv are installed.
pub fn check_dependencies() -> Result<()> {
    let mut missing = Vec::new();
    if find_in_path("yt-dlp").is_none() {
        missing.push("yt-dlp");
    }
    if find_in_path("mpv").is_none() {
        missing.push("mpv");
    }
    if missing.is_empty() {
        return Ok(());
    }
    bail!(
        "missing dependencies: {}. Run `spotcli setup` to install them.",
        missing.join(", ")
    );
}

/// Detect the Linux distribution from /etc/os-release.
#[cfg(target_os = "linux")]
pub fn detect_distro() -> Option<String> {
    let content = std::fs::read_to_string("/etc/os-release").ok()?;
    for line in content.lines() {
        if let Some(id) = line.strip_prefix("ID=") {
            return Some(id.trim_matches('"').to_lowercase());
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
pub fn detect_distro() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_path_is_absolute() {
        let path = socket_path();
        assert!(path.is_absolute() || path.to_str().unwrap().starts_with(r"\\"));
    }

    #[test]
    fn mpv_socket_path_differs_from_main() {
        assert_ne!(socket_path(), mpv_socket_path());
    }

    #[test]
    fn find_in_path_finds_cargo() {
        assert!(find_in_path("cargo").is_some());
    }

    #[test]
    fn find_in_path_returns_none_for_nonexistent() {
        assert!(find_in_path("definitely_not_a_real_binary_abc123").is_none());
    }

    #[test]
    fn socket_path_ends_with_sock() {
        let path = socket_path();
        let s = path.to_str().unwrap();
        assert!(s.ends_with(".sock") || s.contains("pipe"), "unexpected path: {s}");
    }

    #[test]
    fn mpv_socket_path_ends_with_sock() {
        let path = mpv_socket_path();
        let s = path.to_str().unwrap();
        assert!(s.ends_with(".sock") || s.contains("pipe"), "unexpected path: {s}");
    }

    #[test]
    fn check_dependencies_passes_when_both_present() {
        // This test assumes yt-dlp and mpv are installed (from spotcli setup)
        // If they're not installed, this test is skipped implicitly by being expected to pass
        if find_in_path("yt-dlp").is_some() && find_in_path("mpv").is_some() {
            assert!(check_dependencies().is_ok());
        }
    }

    #[test]
    fn detect_distro_returns_some_on_linux() {
        // On Linux, /etc/os-release should exist
        #[cfg(target_os = "linux")]
        {
            let distro = detect_distro();
            assert!(distro.is_some(), "detect_distro should return Some on Linux");
            let id = distro.unwrap();
            assert!(!id.is_empty());
            // Should be lowercase
            assert_eq!(id, id.to_lowercase());
        }
    }

    #[test]
    fn find_in_path_finds_sh() {
        #[cfg(unix)]
        assert!(find_in_path("sh").is_some());
    }

    #[test]
    fn socket_paths_in_same_directory() {
        let sock = socket_path();
        let mpv = mpv_socket_path();
        #[cfg(unix)]
        assert_eq!(sock.parent(), mpv.parent());
    }
}
