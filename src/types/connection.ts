// Mirrors src-tauri/src/state.rs::ConnectionState (serde adjacently-tagged
// via `#[serde(tag = "state")]`) and src-tauri/src/aether/profiles.rs.

export type ConnectionStatus =
  | { state: "Idle" }
  | { state: "Launching" }
  | { state: "Connecting" }
  | { state: "Connected"; socks_addr: string; connected_at_ms: number }
  | {
      state: "Reconnecting";
      attempt: number;
      max_attempts: number;
      reason?: string;
      strategy_label?: string;
    }
  | { state: "Disconnecting" }
  | { state: "Error"; message: string; phase: string };

export type Protocol = "auto" | "masque" | "wireguard" | "gool";
export type ScanMode = "turbo" | "balanced" | "thorough" | "stealth" | "ironclad";
export type IpVersion = "v4" | "v6" | "both";
export type MasqueNoize = "firewall" | "gfw" | "off";
export type WgNoize = "balanced" | "aggressive" | "light" | "off";

export interface ConnectionProfile {
  protocol: Protocol;
  scan_mode: ScanMode;
  ip_version: IpVersion;
  /** Aether ≥1.1.1: reuse the last known-working gateway with a quick
   * recheck instead of a full scan. */
  quick_reconnect: boolean;
  /** Aether ≥1.2.0: run MASQUE over HTTP/2 (TCP) instead of the default
   * HTTP/3 (QUIC) — for networks that block or throttle UDP. */
  masque_http2: boolean;
  /** Obfuscation profile for MASQUE (firewall/gfw/off). */
  masque_noize: MasqueNoize;
  /** Obfuscation profile for WireGuard/gool (balanced/aggressive/light/off). */
  wg_noize: WgNoize;
  /** Local SOCKS5 listen address (--bind). Default 127.0.0.1:1819. */
  bind_address: string;
}

export interface LogLine {
  line: string;
  timestamp: number;
}

export interface LiveStats {
  connected_at_ms: number | null;
  current_protocol: string | null;
  gateway: string | null;
  latency_ms: number | null;
  socks_port: number | null;
  current_scan_mode: string | null;
  reconnect_count: number;
  current_strategy_label: string | null;
  bytes_sent: number | null;
  bytes_received: number | null;
}

export interface StrategyEvent {
  strategy: {
    profile: ConnectionProfile;
    label: string;
    reason: string;
  };
  reason: string;
  attempt: number;
  timestamp: number;
}

export interface ProxyConfig {
  socks5: string;
  http: string;
  pac_url: string;
  env_variable: string;
}
