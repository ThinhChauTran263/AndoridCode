import { useMemo, useState } from "react";
import {
  AlertTriangle,
  Bot,
  Check,
  FileWarning,
  GitBranch,
  Layers,
  Pause,
  Play,
  RotateCcw,
  ShieldBan,
  Target,
  Wrench,
  X,
  XCircle,
} from "lucide-react";
import {
  avatarInitials,
  formatDurationMs,
  proceduralAvatarSwatch,
  type CrewChangeCard,
  type CrewSnapshot,
  type CrewTimelineBar,
  type CrewmateInfo,
  type WorkLedgerTask,
  type WorkLedgerTaskStatus,
} from "./types.js";

export interface CrewAndTeamsTabProps {
  data: CrewSnapshot;
  onPauseAll: () => void;
  onResumeAll: () => void;
  onContinueWorker: (workerId: string) => void;
  onCardAction: (cardId: string, action: "approve" | "reject" | "undo") => void;
}

const TERMINAL_LEDGER_STATUSES = new Set<WorkLedgerTaskStatus>([
  "done",
  "accepted",
  "rejected",
  "abandoned",
]);

function normalizeScopePrefix(scope: string): string {
  return scope
    .trim()
    .replace(/\\/g, "/")
    .replace(/^\.\//, "")
    .replace(/\/\*+$/, "")
    .replace(/\*+$/, "")
    .replace(/\/+$/, "")
    .toLowerCase();
}

function scopesOverlap(a: string, b: string): boolean {
  const na = normalizeScopePrefix(a);
  const nb = normalizeScopePrefix(b);
  if (!na || !nb) return false;
  if (na === nb) return true;
  return na.startsWith(`${nb}/`) || nb.startsWith(`${na}/`);
}

interface OverlapMapEntry {
  conflictingTaskIds: string[];
  conflictingScopes: string[];
}

function computeWriteScopeOverlaps(tasks: WorkLedgerTask[]): Map<string, OverlapMapEntry> {
  const result = new Map<string, OverlapMapEntry>();
  const activeTasks = tasks.filter((t) => !TERMINAL_LEDGER_STATUSES.has(t.status));

  for (const task of tasks) {
    if (task.overlappingTaskIds && task.overlappingTaskIds.length > 0) {
      result.set(task.id, {
        conflictingTaskIds: [...task.overlappingTaskIds],
        conflictingScopes: [...task.writeScopes],
      });
    }
  }

  for (let i = 0; i < activeTasks.length; i += 1) {
    const tA = activeTasks[i]!;
    for (let j = i + 1; j < activeTasks.length; j += 1) {
      const tB = activeTasks[j]!;
      const sharedScopes: string[] = [];
      for (const sA of tA.writeScopes) {
        for (const sB of tB.writeScopes) {
          if (scopesOverlap(sA, sB)) {
            sharedScopes.push(sA.length <= sB.length ? sA : sB);
          }
        }
      }
      if (sharedScopes.length > 0) {
        const entryA = result.get(tA.id) ?? { conflictingTaskIds: [], conflictingScopes: [] };
        if (!entryA.conflictingTaskIds.includes(tB.id)) entryA.conflictingTaskIds.push(tB.id);
        for (const s of sharedScopes) {
          if (!entryA.conflictingScopes.includes(s)) entryA.conflictingScopes.push(s);
        }
        result.set(tA.id, entryA);

        const entryB = result.get(tB.id) ?? { conflictingTaskIds: [], conflictingScopes: [] };
        if (!entryB.conflictingTaskIds.includes(tA.id)) entryB.conflictingTaskIds.push(tA.id);
        for (const s of sharedScopes) {
          if (!entryB.conflictingScopes.includes(s)) entryB.conflictingScopes.push(s);
        }
        result.set(tB.id, entryB);
      }
    }
  }

  return result;
}

function statusDotClass(status: CrewmateInfo["status"]): string {
  switch (status) {
    case "working":
      return "bg-sky-500 animate-pulse";
    case "waiting":
      return "bg-violet-500";
    case "paused":
      return "bg-warning";
    case "failed":
      return "bg-destructive";
    default:
      return "bg-foreground-subtlest";
  }
}

function ledgerStatusClass(status: WorkLedgerTaskStatus): string {
  switch (status) {
    case "progress":
      return "bg-progress-surface text-progress-surface-foreground";
    case "done":
    case "accepted":
      return "bg-success-surface text-success-surface-foreground";
    case "blocked":
    case "question":
      return "bg-warning-surface text-warning-surface-foreground";
    case "rejected":
    case "abandoned":
      return "bg-destructive-surface text-destructive-surface-foreground";
    default:
      return "bg-surface text-foreground-subtle";
  }
}

function formatChangeCardKindLabel(kind: string): string {
  switch (kind) {
    case "hook.create":
      return "Hook Create";
    case "crewmate.memory":
      return "Crewmate Memory";
    case "crewmate.goal":
      return "Crewmate Goal";
    case "mcp_server":
      return "MCP Server";
    default:
      return kind;
  }
}

export function CrewAndTeamsTab({
  data,
  onPauseAll,
  onResumeAll,
  onContinueWorker,
  onCardAction,
}: CrewAndTeamsTabProps) {
  const [selectedTimelineBar, setSelectedTimelineBar] = useState<CrewTimelineBar | null>(null);
  const [cardFilter, setCardFilter] = useState<"pending" | "all">("all");
  const [ledgerFilter, setLedgerFilter] = useState<"all" | "active" | "blocked" | "done">("all");

  // Group timeline items into per-session swimlanes
  const timelineLanes = useMemo(() => {
    const crewById = new Map(data.crewmates.map((m) => [m.id, m.name]));
    const lanes = new Map<string, { sessionId: string; title: string; items: CrewTimelineBar[] }>();
    for (const bar of data.timeline) {
      const existing = lanes.get(bar.sessionId);
      if (existing) {
        existing.items.push(bar);
      } else {
        lanes.set(bar.sessionId, {
          sessionId: bar.sessionId,
          title: bar.laneLabel || crewById.get(bar.sessionId) || bar.sessionId,
          items: [bar],
        });
      }
    }
    return Array.from(lanes.values());
  }, [data.timeline, data.crewmates]);

  const filteredChangeCards = useMemo(() => {
    if (cardFilter === "pending") {
      return data.changeCards.filter((c) => c.status === "pending");
    }
    return data.changeCards;
  }, [data.changeCards, cardFilter]);

  const pendingCardsCount = useMemo(
    () => data.changeCards.filter((c) => c.status === "pending").length,
    [data.changeCards],
  );

  const overlapMap = useMemo(() => computeWriteScopeOverlaps(data.workLedger), [data.workLedger]);
  const totalOverlapCount = overlapMap.size;

  const taskById = useMemo(
    () => new Map(data.workLedger.map((t) => [t.id, t])),
    [data.workLedger],
  );

  const filteredLedgerTasks = useMemo(() => {
    return data.workLedger.filter((task) => {
      if (ledgerFilter === "all") return true;
      if (ledgerFilter === "active") return task.status === "open" || task.status === "progress";
      if (ledgerFilter === "blocked") return task.status === "blocked" || task.status === "question";
      return TERMINAL_LEDGER_STATUSES.has(task.status);
    });
  }, [data.workLedger, ledgerFilter]);

  const workingCount = data.crewmates.filter((m) => m.status === "working").length;

  return (
    <div className="space-y-3">
      {/* =====================================================================
       * 1. Crew Execution Gate (Pause All / Resume All)
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
              <Bot className="size-4 text-sky-500" />
              <span>Crew Execution Gate</span>
            </div>
            <div className="text-ui-xs text-foreground-subtle">
              {data.pausedAll
                ? "All crewmates paused cleanly at turn boundaries"
                : `${workingCount} working · ${data.crewmates.length} total crewmate${data.crewmates.length === 1 ? "" : "s"}`}
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={onPauseAll}
              disabled={data.pausedAll}
              className={`ac-touch-target inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 text-ui-xs font-medium transition-colors ${
                data.pausedAll
                  ? "bg-surface text-foreground-subtlest cursor-not-allowed"
                  : "bg-warning-surface text-warning-surface-foreground hover:opacity-90"
              }`}
            >
              <Pause className="size-3.5" />
              <span>Pause All</span>
            </button>
            <button
              type="button"
              onClick={onResumeAll}
              disabled={!data.pausedAll}
              className={`ac-touch-target inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 text-ui-xs font-medium transition-colors ${
                !data.pausedAll
                  ? "bg-surface text-foreground-subtlest cursor-not-allowed"
                  : "bg-success-surface text-success-surface-foreground hover:opacity-90"
              }`}
            >
              <Play className="size-3.5" />
              <span>Resume All</span>
            </button>
          </div>
        </div>
      </div>

      {/* =====================================================================
       * 2. Crewmates & Teams Roster
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-2">
        <div className="flex items-center justify-between">
          <span className="text-ui-sm font-semibold text-foreground">
            Crewmates Roster ({data.crewmates.length})
          </span>
          <span className="text-[11px] text-foreground-subtle">Per-worker control</span>
        </div>

        {data.crewmates.length === 0 ? (
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            No delegated crewmates running. Delegate parallel tasks from chat to coordinate crewmates here.
          </div>
        ) : (
          <div className="space-y-2">
            {data.crewmates.map((mate) => {
              const swatch = proceduralAvatarSwatch(mate.id || mate.name);
              const krPct =
                typeof mate.krProgressPct === "number"
                  ? Math.min(100, Math.max(0, Math.round(mate.krProgressPct)))
                  : typeof mate.krCompleted === "number" &&
                      typeof mate.krTotal === "number" &&
                      mate.krTotal > 0
                    ? Math.round((mate.krCompleted / mate.krTotal) * 100)
                    : null;
              const showContinue =
                mate.canContinue === true ||
                mate.status === "paused" ||
                mate.status === "waiting" ||
                mate.status === "failed";

              return (
                <div
                  key={mate.id}
                  className="rounded-lg border border-border bg-surface p-2.5 space-y-2"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-start gap-2.5 min-w-0 flex-1">
                      {/* Procedural avatar + live status dot */}
                      <div className="relative shrink-0">
                        <div
                          className={`flex size-9 items-center justify-center rounded-full border font-semibold text-xs ${swatch}`}
                          aria-hidden="true"
                        >
                          {avatarInitials(mate.name)}
                        </div>
                        <span
                          className={`absolute -right-0.5 -bottom-0.5 size-2.5 rounded-full ring-2 ring-card ${statusDotClass(mate.status)}`}
                          title={`Status: ${mate.status}`}
                        />
                      </div>

                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="truncate text-ui-sm font-semibold text-foreground">
                            {mate.name}
                          </span>
                          <span className="rounded bg-tag px-1.5 py-0.5 font-mono text-[10px] text-foreground-subtle">
                            {mate.role}
                          </span>
                          <span
                            className={`rounded-full px-1.5 py-0.5 text-[10px] font-medium capitalize ${
                              mate.status === "working"
                                ? "bg-progress-surface text-progress-surface-foreground"
                                : mate.status === "failed"
                                  ? "bg-destructive-surface text-destructive-surface-foreground"
                                  : mate.status === "paused" || mate.status === "waiting"
                                    ? "bg-warning-surface text-warning-surface-foreground"
                                    : "bg-card text-foreground-subtle"
                            }`}
                          >
                            {mate.status}
                          </span>
                        </div>

                        {mate.currentTask && (
                          <div className="mt-0.5 truncate text-ui-xs text-foreground-subtle">
                            {mate.currentTask}
                          </div>
                        )}
                      </div>
                    </div>

                    {showContinue && (
                      <button
                        type="button"
                        onClick={() => onContinueWorker(mate.id)}
                        className="ac-touch-target inline-flex shrink-0 items-center gap-1 rounded-md border border-border bg-card px-2 py-1 text-[11px] font-medium text-foreground hover:bg-hover"
                      >
                        <Play className="size-3 text-sky-500" />
                        <span>Continue</span>
                      </button>
                    )}
                  </div>

                  {/* Goal / KR progress pill */}
                  {(mate.goalLabel || krPct !== null) && (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border/70 bg-card px-2 py-1.5 text-[11px]">
                      <div className="flex items-center gap-1.5 min-w-0">
                        <Target className="size-3 shrink-0 text-teal-500" />
                        <span className="truncate text-foreground">
                          {mate.goalLabel || "Key Result Progress"}
                        </span>
                      </div>
                      {krPct !== null && (
                        <div className="flex items-center gap-1.5 shrink-0">
                          <div className="h-1.5 w-14 overflow-hidden rounded-full bg-surface">
                            <div
                              className="h-full rounded-full bg-teal-500 transition-all"
                              style={{ width: `${krPct}%` }}
                            />
                          </div>
                          <span className="font-mono text-[10px] font-semibold text-foreground-subtle">
                            {typeof mate.krCompleted === "number" && typeof mate.krTotal === "number"
                              ? `${mate.krCompleted}/${mate.krTotal} KR`
                              : `${krPct}%`}
                          </span>
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* =====================================================================
       * 3. Crew Timeline Gantt View (Horizontal Scrollable Swimlanes)
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
            <Layers className="size-4 text-violet-500" />
            <span>Crew Timeline Gantt</span>
          </div>
          {/* Legend */}
          <div className="flex flex-wrap items-center gap-2 text-[10px] text-foreground-subtle">
            <span className="inline-flex items-center gap-1">
              <span className="size-2 rounded-xs bg-sky-500" />
              turn
            </span>
            <span className="inline-flex items-center gap-1">
              <span className="size-2 rounded-xs bg-amber-500" />
              tool
            </span>
            <span className="inline-flex items-center gap-1">
              <span className="size-2 rounded-xs bg-violet-500" />
              waiting
            </span>
            <span className="inline-flex items-center gap-1">
              <span className="size-2 rotate-45 bg-destructive" />
              failed
            </span>
            <span className="inline-flex items-center gap-1">
              <span className="size-2 rounded-full bg-rose-500" />
              refused
            </span>
          </div>
        </div>

        {timelineLanes.length === 0 ? (
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            Per-session swimlane Gantt tracks appear here as crewmates run turns, tool batches, and approvals.
          </div>
        ) : (
          <div className="ac-scroll-x rounded-md border border-border bg-background/60 p-2">
            <div className="min-w-[440px] space-y-2">
              {/* Timebase axis header */}
              <div className="grid grid-cols-[96px_1fr] items-center gap-2 text-[10px] font-mono text-foreground-subtlest">
                <span className="uppercase tracking-wider">Session</span>
                <div className="flex items-center justify-between px-0.5">
                  <span>0%</span>
                  <span>25%</span>
                  <span>50%</span>
                  <span>75%</span>
                  <span>100%</span>
                </div>
              </div>

              {/* Swimlanes */}
              {timelineLanes.map((lane) => (
                <div
                  key={lane.sessionId}
                  className="grid grid-cols-[96px_1fr] items-center gap-2"
                >
                  <div
                    className="truncate text-[11px] font-medium text-foreground"
                    title={lane.title}
                  >
                    {lane.title}
                  </div>
                  <div className="relative h-7 rounded-md border border-border/70 bg-surface overflow-hidden">
                    {/* Vertical quarter guide lines */}
                    {[25, 50, 75].map((pct) => (
                      <span
                        key={pct}
                        aria-hidden="true"
                        className="pointer-events-none absolute top-0 bottom-0 w-px bg-border/60"
                        style={{ left: `${pct}%` }}
                      />
                    ))}

                    {/* Bars & Point Markers */}
                    {lane.items.map((bar) => {
                      const leftPct = Math.min(96, Math.max(0, bar.startPct));
                      const widthPct = Math.min(100 - leftPct, Math.max(3, bar.widthPct));
                      const isMarker = bar.kind === "failed" || bar.kind === "refused";
                      const isSelected = selectedTimelineBar?.id === bar.id;

                      if (isMarker) {
                        return (
                          <button
                            key={bar.id}
                            type="button"
                            onClick={() => setSelectedTimelineBar(bar)}
                            title={`${bar.kind.toUpperCase()}: ${bar.label}`}
                            style={{ left: `${leftPct}%` }}
                            className={`absolute top-1/2 -translate-x-1/2 -translate-y-1/2 inline-flex size-4 items-center justify-center rounded-full shadow-xs transition-transform hover:scale-110 ${
                              bar.kind === "failed"
                                ? "bg-destructive text-destructive-foreground"
                                : "bg-rose-600 text-white"
                            } ${isSelected ? "ring-2 ring-foreground" : ""}`}
                          >
                            {bar.kind === "failed" ? (
                              <XCircle className="size-3" />
                            ) : (
                              <ShieldBan className="size-3" />
                            )}
                          </button>
                        );
                      }

                      const barBg =
                        bar.kind === "tool"
                          ? "bg-amber-500/85 hover:bg-amber-500 text-neutral-950"
                          : bar.kind === "waiting"
                            ? "bg-violet-500/80 hover:bg-violet-500 text-white"
                            : "bg-sky-500/85 hover:bg-sky-500 text-white";

                      return (
                        <button
                          key={bar.id}
                          type="button"
                          onClick={() => setSelectedTimelineBar(bar)}
                          title={`${bar.label} (${formatDurationMs(bar.durationMs)})`}
                          style={{
                            left: `${leftPct}%`,
                            width: `${widthPct}%`,
                          }}
                          className={`absolute top-1 bottom-1 flex items-center overflow-hidden rounded px-1 font-mono text-[10px] font-medium transition-opacity ${barBg} ${
                            isSelected ? "ring-2 ring-foreground" : ""
                          }`}
                        >
                          <span className="truncate">{bar.label}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {selectedTimelineBar && (
          <div className="flex items-center justify-between gap-2 rounded-md border border-border bg-surface px-2.5 py-1.5 text-ui-xs">
            <div className="min-w-0 flex items-center gap-2">
              <span className="rounded bg-card px-1.5 py-0.5 font-mono text-[10px] uppercase text-foreground">
                {selectedTimelineBar.kind}
              </span>
              <span className="truncate text-foreground">{selectedTimelineBar.label}</span>
            </div>
            <div className="flex shrink-0 items-center gap-2 font-mono text-[11px] text-foreground-subtle">
              {typeof selectedTimelineBar.durationMs === "number" && (
                <span>{formatDurationMs(selectedTimelineBar.durationMs)}</span>
              )}
              <button
                type="button"
                onClick={() => setSelectedTimelineBar(null)}
                aria-label="Clear selected timeline bar"
                className="text-foreground-subtle hover:text-foreground"
              >
                <X className="size-3" />
              </button>
            </div>
          </div>
        )}
      </div>

      {/* =====================================================================
       * 4. Change Cards Inbox (hook.create, crewmate.memory, goal, mcp_server)
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-2">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
            <Wrench className="size-4 text-amber-500" />
            <span>Change Cards Inbox ({data.changeCards.length})</span>
          </div>
          <div className="inline-flex rounded-md border border-border bg-surface p-0.5 text-[11px]">
            <button
              type="button"
              onClick={() => setCardFilter("all")}
              className={`rounded px-2 py-0.5 font-medium ${
                cardFilter === "all" ? "bg-card text-foreground shadow-2xs" : "text-foreground-subtle"
              }`}
            >
              All
            </button>
            <button
              type="button"
              onClick={() => setCardFilter("pending")}
              className={`rounded px-2 py-0.5 font-medium ${
                cardFilter === "pending"
                  ? "bg-card text-foreground shadow-2xs"
                  : "text-foreground-subtle"
              }`}
            >
              Pending ({pendingCardsCount})
            </button>
          </div>
        </div>

        {filteredChangeCards.length === 0 ? (
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            Structured agent proposals (<code className="font-mono">hook.create</code>,{" "}
            <code className="font-mono">crewmate.memory</code>,{" "}
            <code className="font-mono">crewmate.goal</code>,{" "}
            <code className="font-mono">mcp_server</code>) queue here with Apply &amp; Undo safeguards.
          </div>
        ) : (
          <div className="space-y-2">
            {filteredChangeCards.map((card: CrewChangeCard) => (
              <div
                key={card.id}
                className="rounded-md border border-border bg-surface p-2.5 space-y-2"
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="text-ui-sm font-medium text-foreground">{card.title}</div>
                    <div className="mt-0.5 flex flex-wrap items-center gap-1.5">
                      <span className="rounded bg-card px-1.5 py-0.5 font-mono text-[10px] text-foreground-subtle border border-border/70">
                        {formatChangeCardKindLabel(card.kind)}
                      </span>
                      {card.crewmateName && (
                        <span className="text-[11px] text-foreground-subtle">
                          by {card.crewmateName}
                        </span>
                      )}
                    </div>
                  </div>
                  <span
                    className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase ${
                      card.riskTier === "high"
                        ? "bg-destructive-surface text-destructive-surface-foreground"
                        : card.riskTier === "medium"
                          ? "bg-warning-surface text-warning-surface-foreground"
                          : "bg-success-surface text-success-surface-foreground"
                    }`}
                  >
                    {card.riskTier}
                  </span>
                </div>

                {/* Syntax-tinted preview diff */}
                <div className="ac-scroll-x max-h-32 overflow-y-auto rounded border border-border/80 bg-background font-mono text-[11px]">
                  {card.diffSummary.split("\n").map((line, i) => {
                    const isAdd = line.startsWith("+") && !line.startsWith("+++");
                    const isDel = line.startsWith("-") && !line.startsWith("---");
                    return (
                      <div
                        key={i}
                        className={`px-2 py-0.5 whitespace-pre ${
                          isAdd
                            ? "bg-success-surface text-diff-added"
                            : isDel
                              ? "bg-destructive-surface text-diff-removed"
                              : "text-foreground-subtle"
                        }`}
                      >
                        {line || " "}
                      </div>
                    );
                  })}
                </div>

                {card.status === "pending" ? (
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => onCardAction(card.id, "approve")}
                      className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md bg-primary px-2.5 py-1.5 text-ui-xs font-medium text-primary-foreground hover:opacity-90"
                    >
                      <Check className="size-3.5" />
                      <span>Apply</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => onCardAction(card.id, "reject")}
                      className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-border bg-card px-2.5 py-1.5 text-ui-xs font-medium text-foreground hover:bg-hover"
                    >
                      <X className="size-3.5" />
                      <span>Reject</span>
                    </button>
                  </div>
                ) : (
                  <div className="flex items-center justify-between text-ui-xs text-foreground-subtle">
                    <span className="capitalize">
                      Status: {card.status === "approved" ? "Applied" : card.status}
                    </span>
                    {card.status === "approved" && !card.offersNoUndo && (
                      <button
                        type="button"
                        onClick={() => onCardAction(card.id, "undo")}
                        className="ac-touch-target inline-flex items-center gap-1 rounded-md border border-border bg-card px-2 py-1 text-[11px] font-medium text-sky-500 hover:bg-hover"
                      >
                        <RotateCcw className="size-3" />
                        <span>{card.undoLabel || "Undo"}</span>
                      </button>
                    )}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </div>

      {/* =====================================================================
       * 5. Work Ledger / Agent Team Task Board (DAG + Write-Scope Overlaps)
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
            <GitBranch className="size-4 text-teal-500" />
            <span>Work Ledger &amp; Team DAG ({data.workLedger.length})</span>
          </div>
          <div className="inline-flex rounded-md border border-border bg-surface p-0.5 text-[11px]">
            {(["all", "active", "blocked", "done"] as const).map((key) => (
              <button
                key={key}
                type="button"
                onClick={() => setLedgerFilter(key)}
                className={`rounded px-2 py-0.5 capitalize font-medium ${
                  ledgerFilter === key
                    ? "bg-card text-foreground shadow-2xs"
                    : "text-foreground-subtle"
                }`}
              >
                {key}
              </button>
            ))}
          </div>
        </div>

        {/* Global write-scope overlap alert banner */}
        {totalOverlapCount > 0 && (
          <div className="flex items-start gap-2 rounded-md border border-warning/40 bg-warning-surface px-2.5 py-2 text-ui-xs text-warning-surface-foreground">
            <AlertTriangle className="mt-0.5 size-4 shrink-0 text-warning" />
            <div>
              <span className="font-semibold">Write-scope overlap detected:</span>{" "}
              {totalOverlapCount} active task{totalOverlapCount === 1 ? "" : "s"} target overlapping workspace paths. Review scopes before parallel edits.
            </div>
          </div>
        )}

        {filteredLedgerTasks.length === 0 ? (
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            No Work Ledger tasks match this filter. Agent team tasks, dependency edges, and write-scope lock warnings appear here live.
          </div>
        ) : (
          <div className="space-y-2">
            {filteredLedgerTasks.map((task) => {
              const overlap = overlapMap.get(task.id);
              const ownerSwatch = proceduralAvatarSwatch(task.owner);
              return (
                <div
                  key={task.id}
                  className={`rounded-md border p-2.5 space-y-2 ${
                    overlap
                      ? "border-warning/50 bg-warning-surface/35"
                      : "border-border bg-surface"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-mono text-[10px] text-foreground-subtlest">
                          #{task.id}
                        </span>
                        {task.priority && (
                          <span
                            className={`rounded px-1 py-0.5 font-mono text-[10px] font-bold ${
                              task.priority === "P0"
                                ? "bg-destructive-surface text-destructive-surface-foreground"
                                : task.priority === "P1"
                                  ? "bg-progress-surface text-progress-surface-foreground"
                                  : "bg-tag text-foreground-subtle"
                            }`}
                          >
                            {task.priority}
                          </span>
                        )}
                        <span className="text-ui-sm font-medium text-foreground">
                          {task.title}
                        </span>
                      </div>

                      <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] text-foreground-subtle">
                        <span
                          className={`inline-flex size-5 items-center justify-center rounded-full border text-[9px] font-semibold ${ownerSwatch}`}
                        >
                          {avatarInitials(task.owner)}
                        </span>
                        <span className="font-medium text-foreground">{task.owner}</span>
                        {task.ownerRole && <span>({task.ownerRole})</span>}
                        {typeof task.revision === "number" && (
                          <span className="font-mono text-[10px] text-foreground-subtlest">
                            rev {task.revision}
                          </span>
                        )}
                      </div>
                    </div>

                    <span
                      className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold capitalize ${ledgerStatusClass(task.status)}`}
                    >
                      {task.status}
                    </span>
                  </div>

                  {task.reason && (
                    <div className="text-ui-xs text-foreground-subtle">{task.reason}</div>
                  )}

                  {/* Dependencies DAG pills */}
                  {task.dependencies.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1 text-[10px]">
                      <span className="text-foreground-subtlest">Deps:</span>
                      {task.dependencies.map((depId) => {
                        const depTask = taskById.get(depId);
                        const depDone = depTask
                          ? depTask.status === "done" || depTask.status === "accepted"
                          : false;
                        return (
                          <span
                            key={depId}
                            className={`inline-flex items-center gap-1 rounded-full border px-1.5 py-0.5 font-mono ${
                              depDone
                                ? "border-success/30 bg-success-surface text-success-surface-foreground"
                                : "border-border bg-card text-foreground-subtle"
                            }`}
                          >
                            <span>← #{depId}</span>
                            {depTask && <span className="capitalize">({depTask.status})</span>}
                          </span>
                        );
                      })}
                    </div>
                  )}

                  {/* Write Scopes + Overlap Warning */}
                  {task.writeScopes.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1">
                      {task.writeScopes.map((scope) => {
                        const isConflicting = overlap?.conflictingScopes.some((c) =>
                          scopesOverlap(c, scope),
                        );
                        return (
                          <span
                            key={scope}
                            className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 font-mono text-[10px] ${
                              isConflicting
                                ? "border-warning/50 bg-warning-surface text-warning-surface-foreground font-semibold"
                                : "border-border bg-card text-foreground-subtle"
                            }`}
                          >
                            {isConflicting && <FileWarning className="size-3 shrink-0" />}
                            <span className="truncate max-w-[180px]">{scope}</span>
                          </span>
                        );
                      })}
                    </div>
                  )}

                  {overlap && (
                    <div className="flex items-center gap-1.5 text-[11px] font-medium text-warning-surface-foreground">
                      <AlertTriangle className="size-3.5 shrink-0 text-warning" />
                      <span>
                        Overlaps write scope with{" "}
                        {overlap.conflictingTaskIds.map((id) => `#${id}`).join(", ")}
                      </span>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
