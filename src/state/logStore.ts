import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  LogCategory,
  LogFilter,
  StructuredLogEntry,
} from "@/types/logs";

const MAX_LOG_ENTRIES = 500;

interface LogState {
  entries: StructuredLogEntry[];
  filter: LogFilter;
  loading: boolean;
  setFilter: (filter: Partial<LogFilter>) => void;
  loadLogs: () => Promise<void>;
  exportLogs: (format: "text" | "json") => Promise<string>;
  initLogListeners: () => Promise<() => void>;
}

export const useLogStore = create<LogState>((set, get) => ({
  entries: [],
  filter: {},
  loading: false,

  setFilter: (partial) => {
    set((s) => ({ filter: { ...s.filter, ...partial } }));
  },

  loadLogs: async () => {
    set({ loading: true });
    try {
      const entries = await invoke<StructuredLogEntry[]>("get_logs", {
        filter: get().filter,
      });
      set({ entries, loading: false });
    } catch (e) {
      console.error("Failed to load logs:", e);
      set({ loading: false });
    }
  },

  exportLogs: async (format) => {
    return invoke<string>("export_logs", { format });
  },

  initLogListeners: async () => {
    let pendingLogs: StructuredLogEntry[] = [];
    let flushTimer: ReturnType<typeof setTimeout> | null = null;

    const flushLogs = () => {
      flushTimer = null;
      const batch = pendingLogs;
      pendingLogs = [];
      useLogStore.setState((s) => ({
        entries: [...s.entries, ...batch].slice(-MAX_LOG_ENTRIES),
      }));
    };

    const unlisten = await listen<StructuredLogEntry>(
      "aether://structured-log",
      (e) => {
        pendingLogs.push(e.payload);
        flushTimer ??= setTimeout(flushLogs, 100);
      },
    );

    return () => {
      unlisten();
      if (flushTimer !== null) clearTimeout(flushTimer);
    };
  },
}));

/** Helper to toggle a category in the filter. */
export function toggleCategory(category: LogCategory) {
  useLogStore.setState((s) => {
    const current = s.filter.categories ?? [];
    const next = current.includes(category)
      ? current.filter((c) => c !== category)
      : [...current, category];
    return {
      filter: {
        ...s.filter,
        categories: next.length > 0 ? next : undefined,
      },
    };
  });
}
