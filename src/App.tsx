import { useEffect } from "react";
import { AnimatePresence, motion, MotionConfig } from "motion/react";
import { ConnectButton } from "@/components/ConnectButton";
import { ConnectionStatusLine } from "@/components/ConnectionStatusLine";
import { LiveStatsPanel } from "@/components/LiveStats";
import { AdvancedPanel } from "@/components/AdvancedPanel";
import { CloseToTrayToggle } from "@/components/CloseToTrayToggle";
import { AmbientBackground } from "@/components/AmbientBackground";
import { SidecarErrorScreen } from "@/components/SidecarErrorScreen";
import { TooltipProvider } from "@/components/ui/tooltip";
import { TitleBar } from "@/components/TitleBar";
import {
  initConnectionListeners,
  useConnectionStore,
} from "@/state/connectionStore";
import { useDiagnosticsStore } from "@/state/diagnosticsStore";
import { useLogStore } from "@/state/logStore";

const SCREEN_TRANSITION = {
  initial: { opacity: 0, y: 8 },
  animate: { opacity: 1, y: 0 },
  exit: { opacity: 0, y: -4 },
  transition: { duration: 0.16, ease: [0.22, 1, 0.36, 1] as const },
};

function MainScreen() {
  return (
    <div className="relative z-10 flex h-full flex-col items-center overflow-y-auto p-6">
      <div className="flex flex-1 flex-col items-center justify-center gap-4">
        <ConnectButton />
        <ConnectionStatusLine />
        <LiveStatsPanel />
      </div>
      <AdvancedPanel />
      <CloseToTrayToggle />
    </div>
  );
}

export function App() {
  const sidecarError = useConnectionStore((s) => s.sidecarError);
  const retryAfterSidecarError = useConnectionStore(
    (s) => s.retryAfterSidecarError,
  );
  const connect = useConnectionStore((s) => s.connect);
  const initDiagnosticsListeners = useDiagnosticsStore(
    (s) => s.initDiagnosticsListeners,
  );
  const initLogListeners = useLogStore((s) => s.initLogListeners);

  useEffect(() => {
    const cleanups: (() => void)[] = [];

    // Initialize connection listeners (existing)
    void initConnectionListeners().then((unlisten) => {
      cleanups.push(unlisten);
    });

    // Initialize diagnostics listeners (new)
    void initDiagnosticsListeners().then((unlisten) => {
      cleanups.push(unlisten);
    });

    // Initialize structured log listeners (new)
    void initLogListeners().then((unlisten) => {
      cleanups.push(unlisten);
    });

    return () => {
      for (const cleanup of cleanups) cleanup();
    };
  }, []);

  return (
    <TooltipProvider>
      <MotionConfig reducedMotion="user">
        <div className="relative flex h-svh w-full flex-col overflow-hidden bg-background">
          <AmbientBackground />
          <TitleBar />
          <div className="relative min-h-0 flex-1">
            <AnimatePresence mode="sync">
              {sidecarError ? (
                <motion.div
                  key="error"
                  className="absolute inset-0 z-10"
                  {...SCREEN_TRANSITION}
                >
                  <SidecarErrorScreen
                    message={sidecarError}
                    onRetry={() => {
                      retryAfterSidecarError();
                      void connect();
                    }}
                  />
                </motion.div>
              ) : (
                <motion.div
                  key="main"
                  className="absolute inset-0"
                  {...SCREEN_TRANSITION}
                >
                  <MainScreen />
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        </div>
      </MotionConfig>
    </TooltipProvider>
  );
}

export default App;
