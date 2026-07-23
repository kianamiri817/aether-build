import { useState } from "react";
import {
  AlertTriangle,
  CheckCircle,
  Info,
  Loader2,
  RefreshCw,
  XCircle,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "@/components/ui/button";
import { useDiagnosticsStore } from "@/state/diagnosticsStore";
import type { DiagnosticProbe, ProbeStatus } from "@/types/diagnostics";

const STATUS_ICON: Record<ProbeStatus, typeof CheckCircle> = {
  ok: CheckCircle,
  warning: AlertTriangle,
  error: XCircle,
  unknown: Info,
};

const STATUS_COLOR: Record<ProbeStatus, string> = {
  ok: "text-emerald-400",
  warning: "text-yellow-400",
  error: "text-red-400",
  unknown: "text-muted-foreground",
};

function ProbeRow({ probe }: { probe: DiagnosticProbe }) {
  const Icon = STATUS_ICON[probe.status];
  return (
    <div className="flex items-start gap-2 py-1.5">
      <Icon size={13} className={`mt-0.5 shrink-0 ${STATUS_COLOR[probe.status]}`} />
      <div className="min-w-0 flex-1">
        <div className="text-xs font-medium text-foreground">{probe.name}</div>
        <div className="text-[11px] text-muted-foreground">{probe.message}</div>
        {probe.recommendation && (
          <div className="mt-0.5 text-[11px] italic text-muted-foreground/70">
            {probe.recommendation}
          </div>
        )}
      </div>
    </div>
  );
}

/**
 * Network diagnostics panel accessible from the Advanced section. Shows
 * probe results with human-readable explanations and a one-click
 * "Run Diagnostics" button. Also includes an "Export Report" button.
 */
export function DiagnosticsPanel() {
  const probes = useDiagnosticsStore((s) => s.probes);
  const loading = useDiagnosticsStore((s) => s.loading);
  const hasRun = useDiagnosticsStore((s) => s.hasRun);
  const runDiagnostics = useDiagnosticsStore((s) => s.runDiagnostics);
  const [exporting, setExporting] = useState(false);

  const handleExport = async () => {
    setExporting(true);
    try {
      const path = await invoke<string>("export_diagnostics_report");
      // Show a brief notification via the status event
      console.log("Diagnostics report saved to:", path);
    } catch (e) {
      console.error("Failed to export report:", e);
    } finally {
      setExporting(false);
    }
  };

  if (!hasRun && probes.length === 0) {
    return (
      <div className="flex flex-col items-center gap-3 py-4">
        <p className="text-center text-xs text-muted-foreground">
          Run network diagnostics to detect connection issues before they happen.
        </p>
        <Button
          variant="outline"
          size="sm"
          onClick={() => void runDiagnostics()}
          disabled={loading}
          className="gap-1.5"
        >
          {loading ? (
            <Loader2 size={12} className="animate-spin" />
          ) : (
            <RefreshCw size={12} />
          )}
          Run Diagnostics
        </Button>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between">
        <span className="text-[10px] tracking-wide text-muted-foreground uppercase">
          Network Probes
        </span>
        <div className="flex gap-1">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => void runDiagnostics()}
            disabled={loading}
            className="h-6 px-1.5 text-[10px]"
          >
            {loading ? (
              <Loader2 size={10} className="animate-spin" />
            ) : (
              <RefreshCw size={10} />
            )}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => void handleExport()}
            disabled={exporting}
            className="h-6 px-1.5 text-[10px]"
          >
            {exporting ? "Saving…" : "Export"}
          </Button>
        </div>
      </div>
      <div className="divide-y divide-white/5">
        {probes.map((probe) => (
          <ProbeRow key={probe.name} probe={probe} />
        ))}
      </div>
    </div>
  );
}
