export type ProbeStatus = "ok" | "warning" | "error" | "unknown";

export interface DiagnosticProbe {
  name: string;
  status: ProbeStatus;
  message: string;
  recommendation: string;
  details: Record<string, string>;
}

export interface DiagnosticsEvent {
  probe_results: DiagnosticProbe[];
  timestamp: number;
}
