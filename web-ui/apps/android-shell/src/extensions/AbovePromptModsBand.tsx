import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  Cloud,
  CloudLightning,
  CloudRain,
  Eye,
  FileCode2,
  Flame,
  GitCommitHorizontal,
  HardDrive,
  Play,
  RotateCcw,
  Sparkles,
  Sun,
  X,
  Zap,
} from "lucide-react";
import {
  buildSparklineString,
  formatCompactTokens,
  formatCountdownSecs,
  formatRelativeTime,
  type ActionCardProposal,
  type AutoResumeRecovery,
  type BlastRadiusAlert,
  type ModsSecuritySnapshot,
  type ReplayStep,
  type TokenWeatherBand,
  type TokenWeatherSnapshot,
} from "./types.js";

export interface AbovePromptModsBandProps {
  data: ModsSecuritySnapshot;
  /** `floating` docks compactly above the chat composer; `embedded` renders full tab layout. */
  variant?: "floating" | "embedded";
  replayIndex: number;
  onChangeReplayIndex: (index: number) => void;
  onBlastRadiusRespond: (alertId: string, decision: "proceed" | "cancel") => void;
  onReplayStep: (action: "prev" | "next" | "goto" | "close", index: number) => void;
  onActionCardRespond: (cardId: string, decision: "accept" | "dismiss") => void;
  onAutoResumeRespond: (recoveryId: string, decision: "continue" | "dismiss") => void;
  /** Optional hook to open the full Extensions drawer to the Mods & Replay tab. */
  onOpenFullPanel?: () => void;
}

interface WeatherVisualMeta {
  label: string;
  symbol: string;
  badgeClass: string;
  barColor: string;
  icon: typeof Sun;
}

function resolveWeatherMeta(band: TokenWeatherBand): WeatherVisualMeta {
  switch (band) {
    case "clear":
      return {
        label: "Clear",
        symbol: "☀",
        badgeClass: "bg-success-surface text-success-surface-foreground border-success/25",
        barColor: "var(--color-success)",
        icon: Sun,
      };
    case "breezy":
    case "cloudy":
      return {
        label: "Cloudy",
        symbol: "☁",
        badgeClass: "bg-progress-surface text-progress-surface-foreground border-sky-500/25",
        barColor: "var(--color-terminal-cyan)",
        icon: Cloud,
      };
    case "showers":
      return {
        label: "Showers",
        symbol: "☂",
        badgeClass: "bg-sky-500/15 text-sky-600 dark:text-sky-300 border-sky-500/30",
        barColor: "var(--color-terminal-blue)",
        icon: CloudRain,
      };
    case "storm":
      return {
        label: "Storm",
        symbol: "☇",
        badgeClass: "bg-fuchsia-500/15 text-fuchsia-600 dark:text-fuchsia-300 border-fuchsia-500/35",
        barColor: "var(--color-terminal-magenta)",
        icon: CloudLightning,
      };
    case "compact-soon":
    case "critical":
      return {
        label: "Compact soon",
        symbol: "↯",
        badgeClass: "bg-destructive-surface text-destructive-surface-foreground border-destructive/30",
        barColor: "var(--color-destructive)",
        icon: Zap,
      };
  }
}

function countDiffChanges(diffText: string): { additions: number; deletions: number } {
  let additions = 0;
  let deletions = 0;
  for (const line of diffText.split("\n")) {
    if (line.startsWith("+") && !line.startsWith("+++")) additions += 1;
    else if (line.startsWith("-") && !line.startsWith("---")) deletions += 1;
  }
  return { additions, deletions };
}

/* ============================================================================
 * 1. Blast Radius Warning Card (Yellow Accent)
 * ========================================================================== */

function BlastRadiusCard({
  alert,
  compact,
  onRespond,
}: {
  alert: BlastRadiusAlert;
  compact: boolean;
  onRespond: (alertId: string, decision: "proceed" | "cancel") => void;
}) {
  const [filesExpanded, setFilesExpanded] = useState(false);
  const status = alert.status ?? "pending";
  const files = alert.affectedFiles ?? [];

  const severityChipClass =
    alert.severity === "critical" || alert.severity === "high"
      ? "bg-destructive-surface text-destructive-surface-foreground border-destructive/30"
      : alert.severity === "medium"
        ? "bg-warning-surface text-warning-surface-foreground border-warning/35"
        : "bg-surface text-foreground-subtle border-border";

  return (
    <div
      className="rounded-lg border border-warning/45 bg-card shadow-xs overflow-hidden"
      style={{ borderLeftWidth: "3px", borderLeftColor: "var(--color-warning)" }}
      data-mod-card="blast-radius"
    >
      <div className="bg-warning-surface px-3 py-2 flex items-start justify-between gap-2">
        <div className="flex items-start gap-2 min-w-0">
          <AlertTriangle className="size-4 shrink-0 mt-0.5 text-warning" aria-hidden="true" />
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-ui-sm font-semibold text-warning-surface-foreground">
                Blast Radius Warning
              </span>
              <span
                className={`rounded-full border px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide ${severityChipClass}`}
              >
                {alert.severity}
              </span>
              {alert.riskKind && (
                <span className="rounded bg-background/60 px-1.5 py-0.5 font-mono text-[10px] text-warning-surface-foreground">
                  {alert.riskKind}
                </span>
              )}
            </div>
            <div className="mt-1 rounded bg-background/75 px-2 py-1 font-mono text-[11px] text-foreground break-all">
              {alert.command}
            </div>
          </div>
        </div>
        {alert.timestampMs > 0 && (
          <span className="shrink-0 text-[10px] text-warning-surface-foreground/80">
            {formatRelativeTime(alert.timestampMs)}
          </span>
        )}
      </div>

      <div className="px-3 py-2 space-y-2">
        <div className="text-ui-xs text-foreground">{alert.affectedSummary}</div>

        {/* Dry-run preview metrics */}
        {(files.length > 0 || alert.affectedSize || typeof alert.affectedCommits === "number" || alert.dryRunHint) && (
          <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
            {files.length > 0 && (
              <button
                type="button"
                onClick={() => setFilesExpanded((v) => !v)}
                className="inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2 py-0.5 text-foreground hover:bg-hover"
              >
                <FileCode2 className="size-3 text-warning" />
                <span>{files.length} file{files.length === 1 ? "" : "s"}</span>
                {filesExpanded ? <ChevronUp className="size-3" /> : <ChevronDown className="size-3" />}
              </button>
            )}
            {alert.affectedSize && (
              <span className="inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2 py-0.5 text-foreground-subtle">
                <HardDrive className="size-3" />
                <span>{alert.affectedSize}</span>
              </span>
            )}
            {typeof alert.affectedCommits === "number" && (
              <span className="inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2 py-0.5 text-foreground-subtle">
                <GitCommitHorizontal className="size-3" />
                <span>{alert.affectedCommits} commit{alert.affectedCommits === 1 ? "" : "s"}</span>
              </span>
            )}
            {alert.dryRunHint && !compact && (
              <span className="truncate font-mono text-[10px] text-foreground-subtle">
                dry-run: {alert.dryRunHint}
              </span>
            )}
          </div>
        )}

        {filesExpanded && files.length > 0 && (
          <ul className="max-h-28 overflow-y-auto rounded-md border border-border bg-background p-2 font-mono text-[11px] text-foreground-subtle space-y-0.5">
            {files.slice(0, 24).map((file) => (
              <li key={file} className="truncate">
                {file}
              </li>
            ))}
            {files.length > 24 && (
              <li className="text-[10px] text-foreground-subtlest">
                +{files.length - 24} more paths...
              </li>
            )}
          </ul>
        )}

        {status === "pending" ? (
          <div className="flex items-center gap-2 pt-0.5">
            <button
              type="button"
              onClick={() => onRespond(alert.id, "cancel")}
              className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1.5 rounded-md border border-border bg-surface px-3 py-1.5 text-ui-xs font-medium text-foreground hover:bg-hover"
            >
              <X className="size-3.5" />
              <span>Cancel</span>
            </button>
            <button
              type="button"
              onClick={() => onRespond(alert.id, "proceed")}
              className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1.5 rounded-md bg-warning px-3 py-1.5 text-ui-xs font-semibold text-warning-foreground hover:opacity-90"
            >
              <Flame className="size-3.5" />
              <span>Proceed</span>
            </button>
          </div>
        ) : (
          <div className="flex items-center justify-between text-[11px] text-foreground-subtle">
            <span className="capitalize">Decision: {status}</span>
          </div>
        )}
      </div>
    </div>
  );
}

/* ============================================================================
 * 2. Replay Theater (/replay) Step Scrubber (Magenta Accent)
 * ========================================================================== */

function ReplayTheaterCard({
  steps,
  replayIndex,
  compact,
  onSelectIndex,
  onReplayStep,
}: {
  steps: ReplayStep[];
  replayIndex: number;
  compact: boolean;
  onSelectIndex: (index: number) => void;
  onReplayStep: (action: "prev" | "next" | "goto" | "close", index: number) => void;
}) {
  const safeIndex = steps.length > 0 ? Math.min(Math.max(0, replayIndex), steps.length - 1) : 0;
  const activeStep = steps[safeIndex] ?? null;

  const diffStats = useMemo(() => {
    if (!activeStep) return { additions: 0, deletions: 0 };
    if (typeof activeStep.additions === "number" || typeof activeStep.deletions === "number") {
      return {
        additions: activeStep.additions ?? 0,
        deletions: activeStep.deletions ?? 0,
      };
    }
    return countDiffChanges(activeStep.diffPreview);
  }, [activeStep]);

  const diffLines = useMemo(() => {
    if (!activeStep?.diffPreview) return [];
    return activeStep.diffPreview.split("\n").slice(0, compact ? 18 : 60);
  }, [activeStep?.diffPreview, compact]);

  if (!activeStep) {
    return (
      <div className="rounded-lg border border-border bg-card p-3 space-y-2">
        <div className="flex items-center gap-1.5 text-ui-sm font-medium text-foreground">
          <Eye className="size-4 text-fuchsia-500" />
          <span>Replay Theater (/replay)</span>
        </div>
        <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
          Run <code className="font-mono text-fuchsia-500">/replay</code> in chat or record file edits to step through diffs here.
        </div>
      </div>
    );
  }

  return (
    <div
      className="rounded-lg border border-fuchsia-500/35 bg-card shadow-xs overflow-hidden"
      style={{ borderLeftWidth: "3px", borderLeftColor: "var(--color-terminal-magenta)" }}
      data-mod-card="replay-theater"
    >
      {/* Header */}
      <div className="flex items-center justify-between gap-2 bg-fuchsia-500/10 px-3 py-2 border-b border-fuchsia-500/20">
        <div className="flex min-w-0 items-center gap-1.5">
          <Eye className="size-4 shrink-0 text-fuchsia-500" aria-hidden="true" />
          <span className="truncate text-ui-sm font-semibold text-foreground">
            Replay Theater
          </span>
          <span className="shrink-0 rounded-full bg-fuchsia-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-fuchsia-600 dark:text-fuchsia-300">
            {safeIndex + 1}/{steps.length}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <span className="font-mono text-[11px] font-medium text-diff-added">
            +{diffStats.additions}
          </span>
          <span className="font-mono text-[11px] font-medium text-diff-removed">
            -{diffStats.deletions}
          </span>
          <button
            type="button"
            onClick={() => onReplayStep("close", safeIndex)}
            aria-label="Close Replay Theater"
            className="inline-flex size-7 items-center justify-center rounded-md text-foreground-subtle hover:bg-hover hover:text-foreground"
          >
            <X className="size-3.5" />
          </button>
        </div>
      </div>

      <div className="p-2.5 space-y-2">
        {/* Step pills 1 2 3 ... */}
        <div className="ac-scroll-x flex items-center gap-1 pb-0.5" role="tablist" aria-label="Replay steps">
          {steps.map((step, idx) => {
            const isSelected = idx === safeIndex;
            return (
              <button
                key={`${step.index}-${idx}`}
                type="button"
                role="tab"
                aria-selected={isSelected}
                title={step.label}
                onClick={() => {
                  onSelectIndex(idx);
                  onReplayStep("goto", idx);
                }}
                className={`inline-flex h-7 min-w-7 shrink-0 items-center justify-center rounded-full px-2 font-mono text-[11px] font-semibold transition-colors ${
                  isSelected
                    ? "bg-fuchsia-500 text-white shadow-xs"
                    : "border border-border bg-surface text-foreground-subtle hover:bg-hover hover:text-foreground"
                }`}
              >
                {idx + 1}
              </button>
            );
          })}
        </div>

        {/* Active file + step label */}
        <div className="flex items-center justify-between gap-2 text-ui-xs">
          <span className="truncate font-mono font-medium text-foreground">
            {activeStep.filePath || activeStep.label}
          </span>
          {activeStep.filePath && activeStep.label !== activeStep.filePath && (
            <span className="shrink-0 truncate max-w-[45%] text-[11px] text-foreground-subtle">
              {activeStep.label}
            </span>
          )}
        </div>

        {/* Colored +/- diff preview */}
        <div className="ac-scroll-x max-h-44 overflow-y-auto rounded-md border border-border bg-background font-mono text-[11px] leading-relaxed">
          {diffLines.map((line, i) => {
            const isAdd = line.startsWith("+") && !line.startsWith("+++");
            const isDel = line.startsWith("-") && !line.startsWith("---");
            const isHunk = line.startsWith("@@");
            return (
              <div
                key={i}
                className={`px-2 py-0.5 whitespace-pre ${
                  isAdd
                    ? "bg-success-surface text-diff-added"
                    : isDel
                      ? "bg-destructive-surface text-diff-removed"
                      : isHunk
                        ? "bg-fuchsia-500/10 text-fuchsia-600 dark:text-fuchsia-300 font-semibold"
                        : "text-foreground-subtle"
                }`}
              >
                {line || " "}
              </div>
            );
          })}
        </div>

        {/* Prev / Next / Close controls */}
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={safeIndex <= 0}
            onClick={() => {
              const prev = Math.max(0, safeIndex - 1);
              onSelectIndex(prev);
              onReplayStep("prev", prev);
            }}
            className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-border bg-surface px-2.5 py-1.5 text-ui-xs font-medium text-foreground hover:bg-hover disabled:opacity-40"
          >
            <ChevronLeft className="size-3.5" />
            <span>Prev</span>
          </button>
          <button
            type="button"
            disabled={safeIndex >= steps.length - 1}
            onClick={() => {
              const next = Math.min(steps.length - 1, safeIndex + 1);
              onSelectIndex(next);
              onReplayStep("next", next);
            }}
            className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-fuchsia-500/35 bg-fuchsia-500/12 px-2.5 py-1.5 text-ui-xs font-medium text-fuchsia-600 dark:text-fuchsia-300 hover:bg-fuchsia-500/20 disabled:opacity-40"
          >
            <span>Next</span>
            <ChevronRight className="size-3.5" />
          </button>
          <button
            type="button"
            onClick={() => onReplayStep("close", safeIndex)}
            className="ac-touch-target inline-flex items-center justify-center gap-1 rounded-md border border-border bg-surface px-2.5 py-1.5 text-ui-xs font-medium text-foreground-subtle hover:bg-hover hover:text-foreground"
          >
            <X className="size-3.5" />
            <span>Close</span>
          </button>
        </div>
      </div>
    </div>
  );
}

/* ============================================================================
 * 3. Token Weather 12-Turn Sparkline Bar (Phone vs Tablet Adaptive)
 * ========================================================================== */

function TokenWeatherBar({
  weather,
  compact,
}: {
  weather: TokenWeatherSnapshot;
  compact: boolean;
}) {
  const [expanded, setExpanded] = useState(!compact);
  const meta = resolveWeatherMeta(weather.band);
  const WeatherIcon = meta.icon;

  const sparkLevels = useMemo(() => {
    const src = weather.sparkline.slice(-12);
    if (src.length === 0) return [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1];
    return src.map((v) => Math.min(7, Math.max(0, Math.round(v))));
  }, [weather.sparkline]);

  const sparkUnicode = useMemo(() => buildSparklineString(sparkLevels), [sparkLevels]);
  const delta = Number.isFinite(weather.trendDeltaPct) ? weather.trendDeltaPct : 0;
  const deltaArrow = delta > 0 ? "▲" : delta < 0 ? "▼" : "•";
  const deltaColor =
    delta > 15
      ? "text-destructive"
      : delta < -5
        ? "text-success"
        : "text-foreground-subtle";

  return (
    <div
      className="rounded-lg border border-border bg-card px-3 py-2 space-y-1.5"
      data-mod-card="token-weather"
    >
      {/* Top responsive strip: compact on phone, single-line detailed on tablet */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span
            className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-semibold ${meta.badgeClass}`}
          >
            <WeatherIcon className="size-3 shrink-0" aria-hidden="true" />
            <span>{meta.label}</span>
          </span>

          {/* Trend delta ▲ / ▼ */}
          <span className={`font-mono text-[11px] font-semibold ${deltaColor}`}>
            {deltaArrow} {delta >= 0 ? "+" : ""}
            {Math.round(delta)}%
          </span>

          {typeof weather.currentPercent === "number" && (
            <span className="hidden sm:inline font-mono text-[11px] text-foreground-subtle">
              {Math.round(weather.currentPercent)}% ctx
            </span>
          )}
        </div>

        {/* 12-turn SVG + Unicode sparkline */}
        <div className="flex items-center gap-2">
          <svg
            width={Math.max(54, sparkLevels.length * 6)}
            height={18}
            viewBox={`0 0 ${Math.max(12, sparkLevels.length) * 6} 18`}
            className="shrink-0 overflow-visible"
            role="img"
            aria-label={`12-turn token sparkline ${sparkUnicode}`}
          >
            {sparkLevels.map((lvl, idx) => {
              const barH = Math.max(2, Math.round(((lvl + 1) / 8) * 16));
              const isLatest = idx === sparkLevels.length - 1;
              return (
                <rect
                  key={idx}
                  x={idx * 6 + 0.5}
                  y={18 - barH}
                  width={4.5}
                  height={barH}
                  rx={1.2}
                  fill={meta.barColor}
                  fillOpacity={isLatest ? 1 : 0.45 + (idx / Math.max(1, sparkLevels.length)) * 0.45}
                />
              );
            })}
          </svg>
          <span
            className="hidden sm:inline font-mono text-xs tracking-wider text-foreground-subtle select-all"
            title="12-turn Unicode sparkline"
          >
            {sparkUnicode}
          </span>
          {compact && (
            <button
              type="button"
              onClick={() => setExpanded((v) => !v)}
              aria-label={expanded ? "Collapse token weather details" : "Expand token weather details"}
              className="inline-flex size-6 items-center justify-center rounded text-foreground-subtle hover:bg-hover"
            >
              {expanded ? <ChevronUp className="size-3.5" /> : <ChevronDown className="size-3.5" />}
            </button>
          )}
        </div>
      </div>

      {/* Forecast detail (always visible on tablet or expanded on phone) */}
      {(expanded || !compact) && (
        <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-1 border-t border-border/70 pt-1.5 text-ui-xs text-foreground-subtle">
          <span className="truncate">{weather.forecastText}</span>
          <div className="flex items-center gap-2 shrink-0 font-mono text-[11px]">
            <span className="sm:hidden tracking-wider">{sparkUnicode}</span>
            {typeof weather.turnsRemaining === "number" && (
              <span>~{weather.turnsRemaining} turns left</span>
            )}
            {typeof weather.contextTokens === "number" && typeof weather.contextLimit === "number" && (
              <span>
                {formatCompactTokens(weather.contextTokens)}/{formatCompactTokens(weather.contextLimit)}
              </span>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

/* ============================================================================
 * 4. Action Cards Strip (Fenced `action-card` Proposals)
 * ========================================================================== */

function ActionCardsStrip({
  cards,
  onRespond,
}: {
  cards: ActionCardProposal[];
  onRespond: (cardId: string, decision: "accept" | "dismiss") => void;
}) {
  if (cards.length === 0) return null;

  return (
    <div className="space-y-1.5" data-mod-card="action-cards">
      <div className="flex items-center justify-between px-0.5 text-[11px] font-medium text-foreground-subtle">
        <span className="inline-flex items-center gap-1">
          <Sparkles className="size-3.5 text-sky-500" />
          <span>Proposed Actions ({cards.length})</span>
        </span>
      </div>
      <div className="ac-scroll-x flex sm:grid sm:grid-cols-2 gap-2 pb-0.5">
        {cards.map((card) => {
          const status = card.status ?? "pending";
          return (
            <div
              key={card.id}
              className="w-[260px] sm:w-auto shrink-0 rounded-lg border border-border bg-card p-2.5 flex flex-col justify-between gap-2 shadow-2xs"
            >
              <div className="space-y-1">
                <div className="flex items-start justify-between gap-1.5">
                  <span className="text-ui-sm font-medium text-foreground leading-snug">
                    {card.title}
                  </span>
                  {card.kind && (
                    <span className="shrink-0 rounded bg-surface px-1.5 py-0.5 font-mono text-[10px] text-foreground-subtle">
                      {card.kind}
                    </span>
                  )}
                </div>
                {card.description && (
                  <p className="text-ui-xs text-foreground-subtle line-clamp-2">
                    {card.description}
                  </p>
                )}
                {card.commandPreview && (
                  <div className="truncate rounded bg-surface px-2 py-1 font-mono text-[10px] text-foreground-subtle">
                    {card.commandPreview}
                  </div>
                )}
              </div>

              {status === "pending" ? (
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => onRespond(card.id, "accept")}
                    className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md bg-primary px-2.5 py-1 text-ui-xs font-medium text-primary-foreground hover:opacity-90"
                  >
                    <Check className="size-3.5" />
                    <span>{card.acceptLabel || "Accept"}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => onRespond(card.id, "dismiss")}
                    className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1 rounded-md border border-border bg-surface px-2.5 py-1 text-ui-xs font-medium text-foreground-subtle hover:bg-hover hover:text-foreground"
                  >
                    <span>{card.dismissLabel || "Not Now"}</span>
                  </button>
                </div>
              ) : (
                <div className="text-[11px] capitalize text-foreground-subtle">
                  {status === "accepted" ? "Accepted" : "Dismissed"}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

/* ============================================================================
 * 5. Session Auto-Resume Recovery Card (Android LMK Interruption)
 * ========================================================================== */

function AutoResumeCard({
  recovery,
  onRespond,
}: {
  recovery: AutoResumeRecovery;
  onRespond: (recoveryId: string, decision: "continue" | "dismiss") => void;
}) {
  const [settleRemainingSecs, setSettleRemainingSecs] = useState(() =>
    Math.max(0, Math.ceil((recovery.settleRemainingMs ?? 0) / 1000)),
  );

  useEffect(() => {
    setSettleRemainingSecs(Math.max(0, Math.ceil((recovery.settleRemainingMs ?? 0) / 1000)));
  }, [recovery.id, recovery.settleRemainingMs]);

  useEffect(() => {
    if (settleRemainingSecs <= 0) return;
    const timer = window.setInterval(() => {
      setSettleRemainingSecs((prev) => Math.max(0, prev - 1));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [settleRemainingSecs > 0]);

  const status = recovery.status ?? "pending";

  return (
    <div
      className="rounded-lg border border-sky-500/35 bg-card shadow-xs overflow-hidden"
      style={{ borderLeftWidth: "3px", borderLeftColor: "var(--color-terminal-blue)" }}
      data-mod-card="auto-resume"
    >
      <div className="bg-progress-surface px-3 py-2 flex items-start justify-between gap-2">
        <div className="flex items-start gap-2 min-w-0">
          <RotateCcw className="size-4 shrink-0 mt-0.5 text-progress-surface-foreground" />
          <div className="min-w-0">
            <div className="text-ui-sm font-semibold text-progress-surface-foreground">
              Session Interrupted ({recovery.interruptedCount})
            </div>
            <div className="text-ui-xs text-progress-surface-foreground/85">
              {recovery.reason}
            </div>
          </div>
        </div>
        {settleRemainingSecs > 0 && (
          <span className="shrink-0 rounded-full bg-background/70 px-2 py-0.5 font-mono text-[10px] text-foreground-subtle">
            Settle {formatCountdownSecs(settleRemainingSecs)}
          </span>
        )}
      </div>

      <div className="px-3 py-2 space-y-2">
        {recovery.sessions.length > 0 && (
          <ul className="space-y-1">
            {recovery.sessions.slice(0, 4).map((sess) => (
              <li
                key={sess.id}
                className="flex items-center justify-between gap-2 rounded bg-surface px-2 py-1 text-ui-xs"
              >
                <span className="truncate font-medium text-foreground">{sess.title}</span>
                {sess.interruptedTool && (
                  <span className="shrink-0 font-mono text-[10px] text-foreground-subtle">
                    {sess.interruptedTool}
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}

        {status === "pending" ? (
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => onRespond(recovery.id, "continue")}
              className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1.5 rounded-md bg-primary px-3 py-1.5 text-ui-xs font-medium text-primary-foreground hover:opacity-90"
            >
              <Play className="size-3.5" />
              <span>Continue</span>
            </button>
            <button
              type="button"
              onClick={() => onRespond(recovery.id, "dismiss")}
              className="ac-touch-target inline-flex flex-1 items-center justify-center gap-1.5 rounded-md border border-border bg-surface px-3 py-1.5 text-ui-xs font-medium text-foreground-subtle hover:bg-hover hover:text-foreground"
            >
              <X className="size-3.5" />
              <span>Dismiss</span>
            </button>
          </div>
        ) : (
          <div className="text-[11px] capitalize text-foreground-subtle">
            Recovery: {status}
          </div>
        )}
      </div>
    </div>
  );
}

/* ============================================================================
 * Main Exported Component: AbovePromptModsBand
 * ========================================================================== */

export function AbovePromptModsBand({
  data,
  variant = "floating",
  replayIndex,
  onChangeReplayIndex,
  onBlastRadiusRespond,
  onReplayStep,
  onActionCardRespond,
  onAutoResumeRespond,
  onOpenFullPanel,
}: AbovePromptModsBandProps) {
  const [collapsed, setCollapsed] = useState(false);

  const pendingBlastAlerts = useMemo(
    () => data.blastRadius.filter((a) => (a.status ?? "pending") === "pending"),
    [data.blastRadius],
  );
  const pendingActionCards = useMemo(
    () => data.actionCards.filter((c) => (c.status ?? "pending") === "pending"),
    [data.actionCards],
  );
  const activeAutoResume =
    data.autoResume && (data.autoResume.status ?? "pending") === "pending"
      ? data.autoResume
      : null;
  const replayOpen = Boolean(data.replayActive && data.replaySteps.length > 0);
  const elevatedWeather =
    data.tokenWeather.band === "showers" ||
    data.tokenWeather.band === "storm" ||
    data.tokenWeather.band === "compact-soon" ||
    data.tokenWeather.band === "critical";

  const activeItemCount =
    pendingBlastAlerts.length +
    (replayOpen ? 1 : 0) +
    pendingActionCards.length +
    (activeAutoResume ? 1 : 0) +
    (elevatedWeather ? 1 : 0);

  if (variant === "floating") {
    if (activeItemCount === 0) return null;

    const weatherMeta = resolveWeatherMeta(data.tokenWeather.band);

    return (
      <section
        className="ac-above-prompt-band"
        aria-label="Active Assistant Mods and Controls"
        data-androidcode-mods-band="true"
      >
        <div className="rounded-xl border border-border-hover bg-panel/95 backdrop-blur-md shadow-lg overflow-hidden">
          {/* Dockable collapse strip */}
          <div className="flex items-center justify-between gap-2 border-b border-border/80 bg-header/90 px-3 py-1.5">
            <button
              type="button"
              onClick={() => setCollapsed((v) => !v)}
              className="flex min-w-0 flex-1 items-center gap-2 text-left"
              aria-expanded={!collapsed}
            >
              <Sparkles className="size-3.5 shrink-0 text-sky-500" aria-hidden="true" />
              <span className="truncate text-ui-xs font-semibold text-foreground">
                Active Mods ({activeItemCount})
              </span>
              {pendingBlastAlerts.length > 0 && (
                <span className="rounded-full bg-warning-surface px-1.5 py-0.5 text-[10px] font-semibold text-warning-surface-foreground">
                  {pendingBlastAlerts.length} Blast
                </span>
              )}
              {replayOpen && (
                <span className="rounded-full bg-fuchsia-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-fuchsia-600 dark:text-fuchsia-300">
                  Replay
                </span>
              )}
              {elevatedWeather && (
                <span className={`rounded-full border px-1.5 py-0.5 text-[10px] font-semibold ${weatherMeta.badgeClass}`}>
                  {weatherMeta.label}
                </span>
              )}
            </button>
            <div className="flex shrink-0 items-center gap-1">
              {onOpenFullPanel && (
                <button
                  type="button"
                  onClick={onOpenFullPanel}
                  className="rounded px-1.5 py-0.5 text-[10px] font-medium text-foreground-subtle hover:bg-hover hover:text-foreground"
                >
                  Open
                </button>
              )}
              <button
                type="button"
                onClick={() => setCollapsed((v) => !v)}
                aria-label={collapsed ? "Expand active mods strip" : "Collapse active mods strip"}
                className="inline-flex size-6 items-center justify-center rounded text-foreground-subtle hover:bg-hover hover:text-foreground"
              >
                {collapsed ? <ChevronUp className="size-3.5" /> : <ChevronDown className="size-3.5" />}
              </button>
            </div>
          </div>

          {!collapsed && (
            <div className="max-h-[46vh] overflow-y-auto p-2.5 space-y-2">
              {pendingBlastAlerts.map((alert) => (
                <BlastRadiusCard
                  key={alert.id}
                  alert={alert}
                  compact={true}
                  onRespond={onBlastRadiusRespond}
                />
              ))}

              {activeAutoResume && (
                <AutoResumeCard
                  recovery={activeAutoResume}
                  onRespond={onAutoResumeRespond}
                />
              )}

              {replayOpen && (
                <ReplayTheaterCard
                  steps={data.replaySteps}
                  replayIndex={replayIndex}
                  compact={true}
                  onSelectIndex={onChangeReplayIndex}
                  onReplayStep={onReplayStep}
                />
              )}

              {pendingActionCards.length > 0 && (
                <ActionCardsStrip
                  cards={pendingActionCards}
                  onRespond={onActionCardRespond}
                />
              )}

              {elevatedWeather && (
                <TokenWeatherBar weather={data.tokenWeather} compact={true} />
              )}
            </div>
          )}
        </div>
      </section>
    );
  }

  /* Embedded drawer view ("Mods & Replay" tab) */
  return (
    <div className="space-y-3">
      {/* Token Weather always shown at top */}
      <TokenWeatherBar weather={data.tokenWeather} compact={false} />

      {/* Auto-Resume Recovery Card if present */}
      {data.autoResume ? (
        <AutoResumeCard recovery={data.autoResume} onRespond={onAutoResumeRespond} />
      ) : (
        <div className="rounded-lg border border-border bg-card p-3 space-y-1.5">
          <div className="flex items-center gap-1.5 text-ui-sm font-medium text-foreground">
            <RotateCcw className="size-4 text-sky-500" />
            <span>Session Auto-Resume</span>
          </div>
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            Clean session state. If Android LMK interrupts a running turn, a recovery card appears here automatically.
          </div>
        </div>
      )}

      {/* Blast Radius Guard */}
      <div className="space-y-2">
        <div className="flex items-center justify-between px-0.5">
          <div className="flex items-center gap-1.5 text-ui-sm font-medium text-foreground">
            <Flame className="size-4 text-warning" />
            <span>Blast Radius Guard ({data.blastRadius.length})</span>
          </div>
        </div>
        {data.blastRadius.length === 0 ? (
          <div className="rounded-lg border border-border bg-card p-3">
            <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
              No destructive shell commands flagged. Dry-run impact previews trigger automatically before risky operations.
            </div>
          </div>
        ) : (
          <div className="space-y-2">
            {data.blastRadius.map((alert) => (
              <BlastRadiusCard
                key={alert.id}
                alert={alert}
                compact={false}
                onRespond={onBlastRadiusRespond}
              />
            ))}
          </div>
        )}
      </div>

      {/* Replay Theater */}
      <ReplayTheaterCard
        steps={data.replaySteps}
        replayIndex={replayIndex}
        compact={false}
        onSelectIndex={onChangeReplayIndex}
        onReplayStep={onReplayStep}
      />

      {/* Action Cards */}
      {data.actionCards.length > 0 ? (
        <ActionCardsStrip cards={data.actionCards} onRespond={onActionCardRespond} />
      ) : (
        <div className="rounded-lg border border-border bg-card p-3 space-y-1.5">
          <div className="flex items-center gap-1.5 text-ui-sm font-medium text-foreground">
            <Sparkles className="size-4 text-sky-500" />
            <span>Action Cards</span>
          </div>
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            Fenced <code className="font-mono">action-card</code> proposals emitted by the assistant appear here for 1-tap approval.
          </div>
        </div>
      )}
    </div>
  );
}
