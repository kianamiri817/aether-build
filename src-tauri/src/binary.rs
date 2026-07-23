use crate::error::AetherError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::Manager;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BinaryInfo {
    pub version: String,
    pub path: String,
    pub checksum: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BinaryUpdate {
    pub current_version: String,
    pub latest_version: String,
    pub download_url: String,
    pub checksum: String,
    pub changelog: String,
}

/// Resolve the path to the bundled Aether binary.
pub fn resolve_binary_path(app: &tauri::AppHandle) -> Result<PathBuf, AetherError> {
    let dir = app
        .path()
        .resource_dir()
        .map_err(|e| AetherError::Internal(e.to_string()))?;
    let name = if cfg!(windows) { "aether.exe" } else { "aether" };
    let path = dir.join("binaries").join(name);
    if !path.exists() {
        return Err(AetherError::BinaryMissing(path.display().to_string()));
    }
    Ok(path)
}

/// Compute SHA-256 checksum of a file.
pub fn compute_checksum(path: &Path) -> Result<String, AetherError> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| AetherError::Internal(format!("Cannot open binary: {e}")))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let bytes_read = file
            .read(&mut buffer)
            .map_err(|e| AetherError::Internal(format!("Read error: {e}")))?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Detect the version of the bundled Aether binary by running `aether --version`.
pub fn detect_version(app: &tauri::AppHandle) -> Option<String> {
    let path = resolve_binary_path(app).ok()?;
    let output = std::process::Command::new(&path)
        .arg("--version")
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    // Aether outputs something like "aether 1.3.0" or "Aether v1.3.0"
    let version = stdout
        .split_whitespace()
        .last()?
        .trim()
        .trim_start_matches('v')
        .to_string();
    if version.is_empty() || !version.chars().next().map_or(false, |c| c.is_ascii_digit()) {
        return None;
    }
    Some(version)
}

/// Get full binary info including checksum.
pub fn get_binary_info(app: &tauri::AppHandle) -> Result<BinaryInfo, AetherError> {
    let path = resolve_binary_path(app)?;
    let version = detect_version(app).unwrap_or_else(|| "unknown".to_string());
    let checksum = compute_checksum(&path)?;
    let size = std::fs::metadata(&path)
        .map(|m| m.len())
        .unwrap_or(0);
    Ok(BinaryInfo {
        version,
        path: path.display().to_string(),
        checksum,
        size,
    })
}

/// Check for binary updates. For now, this checks against a hardcoded
/// latest version. In production, this would fetch from a manifest URL.
pub async fn check_for_update(app: &tauri::AppHandle) -> Result<Option<BinaryUpdate>, AetherError> {
    let info = get_binary_info(app)?;
    // TODO: Fetch from remote manifest. For now, return None (no update).
    // In a real implementation, this would do:
    //   let manifest = reqwest::get("https://api.example.com/aether/manifest.json").await?;
    //   let latest: Manifest = manifest.json().await?;
    //   if info.version != latest.version { ... }
    let _ = info;
    Ok(None)
}

/// Verify binary integrity against an expected checksum.
pub fn verify_integrity(app: &tauri::AppHandle, expected_checksum: &str) -> Result<(), AetherError> {
    let path = resolve_binary_path(app)?;
    let actual = compute_checksum(&path)?;
    if actual != expected_checksum {
        return Err(AetherError::ChecksumMismatch {
            expected: expected_checksum.to_string(),
            actual,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_is_hex_64() {
        // Test with a known file (create a temp file)
        let dir = std::env::temp_dir().join("aether_gui_test_binary");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test.bin");
        std::fs::write(&path, b"hello world").unwrap();
        let checksum = compute_checksum(&path).unwrap();
        assert_eq!(checksum.len(), 64); // SHA-256 hex is 64 chars
        assert!(checksum.chars().all(|c| c.is_ascii_hexdigit()));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }
}
