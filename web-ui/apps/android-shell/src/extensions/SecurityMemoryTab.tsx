import { useEffect, useMemo, useRef, useState } from "react";
import {
  BookOpen,
  CalendarClock,
  Check,
  Clock,
  EyeOff,
  KeyRound,
  Lock,
  Pause,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldAlert,
  ShieldCheck,
  ShieldOff,
  Sparkles,
  Star,
  Timer,
  Trash2,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import {
  formatCountdownSecs,
  formatRelativeTime,
  type AutomationExecutionMode,
  type AutomationJob,
  type DreamProposal,
  type MemoryDecayBand,
  type MemoryGraphNode,
  type MemoryPrivacyMode,
  type ModsSecuritySnapshot,
} from "./types.js";

export interface SecurityMemoryTabProps {
  data: ModsSecuritySnapshot;
  onVerifySel: () => void;
  onRevokeYolo: () => void;
  onRenewYolo: () => void;
  onAddSecret: (name: string, value: string, scope?: string) => void;
  onDeleteSecret: (name: string) => void;
  onToggleMemoryPin: (nodeId: string, pinned: boolean) => void;
  onSetPrivacyMode: (mode: MemoryPrivacyMode) => void;
  onDreamAction: (proposalId: string, action: "approve" | "reject") => void;
  onRagSearch: (query: string) => void;
  onRunAutomationNow: (jobId: string) => void;
  onToggleAutomationPause: (jobId: string, paused: boolean) => void;
  onDeleteAutomation: (jobId: string) => void;
}

type SubSection = "all" | "security" | "memory" | "automations";

const CLUSTER_COLORS = [
  "var(--color-usage-chart-1)",
  "var(--color-usage-chart-2)",
  "var(--color-usage-chart-3)",
  "var(--color-usage-chart-4)",
  "var(--color-usage-chart-5)",
  "var(--color-usage-chart-6)",
] as const;

function hashString(input: string): number {
  let h = 2166136261;
  for (let i = 0; i < input.length; i += 1) {
    h ^= input.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return Math.abs(h);
}

function clusterColor(cluster: string): string {
  return CLUSTER_COLORS[hashString(cluster) % CLUSTER_COLORS.length] ?? CLUSTER_COLORS[0];
}

function decayBandColor(band: MemoryDecayBand): string {
  switch (band) {
    case "strong":
      return "var(--color-success)";
    case "fading":
      return "var(--color-warning)";
    case "faded":
      return "var(--color-foreground-subtlest)";
  }
}

function automationModeMeta(mode: AutomationExecutionMode): {
  label: string;
  badgeClass: string;
} {
  switch (mode) {
    case "zero_token_script":
      return {
        label: "Zero-Token Script",
        badgeClass: "border-success/30 bg-success-surface text-success-surface-foreground",
      };
    case "minimal_context":
      return {
        label: "Minimal Context",
        badgeClass: "border-sky-500/30 bg-progress-surface text-progress-surface-foreground",
      };
    case "full_agent":
      return {
        label: "Full Agent",
        badgeClass: "border-violet-500/30 bg-violet-500/15 text-violet-600 dark:text-violet-300",
      };
  }
}

/* ============================================================================
 * Interactive 2D Memory Scatter Graph (Pinch / Wheel Zoom + Pointer Pan)
 * ========================================================================== */

function Memory2DGraph({
  nodes,
  onTogglePin,
}: {
  nodes: MemoryGraphNode[];
  onTogglePin: (nodeId: string, pinned: boolean) => void;
}) {
  const [colorBy, setColorBy] = useState<"cluster" | "decay">("cluster");
  const [scale, setScale] = useState(1);
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const [selectedId, setSelectedId] = useState<string | null>(null);

  const dragRef = useRef<{
    active: boolean;
    pointerId: number;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null>(null);

  const pinchRef = useRef<{
    initialDistance: number;
    initialScale: number;
  } | null>(null);

  const normalizedNodes = useMemo(() => {
    if (nodes.length === 0) return [];
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (const n of nodes) {
      if (n.x < minX) minX = n.x;
      if (n.x > maxX) maxX = n.x;
      if (n.y < minY) minY = n.y;
      if (n.y > maxY) maxY = n.y;
    }
    const spanX = Math.max(0.001, maxX - minX);
    const spanY = Math.max(0.001, maxY - minY);
    const pad = 26;
    const width = 320;
    const height = 180;

    return nodes.map((node) => {
      const nx = nodes.length === 1 ? width / 2 : pad + ((node.x - minX) / spanX) * (width - pad * 2);
      const ny =
        nodes.length === 1 ? height / 2 : pad + ((node.y - minY) / spanY) * (height - pad * 2);
      return { node, sx: nx, sy: ny };
    });
  }, [nodes]);

  const selectedNode = useMemo(
    () => nodes.find((n) => n.id === selectedId) ?? null,
    [nodes, selectedId],
  );

  const clusters = useMemo(() => {
    const unique = new Set<string>();
    for (const n of nodes) unique.add(n.cluster);
    return Array.from(unique).slice(0, 6);
  }, [nodes]);

  const clampScale = (next: number) => Math.min(4, Math.max(0.65, Number(next.toFixed(2))));

  const handleResetView = () => {
    setScale(1);
    setOffset({ x: 0, y: 0 });
  };

  return (
    <div className="space-y-2">
      {/* Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-1.5">
        <div className="inline-flex rounded-md border border-border bg-surface p-0.5 text-[10px]">
          <button
            type="button"
            onClick={() => setColorBy("cluster")}
            className={`rounded px-2 py-0.5 font-medium ${
              colorBy === "cluster"
                ? "bg-card text-foreground shadow-2xs"
                : "text-foreground-subtle"
            }`}
          >
            By Cluster
          </button>
          <button
            type="button"
            onClick={() => setColorBy("decay")}
            className={`rounded px-2 py-0.5 font-medium ${
              colorBy === "decay"
                ? "bg-card text-foreground shadow-2xs"
                : "text-foreground-subtle"
            }`}
          >
            By Decay
          </button>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setScale((s) => clampScale(s - 0.35))}
            aria-label="Zoom out memory graph"
            className="inline-flex size-7 items-center justify-center rounded border border-border bg-surface text-foreground-subtle hover:bg-hover hover:text-foreground"
          >
            <ZoomOut className="size-3.5" />
          </button>
          <span className="min-w-10 text-center font-mono text-[10px] text-foreground-subtle">
            {Math.round(scale * 100)}%
          </span>
          <button
            type="button"
            onClick={() => setScale((s) => clampScale(s + 0.35))}
            aria-label="Zoom in memory graph"
            className="inline-flex size-7 items-center justify-center rounded border border-border bg-surface text-foreground-subtle hover:bg-hover hover:text-foreground"
          >
            <ZoomIn className="size-3.5" />
          </button>
          <button
            type="button"
            onClick={handleResetView}
            aria-label="Reset memory graph viewport"
            className="inline-flex h-7 items-center rounded border border-border bg-surface px-2 text-[10px] font-medium text-foreground-subtle hover:bg-hover hover:text-foreground"
          >
            Reset
          </button>
        </div>
      </div>

      {/* Interactive SVG Canvas */}
      {nodes.length === 0 ? (
        <div className="rounded-md border border-dashed border-border bg-surface px-3 py-6 text-center text-ui-xs text-foreground-subtle">
          No Memory V2 embeddings indexed yet. Persistent session learnings will plot into 2D semantic clusters here.
        </div>
      ) : (
        <div
          className="relative overflow-hidden rounded-lg border border-border bg-background select-none"
          style={{ touchAction: "none" }}
          onWheel={(e) => {
            e.preventDefault();
            const delta = e.deltaY < 0 ? 0.18 : -0.18;
            setScale((s) => clampScale(s + delta));
          }}
          onPointerDown={(e) => {
            if ((e.target as HTMLElement).closest("[data-memory-node]")) return;
            dragRef.current = {
              active: true,
              pointerId: e.pointerId,
              startX: e.clientX,
              startY: e.clientY,
              origX: offset.x,
              origY: offset.y,
            };
            (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
          }}
          onPointerMove={(e) => {
            const drag = dragRef.current;
            if (!drag || !drag.active || drag.pointerId !== e.pointerId) return;
            setOffset({
              x: drag.origX + (e.clientX - drag.startX),
              y: drag.origY + (e.clientY - drag.startY),
            });
          }}
          onPointerUp={(e) => {
            if (dragRef.current?.pointerId === e.pointerId) {
              dragRef.current = null;
            }
          }}
          onTouchStart={(e) => {
            if (e.touches.length === 2) {
              const t0 = e.touches[0]!;
              const t1 = e.touches[1]!;
              const dist = Math.hypot(t1.clientX - t0.clientX, t1.clientY - t0.clientY);
              pinchRef.current = { initialDistance: Math.max(1, dist), initialScale: scale };
            }
          }}
          onTouchMove={(e) => {
            if (e.touches.length === 2 && pinchRef.current) {
              const t0 = e.touches[0]!;
              const t1 = e.touches[1]!;
              const dist = Math.hypot(t1.clientX - t0.clientX, t1.clientY - t0.clientY);
              const ratio = dist / pinchRef.current.initialDistance;
              setScale(clampScale(pinchRef.current.initialScale * ratio));
            }
          }}
          onTouchEnd={(e) => {
            if (e.touches.length < 2) {
              pinchRef.current = null;
            }
          }}
        >
          <svg
            viewBox="0 0 320 180"
            className="h-48 w-full cursor-grab active:cursor-grabbing"
            role="img"
            aria-label="Interactive 2D Memory Graph"
          >
            {/* Subtle coordinate grid */}
            <g stroke="var(--color-border)" strokeWidth="0.6" strokeDasharray="2 3">
              <line x1="0" y1="90" x2="320" y2="90" />
              <line x1="160" y1="0" x2="160" y2="180" />
              <line x1="0" y1="45" x2="320" y2="45" />
              <line x1="0" y1="135" x2="320" y2="135" />
              <line x1="80" y1="0" x2="80" y2="180" />
              <line x1="240" y1="0" x2="240" y2="180" />
            </g>

            {/* Pan + Zoom transform group */}
            <g
              transform={`translate(${160 + offset.x}, ${90 + offset.y}) scale(${scale}) translate(-160, -90)`}
            >
              {normalizedNodes.map(({ node, sx, sy }) => {
                const fill =
                  colorBy === "cluster"
                    ? clusterColor(node.cluster)
                    : decayBandColor(node.decayBand);
                const radius = Math.max(4, Math.min(9, 4 + node.strength * 4.5));
                const isSelected = node.id === selectedId;
                const opacity =
                  node.decayBand === "faded"
                    ? 0.42
                    : node.decayBand === "fading"
                      ? 0.72
                      : 0.95;

                return (
                  <g
                    key={node.id}
                    data-memory-node={node.id}
                    className="cursor-pointer"
                    onClick={(ev) => {
                      ev.stopPropagation();
                      setSelectedId(node.id);
                    }}
                  >
                    {isSelected && (
                      <circle
                        cx={sx}
                        cy={sy}
                        r={radius + 4}
                        fill="none"
                        stroke="var(--color-foreground)"
                        strokeWidth={1.2 / scale}
                        strokeDasharray="2 2"
                      />
                    )}
                    <circle
                      cx={sx}
                      cy={sy}
                      r={radius}
                      fill={fill}
                      fillOpacity={opacity}
                      stroke={node.pinned ? "var(--color-warning)" : "var(--color-background)"}
                      strokeWidth={(node.pinned ? 1.8 : 1) / scale}
                    />
                    {node.pinned && (
                      <text
                        x={sx}
                        y={sy - radius - 2}
                        textAnchor="middle"
                        fontSize={8 / Math.sqrt(scale)}
                        fill="var(--color-warning)"
                      >
                        ★
                      </text>
                    )}
                  </g>
                );
              })}
            </g>
          </svg>

          {/* Mini Legend Overlay */}
          <div className="pointer-events-none absolute bottom-1.5 left-2 right-2 flex flex-wrap items-center justify-between gap-1 text-[9px] text-foreground-subtle">
            <div className="flex flex-wrap items-center gap-2 rounded bg-card/85 px-1.5 py-0.5 backdrop-blur-xs">
              {colorBy === "cluster" ? (
                clusters.map((c) => (
                  <span key={c} className="inline-flex items-center gap-1">
                    <span
                      className="size-1.5 rounded-full"
                      style={{ backgroundColor: clusterColor(c) }}
                    />
                    <span>{c}</span>
                  </span>
                ))
              ) : (
                <>
                  <span className="inline-flex items-center gap-1">
                    <span className="size-1.5 rounded-full bg-success" />
                    Strong
                  </span>
                  <span className="inline-flex items-center gap-1">
                    <span className="size-1.5 rounded-full bg-warning" />
                    Fading
                  </span>
                  <span className="inline-flex items-center gap-1">
                    <span className="size-1.5 rounded-full bg-foreground-subtlest" />
                    Faded
                  </span>
                </>
              )}
            </div>
            <span className="rounded bg-card/85 px-1.5 py-0.5">Pinch / drag to explore</span>
          </div>
        </div>
      )}

      {/* Selected Memory Node Inspector + Pinned Star Toggle */}
      {selectedNode && (
        <div className="rounded-md border border-border bg-surface p-2.5 space-y-1.5">
          <div className="flex items-start justify-between gap-2">
            <div className="min-w-0">
              <div className="text-ui-xs font-semibold text-foreground">{selectedNode.title}</div>
              <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10px] text-foreground-subtle">
                <span className="rounded bg-card px-1.5 py-0.5 font-mono">
                  {selectedNode.cluster}
                </span>
                <span className="capitalize">
                  {selectedNode.decayBand} ({Math.round(selectedNode.strength * 100)}%)
                </span>
                {typeof selectedNode.daysOld === "number" && (
                  <span>· {selectedNode.daysOld}d old</span>
                )}
              </div>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onClick={() => onTogglePin(selectedNode.id, !selectedNode.pinned)}
                aria-label={selectedNode.pinned ? "Unpin memory" : "Pin memory"}
                className={`ac-touch-target inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium transition-colors ${
                  selectedNode.pinned
                    ? "border-warning/40 bg-warning-surface text-warning-surface-foreground"
                    : "border-border bg-card text-foreground-subtle hover:bg-hover hover:text-foreground"
                }`}
              >
                <Star
                  className={`size-3.5 ${selectedNode.pinned ? "fill-current text-warning" : ""}`}
                />
                <span>{selectedNode.pinned ? "Pinned" : "Pin"}</span>
              </button>
              <button
                type="button"
                onClick={() => setSelectedId(null)}
                aria-label="Close memory details"
                className="inline-flex size-7 items-center justify-center rounded text-foreground-subtle hover:bg-hover"
              >
                <X className="size-3.5" />
              </button>
            </div>
          </div>
          {selectedNode.snippet && (
            <p className="text-ui-xs text-foreground-subtle leading-relaxed">
              {selectedNode.snippet}
            </p>
          )}
        </div>
      )}
    </div>
  );
}

/* ============================================================================
 * Main Exported Component: SecurityMemoryTab
 * ========================================================================== */

export function SecurityMemoryTab({
  data,
  onVerifySel,
  onRevokeYolo,
  onRenewYolo,
  onAddSecret,
  onDeleteSecret,
  onToggleMemoryPin,
  onSetPrivacyMode,
  onDreamAction,
  onRagSearch,
  onRunAutomationNow,
  onToggleAutomationPause,
  onDeleteAutomation,
}: SecurityMemoryTabProps) {
  const [subSection, setSubSection] = useState<SubSection>("all");

  // SEL filters
  const [selOutcomeFilter, setSelOutcomeFilter] = useState<"all" | "allow" | "warn" | "deny">("all");
  const [selSearch, setSelSearch] = useState("");

  // Vault Add Secret form (value is password-masked, never rendered in list, cleared immediately)
  const [addingSecret, setAddingSecret] = useState(false);
  const [newSecretName, setNewSecretName] = useState("");
  const [newSecretValue, setNewSecretValue] = useState("");
  const [newSecretScope, setNewSecretScope] = useState("workspace");

  // RAG search
  const [ragQuery, setRagQuery] = useState("");

  // Live 1-second tick for Expiring YOLO TTL & Automation next-run countdowns
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [yoloTickBaseMs, setYoloTickBaseMs] = useState(() => Date.now());

  useEffect(() => {
    setYoloTickBaseMs(Date.now());
  }, [data.yoloOverride.remainingSecs, data.yoloOverride.active, data.yoloOverride.expiresAtMs]);

  const hasTickingTimers =
    data.yoloOverride.active ||
    Boolean(data.yoloOverride.inRenewGrace) ||
    data.automations.some((j) => j.enabled && !j.paused && typeof j.nextRunAtMs === "number");

  useEffect(() => {
    if (!hasTickingTimers) return;
    const interval = window.setInterval(() => {
      setNowMs(Date.now());
    }, 1000);
    return () => window.clearInterval(interval);
  }, [hasTickingTimers]);

  const yoloRemainingSecs = useMemo(() => {
    if (!data.yoloOverride.active) return 0;
    if (typeof data.yoloOverride.expiresAtMs === "number" && data.yoloOverride.expiresAtMs > 0) {
      return Math.max(0, Math.floor((data.yoloOverride.expiresAtMs - nowMs) / 1000));
    }
    const elapsed = Math.max(0, Math.floor((nowMs - yoloTickBaseMs) / 1000));
    return Math.max(0, data.yoloOverride.remainingSecs - elapsed);
  }, [data.yoloOverride, nowMs, yoloTickBaseMs]);

  const filteredSelEntries = useMemo(() => {
    const q = selSearch.trim().toLowerCase();
    return data.selEntries.filter((entry) => {
      if (selOutcomeFilter !== "all" && entry.outcome !== selOutcomeFilter) return false;
      if (!q) return true;
      return (
        entry.eventType.toLowerCase().includes(q) ||
        entry.summary.toLowerCase().includes(q) ||
        (entry.hashPrefix?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [data.selEntries, selOutcomeFilter, selSearch]);

  const handleSubmitSecret = () => {
    const cleanName = newSecretName.trim().replace(/^secret:\/\//i, "");
    const cleanVal = newSecretValue;
    if (!cleanName || !cleanVal) return;
    onAddSecret(cleanName, cleanVal, newSecretScope);
    // Clear secret input immediately from React memory
    setNewSecretName("");
    setNewSecretValue("");
    setAddingSecret(false);
  };

  const handleRagSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const q = ragQuery.trim();
    if (!q) return;
    onRagSearch(q);
  };

  const showSecurity = subSection === "all" || subSection === "security";
  const showMemory = subSection === "all" || subSection === "memory";
  const showAutomations = subSection === "all" || subSection === "automations";

  return (
    <div className="space-y-3">
      {/* Compact Sub-Section Switcher for Phone Ergonomics */}
      <div className="ac-scroll-x flex items-center gap-1 rounded-lg border border-border bg-card p-1">
        {(
          [
            { id: "all", label: "All" },
            { id: "security", label: "SEL & Vault" },
            { id: "memory", label: "Memory & RAG" },
            { id: "automations", label: "Cron & Loops" },
          ] as const
        ).map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setSubSection(item.id)}
            className={`ac-touch-target shrink-0 flex-1 rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
              subSection === item.id
                ? "bg-primary text-primary-foreground shadow-2xs"
                : "text-foreground-subtle hover:bg-surface hover:text-foreground"
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>

      {/* =====================================================================
       * SECTION A: Security Posture, SEL Hash Chain, Expiring YOLO & Vault
       * =================================================================== */}
      {showSecurity && (
        <>
          {/* Expiring YOLO Override Card */}
          <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
                <Timer className="size-4 text-warning" />
                <span>Expiring YOLO Grant</span>
              </div>

              {data.yoloOverride.active ? (
                <span className="inline-flex items-center gap-1 rounded-full border border-warning/40 bg-warning-surface px-2 py-0.5 font-mono text-[11px] font-semibold text-warning-surface-foreground">
                  <Clock className="size-3" />
                  <span>TTL {formatCountdownSecs(yoloRemainingSecs)}</span>
                </span>
              ) : data.yoloOverride.inRenewGrace ? (
                <span className="rounded-full bg-progress-surface px-2 py-0.5 font-mono text-[11px] font-semibold text-progress-surface-foreground">
                  Renew grace ({formatCountdownSecs(data.yoloOverride.graceRemainingSecs ?? 0)})
                </span>
              ) : (
                <span className="rounded-full bg-surface px-2 py-0.5 text-[11px] font-medium text-foreground-subtle">
                  Mode: {data.yoloOverride.mode}
                </span>
              )}
            </div>

            <div className="text-ui-xs text-foreground-subtle">
              {data.yoloOverride.active
                ? `Active safety override (${data.yoloOverride.source || "ad-hoc"}). Automatically expires when TTL hits zero.`
                : "Standard sandbox approval policy active. High-risk commands require confirmation."}
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={!data.yoloOverride.active}
                onClick={onRevokeYolo}
                className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1.5 rounded-md border border-destructive/35 bg-destructive-surface px-2.5 py-1.5 text-ui-xs font-medium text-destructive-surface-foreground hover:opacity-90 disabled:opacity-40"
              >
                <ShieldOff className="size-3.5" />
                <span>Revoke</span>
              </button>
              <button
                type="button"
                onClick={onRenewYolo}
                className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1.5 rounded-md border border-border bg-surface px-2.5 py-1.5 text-ui-xs font-medium text-foreground hover:bg-hover"
              >
                <RotateCcw className="size-3.5" />
                <span>Renew TTL</span>
              </button>
            </div>
          </div>

          {/* SEL Audit Log + Hash-Chain Verification */}
          <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 min-w-0">
                {data.selChainValid ? (
                  <ShieldCheck className="size-4 shrink-0 text-success" />
                ) : (
                  <ShieldAlert className="size-4 shrink-0 text-destructive" />
                )}
                <span className="text-ui-sm font-semibold text-foreground">SEL Audit Log</span>
                <span
                  className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                    data.selChainValid
                      ? "bg-success-surface text-success-surface-foreground"
                      : "bg-destructive-surface text-destructive-surface-foreground"
                  }`}
                >
                  {data.selChainValid
                    ? `Verified ${data.selTotalEntries} entries`
                    : "Tampered!"}
                </span>
              </div>
              <button
                type="button"
                onClick={onVerifySel}
                className="ac-touch-target inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2.5 py-1 text-[11px] font-medium text-foreground hover:bg-hover"
              >
                <RefreshCw className="size-3" />
                <span>Verify Hash Chain</span>
              </button>
            </div>

            {/* Filter controls */}
            <div className="flex flex-col sm:flex-row gap-1.5">
              <div className="relative flex-1">
                <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-foreground-subtlest" />
                <input
                  type="text"
                  value={selSearch}
                  onChange={(e) => setSelSearch(e.target.value)}
                  placeholder="Filter SEL events or hash..."
                  className="w-full rounded-md border border-input-border bg-input py-1.5 pl-8 pr-2.5 text-ui-xs text-foreground placeholder:text-foreground-subtlest"
                />
              </div>
              <div className="inline-flex rounded-md border border-border bg-surface p-0.5 text-[10px]">
                {(["all", "allow", "warn", "deny"] as const).map((outcome) => (
                  <button
                    key={outcome}
                    type="button"
                    onClick={() => setSelOutcomeFilter(outcome)}
                    className={`rounded px-2 py-1 capitalize font-medium ${
                      selOutcomeFilter === outcome
                        ? "bg-card text-foreground shadow-2xs"
                        : "text-foreground-subtle"
                    }`}
                  >
                    {outcome}
                  </button>
                ))}
              </div>
            </div>

            {filteredSelEntries.length === 0 ? (
              <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
                {data.selEntries.length === 0
                  ? `Hash-chained Security Event Log is ${data.selChainValid ? "verified and intact" : "tampered"}.`
                  : "No SEL entries match the active filter."}
              </div>
            ) : (
              <ul className="max-h-52 space-y-1.5 overflow-y-auto pr-0.5">
                {filteredSelEntries.slice(0, 25).map((entry) => (
                  <li
                    key={entry.id}
                    className="flex items-start justify-between gap-2 rounded-md border border-border bg-surface px-2.5 py-1.5 text-ui-xs"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-mono font-medium text-foreground">
                          {entry.eventType}
                        </span>
                        {entry.hashPrefix && (
                          <span className="font-mono text-[10px] text-foreground-subtlest">
                            #{entry.hashPrefix}
                          </span>
                        )}
                        {entry.timestampMs > 0 && (
                          <span className="text-[10px] text-foreground-subtlest">
                            {formatRelativeTime(entry.timestampMs)}
                          </span>
                        )}
                      </div>
                      <div className="mt-0.5 text-foreground-subtle">{entry.summary}</div>
                    </div>
                    <span
                      className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase ${
                        entry.outcome === "deny"
                          ? "bg-destructive-surface text-destructive-surface-foreground"
                          : entry.outcome === "warn"
                            ? "bg-warning-surface text-warning-surface-foreground"
                            : "bg-success-surface text-success-surface-foreground"
                      }`}
                    >
                      {entry.outcome}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </div>

          {/* Secrets Vault (secret://) — Metadata & Read Counts ONLY */}
          <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
                <KeyRound className="size-4 text-sky-500" />
                <span>Secrets Vault (secret://)</span>
              </div>
              <button
                type="button"
                onClick={() => setAddingSecret((v) => !v)}
                className="ac-touch-target inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2.5 py-1 text-[11px] font-medium text-foreground hover:bg-hover"
              >
                {addingSecret ? <X className="size-3" /> : <Plus className="size-3" />}
                <span>{addingSecret ? "Cancel" : "Add Secret"}</span>
              </button>
            </div>

            <div className="flex items-center gap-1.5 rounded-md bg-surface px-2.5 py-1.5 text-[11px] text-foreground-subtle">
              <Lock className="size-3.5 shrink-0 text-success" />
              <span>Write-only vault: secret values are sealed in native keystore and never displayed.</span>
            </div>

            {addingSecret && (
              <div className="rounded-md border border-border bg-surface p-2.5 space-y-2">
                <input
                  type="text"
                  value={newSecretName}
                  onChange={(e) => setNewSecretName(e.target.value)}
                  placeholder="Secret name (e.g. github_pat)"
                  autoComplete="off"
                  spellCheck={false}
                  className="w-full rounded-md border border-input-border bg-input px-2.5 py-1.5 font-mono text-ui-xs text-foreground"
                />
                <input
                  type="password"
                  value={newSecretValue}
                  onChange={(e) => setNewSecretValue(e.target.value)}
                  placeholder="Secret value (sealed immediately)"
                  autoComplete="new-password"
                  spellCheck={false}
                  className="w-full rounded-md border border-input-border bg-input px-2.5 py-1.5 font-mono text-ui-xs text-foreground"
                />
                <div className="flex items-center justify-between gap-2">
                  <select
                    value={newSecretScope}
                    onChange={(e) => setNewSecretScope(e.target.value)}
                    aria-label="Secret scope"
                    className="rounded-md border border-input-border bg-input px-2 py-1 text-ui-xs text-foreground"
                  >
                    <option value="workspace">Workspace scope</option>
                    <option value="global">Global scope</option>
                    <option value="mcp">MCP tools only</option>
                  </select>
                  <button
                    type="button"
                    disabled={!newSecretName.trim() || !newSecretValue}
                    onClick={handleSubmitSecret}
                    className="ac-touch-target inline-flex items-center gap-1 rounded-md bg-primary px-3 py-1.5 text-ui-xs font-medium text-primary-foreground disabled:opacity-40"
                  >
                    <Check className="size-3.5" />
                    <span>Save Secret</span>
                  </button>
                </div>
              </div>
            )}

            {data.secretsVault.length === 0 ? (
              <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
                No <code className="font-mono">secret://</code> handles registered yet.
              </div>
            ) : (
              <ul className="space-y-1.5">
                {data.secretsVault.map((secret) => (
                  <li
                    key={secret.name}
                    className="flex items-center justify-between gap-2 rounded-md border border-border bg-surface px-2.5 py-2"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="truncate font-mono text-ui-xs font-medium text-foreground">
                          {secret.uri || `secret://${secret.name}`}
                        </span>
                        {secret.scope && (
                          <span className="rounded bg-card px-1.5 py-0.5 text-[10px] text-foreground-subtle">
                            {secret.scope}
                          </span>
                        )}
                      </div>
                      <div className="mt-0.5 text-[10px] text-foreground-subtle">
                        {secret.readCount} read{secret.readCount === 1 ? "" : "s"}
                        {secret.lastReadAtMs
                          ? ` · last used ${formatRelativeTime(secret.lastReadAtMs)}`
                          : ""}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => onDeleteSecret(secret.name)}
                      aria-label={`Delete secret ${secret.name}`}
                      className="ac-touch-target inline-flex size-8 shrink-0 items-center justify-center rounded-md text-foreground-subtle hover:bg-destructive-surface hover:text-destructive"
                    >
                      <Trash2 className="size-3.5" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </>
      )}

      {/* =====================================================================
       * SECTION B: Memory V2 2D Graph, Privacy Mode, Dream & Local RAG
       * =================================================================== */}
      {showMemory && (
        <>
          <div className="rounded-lg border border-border bg-card p-3 space-y-3">
            {/* Header + Privacy Mode Selector */}
            <div className="space-y-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
                  <Sparkles className="size-4 text-violet-500" />
                  <span>Memory V2 &amp; 2D Graph ({data.memoryV2.nodes.length})</span>
                </div>
                <span className="inline-flex items-center gap-1 rounded-full bg-surface px-2 py-0.5 text-[10px] capitalize text-foreground-subtle">
                  {data.memoryV2.privacyMode === "incognito" && <EyeOff className="size-3" />}
                  {data.memoryV2.privacyMode}
                </span>
              </div>

              <div
                role="radiogroup"
                aria-label="Memory privacy mode"
                className="grid grid-cols-3 gap-1 rounded-lg border border-border bg-surface p-1 text-[11px]"
              >
                {(
                  [
                    { id: "persistent", label: "Persistent" },
                    { id: "incognito", label: "Incognito" },
                    { id: "temporary", label: "Temporary" },
                  ] as const
                ).map((mode) => {
                  const active = data.memoryV2.privacyMode === mode.id;
                  return (
                    <button
                      key={mode.id}
                      type="button"
                      role="radio"
                      aria-checked={active}
                      onClick={() => onSetPrivacyMode(mode.id)}
                      className={`ac-touch-target rounded-md py-1 font-medium transition-colors ${
                        active
                          ? "bg-card text-foreground shadow-2xs ring-1 ring-border"
                          : "text-foreground-subtle hover:text-foreground"
                      }`}
                    >
                      {mode.label}
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Interactive 2D Scatter Plot */}
            <Memory2DGraph nodes={data.memoryV2.nodes} onTogglePin={onToggleMemoryPin} />

            {/* Dream Consolidation Proposals */}
            <div className="border-t border-border pt-2.5 space-y-2">
              <div className="flex items-center justify-between text-ui-xs font-semibold text-foreground">
                <span>Dream Consolidation Proposals ({data.memoryV2.dreamProposals.length})</span>
              </div>
              {data.memoryV2.dreamProposals.length === 0 ? (
                <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
                  No pending Dream merges. Overnight memory consolidation proposals queue here for approval.
                </div>
              ) : (
                <div className="space-y-2">
                  {data.memoryV2.dreamProposals.map((proposal: DreamProposal) => (
                    <div
                      key={proposal.id}
                      className="rounded-md border border-border bg-surface p-2.5 space-y-2"
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <div className="text-ui-xs font-semibold text-foreground">
                            {proposal.title}
                          </div>
                          <p className="mt-0.5 text-[11px] text-foreground-subtle">
                            {proposal.summary}
                          </p>
                        </div>
                        <span className="shrink-0 rounded-full bg-violet-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-violet-600 dark:text-violet-300">
                          {proposal.mergedCount} merged
                        </span>
                      </div>

                      {proposal.status === "pending" ? (
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => onDreamAction(proposal.id, "approve")}
                            className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md bg-primary px-2.5 py-1 text-ui-xs font-medium text-primary-foreground"
                          >
                            <Check className="size-3.5" />
                            <span>Approve</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => onDreamAction(proposal.id, "reject")}
                            className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-border bg-card px-2.5 py-1 text-ui-xs font-medium text-foreground-subtle hover:bg-hover"
                          >
                            <X className="size-3.5" />
                            <span>Reject</span>
                          </button>
                        </div>
                      ) : (
                        <div className="text-[11px] capitalize text-foreground-subtle">
                          Status: {proposal.status}
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>

          {/* Local Knowledge Library RAG Search */}
          <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
                <BookOpen className="size-4 text-teal-500" />
                <span>Local Knowledge RAG</span>
              </div>
              <span className="font-mono text-[10px] text-foreground-subtle">
                {data.memoryV2.ragDocumentCount} docs indexed
              </span>
            </div>

            <form onSubmit={handleRagSubmit} className="flex items-center gap-1.5">
              <div className="relative flex-1">
                <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-foreground-subtlest" />
                <input
                  type="search"
                  value={ragQuery}
                  onChange={(e) => setRagQuery(e.target.value)}
                  placeholder="Search local docs, PDFs, Office anchors..."
                  className="w-full rounded-md border border-input-border bg-input py-1.5 pl-8 pr-2.5 text-ui-xs text-foreground placeholder:text-foreground-subtlest"
                />
              </div>
              <button
                type="submit"
                disabled={!ragQuery.trim()}
                className="ac-touch-target shrink-0 rounded-md bg-primary px-3 py-1.5 text-ui-xs font-medium text-primary-foreground disabled:opacity-40"
              >
                Search
              </button>
            </form>

            {data.memoryV2.ragResults.length === 0 ? (
              <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
                Query your local SQLite FTS5 &amp; vector knowledge library completely offline.
              </div>
            ) : (
              <ul className="space-y-1.5">
                {data.memoryV2.ragResults.map((res) => (
                  <li
                    key={res.id}
                    className="rounded-md border border-border bg-surface p-2 space-y-1"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <span className="text-ui-xs font-semibold text-foreground">{res.title}</span>
                      <span className="shrink-0 rounded-full bg-teal-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-teal-600 dark:text-teal-300">
                        {Math.round(res.score * 100)}%
                      </span>
                    </div>
                    <div className="truncate font-mono text-[10px] text-foreground-subtlest">
                      {res.sourcePath}
                      {res.anchor ? res.anchor : ""}
                    </div>
                    <p className="text-[11px] text-foreground-subtle line-clamp-2">{res.snippet}</p>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </>
      )}

      {/* =====================================================================
       * SECTION C: Automations & Zero-Token Cron
       * =================================================================== */}
      {showAutomations && (
        <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
              <CalendarClock className="size-4 text-sky-500" />
              <span>Automations &amp; Zero-Token Cron ({data.automations.length})</span>
            </div>
          </div>

          {data.automations.length === 0 ? (
            <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
              No scheduled Cron, RRULE, or AutoNudge loops configured yet. Zero-token local scripts run with zero LLM spend.
            </div>
          ) : (
            <div className="space-y-2">
              {data.automations.map((job: AutomationJob) => {
                const mode = automationModeMeta(job.mode);
                const isPaused = Boolean(job.paused || !job.enabled);
                const nextRunSecs =
                  typeof job.nextRunAtMs === "number" && job.nextRunAtMs > nowMs
                    ? Math.floor((job.nextRunAtMs - nowMs) / 1000)
                    : null;

                return (
                  <div
                    key={job.id}
                    className="rounded-md border border-border bg-surface p-2.5 space-y-2"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="truncate text-ui-sm font-medium text-foreground">
                            {job.name}
                          </span>
                          <span
                            className={`rounded-full border px-1.5 py-0.5 text-[10px] font-semibold ${mode.badgeClass}`}
                          >
                            {mode.label}
                          </span>
                        </div>
                        <div className="mt-1 flex flex-wrap items-center gap-1.5 font-mono text-[10px] text-foreground-subtle">
                          <span className="rounded bg-card px-1.5 py-0.5 uppercase border border-border/70">
                            {job.scheduleKind}
                          </span>
                          <span>{job.scheduleExpr}</span>
                        </div>
                      </div>

                      <div className="shrink-0 text-right">
                        {isPaused ? (
                          <span className="rounded-full bg-warning-surface px-2 py-0.5 text-[10px] font-semibold text-warning-surface-foreground">
                            Paused
                          </span>
                        ) : nextRunSecs !== null ? (
                          <span className="inline-flex items-center gap-1 rounded-full bg-card px-2 py-0.5 font-mono text-[10px] text-foreground border border-border/70">
                            <Clock className="size-2.5 text-sky-500" />
                            <span>{formatCountdownSecs(nextRunSecs)}</span>
                          </span>
                        ) : (
                          <span className="text-[10px] text-foreground-subtle">Scheduled</span>
                        )}
                      </div>
                    </div>

                    {job.commandOrPrompt && (
                      <div className="truncate rounded bg-background px-2 py-1 font-mono text-[10px] text-foreground-subtle">
                        {job.commandOrPrompt}
                      </div>
                    )}

                    <div className="flex items-center justify-between gap-2">
                      <div className="text-[10px] text-foreground-subtle">
                        {typeof job.runCount === "number" ? `${job.runCount} runs` : ""}
                        {job.lastStatus ? ` · last: ${job.lastStatus}` : ""}
                      </div>

                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => onRunAutomationNow(job.id)}
                          className="ac-touch-target inline-flex items-center gap-1 rounded-md bg-primary px-2 py-1 text-[11px] font-medium text-primary-foreground hover:opacity-90"
                        >
                          <Play className="size-3" />
                          <span>Run Now</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => onToggleAutomationPause(job.id, !isPaused)}
                          aria-label={isPaused ? `Resume ${job.name}` : `Pause ${job.name}`}
                          className="ac-touch-target inline-flex items-center gap-1 rounded-md border border-border bg-card px-2 py-1 text-[11px] font-medium text-foreground hover:bg-hover"
                        >
                          {isPaused ? <Play className="size-3" /> : <Pause className="size-3" />}
                          <span>{isPaused ? "Resume" : "Pause"}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => onDeleteAutomation(job.id)}
                          aria-label={`Delete automation ${job.name}`}
                          className="ac-touch-target inline-flex size-8 items-center justify-center rounded-md text-foreground-subtle hover:bg-destructive-surface hover:text-destructive"
                        >
                          <Trash2 className="size-3.5" />
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
