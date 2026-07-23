export type LogCategory = "info" | "network" | "scan" | "proxy" | "security" | "warning" | "error";

export interface StructuredLogEntry {
  timestamp: number;
  category: LogCategory;
  message: string;
  source: string;
}

export interface LogFilter {
  categories?: LogCategory[];
  source?: string;
  search?: string;
  since?: number;
}

export const CATEGORY_COLORS: Record<LogCategory, string> = {
  info: "text-muted-foreground",
  network: "text-blue-400",
  scan: "text-amber-400",
  proxy: "text-purple-400",
  security: "text-emerald-400",
  warning: "text-yellow-400",
  error: "text-red-400",
};

export const CATEGORY_LABELS: Record<LogCategory, string> = {
  info: "Info",
  network: "Network",
  scan: "Scan",
  proxy: "Proxy",
  security: "Security",
  warning: "Warning",
  error: "Error",
};
