use crate::aether::AetherManager;
use crate::diagnostics::DiagnosticEngine;
use crate::logs::LogRingBuffer;
use serde::Serialize;
use std::sync::{Arc, Mutex};

/// Mirrors the state machine in the approved plan: Idle -> Launching (PTY
/// spawned, answering prompts) -> Connecting (prompts done, waiting on the
/// SOCKS5 port to come alive) -> Connected. Any abnormal exit or timeout
/// from Launching/Connecting/Connected goes to Error rather than a separate
/// Disconnected state — a clean user-requested stop returns to Idle instead.
///
/// `Reconnecting` is the one addition: an unexpected exit or timeout that
/// wasn't user-requested retries automatically (see aether/mod.rs's
/// `handle_unexpected_failure`) rather than dropping straight to Error —
/// this is the brief backoff wait before a fresh Launching begins, shown
/// distinctly so the user knows it's a retry, not a first attempt.
#[derive(Serialize, Clone, Debug)]
#[serde(tag = "state")]
pub enum ConnectionState {
    Idle,
    Launching,
    Connecting,
    /// `connected_at_ms` is an absolute UNIX-epoch timestamp (ms) rather than
    /// a pre-computed elapsed duration, so the frontend can render a live-
    /// updating session timer without needing another event from the backend.
    Connected { socks_addr: String, connected_at_ms: u64 },
    Reconnecting {
        attempt: u32,
        max_attempts: u32,
        /// Human-readable reason for the current strategy, e.g.
        /// "UDP may be blocked — switching MASQUE to HTTP/2 (TCP)".
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        /// Label of the strategy being tried, e.g. "MASQUE (auto) / Balanced + HTTP/2".
        #[serde(skip_serializing_if = "Option::is_none")]
        strategy_label: Option<String>,
    },
    Disconnecting,
    Error { message: String, phase: String },
}

/// Live connection statistics emitted periodically while connected.
#[derive(Serialize, Clone, Debug, Default)]
pub struct LiveStats {
    pub connected_at_ms: Option<u64>,
    pub current_protocol: Option<String>,
    pub gateway: Option<String>,
    pub latency_ms: Option<u64>,
    pub socks_port: Option<u16>,
    pub current_scan_mode: Option<String>,
    pub reconnect_count: u32,
    pub current_strategy_label: Option<String>,
    pub bytes_sent: Option<u64>,
    pub bytes_received: Option<u64>,
}

pub struct AppState {
    pub manager: Arc<Mutex<AetherManager>>,
    pub logs: Arc<Mutex<LogRingBuffer>>,
    pub diagnostics: Arc<Mutex<DiagnosticEngine>>,
    pub live_stats: Arc<Mutex<LiveStats>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            manager: Arc::new(Mutex::new(AetherManager::new())),
            logs: Arc::new(Mutex::new(LogRingBuffer::new(2000))),
            diagnostics: Arc::new(Mutex::new(DiagnosticEngine::new())),
            live_stats: Arc::new(Mutex::new(LiveStats::default())),
        }
    }
}
