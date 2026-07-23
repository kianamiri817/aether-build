// Mock Tauri APIs for browser-only development (no Rust backend).
// Provides stub implementations of invoke() and listen() so the React
// UI renders without the Tauri runtime.

type EventCallback<T> = (event: { payload: T }) => void;

const handlers = new Map<string, Set<EventCallback<any>>>();

export async function invoke<T = unknown>(
  cmd: string,
  _args?: Record<string, unknown>,
): Promise<T> {
  console.log(`[mock] invoke("${cmd}")`);
  // Return sensible defaults for each command
  switch (cmd) {
    case "get_status":
      return { state: "Idle" } as T;
    case "get_default_profile":
      return {
        protocol: "auto",
        scan_mode: "balanced",
        ip_version: "v4",
        quick_reconnect: true,
        masque_http2: false,
        masque_noize: "firewall",
        wg_noize: "balanced",
        bind_address: "127.0.0.1:1819",
      } as T;
    case "get_live_stats":
      return {
        connected_at_ms: null,
        current_protocol: null,
        gateway: null,
        latency_ms: null,
        socks_port: 1819,
        current_scan_mode: null,
        reconnect_count: 0,
        current_strategy_label: null,
        bytes_sent: null,
        bytes_received: null,
      } as T;
    case "get_diagnostics":
      return [] as T;
    case "get_logs":
      return [] as T;
    case "connect": {
      // Simulate a successful connection sequence
      const connectedAt = Date.now();
      const logLines = [
        "[+] Starting Aether v1.3.0",
        "[+] MASQUE transport: HTTP/3 (QUIC)",
        "[+] Scan mode: balanced",
        "[+] Probing gateways...",
        "[+] Discovered gateway: gstatic.com (142.250.80.46)",
        "[+] Route found: MASQUE via gstatic.com",
        "[+] SOCKS5 proxy listening on 127.0.0.1:1819",
        "[+] Connected!",
      ];

      const emitLog = (line: string) => {
        emit("aether://log", { line, timestamp: Date.now() });
        emit("aether://structured-log", {
          timestamp: Date.now(),
          category: "network",
          message: line,
          source: "aether",
        });
      };

      setTimeout(() => {
        emit("aether://status", { state: "Launching" });
        emitLog(logLines[0]);
      }, 200);

      setTimeout(() => {
        emit("aether://status", { state: "Connecting" });
        emitLog(logLines[1]);
      }, 600);

      let logIdx = 2;
      const logInterval = setInterval(() => {
        if (logIdx < logLines.length - 1) {
          emitLog(logLines[logIdx]);
          logIdx++;
        }
      }, 400);

      setTimeout(() => {
        clearInterval(logInterval);
        emitLog(logLines[logLines.length - 1]);
        emit("aether://status", {
          state: "Connected",
          socks_addr: "127.0.0.1:1819",
          connected_at_ms: connectedAt,
        });
        emit("aether://stats", {
          stats: {
            connected_at_ms: connectedAt,
            current_protocol: "MASQUE",
            gateway: "gstatic.com",
            latency_ms: 42,
            socks_port: 1819,
            current_scan_mode: "Balanced",
            reconnect_count: 0,
            current_strategy_label: "MASQUE (auto) / Balanced",
            bytes_sent: 0,
            bytes_received: 0,
          },
          timestamp: Date.now(),
        });
      }, 2200);
      return undefined as T;
    }
    case "disconnect":
      emit("aether://status", { state: "Idle" });
      return undefined as T;
    case "run_diagnostics":
      return [
        {
          name: "UDP Connectivity",
          status: "ok",
          message: "UDP is working normally (mock)",
          recommendation: "",
          details: {},
        },
        {
          name: "QUIC/HTTPS Endpoint",
          status: "ok",
          message: "Cloudflare endpoint reachable (mock)",
          recommendation: "",
          details: {},
        },
        {
          name: "DNS Resolution",
          status: "ok",
          message: "DNS resolution is working normally (mock)",
          recommendation: "",
          details: {},
        },
        {
          name: "SOCKS5 Port",
          status: "ok",
          message: "Port 1819 is available (mock)",
          recommendation: "",
          details: {},
        },
        {
          name: "TCP Connectivity",
          status: "ok",
          message: "TCP connectivity is normal (mock)",
          recommendation: "",
          details: {},
        },
      ] as T;
    case "export_diagnostics_report":
      return "mock-report.txt" as T;
    case "export_logs":
      return "" as T;
    case "get_proxy_config":
      return {
        socks5: "socks5://127.0.0.1:1819",
        http: "http://127.0.0.1:1819",
        pac_url: "pac+http://127.0.0.1:1819/proxy.pac",
        env_variable: "all_proxy=socks5h://127.0.0.1:1819",
      } as T;
    case "copy_proxy_config":
      return undefined as T;
    case "get_close_to_tray":
      return false as T;
    case "set_close_to_tray":
      return undefined as T;
    case "set_default_profile":
      return undefined as T;
    default:
      console.warn(`[mock] unknown command: "${cmd}"`);
      return undefined as T;
  }
}

export async function listen<T = unknown>(
  event: string,
  callback: EventCallback<T>,
): Promise<() => void> {
  if (!handlers.has(event)) {
    handlers.set(event, new Set());
  }
  handlers.get(event)!.add(callback);
  return () => {
    handlers.get(event)?.delete(callback);
  };
}

function emit(event: string, payload: unknown) {
  const set = handlers.get(event);
  if (set) {
    for (const cb of set) {
      cb({ payload });
    }
  }
}

export function getCurrentWindow() {
  return {
    minimize: async () => {},
    toggleMaximize: async () => {},
    close: async () => {},
    onFocusChanged: async (_cb: any) => () => {},
    isFocused: async () => true,
  };
}

// Expose for console debugging
if (typeof window !== "undefined") {
  (window as any).__TAURI_MOCK__ = { emit, invoke };
}
