/* ============================================================================
 * Unified Wire Contracts & Helpers for the `androidcode-extensions` RPC Channel
 *
 * Every Wave B/C/D visual surface (DeepSeek Hidden Mods, KiroCrew Crewmates /
 * Timeline / Change Cards / Work Ledger, TokenEconomizer, Security SEL /
 * Expiring YOLO / secret:// Vault / Memory V2 2D Graph / RAG / Automations)
 * shares this strictly typed, backwards-compatible snapshot contract.
 * ========================================================================== */

export type EconomizerMechanismId = "microSkills" | "toolPrune" | "loopGuard" | "repoMap";
export type LoopGuardLevel = "conservative" | "default" | "aggressive";

export interface EconomizerMicroSkill {
  id: string;
  index: number;
  summary: string;
  uses: number;
  confidence?: number;
  category?: string;
  state?: "Active" | "Candidate" | "Retired";
  firingRate?: number;
}

export interface EconomizerToolEntry {
  name: string;
  schemaTokens: number;
  source: "builtin" | "mcp";
  protected?: boolean;
  pruned?: boolean;
  uses?: number;
}

export interface EconomizerBurnPoint {
  turn: string;
  effective: number;
  saved: number;
  cacheRead?: number;
}

export interface EconomizerStuckTurnAlert {
  active: boolean;
  turnId?: string;
  reason: string;
  editChurn?: number;
  errorStreak?: number;
  stagnationPct?: number;
}

export interface EconomizerMechanismsState {
  microSkills: boolean;
  toolPrune: boolean;
  loopGuard: boolean;
  repoMap: boolean;
}

export interface EconomizerSnapshot {
  enabled: boolean;
  shadowMode: boolean;
  tokensSaved: number;
  savingsPercent: number;
  effectiveTokens: number;
  rawTokens: number;
  cacheHitPercent: number;
  overheadPercent: number;
  loopGuardActive: boolean;
  loopGuardNudges: number;
  loopGuardStatus: string;
  loopGuardLevel: LoopGuardLevel;
  mechanisms: EconomizerMechanismsState;
  stuckTurnAlert: EconomizerStuckTurnAlert | null;
  microSkills: EconomizerMicroSkill[];
  prunedTools: string[];
  protectedTools: string[];
  tools: EconomizerToolEntry[];
  burnHistory: EconomizerBurnPoint[];
}

/* ----------------------------------------------------------------------------
 * KiroCrew Crewmates, Timeline Gantt, Change Cards & Work Ledger / Team DAG
 * -------------------------------------------------------------------------- */

export interface CrewmateInfo {
  id: string;
  name: string;
  role: string;
  status: "idle" | "working" | "waiting" | "paused" | "failed";
  currentTask?: string;
  goalLabel?: string;
  krProgressPct?: number;
  krCompleted?: number;
  krTotal?: number;
  canContinue?: boolean;
}

export interface CrewTimelineBar {
  id: string;
  sessionId: string;
  laneLabel?: string;
  label: string;
  kind: "turn" | "tool" | "waiting" | "failed" | "refused";
  startPct: number;
  widthPct: number;
  durationMs?: number;
  endKind?: "recorded" | "next_row" | "now";
}

export interface CrewChangeCard {
  id: string;
  kind: string;
  title: string;
  diffSummary: string;
  riskTier: "low" | "medium" | "high";
  status: "pending" | "approved" | "rejected" | "undone";
  crewmateName?: string;
  undoLabel?: string;
  offersNoUndo?: boolean;
  createdAtMs?: number;
}

export type WorkLedgerTaskStatus =
  | "open"
  | "progress"
  | "blocked"
  | "question"
  | "done"
  | "accepted"
  | "rejected"
  | "abandoned";

export interface WorkLedgerTask {
  id: string;
  title: string;
  owner: string;
  ownerRole?: string;
  status: WorkLedgerTaskStatus;
  priority?: "P0" | "P1" | "P2";
  dependencies: string[];
  writeScopes: string[];
  overlappingTaskIds?: string[];
  progressPct?: number;
  reason?: string;
  revision?: number;
}

export interface CrewSnapshot {
  pausedAll: boolean;
  crewmates: CrewmateInfo[];
  timeline: CrewTimelineBar[];
  changeCards: CrewChangeCard[];
  workLedger: WorkLedgerTask[];
}

/* ----------------------------------------------------------------------------
 * DeepSeek Hidden Mods & AbovePrompt Band
 * -------------------------------------------------------------------------- */

export interface BlastRadiusAlert {
  id: string;
  command: string;
  severity: "low" | "medium" | "high" | "critical";
  riskKind?: string;
  affectedSummary: string;
  affectedFiles?: string[];
  affectedSize?: string;
  affectedCommits?: number;
  dryRunHint?: string;
  status?: "pending" | "proceeded" | "cancelled";
  timestampMs: number;
}

export interface ReplayStep {
  index: number;
  label: string;
  filePath?: string;
  timestampMs: number;
  diffPreview: string;
  additions?: number;
  deletions?: number;
}

export type TokenWeatherBand =
  | "clear"
  | "breezy"
  | "cloudy"
  | "showers"
  | "storm"
  | "compact-soon"
  | "critical";

export interface TokenWeatherSnapshot {
  band: TokenWeatherBand;
  trendDeltaPct: number;
  sparkline: number[]; // up to 12 turns, 0..7 levels
  forecastText: string;
  currentPercent?: number;
  turnsRemaining?: number;
  contextTokens?: number;
  contextLimit?: number;
}

export interface ActionCardProposal {
  id: string;
  title: string;
  description?: string;
  kind?: string;
  acceptLabel?: string;
  dismissLabel?: string;
  commandPreview?: string;
  status?: "pending" | "accepted" | "dismissed";
  timestampMs?: number;
}

export interface AutoResumeSessionEntry {
  id: string;
  title: string;
  interruptedTool?: string;
  stoppedAtMs?: number;
}

export interface AutoResumeRecovery {
  id: string;
  interruptedCount: number;
  reason: string;
  settleRemainingMs?: number;
  sessions: AutoResumeSessionEntry[];
  status?: "pending" | "resumed" | "dismissed";
}

/* ----------------------------------------------------------------------------
 * Security SEL, Expiring YOLO, secret:// Vault, Memory V2, Local RAG & Cron
 * -------------------------------------------------------------------------- */

export interface SecurityAuditEntry {
  id: string;
  timestampMs: number;
  eventType: string;
  summary: string;
  outcome: "allow" | "deny" | "warn";
  hashPrefix?: string;
}

export interface YoloOverrideStatus {
  active: boolean;
  mode: "normal" | "trust_reads" | "trust" | "yolo";
  source?: string;
  remainingSecs: number;
  maxTtlSecs?: number;
  inRenewGrace?: boolean;
  graceRemainingSecs?: number;
  expiresAtMs?: number;
}

/**
 * Metadata-only handle for a vault entry.
 * Secret values are NEVER transported to or rendered inside the WebView UI.
 */
export interface VaultSecretMetadata {
  name: string;
  uri: string;
  readCount: number;
  lastReadAtMs?: number;
  createdAtMs?: number;
  scope?: string;
}

export type MemoryPrivacyMode = "persistent" | "incognito" | "temporary";
export type MemoryDecayBand = "strong" | "fading" | "faded";

export interface MemoryGraphNode {
  id: string;
  title: string;
  snippet?: string;
  cluster: string;
  x: number; // normalized -1..1 or 0..100
  y: number; // normalized -1..1 or 0..100
  strength: number; // 0..1
  decayBand: MemoryDecayBand;
  pinned: boolean;
  importance?: number;
  daysOld?: number;
  tags?: string[];
}

export interface DreamProposal {
  id: string;
  title: string;
  summary: string;
  mergedCount: number;
  sourceIds?: string[];
  status: "pending" | "approved" | "rejected";
  confidence?: number;
}

export interface RagSearchResult {
  id: string;
  sourcePath: string;
  title: string;
  snippet: string;
  score: number;
  anchor?: string;
}

export interface MemoryV2Snapshot {
  privacyMode: MemoryPrivacyMode;
  nodes: MemoryGraphNode[];
  dreamProposals: DreamProposal[];
  ragResults: RagSearchResult[];
  ragDocumentCount: number;
}

export type AutomationScheduleKind = "cron" | "rrule" | "autonudge";
export type AutomationExecutionMode = "zero_token_script" | "minimal_context" | "full_agent";

export interface AutomationJob {
  id: string;
  name: string;
  scheduleExpr: string;
  scheduleKind: AutomationScheduleKind;
  mode: AutomationExecutionMode;
  enabled: boolean;
  paused?: boolean;
  nextRunAtMs?: number;
  lastRunAtMs?: number;
  lastStatus?: "ok" | "failed" | "skipped" | "running";
  runCount?: number;
  commandOrPrompt?: string;
}

export interface ModsSecuritySnapshot {
  blastRadius: BlastRadiusAlert[];
  replaySteps: ReplayStep[];
  replayActive?: boolean;
  replayCurrentIndex?: number;
  tokenWeather: TokenWeatherSnapshot;
  actionCards: ActionCardProposal[];
  autoResume: AutoResumeRecovery | null;
  selChainValid: boolean;
  selTotalEntries: number;
  selEntries: SecurityAuditEntry[];
  yoloOverride: YoloOverrideStatus;
  secretsVault: VaultSecretMetadata[];
  memoryV2: MemoryV2Snapshot;
  automations: AutomationJob[];
}

export interface ExtensionsStateSnapshot {
  economizer: EconomizerSnapshot;
  crew: CrewSnapshot;
  modsSecurity: ModsSecuritySnapshot;
}

export interface IncomingExtensionsSnapshot {
  economizer?: Partial<EconomizerSnapshot>;
  crew?: Partial<CrewSnapshot>;
  modsSecurity?: Partial<ModsSecuritySnapshot>;
  /** Optional split namespace if a newer daemon emits security/memory/automations separately. */
  securityMemory?: Partial<
    Pick<
      ModsSecuritySnapshot,
      | "selChainValid"
      | "selTotalEntries"
      | "selEntries"
      | "yoloOverride"
      | "secretsVault"
      | "memoryV2"
      | "automations"
    >
  >;
}

export type ExtensionActionDispatcher = (
  method: string,
  arg?: unknown,
  fallbackMessage?: string,
) => Promise<void>;

export const SPARK_CHARS = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"] as const;

export const DEFAULT_PROTECTED_TOOLS: readonly string[] = [
  "ask_user",
  "use_skill",
  "delegate_subagent",
  "multi_edit",
  "list_dir",
  "repo_map",
  "memory_query",
];

export const EMPTY_SNAPSHOT: ExtensionsStateSnapshot = {
  economizer: {
    enabled: true,
    shadowMode: false,
    tokensSaved: 0,
    savingsPercent: 0,
    effectiveTokens: 0,
    rawTokens: 0,
    cacheHitPercent: 0,
    overheadPercent: 0,
    loopGuardActive: true,
    loopGuardNudges: 0,
    loopGuardStatus: "Monitoring tool loops",
    loopGuardLevel: "default",
    mechanisms: {
      microSkills: true,
      toolPrune: true,
      loopGuard: true,
      repoMap: true,
    },
    stuckTurnAlert: null,
    microSkills: [],
    prunedTools: [],
    protectedTools: [...DEFAULT_PROTECTED_TOOLS],
    tools: [],
    burnHistory: [],
  },
  crew: {
    pausedAll: false,
    crewmates: [],
    timeline: [],
    changeCards: [],
    workLedger: [],
  },
  modsSecurity: {
    blastRadius: [],
    replaySteps: [],
    replayActive: false,
    replayCurrentIndex: 0,
    tokenWeather: {
      band: "clear",
      trendDeltaPct: 0,
      sparkline: [1, 1, 2, 1, 2, 2, 1, 1],
      forecastText: "Steady token burn — prompt cache healthy",
    },
    actionCards: [],
    autoResume: null,
    selChainValid: true,
    selTotalEntries: 0,
    selEntries: [],
    yoloOverride: {
      active: false,
      mode: "normal",
      remainingSecs: 0,
      maxTtlSecs: 86_400,
      inRenewGrace: false,
      graceRemainingSecs: 0,
    },
    secretsVault: [],
    memoryV2: {
      privacyMode: "persistent",
      nodes: [],
      dreamProposals: [],
      ragResults: [],
      ragDocumentCount: 0,
    },
    automations: [],
  },
};

/* ============================================================================
 * Snapshot Merger & Domain Formatters
 * ========================================================================== */

function normalizeMicroSkill(skill: EconomizerMicroSkill): EconomizerMicroSkill {
  if (skill.category && skill.category.trim().length > 0) {
    return skill;
  }
  const match = /^\[([^\]]+)\]\s*(.*)$/.exec(skill.summary);
  if (match) {
    return {
      ...skill,
      category: match[1]?.trim() || "EnvFact",
      summary: match[2]?.trim() || skill.summary,
    };
  }
  return {
    ...skill,
    category: "EnvFact",
  };
}

function normalizeToolsList(
  rawTools: EconomizerToolEntry[] | undefined,
  prunedTools: string[],
  protectedTools: string[],
): EconomizerToolEntry[] {
  const protectedSet = new Set(protectedTools);
  const prunedSet = new Set(prunedTools);
  const byName = new Map<string, EconomizerToolEntry>();

  for (const entry of rawTools ?? []) {
    byName.set(entry.name, {
      ...entry,
      source: entry.source ?? (entry.name.startsWith("mcp__") ? "mcp" : "builtin"),
      protected: entry.protected ?? protectedSet.has(entry.name),
      pruned: entry.pruned ?? prunedSet.has(entry.name),
    });
  }

  for (const name of prunedTools) {
    if (!byName.has(name)) {
      byName.set(name, {
        name,
        schemaTokens: name.startsWith("mcp__") ? 420 : 210,
        source: name.startsWith("mcp__") ? "mcp" : "builtin",
        protected: protectedSet.has(name),
        pruned: true,
      });
    }
  }

  for (const name of protectedTools) {
    if (!byName.has(name)) {
      byName.set(name, {
        name,
        schemaTokens: name.startsWith("mcp__") ? 360 : 180,
        source: name.startsWith("mcp__") ? "mcp" : "builtin",
        protected: true,
        pruned: false,
      });
    }
  }

  return Array.from(byName.values());
}

export function mergeSnapshot(
  incoming: IncomingExtensionsSnapshot | null | undefined,
): ExtensionsStateSnapshot {
  if (!incoming || typeof incoming !== "object") return EMPTY_SNAPSHOT;

  const incEcon = incoming.economizer ?? {};
  const prunedTools = Array.isArray(incEcon.prunedTools)
    ? incEcon.prunedTools
    : EMPTY_SNAPSHOT.economizer.prunedTools;
  const protectedTools = Array.isArray(incEcon.protectedTools)
    ? incEcon.protectedTools
    : EMPTY_SNAPSHOT.economizer.protectedTools;
  const microSkills = Array.isArray(incEcon.microSkills)
    ? incEcon.microSkills.map(normalizeMicroSkill)
    : EMPTY_SNAPSHOT.economizer.microSkills;

  const incCrew = incoming.crew ?? {};
  const incMods = incoming.modsSecurity ?? {};
  const incSec = incoming.securityMemory ?? {};

  return {
    economizer: {
      ...EMPTY_SNAPSHOT.economizer,
      ...incEcon,
      mechanisms: {
        ...EMPTY_SNAPSHOT.economizer.mechanisms,
        ...(incEcon.mechanisms ?? {}),
      },
      microSkills,
      prunedTools,
      protectedTools,
      tools: normalizeToolsList(incEcon.tools, prunedTools, protectedTools),
      burnHistory: Array.isArray(incEcon.burnHistory)
        ? incEcon.burnHistory
        : EMPTY_SNAPSHOT.economizer.burnHistory,
      stuckTurnAlert:
        incEcon.stuckTurnAlert !== undefined
          ? incEcon.stuckTurnAlert
          : EMPTY_SNAPSHOT.economizer.stuckTurnAlert,
    },
    crew: {
      ...EMPTY_SNAPSHOT.crew,
      ...incCrew,
      crewmates: Array.isArray(incCrew.crewmates)
        ? incCrew.crewmates
        : EMPTY_SNAPSHOT.crew.crewmates,
      timeline: Array.isArray(incCrew.timeline)
        ? incCrew.timeline
        : EMPTY_SNAPSHOT.crew.timeline,
      changeCards: Array.isArray(incCrew.changeCards)
        ? incCrew.changeCards
        : EMPTY_SNAPSHOT.crew.changeCards,
      workLedger: Array.isArray(incCrew.workLedger)
        ? incCrew.workLedger
        : EMPTY_SNAPSHOT.crew.workLedger,
    },
    modsSecurity: {
      ...EMPTY_SNAPSHOT.modsSecurity,
      ...incMods,
      ...incSec,
      blastRadius: Array.isArray(incMods.blastRadius)
        ? incMods.blastRadius
        : EMPTY_SNAPSHOT.modsSecurity.blastRadius,
      replaySteps: Array.isArray(incMods.replaySteps)
        ? incMods.replaySteps
        : EMPTY_SNAPSHOT.modsSecurity.replaySteps,
      actionCards: Array.isArray(incMods.actionCards)
        ? incMods.actionCards
        : EMPTY_SNAPSHOT.modsSecurity.actionCards,
      autoResume:
        incMods.autoResume !== undefined
          ? incMods.autoResume
          : EMPTY_SNAPSHOT.modsSecurity.autoResume,
      tokenWeather: {
        ...EMPTY_SNAPSHOT.modsSecurity.tokenWeather,
        ...(incMods.tokenWeather ?? {}),
      },
      selEntries: Array.isArray(incSec.selEntries ?? incMods.selEntries)
        ? (incSec.selEntries ?? incMods.selEntries ?? [])
        : EMPTY_SNAPSHOT.modsSecurity.selEntries,
      yoloOverride: {
        ...EMPTY_SNAPSHOT.modsSecurity.yoloOverride,
        ...(incMods.yoloOverride ?? {}),
        ...(incSec.yoloOverride ?? {}),
      },
      secretsVault: Array.isArray(incSec.secretsVault ?? incMods.secretsVault)
        ? (incSec.secretsVault ?? incMods.secretsVault ?? []).map((entry) => ({
            // Strip any accidental extra properties so secret values can never enter UI state.
            name: String(entry.name),
            uri: entry.uri || `secret://${entry.name}`,
            readCount: Number.isFinite(entry.readCount) ? entry.readCount : 0,
            lastReadAtMs: entry.lastReadAtMs,
            createdAtMs: entry.createdAtMs,
            scope: entry.scope,
          }))
        : EMPTY_SNAPSHOT.modsSecurity.secretsVault,
      memoryV2: {
        ...EMPTY_SNAPSHOT.modsSecurity.memoryV2,
        ...(incMods.memoryV2 ?? {}),
        ...(incSec.memoryV2 ?? {}),
        nodes: Array.isArray(incSec.memoryV2?.nodes ?? incMods.memoryV2?.nodes)
          ? (incSec.memoryV2?.nodes ?? incMods.memoryV2?.nodes ?? [])
          : EMPTY_SNAPSHOT.modsSecurity.memoryV2.nodes,
        dreamProposals: Array.isArray(
          incSec.memoryV2?.dreamProposals ?? incMods.memoryV2?.dreamProposals,
        )
          ? (incSec.memoryV2?.dreamProposals ?? incMods.memoryV2?.dreamProposals ?? [])
          : EMPTY_SNAPSHOT.modsSecurity.memoryV2.dreamProposals,
        ragResults: Array.isArray(incSec.memoryV2?.ragResults ?? incMods.memoryV2?.ragResults)
          ? (incSec.memoryV2?.ragResults ?? incMods.memoryV2?.ragResults ?? [])
          : EMPTY_SNAPSHOT.modsSecurity.memoryV2.ragResults,
      },
      automations: Array.isArray(incSec.automations ?? incMods.automations)
        ? (incSec.automations ?? incMods.automations ?? [])
        : EMPTY_SNAPSHOT.modsSecurity.automations,
    },
  };
}

export function formatCompactTokens(value: number): string {
  const safe = Number.isFinite(value) ? Math.max(0, value) : 0;
  if (safe >= 1_000_000) return `${(safe / 1_000_000).toFixed(2)}M`;
  if (safe >= 1_000) return `${(safe / 1_000).toFixed(1)}k`;
  return String(Math.round(safe));
}

export function formatDurationMs(ms?: number): string {
  if (typeof ms !== "number" || !Number.isFinite(ms) || ms < 0) return "0s";
  if (ms < 1000) return `${Math.round(ms)}ms`;
  const secs = ms / 1000;
  if (secs < 60) return `${secs.toFixed(1)}s`;
  const mins = Math.floor(secs / 60);
  const remSecs = Math.round(secs % 60);
  return `${mins}m ${remSecs}s`;
}

export function formatCountdownSecs(totalSecs: number): string {
  const clamped = Math.max(0, Math.floor(Number.isFinite(totalSecs) ? totalSecs : 0));
  const hrs = Math.floor(clamped / 3600);
  const mins = Math.floor((clamped % 3600) / 60);
  const secs = clamped % 60;
  if (hrs > 0) {
    return `${hrs}h ${String(mins).padStart(2, "0")}m ${String(secs).padStart(2, "0")}s`;
  }
  if (mins > 0) {
    return `${mins}m ${String(secs).padStart(2, "0")}s`;
  }
  return `${secs}s`;
}

export function formatRelativeTime(timestampMs?: number): string {
  if (!timestampMs || !Number.isFinite(timestampMs)) return "";
  const diffSec = Math.round((Date.now() - timestampMs) / 1000);
  if (Math.abs(diffSec) < 5) return "just now";
  if (diffSec > 0) {
    if (diffSec < 60) return `${diffSec}s ago`;
    if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
    if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
    return `${Math.floor(diffSec / 86400)}d ago`;
  }
  const ahead = Math.abs(diffSec);
  if (ahead < 60) return `in ${ahead}s`;
  if (ahead < 3600) return `in ${Math.floor(ahead / 60)}m`;
  if (ahead < 86400) return `in ${Math.floor(ahead / 3600)}h`;
  return `in ${Math.floor(ahead / 86400)}d`;
}

export function buildSparklineString(values: readonly number[]): string {
  return values
    .slice(-12)
    .map((lvl) => SPARK_CHARS[Math.min(7, Math.max(0, Math.round(lvl)))] ?? "▁")
    .join("");
}

const AVATAR_SWATCHES = [
  "bg-sky-500/18 text-sky-600 dark:text-sky-300 border-sky-500/30",
  "bg-teal-500/18 text-teal-600 dark:text-teal-300 border-teal-500/30",
  "bg-violet-500/18 text-violet-600 dark:text-violet-300 border-violet-500/30",
  "bg-amber-500/18 text-amber-700 dark:text-amber-300 border-amber-500/30",
  "bg-rose-500/18 text-rose-600 dark:text-rose-300 border-rose-500/30",
  "bg-indigo-500/18 text-indigo-600 dark:text-indigo-300 border-indigo-500/30",
  "bg-emerald-500/18 text-emerald-700 dark:text-emerald-300 border-emerald-500/30",
  "bg-cyan-500/18 text-cyan-700 dark:text-cyan-300 border-cyan-500/30",
] as const;

export function proceduralAvatarSwatch(seed: string): string {
  let hash = 2166136261;
  for (let i = 0; i < seed.length; i += 1) {
    hash ^= seed.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return AVATAR_SWATCHES[Math.abs(hash) % AVATAR_SWATCHES.length] ?? AVATAR_SWATCHES[0];
}

export function avatarInitials(name: string): string {
  const parts = name
    .trim()
    .split(/[\s\-_/]+/)
    .filter(Boolean);
  if (parts.length === 0) return "AG";
  if (parts.length === 1) return parts[0]!.slice(0, 2).toUpperCase();
  return `${parts[0]![0] ?? ""}${parts[1]![0] ?? ""}`.toUpperCase();
}

export function hasActiveAbovePromptMods(mods: ModsSecuritySnapshot): boolean {
  const pendingBlast = mods.blastRadius.some((a) => (a.status ?? "pending") === "pending");
  const replayOpen = Boolean(mods.replayActive && mods.replaySteps.length > 0);
  const pendingActions = mods.actionCards.some((c) => (c.status ?? "pending") === "pending");
  const pendingResume = Boolean(
    mods.autoResume && (mods.autoResume.status ?? "pending") === "pending",
  );
  const elevatedWeather =
    mods.tokenWeather.band === "showers" ||
    mods.tokenWeather.band === "storm" ||
    mods.tokenWeather.band === "compact-soon" ||
    mods.tokenWeather.band === "critical";
  return pendingBlast || replayOpen || pendingActions || pendingResume || elevatedWeather;
}
