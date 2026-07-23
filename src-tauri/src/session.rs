use crate::aether::profiles::ConnectionProfile;
use crate::events::now_millis;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::Manager;

const SESSION_FILE: &str = "session.json";
const HISTORY_FILE: &str = "connection-history.json";
const MAX_HISTORY: usize = 50;

/// A saved session for crash recovery. Persisted to disk on every state
/// transition so the app can restore context after an unexpected exit.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SavedSession {
    pub profile: ConnectionProfile,
    pub strategy_label: String,
    pub socks_addr: String,
    pub connected_at_ms: u64,
    pub saved_at_ms: u64,
    pub reconnect_count: u32,
}

/// A single connection history record.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SessionRecord {
    pub started_at_ms: u64,
    pub ended_at_ms: Option<u64>,
    pub protocol_used: String,
    pub strategy_used: String,
    pub success: bool,
    pub error: Option<String>,
    pub duration_secs: Option<u64>,
}

/// Persistent session state on disk.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct SessionState {
    pub last_session: Option<SavedSession>,
    pub history: Vec<SessionRecord>,
}

impl SessionState {
    fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(SESSION_FILE);
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self, data_dir: &Path) {
        let path = data_dir.join(SESSION_FILE);
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&path, json);
        }
    }
}

/// Called when a connection reaches the Connected state — persist so we can
/// recover after a crash.
pub fn save_connected_session(
    data_dir: &Path,
    profile: &ConnectionProfile,
    strategy_label: &str,
    socks_addr: &str,
    connected_at_ms: u64,
    reconnect_count: u32,
) {
    let mut state = SessionState::load(data_dir);
    state.last_session = Some(SavedSession {
        profile: profile.clone(),
        strategy_label: strategy_label.to_string(),
        socks_addr: socks_addr.to_string(),
        connected_at_ms,
        saved_at_ms: now_millis(),
        reconnect_count,
    });
    state.save(data_dir);
}

/// Called on clean disconnect — clear the recovery snapshot and record history.
pub fn save_clean_disconnect(
    data_dir: &Path,
    connected_at_ms: u64,
    protocol: &str,
    strategy: &str,
) {
    let mut state = SessionState::load(data_dir);

    let duration_secs = (now_millis() - connected_at_ms) / 1000;
    state.history.push(SessionRecord {
        started_at_ms: connected_at_ms,
        ended_at_ms: Some(now_millis()),
        protocol_used: protocol.to_string(),
        strategy_used: strategy.to_string(),
        success: true,
        error: None,
        duration_secs: Some(duration_secs),
    });

    // Trim history
    if state.history.len() > MAX_HISTORY {
        let excess = state.history.len() - MAX_HISTORY;
        state.history.drain(..excess);
    }

    state.last_session = None;
    state.save(data_dir);
}

/// Called on error — record the failure in history.
pub fn save_error(
    data_dir: &Path,
    started_at_ms: u64,
    protocol: &str,
    strategy: &str,
    error: &str,
) {
    let mut state = SessionState::load(data_dir);
    state.history.push(SessionRecord {
        started_at_ms,
        ended_at_ms: Some(now_millis()),
        protocol_used: protocol.to_string(),
        strategy_used: strategy.to_string(),
        success: false,
        error: Some(error.to_string()),
        duration_secs: None,
    });
    if state.history.len() > MAX_HISTORY {
        let excess = state.history.len() - MAX_HISTORY;
        state.history.drain(..excess);
    }
    state.last_session = None;
    state.save(data_dir);
}

/// Check if there's a session to recover from (app crashed while connected).
pub fn has_recovery_session(data_dir: &Path) -> bool {
    let state = SessionState::load(data_dir);
    state.last_session.is_some()
}

/// Get recovery session info (without consuming it).
pub fn get_recovery_info(data_dir: &Path) -> Option<SavedSession> {
    let state = SessionState::load(data_dir);
    state.last_session.clone()
}

/// Clear the recovery session (called after successful recovery or user decline).
pub fn clear_recovery_session(data_dir: &Path) {
    let mut state = SessionState::load(data_dir);
    state.last_session = None;
    state.save(data_dir);
}

/// Get connection history.
pub fn get_history(data_dir: &Path) -> Vec<SessionRecord> {
    let state = SessionState::load(data_dir);
    state.history
}

/// Save session on app exit — called from RunEvent::Exit.
pub fn save_session_on_exit(app_handle: &tauri::AppHandle, state: &AppState) {
    let data_dir = app_handle
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir());

    let mgr = state.manager.lock().unwrap();
    match &mgr.state {
        crate::state::ConnectionState::Connected {
            socks_addr,
            connected_at_ms,
        } => {
            // Clone the data we need before dropping the lock guard
            let socks = socks_addr.clone();
            let at_ms = *connected_at_ms;
            drop(mgr);
            // Connected when app exits — this is a crash/improper shutdown scenario
            // (clean exit would go through disconnect first). Save for recovery.
            save_connected_session(
                &data_dir,
                &ConnectionProfile::default(), // Best effort — profile may not be current
                "unknown",
                &socks,
                at_ms,
                0,
            );
        }
        _ => {
            // Not connected — just clean up
            drop(mgr);
            let mut session_state = SessionState::load(&data_dir);
            session_state.last_session = None;
            session_state.save(&data_dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("aether_gui_test_session");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn session_save_and_load() {
        let dir = temp_dir();
        let profile = ConnectionProfile::default();
        save_connected_session(&dir, &profile, "MASQUE / Balanced", "127.0.0.1:1819", 1000, 0);

        let info = get_recovery_info(&dir);
        assert!(info.is_some());
        let info = info.unwrap();
        assert_eq!(info.socks_addr, "127.0.0.1:1819");
        assert_eq!(info.strategy_label, "MASQUE / Balanced");

        clear_recovery_session(&dir);
        assert!(!has_recovery_session(&dir));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_records() {
        let dir = temp_dir();
        save_error(&dir, 1000, "MASQUE", "MASQUE / Balanced", "timeout");
        save_clean_disconnect(&dir, 2000, "WireGuard", "WireGuard / Stealth");

        let history = get_history(&dir);
        assert_eq!(history.len(), 2);
        assert!(!history[0].success);
        assert!(history[1].success);

        let _ = fs::remove_dir_all(&dir);
    }
}
