import { lazy, Suspense, useMemo, useState } from "react";
import {
  Activity,
  AlertOctagon,
  Brain,
  Database,
  Gauge,
  Layers,
  OctagonX,
  Percent,
  RotateCcw,
  Shield,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wrench,
} from "lucide-react";
import {
  formatCompactTokens,
  type EconomizerMechanismId,
  type EconomizerMicroSkill,
  type EconomizerSnapshot,
  type EconomizerToolEntry,
  type LoopGuardLevel,
} from "./types.js";

const LazyEconomizerBurnChart = lazy(() => import("./EconomizerBurnChart.js"));

export interface TokenEconomizerTabProps {
  data: EconomizerSnapshot;
  onToggleShadow: (shadowMode: boolean) => void;
  onToggleMechanism: (mechanism: EconomizerMechanismId, enabled: boolean) => void;
  onChangeLoopGuardLevel: (level: LoopGuardLevel) => void;
  onStopTurn: (turnId?: string) => void;
  onForgetMicroSkill: (index: number, id?: string) => void;
  onUntool: (toolName: string) => void;
  onProtectTool: (toolName: string, protect: boolean) => void;
}

const MECHANISM_ITEMS: ReadonlyArray<{
  id: EconomizerMechanismId;
  label: string;
  desc: string;
}> = [
  { id: "microSkills", label: "MicroSkills", desc: "Distill & inject workspace EnvFacts" },
  { id: "toolPrune", label: "ToolPrune", desc: "Fold cold tool schemas out of context" },
  { id: "loopGuard", label: "LoopGuard", desc: "Detect stagnation & edit churn loops" },
  { id: "repoMap", label: "RepoMap", desc: "Compact structural symbol index" },
];

const LOOP_GUARD_LEVELS: ReadonlyArray<{
  id: LoopGuardLevel;
  label: string;
}> = [
  { id: "conservative", label: "Conservative" },
  { id: "default", label: "Default" },
  { id: "aggressive", label: "Aggressive" },
];

function microSkillCategoryBadgeClass(category?: string): string {
  const norm = (category ?? "").toLowerCase();
  if (norm.includes("form") || norm.includes("repair")) {
    return "bg-progress-surface text-progress-surface-foreground border-sky-500/25";
  }
  if (norm.includes("boundary") || norm.includes("path") || norm.includes("guard")) {
    return "bg-warning-surface text-warning-surface-foreground border-warning/30";
  }
  if (norm.includes("absent") || norm.includes("missing")) {
    return "bg-destructive-surface text-destructive-surface-foreground border-destructive/25";
  }
  if (norm.includes("shell") || norm.includes("cmd") || norm.includes("build")) {
    return "bg-violet-500/15 text-violet-600 dark:text-violet-300 border-violet-500/25";
  }
  return "bg-success-surface text-success-surface-foreground border-success/25";
}

function ToggleSwitch({
  checked,
  label,
  onChange,
}: {
  checked: boolean;
  label: string;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full transition-colors ${
        checked ? "bg-sky-500" : "bg-secondary"
      }`}
    >
      <span
        className={`inline-block size-4 rounded-full bg-white shadow transition-transform ${
          checked ? "translate-x-6" : "translate-x-1"
        }`}
      />
    </button>
  );
}

export function TokenEconomizerTab({
  data,
  onToggleShadow,
  onToggleMechanism,
  onChangeLoopGuardLevel,
  onStopTurn,
  onForgetMicroSkill,
  onUntool,
  onProtectTool,
}: TokenEconomizerTabProps) {
  const [toolFilter, setToolFilter] = useState<"pruned" | "loaded" | "all">("pruned");
  const [skillCategoryFilter, setSkillCategoryFilter] = useState<string>("all");

  const skillCategories = useMemo(() => {
    const cats = new Set<string>();
    for (const s of data.microSkills) {
      cats.add(s.category || "EnvFact");
    }
    return Array.from(cats);
  }, [data.microSkills]);

  const filteredMicroSkills = useMemo(() => {
    if (skillCategoryFilter === "all") return data.microSkills;
    return data.microSkills.filter((s) => (s.category || "EnvFact") === skillCategoryFilter);
  }, [data.microSkills, skillCategoryFilter]);

  const prunedEntries = useMemo(
    () => data.tools.filter((t) => t.pruned),
    [data.tools],
  );
  const loadedEntries = useMemo(
    () => data.tools.filter((t) => !t.pruned),
    [data.tools],
  );

  const visibleTools = useMemo<EconomizerToolEntry[]>(() => {
    if (toolFilter === "pruned") return prunedEntries;
    if (toolFilter === "loaded") return loadedEntries;
    return data.tools;
  }, [data.tools, loadedEntries, prunedEntries, toolFilter]);

  const totalSchemaTokensSaved = useMemo(
    () => prunedEntries.reduce((acc, item) => acc + Math.max(0, item.schemaTokens), 0),
    [prunedEntries],
  );

  const chartData = useMemo(() => {
    if (data.burnHistory.length > 0) return data.burnHistory;
    if (data.effectiveTokens > 0 || data.tokensSaved > 0) {
      return [
        { turn: "T-2", effective: Math.round(data.effectiveTokens * 0.45), saved: Math.round(data.tokensSaved * 0.35) },
        { turn: "T-1", effective: Math.round(data.effectiveTokens * 0.72), saved: Math.round(data.tokensSaved * 0.68) },
        { turn: "Now", effective: data.effectiveTokens, saved: data.tokensSaved },
      ];
    }
    return [];
  }, [data.burnHistory, data.effectiveTokens, data.tokensSaved]);

  return (
    <div className="space-y-3">
      {/* =====================================================================
       * 1. Stuck-Turn Alert Banner (LoopGuard Intervention)
       * =================================================================== */}
      {data.stuckTurnAlert?.active && (
        <div
          role="alert"
          className="rounded-lg border border-destructive/45 bg-destructive-surface p-3 space-y-2"
          data-economizer-alert="stuck-turn"
        >
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-start gap-2 min-w-0">
              <AlertOctagon className="size-4 shrink-0 mt-0.5 text-destructive" />
              <div className="min-w-0">
                <div className="text-ui-sm font-semibold text-destructive-surface-foreground">
                  Stuck-Turn Loop Detected
                </div>
                <div className="mt-0.5 text-ui-xs text-destructive-surface-foreground/90">
                  {data.stuckTurnAlert.reason}
                </div>
                <div className="mt-1 flex flex-wrap gap-1.5 font-mono text-[10px] text-destructive-surface-foreground/85">
                  {typeof data.stuckTurnAlert.editChurn === "number" && (
                    <span className="rounded bg-background/60 px-1.5 py-0.5">
                      churn: {data.stuckTurnAlert.editChurn}x
                    </span>
                  )}
                  {typeof data.stuckTurnAlert.errorStreak === "number" && (
                    <span className="rounded bg-background/60 px-1.5 py-0.5">
                      errors: {data.stuckTurnAlert.errorStreak}
                    </span>
                  )}
                  {typeof data.stuckTurnAlert.stagnationPct === "number" && (
                    <span className="rounded bg-background/60 px-1.5 py-0.5">
                      stagnation: {Math.round(data.stuckTurnAlert.stagnationPct)}%
                    </span>
                  )}
                </div>
              </div>
            </div>
            <button
              type="button"
              onClick={() => onStopTurn(data.stuckTurnAlert?.turnId)}
              className="ac-touch-target inline-flex shrink-0 items-center gap-1 rounded-md bg-destructive px-2.5 py-1.5 text-ui-xs font-semibold text-destructive-foreground hover:opacity-90"
            >
              <OctagonX className="size-3.5" />
              <span>Stop Turn</span>
            </button>
          </div>
        </div>
      )}

      {/* =====================================================================
       * 2. Mode Header + 4-Card KPI Strip
       * =================================================================== */}
      <div className="flex items-center justify-between gap-2 px-0.5">
        <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
          <Sparkles className="size-4 text-sky-500" />
          <span>Token Optimizer</span>
        </div>
        <span
          className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-semibold ${
            data.shadowMode
              ? "border-warning/35 bg-warning-surface text-warning-surface-foreground"
              : "border-success/30 bg-success-surface text-success-surface-foreground"
          }`}
        >
          <span
            className={`size-1.5 rounded-full ${
              data.shadowMode ? "bg-warning" : "bg-success"
            }`}
          />
          <span>{data.shadowMode ? "Shadow Dry-Run" : "Active"}</span>
        </span>
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div className="rounded-lg border border-border bg-card p-2.5">
          <div className="flex items-center gap-1.5 text-[11px] text-foreground-subtle">
            <Activity className="size-3.5 text-sky-500" />
            <span>Effective Tokens</span>
          </div>
          <div className="mt-1 font-mono text-base font-semibold text-foreground">
            {formatCompactTokens(data.effectiveTokens)}
          </div>
          <div className="text-[10px] text-foreground-subtle">
            of {formatCompactTokens(data.rawTokens)} raw
          </div>
        </div>

        <div className="rounded-lg border border-border bg-card p-2.5">
          <div className="flex items-center gap-1.5 text-[11px] text-foreground-subtle">
            <Gauge className="size-3.5 text-teal-500" />
            <span>Saved Tokens</span>
          </div>
          <div className="mt-1 font-mono text-base font-semibold text-foreground">
            {formatCompactTokens(data.tokensSaved)}
          </div>
          <div className="text-[10px] font-medium text-success">
            {data.savingsPercent.toFixed(1)}% saved
          </div>
        </div>

        <div className="rounded-lg border border-border bg-card p-2.5">
          <div className="flex items-center gap-1.5 text-[11px] text-foreground-subtle">
            <Database className="size-3.5 text-violet-500" />
            <span>Cache Hit %</span>
          </div>
          <div className="mt-1 font-mono text-base font-semibold text-foreground">
            {data.cacheHitPercent.toFixed(1)}%
          </div>
          <div className="text-[10px] text-foreground-subtle">Prompt prefix reuse</div>
        </div>

        <div className="rounded-lg border border-border bg-card p-2.5">
          <div className="flex items-center gap-1.5 text-[11px] text-foreground-subtle">
            <Percent className="size-3.5 text-amber-500" />
            <span>Overhead %</span>
          </div>
          <div className="mt-1 font-mono text-base font-semibold text-foreground">
            {data.overheadPercent.toFixed(1)}%
          </div>
          <div className="text-[10px] text-foreground-subtle">
            {data.loopGuardNudges} LoopGuard nudge{data.loopGuardNudges === 1 ? "" : "s"}
          </div>
        </div>
      </div>

      {/* =====================================================================
       * 3. Lazy Recharts Effective vs Saved Token Chart
       * =================================================================== */}
      {chartData.length > 0 && (
        <div className="rounded-lg border border-border bg-card p-3 space-y-1.5">
          <div className="flex items-center justify-between text-ui-xs">
            <span className="font-medium text-foreground">Effective vs. Saved Burn</span>
            <div className="flex items-center gap-2 text-[10px] text-foreground-subtle">
              <span className="inline-flex items-center gap-1">
                <span
                  className="size-2 rounded-full"
                  style={{ backgroundColor: "var(--color-usage-chart-1)" }}
                />
                Effective
              </span>
              <span className="inline-flex items-center gap-1">
                <span
                  className="size-2 rounded-full"
                  style={{ backgroundColor: "var(--color-usage-chart-2)" }}
                />
                Saved
              </span>
            </div>
          </div>
          <Suspense
            fallback={
              <div className="h-36 w-full animate-pulse rounded-md bg-surface" aria-hidden="true" />
            }
          >
            <LazyEconomizerBurnChart data={chartData} />
          </Suspense>
        </div>
      )}

      {/* =====================================================================
       * 4. Master Shadow Mode + Per-Mechanism Toggles + LoopGuard Level
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-3">
        {/* Master Shadow Dry-Run */}
        <div className="flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="text-ui-sm font-semibold text-foreground">Shadow Dry-Run Mode</div>
            <div className="text-ui-xs text-foreground-subtle">
              Measure projected token savings without mutating prompts or pruning schemas
            </div>
          </div>
          <ToggleSwitch
            checked={data.shadowMode}
            label="Toggle Shadow Dry-Run Mode"
            onChange={onToggleShadow}
          />
        </div>

        {/* Per-Mechanism Mode Toggles */}
        <div className="border-t border-border pt-2.5 space-y-2">
          <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wide text-foreground-subtle">
            <Layers className="size-3.5" />
            <span>Mechanisms</span>
          </div>
          <div className="grid grid-cols-1 gap-1.5">
            {MECHANISM_ITEMS.map((mech) => {
              const enabled = data.mechanisms[mech.id];
              return (
                <div
                  key={mech.id}
                  className="flex items-center justify-between gap-2 rounded-md border border-border/80 bg-surface px-2.5 py-2"
                >
                  <div className="min-w-0">
                    <div className="text-ui-xs font-medium text-foreground">{mech.label}</div>
                    <div className="text-[11px] text-foreground-subtle truncate">{mech.desc}</div>
                  </div>
                  <ToggleSwitch
                    checked={enabled}
                    label={`Toggle ${mech.label}`}
                    onChange={(next) => onToggleMechanism(mech.id, next)}
                  />
                </div>
              );
            })}
          </div>
        </div>

        {/* LoopGuard Aggressiveness Selector */}
        <div className="border-t border-border pt-2.5 space-y-2">
          <div className="flex items-center justify-between gap-2 text-ui-xs">
            <div className="flex items-center gap-1.5 font-medium text-foreground">
              <RotateCcw className="size-3.5 text-amber-500" />
              <span>LoopGuard Aggressiveness</span>
            </div>
            <span className="truncate rounded-full bg-surface px-2 py-0.5 text-[10px] text-foreground-subtle">
              {data.loopGuardStatus}
            </span>
          </div>
          <div
            role="radiogroup"
            aria-label="LoopGuard aggressiveness level"
            className="grid grid-cols-3 gap-1 rounded-lg border border-border bg-surface p-1"
          >
            {LOOP_GUARD_LEVELS.map((lvl) => {
              const active = data.loopGuardLevel === lvl.id;
              return (
                <button
                  key={lvl.id}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  onClick={() => onChangeLoopGuardLevel(lvl.id)}
                  className={`ac-touch-target rounded-md px-2 py-1 text-[11px] font-medium transition-colors ${
                    active
                      ? "bg-card text-foreground shadow-xs ring-1 ring-border"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  {lvl.label}
                </button>
              );
            })}
          </div>
        </div>
      </div>

      {/* =====================================================================
       * 5. MicroSkills Inspector (Learned EnvFacts + 1-tap Forget)
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
            <Brain className="size-4 text-violet-500" />
            <span>MicroSkills Inspector ({data.microSkills.length})</span>
          </div>
          {skillCategories.length > 1 && (
            <div className="ac-scroll-x flex items-center gap-1">
              <button
                type="button"
                onClick={() => setSkillCategoryFilter("all")}
                className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                  skillCategoryFilter === "all"
                    ? "bg-primary text-primary-foreground"
                    : "bg-surface text-foreground-subtle"
                }`}
              >
                All
              </button>
              {skillCategories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  onClick={() => setSkillCategoryFilter(cat)}
                  className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                    skillCategoryFilter === cat
                      ? "bg-primary text-primary-foreground"
                      : "bg-surface text-foreground-subtle"
                  }`}
                >
                  {cat}
                </button>
              ))}
            </div>
          )}
        </div>

        {filteredMicroSkills.length === 0 ? (
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            No distilled EnvFacts yet. Repeated form repairs, path boundaries, and absent-tool checks automatically distill here.
          </div>
        ) : (
          <ul className="space-y-1.5">
            {filteredMicroSkills.map((skill: EconomizerMicroSkill) => {
              const cat = skill.category || "EnvFact";
              return (
                <li
                  key={skill.id}
                  className="flex items-start justify-between gap-2 rounded-md border border-border bg-surface px-2.5 py-2 text-ui-xs"
                >
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span
                        className={`rounded-full border px-1.5 py-0.5 font-mono text-[10px] font-semibold ${microSkillCategoryBadgeClass(cat)}`}
                      >
                        {cat}
                      </span>
                      {skill.state && (
                        <span className="rounded bg-card px-1.5 py-0.5 text-[10px] text-foreground-subtle">
                          {skill.state}
                        </span>
                      )}
                      <span className="font-mono text-[10px] text-foreground-subtlest">
                        #{skill.index}
                      </span>
                    </div>
                    <div className="text-foreground leading-snug">{skill.summary}</div>
                    <div className="flex items-center gap-2 text-[10px] text-foreground-subtle">
                      <span>Confirmed {skill.uses}x</span>
                      {typeof skill.firingRate === "number" && (
                        <span>· Fire rate {Math.round(skill.firingRate * 100)}%</span>
                      )}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => onForgetMicroSkill(skill.index, skill.id)}
                    aria-label={`Forget microskill ${skill.index}`}
                    title="Forget this MicroSkill"
                    className="ac-touch-target inline-flex shrink-0 items-center gap-1 rounded-md border border-border bg-card px-2 py-1 text-[11px] font-medium text-foreground-subtle hover:border-destructive/40 hover:bg-destructive-surface hover:text-destructive"
                  >
                    <Trash2 className="size-3.5" />
                    <span className="hidden sm:inline">Forget</span>
                  </button>
                </li>
              );
            })}
          </ul>
        )}
      </div>

      {/* =====================================================================
       * 6. ToolPrune Inspector (Loaded vs Pruned + Restore untool + Protect)
       * =================================================================== */}
      <div className="rounded-lg border border-border bg-card p-3 space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-ui-sm font-semibold text-foreground">
            <Wrench className="size-4 text-sky-500" />
            <span>ToolPrune Inspector</span>
          </div>
          {totalSchemaTokensSaved > 0 && (
            <span className="rounded-full bg-success-surface px-2 py-0.5 font-mono text-[10px] font-semibold text-success-surface-foreground">
              -{formatCompactTokens(totalSchemaTokensSaved)} tok/turn
            </span>
          )}
        </div>

        {/* Segmented filter */}
        <div className="grid grid-cols-3 gap-1 rounded-lg border border-border bg-surface p-1 text-[11px]">
          <button
            type="button"
            onClick={() => setToolFilter("pruned")}
            className={`rounded-md py-1 font-medium ${
              toolFilter === "pruned"
                ? "bg-card text-foreground shadow-2xs"
                : "text-foreground-subtle"
            }`}
          >
            Pruned ({prunedEntries.length})
          </button>
          <button
            type="button"
            onClick={() => setToolFilter("loaded")}
            className={`rounded-md py-1 font-medium ${
              toolFilter === "loaded"
                ? "bg-card text-foreground shadow-2xs"
                : "text-foreground-subtle"
            }`}
          >
            Loaded ({loadedEntries.length})
          </button>
          <button
            type="button"
            onClick={() => setToolFilter("all")}
            className={`rounded-md py-1 font-medium ${
              toolFilter === "all"
                ? "bg-card text-foreground shadow-2xs"
                : "text-foreground-subtle"
            }`}
          >
            All ({data.tools.length})
          </button>
        </div>

        {visibleTools.length === 0 ? (
          <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
            {toolFilter === "pruned"
              ? "No pruned tools right now. Idle builtin & mcp__* tool schemas fold automatically after cold sessions."
              : "No tool entries reported in this bucket."}
          </div>
        ) : (
          <ul className="space-y-1.5 max-h-60 overflow-y-auto pr-0.5">
            {visibleTools.map((tool) => {
              const isMcp = tool.source === "mcp" || tool.name.startsWith("mcp__");
              const isProtected = Boolean(tool.protected);
              const isPruned = Boolean(tool.pruned);

              return (
                <li
                  key={tool.name}
                  className="flex items-center justify-between gap-2 rounded-md border border-border bg-surface px-2.5 py-2"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="truncate font-mono text-ui-xs font-medium text-foreground">
                        {tool.name}
                      </span>
                      <span
                        className={`rounded px-1.5 py-0.5 font-mono text-[9px] font-semibold uppercase ${
                          isMcp
                            ? "bg-violet-500/15 text-violet-600 dark:text-violet-300"
                            : "bg-card text-foreground-subtle border border-border/70"
                        }`}
                      >
                        {isMcp ? "MCP" : "Builtin"}
                      </span>
                      {isProtected && (
                        <span className="inline-flex items-center gap-0.5 rounded bg-success-surface px-1.5 py-0.5 text-[9px] font-semibold text-success-surface-foreground">
                          <ShieldCheck className="size-2.5" />
                          Protected
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 font-mono text-[10px] text-foreground-subtle">
                      {isPruned
                        ? `Saves ~${formatCompactTokens(tool.schemaTokens)} tok schema`
                        : `Schema cost ~${formatCompactTokens(tool.schemaTokens)} tok`}
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1">
                    {isPruned && (
                      <button
                        type="button"
                        onClick={() => onUntool(tool.name)}
                        title="Restore tool immediately (untool)"
                        className="ac-touch-target inline-flex items-center gap-1 rounded-md bg-primary px-2 py-1 text-[11px] font-medium text-primary-foreground hover:opacity-90"
                      >
                        <RotateCcw className="size-3" />
                        <span>Restore</span>
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => onProtectTool(tool.name, !isProtected)}
                      title={
                        isProtected
                          ? "Remove ToolPrune protection"
                          : "Protect tool from ever being pruned"
                      }
                      className={`ac-touch-target inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium transition-colors ${
                        isProtected
                          ? "border-success/35 bg-success-surface text-success-surface-foreground"
                          : "border-border bg-card text-foreground-subtle hover:bg-hover hover:text-foreground"
                      }`}
                    >
                      <Shield className="size-3" />
                      <span>{isProtected ? "Pinned" : "Protect"}</span>
                    </button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}
