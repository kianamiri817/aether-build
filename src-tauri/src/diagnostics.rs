use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};
use tauri::Manager;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProbeStatus {
    Ok,
    Warning,
    Error,
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProbeResult {
    pub name: String,
    pub status: ProbeStatus,
    pub message: String,
    pub recommendation: String,
    pub details: HashMap<String, String>,
}

pub struct DiagnosticEngine {
    results: Vec<ProbeResult>,
}

impl DiagnosticEngine {
    pub fn new() -> Self {
        Self { results: Vec::new() }
    }

    /// Run all diagnostic probes and return results. Probes run sequentially
    /// since each is fast (sub-second) and we want ordered output.
    pub fn run_all(&mut self) -> Vec<ProbeResult> {
        self.results.clear();
        self.results.push(probe_udp());
        self.results.push(probe_quic());
        self.results.push(probe_dns());
        self.results.push(probe_socks_port());
        self.results.push(probe_tcp_connectivity());
        self.results.clone()
    }

    pub fn results(&self) -> &[ProbeResult] {
        &self.results
    }

    pub fn has_warnings_or_errors(&self) -> bool {
        self.results
            .iter()
            .any(|r| r.status == ProbeStatus::Warning || r.status == ProbeStatus::Error)
    }
}

/// Probe: Can we send/receive a UDP packet?
fn probe_udp() -> ProbeResult {
    let mut details = HashMap::new();
    let target: SocketAddr = "8.8.8.8:53".parse().unwrap();
    details.insert("target".to_string(), target.to_string());

    let start = Instant::now();
    match UdpSocket::bind("0.0.0.0:0") {
        Ok(socket) => {
            if socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .is_err()
            {
                return ProbeResult {
                    name: "UDP Connectivity".to_string(),
                    status: ProbeStatus::Unknown,
                    message: "Could not configure UDP socket".to_string(),
                    recommendation: "Check system network settings".to_string(),
                    details,
                };
            }
            // Send a DNS query packet (minimal valid DNS query)
            let query: [u8; 28] = [
                0x00, 0x01, // Transaction ID
                0x01, 0x00, // Flags: standard query
                0x00, 0x01, // Questions: 1
                0x00, 0x00, // Answers: 0
                0x00, 0x00, // Authority: 0
                0x00, 0x00, // Additional: 0
                // Query: google.com
                0x06, b'g', b'o', b'o', b'g', b'l', b'e',
                0x03, b'c', b'o', b'm',
                0x00,       // Root
                0x00, 0x01, // Type A
                0x00, 0x01, // Class IN
            ];
            match socket.send_to(&query, target) {
                Ok(_) => {
                    let mut buf = [0u8; 512];
                    match socket.recv(&mut buf) {
                        Ok(_) => {
                            let elapsed = start.elapsed().as_millis() as u64;
                            details.insert("latency_ms".to_string(), elapsed.to_string());
                            ProbeResult {
                                name: "UDP Connectivity".to_string(),
                                status: ProbeStatus::Ok,
                                message: "UDP is working normally".to_string(),
                                recommendation: String::new(),
                                details,
                            }
                        }
                        Err(_) => {
                            let elapsed = start.elapsed().as_millis() as u64;
                            details.insert("latency_ms".to_string(), elapsed.to_string());
                            ProbeResult {
                                name: "UDP Connectivity".to_string(),
                                status: ProbeStatus::Warning,
                                message: "UDP packet sent but no response received — UDP may be blocked or filtered".to_string(),
                                recommendation: "MASQUE over HTTP/2 (TCP) will be used as fallback".to_string(),
                                details,
                            }
                        }
                    }
                }
                Err(_) => {
                    ProbeResult {
                        name: "UDP Connectivity".to_string(),
                        status: ProbeStatus::Error,
                        message: "Could not send UDP packet — UDP appears blocked by your network".to_string(),
                        recommendation: "Automatically switching to TCP-based transports (HTTP/2)".to_string(),
                        details,
                    }
                }
            }
        }
        Err(e) => {
            details.insert("error".to_string(), e.to_string());
            ProbeResult {
                name: "UDP Connectivity".to_string(),
                status: ProbeStatus::Error,
                message: "Could not create UDP socket".to_string(),
                recommendation: "Check firewall and network settings".to_string(),
                details,
            }
        }
    }
}

/// Probe: Can we reach a QUIC endpoint?
fn probe_quic() -> ProbeResult {
    let mut details = HashMap::new();
    // QUIC runs over UDP, so if UDP works, QUIC likely works.
    // We probe by attempting a TCP connection to a known QUIC endpoint's
    // fallback port — if even TCP fails, the network is heavily restricted.
    let target: SocketAddr = "1.1.1.1:443".parse().unwrap();
    details.insert("target".to_string(), target.to_string());

    let start = Instant::now();
    match TcpStream::connect_timeout(&target, Duration::from_secs(3)) {
        Ok(_) => {
            let elapsed = start.elapsed().as_millis() as u64;
            details.insert("latency_ms".to_string(), elapsed.to_string());
            ProbeResult {
                name: "QUIC/HTTPS Endpoint".to_string(),
                status: ProbeStatus::Ok,
                message: "Cloudflare endpoint reachable — QUIC should work if UDP is available".to_string(),
                recommendation: String::new(),
                details,
            }
        }
        Err(e) => {
            details.insert("error".to_string(), e.to_string());
            ProbeResult {
                name: "QUIC/HTTPS Endpoint".to_string(),
                status: ProbeStatus::Warning,
                message: "Could not reach Cloudflare endpoint — QUIC may be blocked".to_string(),
                recommendation: "TCP transports will be preferred automatically".to_string(),
                details,
            }
        }
    }
}

/// Probe: DNS resolution
fn probe_dns() -> ProbeResult {
    use std::net::ToSocketAddrs;
    let mut details = HashMap::new();

    let targets = [("google.com", "Google"), ("cloudflare.com", "Cloudflare")];
    let mut failures = 0;
    let mut total = 0;

    for (host, label) in targets {
        total += 1;
        let start = Instant::now();
        match format!("{host}:443").to_socket_addrs() {
            Ok(addrs) => {
                let addr = addrs.into_iter().next();
                let elapsed = start.elapsed().as_millis() as u64;
                if let Some(a) = addr {
                    details.insert(
                        format!("{label}_latency_ms"),
                        elapsed.to_string(),
                    );
                    details.insert(format!("{label}_resolved"), a.to_string());
                }
            }
            Err(_) => {
                failures += 1;
                details.insert(format!("{label}_error"), "resolution failed".to_string());
            }
        }
    }

    if failures == 0 {
        ProbeResult {
            name: "DNS Resolution".to_string(),
            status: ProbeStatus::Ok,
            message: "DNS resolution is working normally".to_string(),
            recommendation: String::new(),
            details,
        }
    } else if failures < total {
        ProbeResult {
            name: "DNS Resolution".to_string(),
            status: ProbeStatus::Warning,
            message: format!(
                "DNS partially failing ({failures}/{total} lookups failed)"
            ),
            recommendation:
                "Some domains may not resolve — connection may take longer".to_string(),
            details,
        }
    } else {
        ProbeResult {
            name: "DNS Resolution".to_string(),
            status: ProbeStatus::Error,
            message: "DNS resolution is failing — cannot resolve any domains".to_string(),
            recommendation:
                "Check DNS settings and network configuration".to_string(),
            details,
        }
    }
}

/// Probe: Is the SOCKS5 port available?
fn probe_socks_port() -> ProbeResult {
    let mut details = HashMap::new();
    let port: SocketAddr = "127.0.0.1:1819".parse().unwrap();
    details.insert("port".to_string(), "1819".to_string());

    match TcpStream::connect_timeout(&port, Duration::from_millis(200)) {
        Ok(_) => {
            details.insert("status".to_string(), "occupied".to_string());
            ProbeResult {
                name: "SOCKS5 Port".to_string(),
                status: ProbeStatus::Warning,
                message: "Port 1819 is already in use — another Aether instance may be running".to_string(),
                recommendation: "Close the other instance, or change the SOCKS5 port in settings".to_string(),
                details,
            }
        }
        Err(_) => {
            details.insert("status".to_string(), "available".to_string());
            ProbeResult {
                name: "SOCKS5 Port".to_string(),
                status: ProbeStatus::Ok,
                message: "Port 1819 is available".to_string(),
                recommendation: String::new(),
                details,
            }
        }
    }
}

/// Probe: General TCP connectivity
fn probe_tcp_connectivity() -> ProbeResult {
    let mut details = HashMap::new();
    let targets: Vec<(&str, SocketAddr)> = vec![
        ("Google", "142.250.80.46:443".parse().unwrap()),
        ("Cloudflare", "1.1.1.1:443".parse().unwrap()),
    ];

    let mut successes = 0;
    let mut total_latency: u64 = 0;

    for (label, addr) in &targets {
        let start = Instant::now();
        match TcpStream::connect_timeout(addr, Duration::from_secs(3)) {
            Ok(_) => {
                successes += 1;
                let elapsed = start.elapsed().as_millis() as u64;
                total_latency += elapsed;
                details.insert(format!("{label}_latency_ms"), elapsed.to_string());
            }
            Err(e) => {
                details.insert(format!("{label}_error"), e.to_string());
            }
        }
    }

    let total = targets.len();
    if successes > 0 {
        let avg_latency = total_latency / successes as u64;
        details.insert("avg_latency_ms".to_string(), avg_latency.to_string());
        ProbeResult {
            name: "TCP Connectivity".to_string(),
            status: if successes == total {
                ProbeStatus::Ok
            } else {
                ProbeStatus::Warning
            },
            message: if successes == total {
                "TCP connectivity is normal".to_string()
            } else {
                format!("Partial TCP connectivity ({successes}/{total} targets reachable)")
            },
            recommendation: if successes < total {
                "Some network endpoints are unreachable — connection may be slower".to_string()
            } else {
                String::new()
            },
            details,
        }
    } else {
        ProbeResult {
            name: "TCP Connectivity".to_string(),
            status: ProbeStatus::Error,
            message: "Cannot reach any external TCP endpoints — network may be restricted".to_string(),
            recommendation:
                "Check your internet connection and firewall settings".to_string(),
            details,
        }
    }
}

/// Generate a comprehensive diagnostics report as a text file.
/// Returns the path to the saved report file.
pub async fn export_report(app: &tauri::AppHandle) -> Result<String, crate::error::AetherError> {
    use crate::binary;
    use crate::state::AppState;
    use sysinfo::System;

    let mut report = String::new();
    report.push_str("=== Aether-GUI Diagnostics Report ===\n\n");

    // System info
    let sys = System::new_all();
    report.push_str(&format!("OS: {} {}\n", System::name().unwrap_or_default(), System::os_version().unwrap_or_default()));
    report.push_str(&format!("Architecture: {:?}\n", std::env::consts::ARCH));
    report.push_str(&format!("Hostname: {:?}\n", System::host_name().unwrap_or_default()));
    report.push_str(&format!("Total Memory: {} MB\n", sys.total_memory() / 1024 / 1024));
    report.push_str("\n");

    // Binary info
    match binary::get_binary_info(app) {
        Ok(info) => {
            report.push_str("=== Aether Binary ===\n");
            report.push_str(&format!("Version: {}\n", info.version));
            report.push_str(&format!("Path: {}\n", info.path));
            report.push_str(&format!("Checksum: {}\n", info.checksum));
            report.push_str(&format!("Size: {} bytes\n", info.size));
        }
        Err(e) => {
            report.push_str(&format!("Binary info unavailable: {e}\n"));
        }
    }
    report.push_str(&format!("GUI Version: {}\n", env!("CARGO_PKG_VERSION")));
    report.push_str("\n");

    // Diagnostic probes
    let state = app.state::<AppState>();
    let probe_results: Vec<ProbeResult> = {
        let engine = state.diagnostics.lock().map_err(|e| crate::error::AetherError::Internal(e.to_string()))?;
        engine.results().to_vec()
    };
    report.push_str("=== Network Diagnostics ===\n");
    for probe in &probe_results {
        report.push_str(&format!("[{:?}] {}: {}\n", probe.status, probe.name, probe.message));
        if !probe.recommendation.is_empty() {
            report.push_str(&format!("  Recommendation: {}\n", probe.recommendation));
        }
    }
    report.push_str("\n");

    // Connection history
    let data_dir = app.path().app_data_dir().map_err(|e| crate::error::AetherError::Internal(e.to_string()))?;
    let history = crate::session::get_history(&data_dir);
    report.push_str("=== Connection History ===\n");
    if history.is_empty() {
        report.push_str("No connection history.\n");
    } else {
        for record in history.iter().rev().take(20) {
            let status = if record.success { "SUCCESS" } else { "FAILED" };
            report.push_str(&format!(
                "[{status}] {} via {} ({}s)\n",
                record.protocol_used,
                record.strategy_used,
                record.duration_secs.unwrap_or(0)
            ));
            if let Some(ref err) = record.error {
                report.push_str(&format!("  Error: {err}\n"));
            }
        }
    }
    report.push_str("\n");

    // Recent logs
    let logs = state.logs.lock().map_err(|e| crate::error::AetherError::Internal(e.to_string()))?;
    report.push_str("=== Recent Logs (last 100) ===\n");
    for entry in logs.recent(100) {
        report.push_str(&format!(
            "[{}] [{}] [{}] {}\n",
            entry.timestamp,
            entry.category.as_str(),
            entry.source,
            entry.message
        ));
    }

    // Save report
    let report_path = data_dir.join("diagnostics-report.txt");
    std::fs::write(&report_path, &report).map_err(|e| crate::error::AetherError::ReportFailed(e.to_string()))?;

    Ok(report_path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_starts_empty() {
        let engine = DiagnosticEngine::new();
        assert!(engine.results().is_empty());
    }

    #[test]
    fn probe_udp_returns_result() {
        let result = probe_udp();
        assert_eq!(result.name, "UDP Connectivity");
        assert!(!result.message.is_empty());
    }

    #[test]
    fn probe_dns_returns_result() {
        let result = probe_dns();
        assert_eq!(result.name, "DNS Resolution");
        assert!(!result.message.is_empty());
    }

    #[test]
    fn probe_socks_port_returns_result() {
        let result = probe_socks_port();
        assert_eq!(result.name, "SOCKS5 Port");
        assert!(!result.message.is_empty());
    }

    #[test]
    fn probe_tcp_returns_result() {
        let result = probe_tcp_connectivity();
        assert_eq!(result.name, "TCP Connectivity");
        assert!(!result.message.is_empty());
    }
}
