use crate::aether::profiles::ConnectionProfile;
use crate::error::AetherError;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProxyConfig {
    pub socks5: String,
    pub http: String,
    pub pac_url: String,
    pub env_variable: String,
}

/// Generate proxy configuration strings from the current connection profile.
pub fn generate_proxy_config(profile: &ConnectionProfile) -> ProxyConfig {
    let addr = &profile.bind_address;
    ProxyConfig {
        socks5: format!("socks5://{addr}"),
        http: format!("http://{addr}"),
        pac_url: format!("pac+http://{addr}/proxy.pac"),
        env_variable: format!("all_proxy=socks5h://{addr}"),
    }
}

/// Copy the SOCKS5 proxy string to the system clipboard.
pub fn copy_to_clipboard(config: &ProxyConfig) -> Result<(), AetherError> {
    // Use a simple approach: write to a temp file and use platform clipboard.
    // On Windows, we can use powershell; on Unix, xclip/xsel.
    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("Set-Clipboard -Value '{}'", config.socks5)])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| AetherError::ClipboardFailed(e.to_string()))?;

        // Also try the simpler clip approach as fallback
        if let Some(ref mut stdin) = child.stdin {
            let _ = stdin.write_all(config.socks5.as_bytes());
        }
        let _ = child.wait();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("pbcopy")
            .arg(&config.socks5)
            .spawn()
            .and_then(|mut c| c.wait());
    }

    #[cfg(target_os = "linux")]
    {
        // Try xclip first, then xsel
        let result = std::process::Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                if let Some(ref mut stdin) = child.stdin {
                    stdin.write_all(config.socks5.as_bytes())?;
                }
                child.wait()
            });

        if result.is_err() {
            let _ = std::process::Command::new("xsel")
                .args(["--clipboard", "--input"])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut child| {
                    use std::io::Write;
                    if let Some(ref mut stdin) = child.stdin {
                        stdin.write_all(config.socks5.as_bytes())?;
                    }
                    child.wait()
                });
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aether::profiles::ConnectionProfile;

    #[test]
    fn generates_correct_proxy_config() {
        let profile = ConnectionProfile::default();
        let config = generate_proxy_config(&profile);
        assert_eq!(config.socks5, "socks5://127.0.0.1:1819");
        assert_eq!(config.http, "http://127.0.0.1:1819");
    }

    #[test]
    fn custom_port_in_config() {
        let mut profile = ConnectionProfile::default();
        profile.bind_address = "127.0.0.1:9999".into();
        let config = generate_proxy_config(&profile);
        assert_eq!(config.socks5, "socks5://127.0.0.1:9999");
    }
}
