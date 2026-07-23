use crate::aether::{self, profiles::ConnectionProfile};
use crate::diagnostics::ProbeResult;
use crate::error::AetherError;
use crate::logs::{LogFilter, StructuredLogEntry};
use crate::proxy;
use crate::state::{AppState, ConnectionState, LiveStats};
use crate::tray;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn connect(
    app: AppHandle,
    state: State<AppState>,
    profile_override: Option<ConnectionProfile>,
) -> Result<(), AetherError> {
    aether::start_connect(app, state.manager.clone(), profile_override)
}

#[tauri::command]
pub fn disconnect(app: AppHandle, state: State<AppState>) -> Result<(), AetherError> {
    aether::request_disconnect(&app, &state.manager)
}

#[tauri::command]
pub fn get_status(state: State<AppState>) -> ConnectionState {
    state.manager.lock().unwrap().status()
}

#[tauri::command]
pub fn get_default_profile(app: AppHandle) -> ConnectionProfile {
    aether::profiles::load(&app)
}

#[tauri::command]
pub fn set_default_profile(app: AppHandle, profile: ConnectionProfile) -> Result<(), AetherError> {
    aether::profiles::save(&app, &profile);
    Ok(())
}

#[tauri::command]
pub fn get_close_to_tray() -> bool {
    tray::get_close_to_tray()
}

#[tauri::command]
pub fn set_close_to_tray(app: AppHandle, enabled: bool) {
    tray::set_close_to_tray(&app, enabled);
}

// ── Diagnostics ──────────────────────────────────────────────────────────

#[tauri::command]
pub async fn run_diagnostics(app: AppHandle) -> Result<Vec<ProbeResult>, AetherError> {
    let state = app.state::<AppState>();
    let results = {
        let mut engine = state.diagnostics.lock().map_err(|e| AetherError::Internal(e.to_string()))?;
        engine.run_all()
    };
    let _ = app.emit(
        crate::events::DIAGNOSTICS_EVENT,
        &crate::events::DiagnosticsEvent {
            probe_results: results.clone(),
            timestamp: crate::events::now_millis(),
        },
    );
    Ok(results)
}

#[tauri::command]
pub fn get_diagnostics(state: State<AppState>) -> Vec<ProbeResult> {
    state
        .diagnostics
        .lock()
        .map(|e| e.results().to_vec())
        .unwrap_or_default()
}

// ── Logs ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn get_logs(state: State<AppState>, filter: Option<LogFilter>) -> Vec<StructuredLogEntry> {
    let logs = state.logs.lock().unwrap();
    if let Some(f) = filter {
        logs.query(&f).into_iter().cloned().collect()
    } else {
        logs.recent(200).into_iter().cloned().collect()
    }
}

#[tauri::command]
pub fn export_logs(state: State<AppState>, format: Option<String>) -> Result<String, AetherError> {
    let logs = state.logs.lock().unwrap();
    match format.as_deref() {
        Some("json") => Ok(logs.export_json()),
        _ => Ok(logs.export_text()),
    }
}

// ── Live Stats ───────────────────────────────────────────────────────────

#[tauri::command]
pub fn get_live_stats(state: State<AppState>) -> LiveStats {
    state
        .live_stats
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

// ── Proxy ────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn get_proxy_config(profile: ConnectionProfile) -> proxy::ProxyConfig {
    proxy::generate_proxy_config(&profile)
}

#[tauri::command]
pub fn copy_proxy_config(config: proxy::ProxyConfig) -> Result<(), AetherError> {
    proxy::copy_to_clipboard(&config)
}

// ── Diagnostics Report ───────────────────────────────────────────────────

#[tauri::command]
pub async fn export_diagnostics_report(app: AppHandle) -> Result<String, AetherError> {
    crate::diagnostics::export_report(&app).await
}
