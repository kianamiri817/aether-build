use crate::aether::strategy::ConnectionStrategy;
use crate::diagnostics::ProbeResult;
use crate::state::LiveStats;
use serde::Serialize;

pub const STATUS_EVENT: &str = "aether://status";
pub const LOG_EVENT: &str = "aether://log";
pub const STRUCTURED_LOG_EVENT: &str = "aether://structured-log";
pub const DIAGNOSTICS_EVENT: &str = "aether://diagnostics";
pub const STATS_EVENT: &str = "aether://stats";
pub const STRATEGY_EVENT: &str = "aether://strategy";

#[derive(Serialize, Clone, Debug)]
pub struct LogEvent {
    pub line: String,
    /// Milliseconds since UNIX_EPOCH — avoids pulling in a date/time crate
    /// just to format a value the frontend can turn into a Date() itself.
    pub timestamp: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct DiagnosticsEvent {
    pub probe_results: Vec<ProbeResult>,
    pub timestamp: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct StatsEvent {
    pub stats: LiveStats,
    pub timestamp: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct StrategyEvent {
    pub strategy: ConnectionStrategy,
    pub reason: String,
    pub attempt: u32,
    pub timestamp: u64,
}

pub fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
