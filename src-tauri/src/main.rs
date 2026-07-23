#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aether;
mod binary;
mod commands;
mod diagnostics;
mod error;
mod events;
mod focus;
mod logs;
mod proxy;
mod session;
mod state;
mod tray;

use state::AppState;
use tauri::{Emitter, Manager, WindowEvent};

/// Single-instance guard using a named mutex on Windows. On other platforms,
/// we rely on Tauri's built-in single-instance support or accept the risk.
#[cfg(windows)]
fn ensure_single_instance() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false; // Already running in this process
    }

    // Use a lock file to detect another instance
    let lock_path = std::env::temp_dir().join("aether-gui-single-instance.lock");
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
    {
        Ok(mut file) => {
            use std::io::Write;
            let _ = writeln!(file, "{}", std::process::id());
            true
        }
        Err(_) => false, // Lock file already exists — another instance is running
    }
}

#[cfg(not(windows))]
fn ensure_single_instance() -> bool {
    true // TODO: implement for Linux/macOS
}

fn main() {
    if !ensure_single_instance() {
        eprintln!("Aether-GUI is already running.");
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(AppState::default())
        .setup(|app| {
            let data_dir = app.handle().path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            // Reap any Aether process left running from a prior crash before
            // the user can click Connect and spawn a second one onto the
            // same port.
            aether::orphan::reap_orphan(&data_dir);
            focus::spawn_watcher(app.handle().clone());
            tray::init(app)?;

            // Check for crash recovery session
            if session::has_recovery_session(&data_dir) {
                if let Some(info) = session::get_recovery_info(&data_dir) {
                    let _ = app.handle().emit(
                        "aether://session-recovery",
                        &info,
                    );
                }
            }

            // Run network diagnostics in background on startup
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut engine = diagnostics::DiagnosticEngine::new();
                let results = engine.run_all();
                let state = app_handle.state::<AppState>();
                if let Ok(mut diag) = state.diagnostics.lock() {
                    *diag = engine;
                }
                let _ = app_handle.emit(
                    events::DIAGNOSTICS_EVENT,
                    &events::DiagnosticsEvent {
                        probe_results: results,
                        timestamp: events::now_millis(),
                    },
                );
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::connect,
            commands::disconnect,
            commands::get_status,
            commands::get_default_profile,
            commands::set_default_profile,
            commands::get_close_to_tray,
            commands::set_close_to_tray,
            commands::run_diagnostics,
            commands::get_diagnostics,
            commands::get_logs,
            commands::export_logs,
            commands::get_live_stats,
            commands::get_proxy_config,
            commands::copy_proxy_config,
            commands::export_diagnostics_report,
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if tray::get_close_to_tray() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error building tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app_handle.state::<AppState>();
                let data_dir = app_handle
                    .path()
                    .app_data_dir()
                    .unwrap_or_else(|_| std::env::temp_dir());

                // Persist session before shutdown
                session::save_session_on_exit(app_handle, &state);

                aether::shutdown_blocking(&state.manager, &data_dir);
            }
        });
}
