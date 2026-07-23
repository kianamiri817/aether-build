use super::profiles::{ConnectionProfile, MasqueNoize, Protocol, ScanMode, WgNoize};
use crate::events::now_millis;
use serde::Serialize;
use std::collections::VecDeque;

/// A single connection attempt configuration derived from the user's base
/// profile. The strategy engine escalates through these when failures
/// accumulate, modifying one dimension at a time to isolate the problem.
#[derive(Serialize, Clone, Debug)]
pub struct ConnectionStrategy {
    pub profile: ConnectionProfile,
    pub label: String,
    pub reason: String,
}

/// Records one failed connection attempt for the failure analyzer.
#[derive(Clone, Debug)]
pub struct FailureRecord {
    pub timestamp: u64,
    pub strategy_index: usize,
    pub phase: &'static str,
    pub message: String,
    pub duration_ms: u64,
    pub suspected_cause: FailureCause,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub enum FailureCause {
    Unknown,
    UdpBlocked,
    DnsFailure,
    GatewayUnreachable,
    PortConflict,
    ScanTimeout,
    ProcessCrash,
    Timeout,
}

impl FailureCause {
    pub fn human_message(&self) -> &'static str {
        match self {
            FailureCause::Unknown => "An unknown error occurred.",
            FailureCause::UdpBlocked => "UDP appears blocked by your network.",
            FailureCause::DnsFailure => "DNS resolution is failing.",
            FailureCause::GatewayUnreachable => "No reachable gateways found.",
            FailureCause::PortConflict => "The SOCKS5 port is already in use.",
            FailureCause::ScanTimeout => "Route scanning timed out without finding a working route.",
            FailureCause::ProcessCrash => "The Aether process exited unexpectedly.",
            FailureCause::Timeout => "The connection attempt timed out.",
        }
    }
}

/// Maintains an ordered queue of connection strategies and a history of
/// failures. On each failure the engine analyzes the cause and either
/// retries the same strategy (transient) or escalates to the next one
/// (systematic).
pub struct StrategyQueue {
    strategies: VecDeque<ConnectionStrategy>,
    current_index: usize,
    failure_history: Vec<FailureRecord>,
    base_profile: ConnectionProfile,
}

impl StrategyQueue {
    /// Build a new queue from the user's chosen profile. The queue starts
    /// with the user's exact choice and escalates through variants.
    pub fn new(base_profile: ConnectionProfile) -> Self {
        let mut strategies = VecDeque::new();
        Self::build_strategy_queue(&base_profile, &mut strategies);
        Self {
            strategies,
            current_index: 0,
            failure_history: Vec::new(),
            base_profile,
        }
    }

    pub fn current(&self) -> &ConnectionStrategy {
        &self.strategies[self.current_index]
    }

    pub fn current_profile(&self) -> &ConnectionProfile {
        &self.current().profile
    }

    pub fn current_label(&self) -> &str {
        &self.current().label
    }

    pub fn attempt_number(&self) -> u32 {
        (self.failure_history.len() as u32) + 1
    }

    pub fn total_strategies(&self) -> usize {
        self.strategies.len()
    }

    pub fn failure_history(&self) -> &[FailureRecord] {
        &self.failure_history
    }

    /// Record a failure and decide whether to escalate. Returns the next
    /// strategy to try, or `None` if all strategies are exhausted.
    pub fn record_failure(
        &mut self,
        phase: &'static str,
        message: String,
        duration_ms: u64,
        recent_log_lines: &[String],
    ) -> Option<&ConnectionStrategy> {
        let cause = Self::analyze_failure(recent_log_lines, phase, duration_ms);

        let record = FailureRecord {
            timestamp: now_millis(),
            strategy_index: self.current_index,
            phase,
            message,
            duration_ms,
            suspected_cause: cause.clone(),
        };
        self.failure_history.push(record);

        // Decide whether to escalate based on failure pattern
        let should_escalate = self.should_escalate(&cause);

        if should_escalate && self.current_index + 1 < self.strategies.len() {
            self.current_index += 1;
        }

        if self.current_index < self.strategies.len() {
            Some(self.current())
        } else {
            None // All strategies exhausted
        }
    }

    /// Determine if we should move to the next strategy based on the
    /// failure cause and history.
    fn should_escalate(&self, cause: &FailureCause) -> bool {
        // Port conflicts never benefit from retrying the same config
        if *cause == FailureCause::PortConflict {
            return false; // Same port won't magically free itself
        }

        // Process crashes and unknown errors: escalate after 1 retry
        // of the same strategy
        let same_strategy_failures = self
            .failure_history
            .iter()
            .filter(|f| f.strategy_index == self.current_index)
            .count();

        match cause {
            FailureCause::UdpBlocked => {
                // UDP blocked → definitely escalate (HTTP/2 or protocol switch)
                true
            }
            FailureCause::DnsFailure => {
                // DNS issues might be transient; retry once, then escalate
                same_strategy_failures >= 1
            }
            FailureCause::ScanTimeout => {
                // Scan timed out → escalate to more thorough scan or different protocol
                same_strategy_failures >= 1
            }
            FailureCause::ProcessCrash => {
                // Crash → might be transient; retry once
                same_strategy_failures >= 1
            }
            FailureCause::GatewayUnreachable => {
                // No gateways → escalate after one retry
                same_strategy_failures >= 1
            }
            FailureCause::Timeout => {
                // Generic timeout → escalate after one retry
                same_strategy_failures >= 1
            }
            FailureCause::Unknown => {
                // Unknown → escalate after one retry
                same_strategy_failures >= 1
            }
            FailureCause::PortConflict => unreachable!("handled by early return above"),
        }
    }

    /// Analyze recent log lines to determine the likely cause of failure.
    fn analyze_failure(
        recent_log_lines: &[String],
        phase: &'static str,
        duration_ms: u64,
    ) -> FailureCause {
        // Check log content for diagnostic keywords
        let combined = recent_log_lines.join(" ").to_lowercase();

        if combined.contains("udp") && (combined.contains("blocked") || combined.contains("refused"))
        {
            return FailureCause::UdpBlocked;
        }

        if combined.contains("quic")
            && (combined.contains("failed") || combined.contains("timeout"))
        {
            return FailureCause::UdpBlocked;
        }

        if combined.contains("dns")
            && (combined.contains("failed") || combined.contains("timeout") || combined.contains("error"))
        {
            return FailureCause::DnsFailure;
        }

        if combined.contains("port") && combined.contains("in use") {
            return FailureCause::PortConflict;
        }

        if combined.contains("no route") || combined.contains("no gateway") {
            return FailureCause::GatewayUnreachable;
        }

        if combined.contains("budget") && combined.contains("exhausted") {
            return FailureCause::ScanTimeout;
        }

        // Phase-based heuristics
        if phase == "connecting" && duration_ms < 5000 {
            return FailureCause::ProcessCrash;
        }

        if phase == "connecting" {
            return FailureCause::ScanTimeout;
        }

        FailureCause::Unknown
    }

    /// Build the strategy escalation chain from the base profile.
    fn build_strategy_queue(
        base: &ConnectionProfile,
        queue: &mut VecDeque<ConnectionStrategy>,
    ) {
        // Strategy 1: User's exact profile (no modifications)
        queue.push_back(ConnectionStrategy {
            profile: base.clone(),
            label: Self::profile_label(base),
            reason: "Using your selected settings".to_string(),
        });

        // Strategy 2: If MASQUE, try HTTP/2 (UDP might be blocked)
        if matches!(base.protocol, Protocol::Auto | Protocol::Masque) && !base.masque_http2 {
            let mut p = base.clone();
            p.masque_http2 = true;
            queue.push_back(ConnectionStrategy {
                profile: p.clone(),
                label: format!("{} + HTTP/2", Self::profile_label(base)),
                reason: "UDP may be blocked — switching MASQUE to HTTP/2 (TCP)".to_string(),
            });
        }

        // Strategy 3: Escalate scan mode to Stealth
        if !matches!(base.scan_mode, ScanMode::Stealth | ScanMode::Ironclad) {
            let mut p = base.clone();
            p.scan_mode = ScanMode::Stealth;
            queue.push_back(ConnectionStrategy {
                profile: p.clone(),
                label: format!("{} + Stealth scan", Self::profile_label(&p)),
                reason: "Previous scan found no routes — trying a more thorough scan".to_string(),
            });
        }

        // Strategy 4: Escalate obfuscation
        match base.protocol {
            Protocol::Auto | Protocol::Masque => {
                if base.masque_noize != MasqueNoize::Gfw {
                    let mut p = base.clone();
                    p.masque_noize = MasqueNoize::Gfw;
                    queue.push_back(ConnectionStrategy {
                        profile: p.clone(),
                        label: format!("{} + GFW obfuscation", Self::profile_label(&p)),
                        reason:
                            "Traffic may be identified — escalating MASQUE obfuscation".to_string(),
                    });
                }
            }
            Protocol::Wireguard | Protocol::Gool => {
                if base.wg_noize != WgNoize::Aggressive {
                    let mut p = base.clone();
                    p.wg_noize = WgNoize::Aggressive;
                    queue.push_back(ConnectionStrategy {
                        profile: p.clone(),
                        label: format!("{} + Aggressive obfuscation", Self::profile_label(&p)),
                        reason:
                            "Traffic may be identified — escalating WireGuard obfuscation"
                                .to_string(),
                    });
                }
            }
        }

        // Strategy 5: Switch protocol family
        let alt_protocol = match base.protocol {
            Protocol::Auto | Protocol::Masque => Protocol::Wireguard,
            Protocol::Wireguard => Protocol::Masque,
            Protocol::Gool => Protocol::Masque,
        };
        let mut p = base.clone();
        p.protocol = alt_protocol.clone();
        queue.push_back(ConnectionStrategy {
            profile: p.clone(),
            label: format!("{} fallback", Self::profile_label(&p)),
            reason: format!(
                "Switching from {} to {} as a last resort",
                Self::protocol_name(&base.protocol),
                Self::protocol_name(&alt_protocol)
            ),
        });

        // Strategy 6: Alt protocol + HTTP/2 if MASQUE-based alt
        if matches!(alt_protocol, Protocol::Auto | Protocol::Masque) && !p.masque_http2 {
            let mut p2 = p.clone();
            p2.masque_http2 = true;
            queue.push_back(ConnectionStrategy {
                profile: p2,
                label: format!(
                    "{} + HTTP/2 fallback",
                    Self::profile_label(&p)
                ),
                reason: "Trying fallback protocol over TCP".to_string(),
            });
        }
    }

    fn profile_label(p: &ConnectionProfile) -> String {
        format!(
            "{} / {}",
            Self::protocol_name(&p.protocol),
            Self::scan_mode_name(&p.scan_mode)
        )
    }

    fn protocol_name(p: &Protocol) -> &'static str {
        match p {
            Protocol::Auto => "MASQUE (auto)",
            Protocol::Masque => "MASQUE",
            Protocol::Wireguard => "WireGuard",
            Protocol::Gool => "gool",
        }
    }

    fn scan_mode_name(m: &ScanMode) -> &'static str {
        match m {
            ScanMode::Turbo => "Turbo",
            ScanMode::Balanced => "Balanced",
            ScanMode::Thorough => "Thorough",
            ScanMode::Stealth => "Stealth",
            ScanMode::Ironclad => "Ironclad",
        }
    }
}

/// Compute exponential backoff with jitter for the given attempt number.
/// Attempt 1 = ~2s, attempt 2 = ~5s, attempt 3 = ~12s, etc.
pub fn backoff_duration(attempt: u32) -> std::time::Duration {
    use rand::Rng;
    let base_ms = match attempt {
        0 => 2000,
        1 => 5000,
        2 => 12000,
        3 => 25000,
        _ => 45000,
    };
    // Add ±25% jitter
    let jitter_range = base_ms / 4;
    let jitter = rand::thread_rng().gen_range(-jitter_range..=jitter_range);
    std::time::Duration::from_millis((base_ms + jitter) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_profile() -> ConnectionProfile {
        ConnectionProfile::default()
    }

    #[test]
    fn strategy_queue_starts_with_user_profile() {
        let queue = StrategyQueue::new(base_profile());
        assert_eq!(queue.current().label, "MASQUE (auto) / Balanced");
    }

    #[test]
    fn strategy_queue_escalates_http2_for_masque() {
        let queue = StrategyQueue::new(base_profile());
        let strategies: Vec<_> = queue.strategies.iter().collect();
        // Should have HTTP/2 variant as second strategy
        assert!(strategies[1].label.contains("HTTP/2"));
    }

    #[test]
    fn strategy_queue_includes_protocol_fallback() {
        let queue = StrategyQueue::new(base_profile());
        let strategies: Vec<_> = queue.strategies.iter().collect();
        // Should have a WireGuard fallback
        assert!(strategies.iter().any(|s| s.label.contains("WireGuard")));
    }

    #[test]
    fn udp_blocked_cause_escalates() {
        let mut queue = StrategyQueue::new(base_profile());
        let next = queue.record_failure(
            "connecting",
            "QUIC failed".into(),
            3000,
            &["QUIC handshake blocked".into()],
        );
        assert!(next.is_some());
        // Should have escalated to HTTP/2
        assert!(queue.current().label.contains("HTTP/2"));
    }

    #[test]
    fn port_conflict_does_not_escalate() {
        let mut queue = StrategyQueue::new(base_profile());
        let next = queue.record_failure(
            "launching",
            "port in use".into(),
            100,
            &["port 1819 is already in use".into()],
        );
        // Should NOT escalate — same port won't free itself
        assert!(next.is_some());
        assert_eq!(queue.current_index, 0);
    }

    #[test]
    fn backoff_increases_with_attempt() {
        let d0 = backoff_duration(0);
        let d1 = backoff_duration(1);
        let d2 = backoff_duration(2);
        // Base values: 2s < 5s < 12s, with jitter range
        assert!(d0.as_millis() < 3000);
        assert!(d1.as_millis() > 3000);
        assert!(d2.as_millis() > 8000);
    }

    #[test]
    fn analyze_failure_detects_udp_blocked() {
        let lines = vec!["[+] QUIC handshake failed".into(), "UDP blocked by ISP".into()];
        let cause = StrategyQueue::analyze_failure(&lines, "connecting", 5000);
        assert_eq!(cause, FailureCause::UdpBlocked);
    }

    #[test]
    fn analyze_failure_detects_port_conflict() {
        let lines = vec!["port 1819 is already in use by another process".into()];
        let cause = StrategyQueue::analyze_failure(&lines, "launching", 100);
        assert_eq!(cause, FailureCause::PortConflict);
    }

    #[test]
    fn analyze_failure_detects_scan_timeout() {
        let lines = vec!["budget exhausted".into()];
        let cause = StrategyQueue::analyze_failure(&lines, "connecting", 120000);
        assert_eq!(cause, FailureCause::ScanTimeout);
    }
}
