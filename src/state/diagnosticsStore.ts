import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DiagnosticsEvent, DiagnosticProbe } from "@/types/diagnostics";

interface DiagnosticsState {
  probes: DiagnosticProbe[];
  loading: boolean;
  hasRun: boolean;
  runDiagnostics: () => Promise<void>;
  initDiagnosticsListeners: () => Promise<() => void>;
}

export const useDiagnosticsStore = create<DiagnosticsState>((set) => ({
  probes: [],
  loading: false,
  hasRun: false,

  runDiagnostics: async () => {
    set({ loading: true });
    try {
      const results = await invoke<DiagnosticProbe[]>("run_diagnostics");
      set({ probes: results, loading: false, hasRun: true });
    } catch (e) {
      console.error("Failed to run diagnostics:", e);
      set({ loading: false });
    }
  },

  initDiagnosticsListeners: async () => {
    const unlisten = await listen<DiagnosticsEvent>(
      "aether://diagnostics",
      (e) => {
        useDiagnosticsStore.setState({
          probes: e.payload.probe_results,
          hasRun: true,
        });
      },
    );

    // Also load any existing results
    try {
      const existing = await invoke<DiagnosticProbe[]>("get_diagnostics");
      if (existing.length > 0) {
        useDiagnosticsStore.setState({ probes: existing, hasRun: true });
      }
    } catch {
      // Diagnostics not yet run — that's fine
    }

    return () => {
      unlisten();
    };
  },
}));
