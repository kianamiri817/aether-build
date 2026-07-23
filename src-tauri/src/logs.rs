use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogCategory {
    Info,
    Network,
    Scan,
    Proxy,
    Security,
    Warning,
    Error,
}

impl LogCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            LogCategory::Info => "info",
            LogCategory::Network => "network",
            LogCategory::Scan => "scan",
            LogCategory::Proxy => "proxy",
            LogCategory::Security => "security",
            LogCategory::Warning => "warning",
            LogCategory::Error => "error",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StructuredLogEntry {
    pub timestamp: u64,
    pub category: LogCategory,
    pub message: String,
    pub source: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct LogFilter {
    pub categories: Option<Vec<LogCategory>>,
    pub source: Option<String>,
    pub search: Option<String>,
    pub since: Option<u64>,
}

pub struct LogRingBuffer {
    entries: VecDeque<StructuredLogEntry>,
    max_capacity: usize,
}

impl LogRingBuffer {
    pub fn new(max_capacity: usize) -> Self {
        Self {
            entries: VecDeque::with_capacity(max_capacity.min(4096)),
            max_capacity,
        }
    }

    pub fn push(&mut self, category: LogCategory, source: &str, message: String) {
        let entry = StructuredLogEntry {
            timestamp: crate::events::now_millis(),
            category,
            message,
            source: source.to_string(),
        };
        if self.entries.len() >= self.max_capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn push_raw_line(&mut self, line: &str) {
        let category = classify_line(line);
        let entry = StructuredLogEntry {
            timestamp: crate::events::now_millis(),
            category,
            message: line.to_string(),
            source: "aether".to_string(),
        };
        if self.entries.len() >= self.max_capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    pub fn query(&self, filter: &LogFilter) -> Vec<&StructuredLogEntry> {
        self.entries
            .iter()
            .filter(|e| {
                if let Some(ref cats) = filter.categories {
                    if !cats.contains(&e.category) {
                        return false;
                    }
                }
                if let Some(ref src) = filter.source {
                    if e.source != *src {
                        return false;
                    }
                }
                if let Some(ref search) = filter.search {
                    if !e.message.to_lowercase().contains(&search.to_lowercase()) {
                        return false;
                    }
                }
                if let Some(since) = filter.since {
                    if e.timestamp < since {
                        return false;
                    }
                }
                true
            })
            .collect()
    }

    pub fn recent(&self, n: usize) -> Vec<&StructuredLogEntry> {
        let len = self.entries.len();
        let start = len.saturating_sub(n);
        self.entries.range(start..).collect()
    }

    pub fn export_json(&self) -> String {
        let entries: Vec<&StructuredLogEntry> = self.entries.iter().collect();
        serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn export_text(&self) -> String {
        let mut out = String::new();
        for entry in &self.entries {
            let ts = entry.timestamp;
            let cat = entry.category.as_str();
            let src = &entry.source;
            let msg = &entry.message;
            out.push_str(&format!("[{ts}] [{cat}] [{src}] {msg}\n"));
        }
        out
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Classify a raw Aether log line into a structured category based on keywords.
pub fn classify_line(line: &str) -> LogCategory {
    let lower = line.to_lowercase();

    // Error patterns
    if lower.contains("error")
        || lower.contains("failed")
        || lower.contains("fatal")
        || lower.starts_with("[-]")
        || lower.contains("panic")
    {
        return LogCategory::Error;
    }

    // Warning patterns
    if lower.contains("warn")
        || lower.contains("warning")
        || lower.contains("blocked")
        || lower.contains("timeout")
        || lower.contains("retry")
    {
        return LogCategory::Warning;
    }

    // Network patterns
    if lower.contains("masque")
        || lower.contains("quic")
        || lower.contains("http/3")
        || lower.contains("http/2")
        || lower.contains("udp")
        || lower.contains("tcp")
        || lower.contains("tls")
        || lower.contains("connection")
        || lower.contains("gateway")
        || lower.contains("relay")
        || lower.contains("wireguard")
        || lower.contains("warp")
        || lower.contains("gool")
    {
        return LogCategory::Network;
    }

    // Scan patterns
    if lower.contains("scan")
        || lower.contains("probing")
        || lower.contains("route")
        || lower.contains("budget")
        || lower.contains("searching")
        || lower.contains("discovered")
    {
        return LogCategory::Scan;
    }

    // Proxy patterns
    if lower.contains("socks")
        || lower.contains("proxy")
        || lower.contains("bind")
        || lower.contains("listen")
    {
        return LogCategory::Proxy;
    }

    // Security patterns
    if lower.contains("cipher")
        || lower.contains("certificate")
        || lower.contains("handshake")
        || lower.contains("identity")
        || lower.contains("noize")
        || lower.contains("obfuscat")
    {
        return LogCategory::Security;
    }

    // Default to Info
    LogCategory::Info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_error_lines() {
        assert_eq!(classify_line("[-] Connection failed"), LogCategory::Error);
        assert_eq!(classify_line("error: something broke"), LogCategory::Error);
        assert_eq!(classify_line("FATAL: cannot start"), LogCategory::Error);
    }

    #[test]
    fn classify_warning_lines() {
        assert_eq!(classify_line("[!] UDP blocked"), LogCategory::Warning);
        assert_eq!(classify_line("warning: timeout"), LogCategory::Warning);
    }

    #[test]
    fn classify_network_lines() {
        assert_eq!(classify_line("[+] MASQUE transport: HTTP/3"), LogCategory::Network);
        assert_eq!(classify_line("QUIC handshake completed"), LogCategory::Network);
        assert_eq!(classify_line("WireGuard tunnel established"), LogCategory::Network);
    }

    #[test]
    fn classify_scan_lines() {
        assert_eq!(classify_line("Scan mode: balanced"), LogCategory::Scan);
        assert_eq!(classify_line("budget=120s"), LogCategory::Scan);
    }

    #[test]
    fn classify_info_default() {
        assert_eq!(classify_line("Starting Aether v1.3.0"), LogCategory::Info);
    }

    #[test]
    fn ring_buffer_capacity() {
        let mut buf = LogRingBuffer::new(3);
        for i in 0..5 {
            buf.push(LogCategory::Info, "test", format!("line {i}"));
        }
        assert_eq!(buf.len(), 3);
        let recent = buf.recent(10);
        assert_eq!(recent[0].message, "line 2");
        assert_eq!(recent[2].message, "line 4");
    }

    #[test]
    fn ring_buffer_filter() {
        let mut buf = LogRingBuffer::new(100);
        buf.push(LogCategory::Info, "aether", "info line".into());
        buf.push(LogCategory::Error, "aether", "error line".into());
        buf.push(LogCategory::Network, "diagnostics", "network probe".into());

        let filter = LogFilter {
            categories: Some(vec![LogCategory::Error]),
            ..Default::default()
        };
        let results = buf.query(&filter);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].message, "error line");

        let filter = LogFilter {
            source: Some("diagnostics".into()),
            ..Default::default()
        };
        let results = buf.query(&filter);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].message, "network probe");

        let filter = LogFilter {
            search: Some("info".into()),
            ..Default::default()
        };
        let results = buf.query(&filter);
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn export_formats() {
        let mut buf = LogRingBuffer::new(10);
        buf.push(LogCategory::Info, "test", "hello".into());
        let json = buf.export_json();
        assert!(json.contains("hello"));
        let text = buf.export_text();
        assert!(text.contains("[info]"));
        assert!(text.contains("hello"));
    }
}
