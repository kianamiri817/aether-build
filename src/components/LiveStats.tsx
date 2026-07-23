import { useConnectionStore } from "@/state/connectionStore";

function formatBytes(bytes: number | null): string {
  if (bytes == null) return "—";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function StatRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between">
      <span className="text-[10px] text-muted-foreground">{label}</span>
      <span className="font-mono text-[11px] text-foreground">{value}</span>
    </div>
  );
}

/**
 * Compact live statistics panel shown below ConnectionStatusLine when
 * connected. Displays protocol, gateway, latency, and SOCKS port.
 * Uses the same muted color scheme as ConnectionStatusLine — no status
 * colors here, keeping the visual hierarchy clean.
 */
export function LiveStatsPanel() {
  const status = useConnectionStore((s) => s.status);
  const stats = useConnectionStore((s) => s.liveStats);

  if (status.state !== "Connected") return null;

  const protocol = stats.current_protocol?.replace(/"/g, "") ?? "MASQUE (auto)";
  const scanMode = stats.current_scan_mode?.replace(/"/g, "") ?? "Balanced";
  const gateway = stats.gateway ?? "Discovering…";
  const latency =
    stats.latency_ms != null ? `${stats.latency_ms} ms` : "—";
  const socksPort = stats.socks_port?.toString() ?? "1819";

  return (
    <div className="w-full max-w-xs space-y-1 rounded-lg bg-black/20 px-3 py-2 ring-1 ring-white/5">
      <StatRow label="Protocol" value={protocol} />
      <StatRow label="Scan" value={scanMode} />
      <StatRow label="Gateway" value={gateway} />
      <StatRow label="Latency" value={latency} />
      <StatRow label="SOCKS5" value={`127.0.0.1:${socksPort}`} />
      {stats.reconnect_count > 0 && (
        <StatRow
          label="Reconnects"
          value={stats.reconnect_count.toString()}
        />
      )}
      <div className="flex items-center justify-between pt-0.5">
        <span className="text-[10px] text-muted-foreground">Traffic</span>
        <span className="font-mono text-[11px] text-foreground">
          {formatBytes(stats.bytes_sent)} ↑ / {formatBytes(stats.bytes_received)} ↓
        </span>
      </div>
    </div>
  );
}
