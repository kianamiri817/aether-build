pub mod orphan;
pub mod profiles;
pub mod prompts;
pub mod pty;
pub mod status;
pub mod strategy;

use crate::error::AetherError;
use crate::events::{now_millis, LogEvent, StrategyEvent, LOG_EVENT, STATUS_EVENT, STRATEGY_EVENT};
use crate::logs::LogRingBuffer;
use crate::session;
use crate::state::{ConnectionState, LiveStats};
use profiles::ConnectionProfile;
use pty::PtySession;
use strategy::StrategyQueue;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub struct AetherManager {
    session: Option<PtySession>,
    pub state: ConnectionState,
    user_requested_stop: bool,
    /// Consecutive auto-retry attempts for the current connection lineage.
    /// Reset to 0 on a fresh user-initiated connect, on reaching Connected
    /// (a proven-working connection earns a full retry budget for whatever
    /// drops it next), and on a user-requested disconnect.
    retry_count: u32,
    /// The smart strategy queue for the current connection attempt.
    strategy_queue: Option<StrategyQueue>,
    /// Profile that was used for the current/last successful connection.
    active_profile: Option<ConnectionProfile>,
    /// Timestamp when the current connection lineage started (for history).
    lineage_started_at: u64,
}

impl AetherManager {
    pub fn new() -> Self {
        Self {
            session: None,
            state: ConnectionState::Idle,
            user_requested_stop: false,
            retry_count: 0,
            strategy_queue: None,
            active_profile: None,
            lineage_started_at: 0,
        }
    }

    pub fn status(&self) -> ConnectionState {
        self.state.clone()
    }

    pub fn current_strategy_label(&self) -> Option<String> {
        self.strategy_queue
            .as_ref()
            .map(|q| q.current_label().to_string())
    }
}

fn app_data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
}

fn resolve_binary(app: &AppHandle) -> Result<PathBuf, AetherError> {
    let dir = app
        .path()
        .resource_dir()
        .map_err(|e| AetherError::Internal(e.to_string()))?;
    let name = if cfg!(windows) { "aether.exe" } else { "aether" };
    let path = dir.join("binaries").join(name);
    if !path.exists() {
        return Err(AetherError::BinaryMissing(path.display().to_string()));
    }
    // Bundlers don't reliably preserve the exec bit on resource files, and a
    // non-executable core binary would fail every spawn with a cryptic error.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(path)
}

fn set_state_and_emit(app: &AppHandle, manager: &Arc<Mutex<AetherManager>>, new_state: ConnectionState) {
    manager.lock().unwrap().state = new_state.clone();
    let _ = app.emit(STATUS_EVENT, &new_state);
}

/// Emit a structured log entry to both the raw log channel and the structured log buffer.
fn emit_structured_log(
    app: &AppHandle,
    logs: &Arc<Mutex<LogRingBuffer>>,
    category: crate::logs::LogCategory,
    source: &str,
    message: String,
) {
    logs.lock().unwrap().push(category.clone(), source, message.clone());
    let _ = app.emit(
        crate::events::STRUCTURED_LOG_EVENT,
        &crate::logs::StructuredLogEntry {
            timestamp: now_millis(),
            category,
            message,
            source: source.to_string(),
        },
    );
}

/// Kicks off a connection attempt and returns as soon as Aether is spawned
/// (or a synchronous precondition fails: already running / port already
/// bound / binary missing). The actual Launching -> Connecting -> Connected
/// transitions happen on a background thread and reach the frontend via the
/// `aether://status` event, matching the IPC contract in the approved plan.
pub fn start_connect(
    app: AppHandle,
    manager: Arc<Mutex<AetherManager>>,
    profile_override: Option<ConnectionProfile>,
) -> Result<(), AetherError> {
    let logs = app.state::<crate::state::AppState>().logs.clone();

    // Resolve everything fallible that doesn't touch AetherManager's state
    // first, so that once we transition to Launching below, the only
    // remaining failure mode is pty::spawn itself — which is handled
    // explicitly inside spawn_and_monitor rather than ever leaving the
    // state machine stuck in Launching with no process behind it.
    let profile = profile_override.unwrap_or_else(|| profiles::load(&app));
    let binary = resolve_binary(&app)?;
    let data_dir = app_data_dir(&app);
    std::fs::create_dir_all(&data_dir).map_err(|e| AetherError::Internal(e.to_string()))?;

    {
        let mut mgr = manager.lock().unwrap();
        if !matches!(mgr.state, ConnectionState::Idle | ConnectionState::Error { .. }) {
            return Err(AetherError::AlreadyRunning);
        }
        // Defensive guard independent of the pid-file mechanism in orphan.rs
        // (covers a manually-started Aether or a missing/corrupted pid file),
        // checked under the same lock as the state check above so a rapid
        // double-click can't race two connect() calls past this guard before
        // the first transitions to Launching.
        let socks = status::parse_bind_address(&profile.bind_address);
        if status::port_is_live(&socks) {
            return Err(AetherError::PortInUse(socks.port()));
        }
        mgr.state = ConnectionState::Launching;
        // A fresh user-initiated connect always gets a full retry budget,
        // independent of whatever happened on a previous, unrelated attempt.
        mgr.retry_count = 0;
        mgr.lineage_started_at = now_millis();
        // Build a fresh strategy queue from the user's profile
        mgr.strategy_queue = Some(StrategyQueue::new(profile.clone()));
        mgr.active_profile = Some(profile.clone());
    }

    emit_structured_log(
        &app,
        &logs,
        crate::logs::LogCategory::Info,
        "connection-engine",
        format!(
            "Starting connection with {}",
            manager
                .lock()
                .unwrap()
                .strategy_queue
                .as_ref()
                .map(|q| q.current_label())
                .unwrap_or("default profile")
        ),
    );

    let _ = app.emit(STATUS_EVENT, &ConnectionState::Launching);

    spawn_and_monitor(app, manager, binary, data_dir, profile, logs)
}

/// Spawns the PTY session and the log-forwarding + monitor threads. Shared
/// by the initial user-initiated connect and by `handle_unexpected_failure`'s
/// auto-retry — both start from the same place (a fresh PTY, `Launching`
/// already set by the caller) and only differ in what led here.
fn spawn_and_monitor(
    app: AppHandle,
    manager: Arc<Mutex<AetherManager>>,
    binary: PathBuf,
    data_dir: PathBuf,
    profile: ConnectionProfile,
    logs: Arc<Mutex<LogRingBuffer>>,
) -> Result<(), AetherError> {
    let (log_tx, log_rx) = mpsc::channel::<LogEvent>();
    let session_or_err = pty::spawn(&binary, &data_dir, profile.clone(), log_tx);
    let session = match session_or_err {
        Ok(session) => session,
        Err(e) => {
            // Must not leave the state machine stuck in Launching with no
            // process behind it. A spawn failure is an OS/environment-level
            // problem (not a network drop), so it is not auto-retried —
            // retrying blindly here would just mask a real setup issue.
            set_state_and_emit(
                &app,
                &manager,
                ConnectionState::Error { message: e.to_string(), phase: "launching".into() },
            );
            return Err(e);
        }
    };
    orphan::write_pid(&data_dir, session.pid());

    {
        let mut mgr = manager.lock().unwrap();
        mgr.session = Some(session);
        mgr.user_requested_stop = false;
    }

    // Forward every log line to the frontend's advanced/log panel and to
    // the structured log buffer as it arrives.
    {
        let app_for_logs = app.clone();
        let logs_for_structured = Arc::clone(&logs);
        std::thread::spawn(move || {
            for log in log_rx {
                let _ = app_for_logs.emit(LOG_EVENT, &log);
                // Also push to structured log buffer for categorization
                logs_for_structured.lock().unwrap().push_raw_line(&log.line);
            }
        });
    }

    {
        let app = app.clone();
        let manager = Arc::clone(&manager);
        let binary = binary.clone();
        let data_dir = data_dir.clone();
        std::thread::spawn(move || monitor_connect(app, manager, binary, data_dir, profile, logs));
    }

    Ok(())
}

/// Common landing spot for every unexpected failure (process exit before
/// connecting, scan timeout, or process exit after being connected) that
/// was NOT a user-requested disconnect. Uses the strategy engine to
/// escalate through fallback strategies with exponential backoff before
/// giving up with a real `Error`.
fn handle_unexpected_failure(
    app: AppHandle,
    manager: Arc<Mutex<AetherManager>>,
    binary: PathBuf,
    data_dir: PathBuf,
    failure_message: String,
    phase: &'static str,
    logs: Arc<Mutex<LogRingBuffer>>,
) {
    let (attempt, max_attempts, next_strategy, reason, strategy_label) = {
        let mut mgr = manager.lock().unwrap();
        if mgr.user_requested_stop {
            // request_disconnect is already handling this exit; don't race
            // it with a retry or an Error state it didn't ask for.
            return;
        }
        mgr.session = None;

        // Get recent log lines for failure analysis
        let recent_lines: Vec<String> = logs
            .lock()
            .unwrap()
            .recent(20)
            .iter()
            .map(|e| e.message.clone())
            .collect();

        let duration_ms = now_millis().saturating_sub(mgr.lineage_started_at);

        // Ask the strategy queue to analyze the failure and escalate.
        // Use take() to temporarily move the queue out, avoiding borrow
        // conflicts between the mutable borrow on strategy_queue and the
        // separate access to retry_count.
        let mut queue = mgr.strategy_queue.take();
        let result = if let Some(ref mut q) = queue {
            let r = q.record_failure(phase, failure_message.clone(), duration_ms, &recent_lines);
            // Consume the reference from record_failure to release the borrow on q,
            // then we can safely call total_strategies().
            let next_data = r.map(|n| (n.profile.clone(), n.label.clone(), n.reason.clone()));
            let total = q.total_strategies();
            next_data.map(|(profile, label, reason)| (profile, label, reason, total))
        } else {
            None
        };
        mgr.strategy_queue = queue;

        match result {
            Some((profile, label, reason, total)) => {
                mgr.retry_count += 1;
                let attempt = mgr.retry_count;
                let max = total as u32 * 2;
                (attempt, max, Some(profile), reason, Some(label))
            }
            None => {
                let attempt = mgr.retry_count;
                let max = mgr.strategy_queue.as_ref().map_or(0, |q| q.total_strategies()) as u32 * 2;
                (attempt, max, None, String::new(), None)
            }
        }
    };

    let data_dir_clone = data_dir.clone();

    if next_strategy.is_none() || attempt > max_attempts {
        // Record error in session history
        let profile = manager
            .lock()
            .unwrap()
            .active_profile
            .clone()
            .unwrap_or_default();
        session::save_error(
            &data_dir_clone,
            manager.lock().unwrap().lineage_started_at,
            &format!("{:?}", profile.protocol),
            &reason,
            &failure_message,
        );

        set_state_and_emit(
            &app,
            &manager,
            ConnectionState::Error {
                message: format!("{failure_message} (exhausted all connection strategies)"),
                phase: phase.into(),
            },
        );
        return;
    }

    let next_profile = next_strategy.unwrap();

    // Emit strategy event so frontend knows what's happening
    let _ = app.emit(
        STRATEGY_EVENT,
        &StrategyEvent {
            strategy: strategy::ConnectionStrategy {
                profile: next_profile.clone(),
                label: strategy_label.clone().unwrap_or_default(),
                reason: reason.clone(),
            },
            reason: reason.clone(),
            attempt,
            timestamp: now_millis(),
        },
    );

    emit_structured_log(
        &app,
        &logs,
        crate::logs::LogCategory::Network,
        "connection-engine",
        format!("Strategy #{attempt}: {reason}"),
    );

    set_state_and_emit(
        &app,
        &manager,
        ConnectionState::Reconnecting {
            attempt,
            max_attempts,
            reason: Some(reason),
            strategy_label,
        },
    );

    let backoff = strategy::backoff_duration(attempt - 1);
    std::thread::spawn(move || {
        std::thread::sleep(backoff);
        {
            let mgr = manager.lock().unwrap();
            if mgr.user_requested_stop {
                return;
            }
        }
        set_state_and_emit(&app, &manager, ConnectionState::Launching);
        // Update the active profile to the new strategy's profile
        {
            let mut mgr = manager.lock().unwrap();
            mgr.active_profile = Some(next_profile.clone());
        }
        emit_structured_log(
            &app,
            &logs,
            crate::logs::LogCategory::Info,
            "connection-engine",
            format!("Retrying with new strategy after {:.1}s backoff", backoff.as_secs_f64()),
        );
        // spawn_and_monitor already lands its own failure in Error/retry —
        // nothing further to do with its Result here.
        let _ = spawn_and_monitor(app, manager, binary, data_dir, next_profile, logs);
    });
}

fn monitor_connect(
    app: AppHandle,
    manager: Arc<Mutex<AetherManager>>,
    binary: PathBuf,
    data_dir: PathBuf,
    profile: ConnectionProfile,
    logs: Arc<Mutex<LogRingBuffer>>,
) {
    let deadline = Instant::now() + status::connect_timeout(&profile.scan_mode);
    let socks = status::parse_bind_address(&profile.bind_address);
    let mut announced_connecting = false;

    loop {
        std::thread::sleep(Duration::from_millis(400));
        let mut mgr = manager.lock().unwrap();
        if mgr.user_requested_stop {
            return;
        }

        if let Some(exit) = mgr.session.as_mut().and_then(|s| s.try_wait()) {
            mgr.session = None;
            drop(mgr);
            handle_unexpected_failure(
                app,
                manager,
                binary,
                data_dir,
                format!("Aether exited before connecting ({exit})"),
                "connecting",
                logs,
            );
            return;
        }

        if !announced_connecting {
            let done = mgr.session.as_ref().map(|s| s.prompts_done()).unwrap_or(false);
            if done {
                mgr.state = ConnectionState::Connecting;
                let new_state = mgr.state.clone();
                drop(mgr);
                let _ = app.emit(STATUS_EVENT, &new_state);
                announced_connecting = true;
                continue;
            }
        }

        if status::port_is_live(&socks) {
            let strategy_label = mgr.current_strategy_label();
            let new_state = ConnectionState::Connected {
                socks_addr: profile.bind_address.clone(),
                connected_at_ms: now_millis(),
            };
            mgr.state = new_state.clone();
            // Proven working — a future drop earns a fresh full retry budget
            // rather than inheriting whatever it took to get here.
            mgr.retry_count = 0;
            drop(mgr);

            let _ = app.emit(STATUS_EVENT, &new_state);

            // Update live stats
            {
                let state = app.state::<crate::state::AppState>();
                if let Ok(mut stats) = state.live_stats.lock() {
                    stats.connected_at_ms = Some(now_millis());
                    stats.current_protocol = Some(format!("{:?}", profile.protocol));
                    stats.current_scan_mode = Some(format!("{:?}", profile.scan_mode));
                    stats.socks_port = Some(socks.port());
                    stats.current_strategy_label = strategy_label.clone();
                    stats.reconnect_count = 0;
                    let _ = app.emit(
                        crate::events::STATS_EVENT,
                        &crate::events::StatsEvent {
                            stats: stats.clone(),
                            timestamp: now_millis(),
                        },
                    );
                };
            }

            // Persist session for crash recovery
            let data_dir_clone = data_dir.clone();
            session::save_connected_session(
                &data_dir_clone,
                &profile,
                &strategy_label.unwrap_or_default(),
                &profile.bind_address,
                now_millis(),
                0,
            );

            emit_structured_log(
                &app,
                &logs,
                crate::logs::LogCategory::Info,
                "connection-engine",
                "Connection established successfully".to_string(),
            );

            // Only persisted as "last successful" once actually proven to
            // work, never on a mere attempt (see profiles::save's doc-comment).
            profiles::save(&app, &profile);
            monitor_connected(app, manager, binary, data_dir, profile, logs);
            return;
        }

        if Instant::now() >= deadline {
            if let Some(session) = mgr.session.as_mut() {
                session.kill();
            }
            mgr.session = None;
            drop(mgr);
            handle_unexpected_failure(
                app,
                manager,
                binary,
                data_dir,
                "Timed out waiting for Aether to find a working route".into(),
                "connecting",
                logs,
            );
            return;
        }
    }
}

/// Watches an established connection purely for an unexpected process exit —
/// there is no polling needed beyond that once `Connected` is reached.
fn monitor_connected(
    app: AppHandle,
    manager: Arc<Mutex<AetherManager>>,
    binary: PathBuf,
    data_dir: PathBuf,
    _profile: ConnectionProfile,
    logs: Arc<Mutex<LogRingBuffer>>,
) {
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let mut mgr = manager.lock().unwrap();
        if mgr.user_requested_stop {
            return;
        }
        if let Some(exit) = mgr.session.as_mut().and_then(|s| s.try_wait()) {
            mgr.session = None;
            drop(mgr);
            emit_structured_log(
                &app,
                &logs,
                crate::logs::LogCategory::Warning,
                "connection-engine",
                format!("Connection lost unexpectedly ({exit})"),
            );
            handle_unexpected_failure(
                app,
                manager,
                binary,
                data_dir,
                format!("Lost connection unexpectedly ({exit})"),
                "connected",
                logs,
            );
            return;
        }
    }
}

pub fn request_disconnect(app: &AppHandle, manager: &Arc<Mutex<AetherManager>>) -> Result<(), AetherError> {
    let _data_dir = app_data_dir(app);
    let logs = app.state::<crate::state::AppState>().logs.clone();

    let had_session = {
        let mut mgr = manager.lock().unwrap();
        // Reconnecting has no live session (the old one already exited; the
        // retry's replacement hasn't spawned yet) — still a valid thing to
        // cancel, it just means there's nothing to send Ctrl-C to.
        let reconnecting = matches!(mgr.state, ConnectionState::Reconnecting { .. });
        if mgr.session.is_none() && !reconnecting {
            return Err(AetherError::NotConnected);
        }
        mgr.user_requested_stop = true;
        mgr.retry_count = 0;
        if let Some(session) = mgr.session.as_ref() {
            session.send_ctrl_c();
        }
        mgr.session.is_some()
    };

    if !had_session {
        // Mid-backoff: the retry thread checks user_requested_stop (just set
        // above) before respawning, so setting the flag is enough — there is
        // no process to wait on, so reflect Idle immediately.
        set_state_and_emit(app, manager, ConnectionState::Idle);
        return Ok(());
    }

    set_state_and_emit(app, manager, ConnectionState::Disconnecting);

    let app = app.clone();
    let manager = Arc::clone(manager);
    std::thread::spawn(move || {
        let deadline = Instant::now() + status::GRACEFUL_SHUTDOWN_GRACE;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut mgr = manager.lock().unwrap();
            let exited = mgr.session.as_mut().and_then(|s| s.try_wait()).is_some();
            if exited || Instant::now() >= deadline {
                if !exited {
                    if let Some(session) = mgr.session.as_mut() {
                        session.kill();
                    }
                }
                // Record clean disconnect in session history
                if let Some(ref profile) = mgr.active_profile {
                    session::save_clean_disconnect(
                        &app_data_dir(&app),
                        mgr.lineage_started_at,
                        &format!("{:?}", profile.protocol),
                        &mgr.current_strategy_label().unwrap_or_default(),
                    );
                }
                mgr.session = None;
                mgr.user_requested_stop = false;
                mgr.strategy_queue = None;
                mgr.active_profile = None;
                drop(mgr);
                orphan::clear_pid(&app_data_dir(&app));

                // Clear live stats
                {
                    let state = app.state::<crate::state::AppState>();
                    if let Ok(mut stats) = state.live_stats.lock() {
                        *stats = LiveStats::default();
                    };
                }

                emit_structured_log(
                    &app,
                    &logs,
                    crate::logs::LogCategory::Info,
                    "connection-engine",
                    "Disconnected cleanly".to_string(),
                );

                set_state_and_emit(&app, &manager, ConnectionState::Idle);
                return;
            }
        }
    });

    Ok(())
}

/// Called from `RunEvent::Exit` — the app is quitting regardless, so this
/// blocks briefly rather than spawning a thread, and skips emitting events
/// nobody is left to receive.
pub fn shutdown_blocking(manager: &Arc<Mutex<AetherManager>>, data_dir: &Path) {
    let mut mgr = manager.lock().unwrap();
    if let Some(session) = mgr.session.as_mut() {
        session.send_ctrl_c();
        std::thread::sleep(Duration::from_millis(500));
        session.kill();
    }
    mgr.session = None;
    drop(mgr);
    orphan::clear_pid(data_dir);
}
