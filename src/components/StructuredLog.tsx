import { useEffect, useRef, useState } from "react";
import { Search, X } from "lucide-react";
import { useLogStore, toggleCategory } from "@/state/logStore";
import type { LogCategory, StructuredLogEntry } from "@/types/logs";
import {
  CATEGORY_COLORS,
  CATEGORY_LABELS,
} from "@/types/logs";

const ALL_CATEGORIES: LogCategory[] = [
  "info",
  "network",
  "scan",
  "proxy",
  "security",
  "warning",
  "error",
];

function CategoryBadge({ category }: { category: LogCategory }) {
  return (
    <span
      className={`inline-block rounded px-1 py-px text-[9px] font-medium uppercase leading-none ${CATEGORY_COLORS[category]}`}
    >
      {CATEGORY_LABELS[category]}
    </span>
  );
}

function LogEntry({ entry }: { entry: StructuredLogEntry }) {
  const time = new Date(entry.timestamp).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
  return (
    <p className="leading-relaxed">
      <span className="text-muted-foreground/50">{time} </span>
      <CategoryBadge category={entry.category} />
      <span className="ml-1 text-muted-foreground">{entry.message}</span>
    </p>
  );
}

/**
 * Structured log viewer with category filtering and search. Replaces the
 * raw log display in AdvancedPanel. Same monospace font, same max-height,
 * same auto-scroll behavior.
 */
export function StructuredLog() {
  const entries = useLogStore((s) => s.entries);
  const filter = useLogStore((s) => s.filter);
  const setFilter = useLogStore((s) => s.setFilter);
  const [autoScroll, setAutoScroll] = useState(true);
  const [searchOpen, setSearchOpen] = useState(false);
  const viewportRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (autoScroll && viewportRef.current) {
      viewportRef.current.scrollTop = viewportRef.current.scrollHeight;
    }
  }, [entries, autoScroll]);

  useEffect(() => {
    if (searchOpen && searchInputRef.current) {
      searchInputRef.current.focus();
    }
  }, [searchOpen]);

  // Filter entries locally for real-time responsiveness
  const filtered = entries.filter((e) => {
    if (filter.categories && filter.categories.length > 0) {
      if (!filter.categories.includes(e.category)) return false;
    }
    if (filter.search) {
      const q = filter.search.toLowerCase();
      if (
        !e.message.toLowerCase().includes(q) &&
        !e.source.toLowerCase().includes(q)
      )
        return false;
    }
    return true;
  });

  return (
    <div className="flex flex-col gap-2">
      {/* Filter bar */}
      <div className="flex flex-wrap items-center gap-1">
        {ALL_CATEGORIES.map((cat) => {
          const active =
            !filter.categories || filter.categories.includes(cat);
          return (
            <button
              key={cat}
              type="button"
              onClick={() => toggleCategory(cat)}
              className={`rounded-full px-1.5 py-0.5 text-[9px] font-medium uppercase leading-none transition-opacity ${
                active
                  ? "bg-white/10 text-foreground"
                  : "text-muted-foreground/40 hover:text-muted-foreground/60"
              }`}
            >
              {CATEGORY_LABELS[cat]}
            </button>
          );
        })}
        <div className="flex-1" />
        <button
          type="button"
          onClick={() => {
            setSearchOpen(!searchOpen);
            if (searchOpen) setFilter({ search: undefined });
          }}
          className="rounded p-0.5 text-muted-foreground hover:text-foreground"
        >
          {searchOpen ? <X size={12} /> : <Search size={12} />}
        </button>
      </div>

      {/* Search input */}
      {searchOpen && (
        <input
          ref={searchInputRef}
          type="text"
          value={filter.search ?? ""}
          onChange={(e) =>
            setFilter({ search: e.target.value || undefined })
          }
          placeholder="Search logs…"
          className="h-6 rounded bg-black/20 px-2 text-xs text-foreground placeholder:text-muted-foreground/40 ring-1 ring-white/10 outline-none focus:ring-primary"
        />
      )}

      {/* Log viewport */}
      <div
        ref={viewportRef}
        onScroll={(e) => {
          const el = e.currentTarget;
          setAutoScroll(
            el.scrollHeight - el.scrollTop - el.clientHeight < 24,
          );
        }}
        className="max-h-64 overflow-y-auto rounded-md bg-black/20 p-2 font-mono text-xs text-muted-foreground ring-1 ring-white/10"
      >
        {filtered.length === 0 ? (
          <p className="text-status-idle">No log entries yet.</p>
        ) : (
          filtered.map((entry, i) => (
            <LogEntry key={`${entry.timestamp}-${i}`} entry={entry} />
          ))
        )}
      </div>
    </div>
  );
}
