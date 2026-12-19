import { useCallback, useEffect, useMemo, useState } from "react";
import type { IChannel } from "@zcode/rpc";
import {
  AlertTriangle,
  Download,
  Flame,
  FolderInput,
  FolderOutput,
  Cpu,
  Globe,
  HardDrive,
  Mic,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  Terminal as TerminalIcon,
  Users,
  X,
  Zap,
} from "lucide-react";
import {
  getNativeBridge,
  type AndroidCodeBootConfig,
} from "../bridge/androidBridge.js";
import {
  openNativePreview,
  openNativeRuntimeEnvironments,
  openNativeStorageSettings,
  openNativeTerminal,
  requestNativeVoiceInput,
  triggerSafExportWorkspace,
  triggerSafImportWorkspace,
} from "../bridge/androidPlatform.js";
import { AbovePromptModsBand } from "./AbovePromptModsBand.js";
import { CrewAndTeamsTab } from "./CrewAndTeamsTab.js";
import { HostsTab } from "./HostsTab.js";
import { SecurityMemoryTab } from "./SecurityMemoryTab.js";
import { TokenEconomizerTab } from "./TokenEconomizerTab.js";
import { WasmReplTab } from "./WasmReplTab.js";
import {
  EMPTY_SNAPSHOT,
  hasActiveAbovePromptMods,
  mergeSnapshot,
  type EconomizerMechanismId,
  type ExtensionsStateSnapshot,
  type IncomingExtensionsSnapshot,
  type LoopGuardLevel,
  type MemoryPrivacyMode,
  type RagSearchResult,
} from "./types.js";

// Re-export all wire contracts so existing consumers of AndroidCodeExtensionsPanel stay 100% compatible.
export type {
  ActionCardProposal,
  AutoResumeRecovery,
  AutoResumeSessionEntry,
  AutomationExecutionMode,
  AutomationJob,
  AutomationScheduleKind,
  BlastRadiusAlert,
  CrewChangeCard,
  CrewSnapshot,
  CrewTimelineBar,
  CrewmateInfo,
  DreamProposal,
  EconomizerBurnPoint,
  EconomizerMechanismId,
  EconomizerMechanismsState,
  EconomizerMicroSkill,
  EconomizerSnapshot,
  EconomizerStuckTurnAlert,
  EconomizerToolEntry,
  ExtensionsStateSnapshot,
  IncomingExtensionsSnapshot,
  LoopGuardLevel,
  MemoryDecayBand,
  MemoryGraphNode,
  MemoryPrivacyMode,
  MemoryV2Snapshot,
  ModsSecuritySnapshot,
  RagSearchResult,
  ReplayStep,
  SecurityAuditEntry,
  TokenWeatherBand,
  TokenWeatherSnapshot,
  VaultSecretMetadata,
  WorkLedgerTask,
  WorkLedgerTaskStatus,
  YoloOverrideStatus,
} from "./types.js";

export type ExtensionTabId = "economizer" | "crew" | "mods" | "security" | "hosts" | "wasm" | "native";

export interface AndroidCodeExtensionsPanelProps {
  channel: IChannel | null;
  boot: AndroidCodeBootConfig;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  connectionState: "connected" | "connecting" | "reconnecting";
  initialTab?: ExtensionTabId;
  showFloatingFab?: boolean;
}

function isSnapshotLike(value: unknown): value is IncomingExtensionsSnapshot {
  if (!value || typeof value !== "object") return false;
  return (
    "economizer" in value ||
    "crew" in value ||
    "modsSecurity" in value ||
    "securityMemory" in value
  );
}

export function AndroidCodeExtensionsPanel({
  channel,
  boot,
  open,
  onOpenChange,
  connectionState,
  initialTab = "economizer",
  showFloatingFab = true,
}: AndroidCodeExtensionsPanelProps) {
  const [activeTab, setActiveTab] = useState<ExtensionTabId>(initialTab);
  const [snapshot, setSnapshot] = useState<ExtensionsStateSnapshot>(EMPTY_SNAPSHOT);
  const [loading, setLoading] = useState(false);
  const [statusNote, setStatusNote] = useState<string | null>(null);
  const [replayIndex, setReplayIndex] = useState(0);
  const [voiceResult, setVoiceResult] = useState<string | null>(null);

  const hasNativeBridge = Boolean(getNativeBridge());

  useEffect(() => {
    setActiveTab(initialTab);
  }, [initialTab]);

  // Allow any shell surface or Kotlin bridge trigger to jump straight to a specific extensions tab.
  useEffect(() => {
    const onOpenEvent = (event: Event) => {
      const detail = (event as CustomEvent<{ tab?: ExtensionTabId }>).detail;
      if (detail?.tab) {
        setActiveTab(detail.tab);
      }
      onOpenChange(true);
    };
    window.addEventListener("androidcode:open-extensions", onOpenEvent);
    return () => window.removeEventListener("androidcode:open-extensions", onOpenEvent);
  }, [onOpenChange]);

  const applyIncomingSnapshot = useCallback((next: IncomingExtensionsSnapshot | null | undefined) => {
    const merged = mergeSnapshot(next);
    setSnapshot(merged);
    if (typeof merged.modsSecurity.replayCurrentIndex === "number") {
      setReplayIndex(merged.modsSecurity.replayCurrentIndex);
    }
    setStatusNote(null);
  }, []);

  const refreshSnapshot = useCallback(async () => {
    if (!channel) return;
    setLoading(true);
    try {
      const result = await channel.call<IncomingExtensionsSnapshot>("getSnapshot");
      applyIncomingSnapshot(result);
    } catch {
      setStatusNote("Awaiting live androidcode-extensions bridge telemetry");
    } finally {
      setLoading(false);
    }
  }, [applyIncomingSnapshot, channel]);

  useEffect(() => {
    if (!channel) return;
    void refreshSnapshot();
    let disposed = false;
    let subscription: { dispose(): void } | null = null;
    try {
      const event = channel.listen<IncomingExtensionsSnapshot>("onSnapshot");
      subscription = event((next) => {
        if (!disposed) {
          applyIncomingSnapshot(next);
        }
      });
    } catch {
      // Bridge may expose pull-only methods until event stream starts
    }
    return () => {
      disposed = true;
      subscription?.dispose();
    };
  }, [applyIncomingSnapshot, channel, refreshSnapshot]);

  const callExtensionAction = useCallback(
    async (method: string, arg?: unknown, fallbackMessage?: string) => {
      if (!channel) {
        setStatusNote("Bridge disconnected");
        return undefined;
      }
      try {
        const result = await channel.call<unknown>(method, arg);
        if (isSnapshotLike(result)) {
          applyIncomingSnapshot(result);
        } else {
          await refreshSnapshot();
        }
        setStatusNote(null);
        return result;
      } catch {
        setStatusNote(fallbackMessage ?? `Action "${method}" queued for local daemon`);
        return undefined;
      }
    },
    [applyIncomingSnapshot, channel, refreshSnapshot],
  );

  // Android hardware Back closes an active floating Replay Theater cleanly when drawer is closed.
  useEffect(() => {
    const handleBack = (event: Event) => {
      if (!open && snapshot.modsSecurity.replayActive && snapshot.modsSecurity.replaySteps.length > 0) {
        event.preventDefault();
        setSnapshot((prev) => ({
          ...prev,
          modsSecurity: { ...prev.modsSecurity, replayActive: false },
        }));
        void callExtensionAction("mods.replayStep", { action: "close", index: replayIndex });
      }
    };
    window.addEventListener("androidcode:back-request", handleBack);
    return () => window.removeEventListener("androidcode:back-request", handleBack);
  }, [callExtensionAction, open, replayIndex, snapshot.modsSecurity.replayActive, snapshot.modsSecurity.replaySteps.length]);

  const clampedReplayIndex = useMemo(() => {
    const len = snapshot.modsSecurity.replaySteps.length;
    if (len === 0) return 0;
    return Math.min(Math.max(0, replayIndex), len - 1);
  }, [replayIndex, snapshot.modsSecurity.replaySteps.length]);

  /* --------------------------------------------------------------------------
   * Action Handlers (Optimistic UI update + RPC dispatch)
   * ------------------------------------------------------------------------ */

  const handleBlastRadiusRespond = useCallback(
    (alertId: string, decision: "proceed" | "cancel") => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          blastRadius: prev.modsSecurity.blastRadius.map((item) =>
            item.id === alertId
              ? { ...item, status: decision === "proceed" ? "proceeded" : "cancelled" }
              : item,
          ),
        },
      }));
      void callExtensionAction("mods.blastRadiusRespond", { alertId, decision });
    },
    [callExtensionAction],
  );

  const handleReplayStep = useCallback(
    (action: "prev" | "next" | "goto" | "close", index: number) => {
      setReplayIndex(index);
      if (action === "close") {
        setSnapshot((prev) => ({
          ...prev,
          modsSecurity: {
            ...prev.modsSecurity,
            replayActive: false,
            replayCurrentIndex: index,
          },
        }));
      } else {
        setSnapshot((prev) => ({
          ...prev,
          modsSecurity: {
            ...prev.modsSecurity,
            replayCurrentIndex: index,
          },
        }));
      }
      void callExtensionAction("mods.replayStep", { action, index });
    },
    [callExtensionAction],
  );

  const handleActionCardRespond = useCallback(
    (cardId: string, decision: "accept" | "dismiss") => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          actionCards: prev.modsSecurity.actionCards.map((c) =>
            c.id === cardId
              ? { ...c, status: decision === "accept" ? "accepted" : "dismissed" }
              : c,
          ),
        },
      }));
      void callExtensionAction("mods.actionCardRespond", { cardId, decision });
    },
    [callExtensionAction],
  );

  const handleAutoResumeRespond = useCallback(
    (recoveryId: string, decision: "continue" | "dismiss") => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          autoResume: prev.modsSecurity.autoResume
            ? {
                ...prev.modsSecurity.autoResume,
                status: decision === "continue" ? "resumed" : "dismissed",
              }
            : null,
        },
      }));
      void callExtensionAction("mods.autoResumeRespond", { recoveryId, decision });
    },
    [callExtensionAction],
  );

  const handleToggleShadow = useCallback(
    (shadowMode: boolean) => {
      setSnapshot((prev) => ({
        ...prev,
        economizer: { ...prev.economizer, shadowMode },
      }));
      void callExtensionAction("economizer.setShadowMode", { shadowMode });
    },
    [callExtensionAction],
  );

  const handleToggleMechanism = useCallback(
    (mechanism: EconomizerMechanismId, enabled: boolean) => {
      setSnapshot((prev) => ({
        ...prev,
        economizer: {
          ...prev.economizer,
          mechanisms: { ...prev.economizer.mechanisms, [mechanism]: enabled },
        },
      }));
      void callExtensionAction("economizer.setMechanismMode", { mechanism, enabled });
    },
    [callExtensionAction],
  );

  const handleChangeLoopGuardLevel = useCallback(
    (level: LoopGuardLevel) => {
      setSnapshot((prev) => ({
        ...prev,
        economizer: { ...prev.economizer, loopGuardLevel: level },
      }));
      void callExtensionAction("economizer.setLoopGuardLevel", { level });
    },
    [callExtensionAction],
  );

  const handleStopTurn = useCallback(
    (turnId?: string) => {
      setSnapshot((prev) => ({
        ...prev,
        economizer: { ...prev.economizer, stuckTurnAlert: null },
      }));
      void callExtensionAction("economizer.stopTurn", { turnId });
    },
    [callExtensionAction],
  );

  const handleForgetMicroSkill = useCallback(
    (index: number, id?: string) => {
      setSnapshot((prev) => ({
        ...prev,
        economizer: {
          ...prev.economizer,
          microSkills: prev.economizer.microSkills.filter((s) =>
            id ? s.id !== id : s.index !== index,
          ),
        },
      }));
      void callExtensionAction("economizer.forgetMicroSkill", { index, id });
    },
    [callExtensionAction],
  );

  const handleUntool = useCallback(
    (toolName: string) => {
      setSnapshot((prev) => ({
        ...prev,
        economizer: {
          ...prev.economizer,
          prunedTools: prev.economizer.prunedTools.filter((t) => t !== toolName),
          tools: prev.economizer.tools.map((t) =>
            t.name === toolName ? { ...t, pruned: false } : t,
          ),
        },
      }));
      void callExtensionAction("economizer.untool", { toolName });
    },
    [callExtensionAction],
  );

  const handleProtectTool = useCallback(
    (toolName: string, protect: boolean) => {
      setSnapshot((prev) => {
        const nextProtected = protect
          ? Array.from(new Set([...prev.economizer.protectedTools, toolName]))
          : prev.economizer.protectedTools.filter((t) => t !== toolName);
        return {
          ...prev,
          economizer: {
            ...prev.economizer,
            protectedTools: nextProtected,
            tools: prev.economizer.tools.map((t) =>
              t.name === toolName ? { ...t, protected: protect, pruned: protect ? false : t.pruned } : t,
            ),
          },
        };
      });
      void callExtensionAction("economizer.protectTool", { toolName, protected: protect });
    },
    [callExtensionAction],
  );

  const handlePauseAll = useCallback(() => {
    setSnapshot((prev) => ({
      ...prev,
      crew: { ...prev.crew, pausedAll: true },
    }));
    void callExtensionAction("crew.pauseAll");
  }, [callExtensionAction]);

  const handleResumeAll = useCallback(() => {
    setSnapshot((prev) => ({
      ...prev,
      crew: { ...prev.crew, pausedAll: false },
    }));
    void callExtensionAction("crew.resumeAll");
  }, [callExtensionAction]);

  const handleContinueWorker = useCallback(
    (workerId: string) => {
      setSnapshot((prev) => ({
        ...prev,
        crew: {
          ...prev.crew,
          crewmates: prev.crew.crewmates.map((m) =>
            m.id === workerId ? { ...m, status: "working" } : m,
          ),
        },
      }));
      void callExtensionAction("crew.continueWorker", { workerId, sessionId: workerId });
    },
    [callExtensionAction],
  );

  const handleCardAction = useCallback(
    (cardId: string, action: "approve" | "reject" | "undo") => {
      const nextStatus =
        action === "approve" ? "approved" : action === "reject" ? "rejected" : "undone";
      setSnapshot((prev) => ({
        ...prev,
        crew: {
          ...prev.crew,
          changeCards: prev.crew.changeCards.map((c) =>
            c.id === cardId ? { ...c, status: nextStatus } : c,
          ),
        },
      }));
      void callExtensionAction("crew.changeCardAction", { cardId, action });
    },
    [callExtensionAction],
  );

  const handleRevokeYolo = useCallback(() => {
    setSnapshot((prev) => ({
      ...prev,
      modsSecurity: {
        ...prev.modsSecurity,
        yoloOverride: {
          ...prev.modsSecurity.yoloOverride,
          active: false,
          remainingSecs: 0,
        },
      },
    }));
    void callExtensionAction("security.revokeYolo");
  }, [callExtensionAction]);

  const handleRenewYolo = useCallback(() => {
    void callExtensionAction("security.renewYolo");
  }, [callExtensionAction]);

  const handleAddSecret = useCallback(
    (name: string, value: string, scope?: string) => {
      // Optimistically insert metadata ONLY — never store the secret value in React state.
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          secretsVault: [
            ...prev.modsSecurity.secretsVault.filter((s) => s.name !== name),
            { name, uri: `secret://${name}`, readCount: 0, scope },
          ],
        },
      }));
      void callExtensionAction("security.addSecret", { name, value, scope });
    },
    [callExtensionAction],
  );

  const handleDeleteSecret = useCallback(
    (name: string) => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          secretsVault: prev.modsSecurity.secretsVault.filter((s) => s.name !== name),
        },
      }));
      void callExtensionAction("security.deleteSecret", { name });
    },
    [callExtensionAction],
  );

  const handleToggleMemoryPin = useCallback(
    (nodeId: string, pinned: boolean) => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          memoryV2: {
            ...prev.modsSecurity.memoryV2,
            nodes: prev.modsSecurity.memoryV2.nodes.map((n) =>
              n.id === nodeId ? { ...n, pinned } : n,
            ),
          },
        },
      }));
      void callExtensionAction("memory.togglePin", { nodeId, pinned });
    },
    [callExtensionAction],
  );

  const handleSetPrivacyMode = useCallback(
    (privacyMode: MemoryPrivacyMode) => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          memoryV2: { ...prev.modsSecurity.memoryV2, privacyMode },
        },
      }));
      void callExtensionAction("memory.setPrivacyMode", { privacyMode });
    },
    [callExtensionAction],
  );

  const handleDreamAction = useCallback(
    (proposalId: string, action: "approve" | "reject") => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          memoryV2: {
            ...prev.modsSecurity.memoryV2,
            dreamProposals: prev.modsSecurity.memoryV2.dreamProposals.map((p) =>
              p.id === proposalId
                ? { ...p, status: action === "approve" ? "approved" : "rejected" }
                : p,
            ),
          },
        },
      }));
      void callExtensionAction("memory.dreamAction", { proposalId, action });
    },
    [callExtensionAction],
  );

  const handleRagSearch = useCallback(
    (query: string) => {
      void callExtensionAction("memory.ragSearch", { query }).then((res) => {
        if (res && typeof res === "object" && "ragResults" in res) {
          const results = (res as { ragResults?: RagSearchResult[] }).ragResults;
          if (Array.isArray(results)) {
            setSnapshot((prev) => ({
              ...prev,
              modsSecurity: {
                ...prev.modsSecurity,
                memoryV2: { ...prev.modsSecurity.memoryV2, ragResults: results },
              },
            }));
          }
        }
      });
    },
    [callExtensionAction],
  );

  const handleRunAutomationNow = useCallback(
    (jobId: string) => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          automations: prev.modsSecurity.automations.map((j) =>
            j.id === jobId ? { ...j, lastStatus: "running" } : j,
          ),
        },
      }));
      void callExtensionAction("automations.runNow", { jobId });
    },
    [callExtensionAction],
  );

  const handleToggleAutomationPause = useCallback(
    (jobId: string, paused: boolean) => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          automations: prev.modsSecurity.automations.map((j) =>
            j.id === jobId ? { ...j, paused, enabled: !paused } : j,
          ),
        },
      }));
      void callExtensionAction("automations.togglePause", { jobId, paused });
    },
    [callExtensionAction],
  );

  const handleDeleteAutomation = useCallback(
    (jobId: string) => {
      setSnapshot((prev) => ({
        ...prev,
        modsSecurity: {
          ...prev.modsSecurity,
          automations: prev.modsSecurity.automations.filter((j) => j.id !== jobId),
        },
      }));
      void callExtensionAction("automations.delete", { jobId });
    },
    [callExtensionAction],
  );

  /* --------------------------------------------------------------------------
   * Badge counters & 5-Tab Bar Configuration
   * ------------------------------------------------------------------------ */

  const pendingChangeCards = snapshot.crew.changeCards.filter((c) => c.status === "pending").length;
  const pendingBlastCount = snapshot.modsSecurity.blastRadius.filter(
    (a) => (a.status ?? "pending") === "pending",
  ).length;
  const pendingModsCount =
    pendingBlastCount +
    snapshot.modsSecurity.actionCards.filter((c) => (c.status ?? "pending") === "pending").length +
    (snapshot.modsSecurity.autoResume &&
    (snapshot.modsSecurity.autoResume.status ?? "pending") === "pending"
      ? 1
      : 0);
  const securityBadgeCount =
    (!snapshot.modsSecurity.selChainValid ? 1 : 0) +
    snapshot.modsSecurity.memoryV2.dreamProposals.filter((p) => p.status === "pending").length;
  const totalAlertCount = pendingBlastCount + pendingChangeCards + (snapshot.economizer.stuckTurnAlert?.active ? 1 : 0);
  const showFloatingModsBand = !open && hasActiveAbovePromptMods(snapshot.modsSecurity);

  const tabs: Array<{ id: ExtensionTabId; label: string; icon: typeof Zap; badge?: number }> = [
    {
      id: "economizer",
      label: "Token Optimizer",
      icon: Zap,
      badge: snapshot.economizer.stuckTurnAlert?.active ? 1 : undefined,
    },
    {
      id: "crew",
      label: "Agents & Teams",
      icon: Users,
      badge: pendingChangeCards || undefined,
    },
    {
      id: "mods",
      label: "Mods & Replay",
      icon: Flame,
      badge: pendingModsCount || undefined,
    },
    {
      id: "security",
      label: "Security & RAG",
      icon: ShieldCheck,
      badge: securityBadgeCount || undefined,
    },
    {
      id: "hosts",
      label: "Hosts",
      icon: Server,
    },
    {
      id: "wasm",
      label: "WASM REPL",
      icon: Cpu,
    },
    {
      id: "native",
      label: "Native Tools",
      icon: TerminalIcon,
    },
  ];

  return (
    <>
      {/* Live Floating AbovePrompt Interactive Mods Strip (when active cards arrive via onSnapshot) */}
      {showFloatingModsBand && (
        <AbovePromptModsBand
          variant="floating"
          data={snapshot.modsSecurity}
          replayIndex={clampedReplayIndex}
          onChangeReplayIndex={setReplayIndex}
          onBlastRadiusRespond={handleBlastRadiusRespond}
          onReplayStep={handleReplayStep}
          onActionCardRespond={handleActionCardRespond}
          onAutoResumeRespond={handleAutoResumeRespond}
          onOpenFullPanel={() => {
            setActiveTab("mods");
            onOpenChange(true);
          }}
        />
      )}

      {/* Floating Launcher Pill (disabled when shell integrates Engines into Top App Bar) */}
      {!open && showFloatingFab && (
        <button
          type="button"
          className="ac-ext-fab"
          aria-label="Open AndroidCode Extensions Panel"
          onClick={() => onOpenChange(true)}
        >
          <Sparkles className="size-4 text-sky-500" aria-hidden="true" />
          <span className="hidden sm:inline">AndroidCode</span>
          {snapshot.economizer.savingsPercent > 0 && (
            <span className="rounded-full bg-success-surface px-1.5 py-0.5 text-[11px] font-semibold text-success-surface-foreground">
              -{Math.round(snapshot.economizer.savingsPercent)}%
            </span>
          )}
          {totalAlertCount > 0 && (
            <span className="rounded-full bg-warning-surface px-1.5 py-0.5 text-[11px] font-semibold text-warning-surface-foreground">
              {totalAlertCount}
            </span>
          )}
        </button>
      )}

      {/* Slide-Over Extensions Drawer */}
      {open && (
        <>
          <div
            className="ac-ext-backdrop"
            aria-hidden="true"
            onClick={() => onOpenChange(false)}
          />
          <aside
            className="ac-ext-drawer"
            role="dialog"
            aria-modal="true"
            aria-label="AndroidCode Extensions"
            data-androidcode-extensions-drawer="true"
          >
            {/* Header */}
            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border bg-header px-3 py-2.5">
              <div className="flex min-w-0 items-center gap-2">
                <Sparkles className="size-4 shrink-0 text-sky-500" aria-hidden="true" />
                <div className="min-w-0">
                  <div className="truncate text-ui-base font-semibold text-foreground">
                    AndroidCode Engines
                  </div>
                  <div className="truncate text-ui-xs text-foreground-subtle">
                    {connectionState === "connected"
                      ? `Bridge :${boot.wsPort}`
                      : `Bridge ${connectionState}...`}
                  </div>
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onClick={() => void refreshSnapshot()}
                  disabled={loading}
                  aria-label="Refresh extensions telemetry"
                  className="ac-touch-target inline-flex size-9 items-center justify-center rounded-md text-foreground-subtle hover:bg-hover hover:text-foreground disabled:opacity-50"
                >
                  <RefreshCw className={`size-4 ${loading ? "animate-spin" : ""}`} />
                </button>
                <button
                  type="button"
                  onClick={() => onOpenChange(false)}
                  aria-label="Close extensions panel"
                  className="ac-touch-target inline-flex size-9 items-center justify-center rounded-md text-foreground-subtle hover:bg-hover hover:text-foreground"
                >
                  <X className="size-4" />
                </button>
              </div>
            </div>

            {/* 5-Tab Navigation Bar */}
            <div
              role="tablist"
              className="ac-scroll-x flex shrink-0 items-center gap-1 border-b border-border bg-panel px-2 py-1.5"
            >
              {tabs.map((tab) => {
                const Icon = tab.icon;
                const active = activeTab === tab.id;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    onClick={() => setActiveTab(tab.id)}
                    className={`ac-touch-target inline-flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1.5 text-ui-sm font-medium transition-colors ${
                      active
                        ? "bg-card text-foreground shadow-xs ring-1 ring-border"
                        : "text-foreground-subtle hover:bg-surface-hover hover:text-foreground"
                    }`}
                  >
                    <Icon className="size-3.5 shrink-0" aria-hidden="true" />
                    <span>{tab.label}</span>
                    {tab.badge ? (
                      <span className="rounded-full bg-warning-surface px-1.5 text-[10px] font-semibold text-warning-surface-foreground">
                        {tab.badge}
                      </span>
                    ) : null}
                  </button>
                );
              })}
            </div>

            {statusNote && (
              <div className="shrink-0 border-b border-border bg-surface px-3 py-1.5 text-ui-xs text-foreground-subtle">
                {statusNote}
              </div>
            )}

            {/* Tab Content */}
            <div className="min-h-0 flex-1 overflow-y-auto p-3 space-y-3">
              {activeTab === "economizer" && (
                <TokenEconomizerTab
                  data={snapshot.economizer}
                  onToggleShadow={handleToggleShadow}
                  onToggleMechanism={handleToggleMechanism}
                  onChangeLoopGuardLevel={handleChangeLoopGuardLevel}
                  onStopTurn={handleStopTurn}
                  onForgetMicroSkill={handleForgetMicroSkill}
                  onUntool={handleUntool}
                  onProtectTool={handleProtectTool}
                />
              )}

              {activeTab === "crew" && (
                <CrewAndTeamsTab
                  data={snapshot.crew}
                  onPauseAll={handlePauseAll}
                  onResumeAll={handleResumeAll}
                  onContinueWorker={handleContinueWorker}
                  onCardAction={handleCardAction}
                />
              )}

              {activeTab === "mods" && (
                <AbovePromptModsBand
                  variant="embedded"
                  data={snapshot.modsSecurity}
                  replayIndex={clampedReplayIndex}
                  onChangeReplayIndex={setReplayIndex}
                  onBlastRadiusRespond={handleBlastRadiusRespond}
                  onReplayStep={handleReplayStep}
                  onActionCardRespond={handleActionCardRespond}
                  onAutoResumeRespond={handleAutoResumeRespond}
                />
              )}

              {activeTab === "security" && (
                <SecurityMemoryTab
                  data={snapshot.modsSecurity}
                  onVerifySel={() => void callExtensionAction("security.verifySelChain")}
                  onRevokeYolo={handleRevokeYolo}
                  onRenewYolo={handleRenewYolo}
                  onAddSecret={handleAddSecret}
                  onDeleteSecret={handleDeleteSecret}
                  onToggleMemoryPin={handleToggleMemoryPin}
                  onSetPrivacyMode={handleSetPrivacyMode}
                  onDreamAction={handleDreamAction}
                  onRagSearch={handleRagSearch}
                  onRunAutomationNow={handleRunAutomationNow}
                  onToggleAutomationPause={handleToggleAutomationPause}
                  onDeleteAutomation={handleDeleteAutomation}
                />
              )}

              {activeTab === "hosts" && <HostsTab channel={channel} />}

              {activeTab === "wasm" && <WasmReplTab />}

              {activeTab === "native" && (
                <NativeSwitcherTab
                  workspace={boot.workspace}
                  hasNativeBridge={hasNativeBridge}
                  voiceResult={voiceResult}
                  onVoiceTranscript={setVoiceResult}
                />
              )}
            </div>
          </aside>
        </>
      )}
    </>
  );
}

/* ============================================================================
 * Tab 5: Native Tools Quick Switcher (Android Kotlin @JavascriptInterface)
 * ========================================================================== */

function NativeSwitcherTab({
  workspace,
  hasNativeBridge,
  voiceResult,
  onVoiceTranscript,
}: {
  workspace?: string;
  hasNativeBridge: boolean;
  voiceResult: string | null;
  onVoiceTranscript: (text: string | null) => void;
}) {
  const [notice, setNotice] = useState<string | null>(null);

  const runAction = (ok: boolean, fallback: string) => {
    setNotice(ok ? null : fallback);
  };

  return (
    <div className="space-y-3">
      {!hasNativeBridge && (
        <div className="flex items-start gap-2 rounded-lg border border-border bg-warning-surface p-2.5 text-ui-xs text-warning-surface-foreground">
          <AlertTriangle className="mt-0.5 size-4 shrink-0" />
          <span>
            Running in browser preview mode (<code>window.AndroidCodeBridge</code> not attached). Native actions activate automatically inside Android WebView.
          </span>
        </div>
      )}

      <div className="grid grid-cols-1 gap-2">
        <button
          type="button"
          onClick={() =>
            runAction(
              openNativeTerminal(workspace),
              "Native Pro PTY Terminal requires AndroidCode host bridge",
            )
          }
          className="ac-touch-target-lg flex items-center gap-3 rounded-lg border border-border bg-card p-3 text-left hover:bg-hover"
        >
          <div className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-surface text-sky-500">
            <TerminalIcon className="size-4" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-ui-sm font-medium text-foreground">Open Native Pro PTY Terminal</div>
            <div className="text-ui-xs text-foreground-subtle">
              Hardware-accelerated canvas terminal + Extra Keys bar
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() =>
            runAction(
              openNativePreview(),
              "Native Preview WebView requires AndroidCode host bridge",
            )
          }
          className="ac-touch-target-lg flex items-center gap-3 rounded-lg border border-border bg-card p-3 text-left hover:bg-hover"
        >
          <div className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-surface text-teal-500">
            <Globe className="size-4" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-ui-sm font-medium text-foreground">Open Native Live Preview</div>
            <div className="text-ui-xs text-foreground-subtle">
              Dev-server WebView with Vision screenshot &amp; console capture
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() =>
            runAction(
              openNativeRuntimeEnvironments(),
              "Runtime Environments requires AndroidCode host bridge",
            )
          }
          className="ac-touch-target-lg flex items-center gap-3 rounded-lg border border-border bg-card p-3 text-left hover:bg-hover"
        >
          <div className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-surface text-emerald-500">
            <Cpu className="size-4" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-ui-sm font-medium text-foreground">Runtime Environments</div>
            <div className="text-ui-xs text-foreground-subtle">
              Real backend status from the on-device daemon
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() =>
            runAction(
              openNativeStorageSettings(),
              "Storage requires AndroidCode host bridge",
            )
          }
          className="ac-touch-target-lg flex items-center gap-3 rounded-lg border border-border bg-card p-3 text-left hover:bg-hover"
        >
          <div className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-surface text-amber-500">
            <HardDrive className="size-4" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-ui-sm font-medium text-foreground">Storage</div>
            <div className="text-ui-xs text-foreground-subtle">
              Usage per group and cache cleanup
            </div>
          </div>
        </button>

        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={() =>
              runAction(
                triggerSafImportWorkspace(),
                "SAF Import Workspace requires AndroidCode host bridge",
              )
            }
            className="ac-touch-target-lg flex flex-col items-start gap-1.5 rounded-lg border border-border bg-card p-3 text-left hover:bg-hover"
          >
            <FolderInput className="size-4 text-violet-500" />
            <div className="text-ui-sm font-medium text-foreground">SAF Import</div>
            <div className="text-ui-xs text-foreground-subtle">Import folder</div>
          </button>

          <button
            type="button"
            onClick={() =>
              runAction(
                triggerSafExportWorkspace(workspace),
                "SAF Export Workspace requires AndroidCode host bridge",
              )
            }
            className="ac-touch-target-lg flex flex-col items-start gap-1.5 rounded-lg border border-border bg-card p-3 text-left hover:bg-hover"
          >
            <FolderOutput className="size-4 text-amber-500" />
            <div className="text-ui-sm font-medium text-foreground">SAF Export</div>
            <div className="text-ui-xs text-foreground-subtle">Export workspace</div>
          </button>
        </div>

        <button
          type="button"
          onClick={() => {
            void requestNativeVoiceInput().then((text) => {
              if (text) {
                onVoiceTranscript(text);
                setNotice(null);
              } else {
                setNotice("Voice input unavailable or canceled");
              }
            });
          }}
          className="ac-touch-target-lg flex items-center gap-3 rounded-lg border border-border bg-card p-3 text-left hover:bg-hover"
        >
          <div className="flex size-9 shrink-0 items-center justify-center rounded-lg bg-surface text-rose-500">
            <Mic className="size-4" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-ui-sm font-medium text-foreground">Native Voice Dictation</div>
            <div className="text-ui-xs text-foreground-subtle">
              Android speech-to-text recognition
            </div>
          </div>
        </button>
      </div>

      {voiceResult && (
        <div className="rounded-lg border border-border bg-surface p-2.5 text-ui-xs">
          <div className="mb-1 flex items-center justify-between text-foreground-subtle">
            <span>Last Voice Transcript</span>
            <Download className="size-3" />
          </div>
          <div className="text-foreground">{voiceResult}</div>
        </div>
      )}

      {notice && (
        <div className="rounded-md bg-surface px-2.5 py-2 text-ui-xs text-foreground-subtle">
          {notice}
        </div>
      )}
    </div>
  );
}
