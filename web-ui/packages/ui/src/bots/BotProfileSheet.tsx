/**
 * Full KiroCrew 0.16.0 Bot Profile Sheet:
 * - Hero animated mascot + Pause / Resume toggle + stable `bot_key`
 * - Tabs: Soul | Safety & Vault | Skills | Live Page | Apps | Routines | Memory | Sessions | Goals | Library
 */
import { useEffect, useState, type ComponentType } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  Activity,
  BellOff,
  Blocks,
  BookOpen,
  Brain,
  CalendarClock,
  Check,
  ChevronLeft,
  Clock,
  Copy,
  FolderOpen,
  LayoutDashboard,
  Lock,
  Pencil,
  Pin,
  Play,
  Plug2,
  Plus,
  RefreshCw,
  Search,
  Send,
  Shield,
  ShieldCheck,
  Target,
  Trash2,
  Undo2,
  Unlock,
  X,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import {
  BotSessionsIcon,
  BotSkillsIcon,
  SoulPersonaIcon,
} from "./BotCustomIcons.js";
import { BotCustomSelect } from "./BotCustomSelect.js";
import { BotMemoryGraph } from "./BotMemoryGraph.js";
import {
  botsApi,
  type AvailableModelOption,
  type BotDetailResponse,
  type BotSummary,
  type ConnectorCatalogMini,
  type RoutinePreset,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";
import { ConnectorBrandIcon } from "../settings/ConnectorBrandIcons.js";
import {
  AvatarFaceEditorCard,
  CrewmateZipCard,
  DashboardTabView,
  HooksAutonudgeWebhookCards,
  LinkedChannelsCard,
  MemoryExtControls,
  SessionsAndLimitsTabView,
  StartersAndBriefingCards,
  UsageWindowCard,
} from "./BotProfileExtTabs.js";
import {
  ModelBudgetVoiceCard,
  SafetyVaultRulesTabView,
  SkillsAndTeachTabView,
} from "./BotVaultAndRulesTab.js";

export type ProfileTab =
  | "soul"
  | "safety"
  | "skills"
  | "dashboard"
  | "apps"
  | "schedules"
  | "memory"
  | "sessions"
  | "goals"
  | "library";

function iconKeyFor(cid: string): string {
  const m: Record<string, string> = {
    "android.calendar": "calendar",
    "android.contacts": "contacts",
    "android.notifications": "notifications",
    "android.clipboard": "clipboard",
    "android.device_status": "device",
    "android.whatsapp": "whatsapp",
    "android.messenger": "messenger",
    "android.zalo": "zalo",
    "google.gmail": "gmail",
    "google.calendar": "gcalendar",
    "google.drive": "gdrive",
    "google.docs": "gdocs",
    "google.sheets": "gsheets",
    "social.telegram": "telegram",
    "social.x": "x",
    "social.facebook": "facebook",
    "social.instagram": "instagram",
  };
  return m[cid] ?? cid.split(".").pop() ?? "mcp";
}

export function BotProfileSheet({
  open,
  initialTab = "soul",
  detail,
  allBots,
  onClose,
  onDetailChange,
  onDeleted,
  onOpenMarketplaceForBot,
}: {
  open: boolean;
  initialTab?: ProfileTab;
  detail: BotDetailResponse;
  allBots: BotSummary[];
  onClose: () => void;
  onDetailChange: (next: BotDetailResponse) => void;
  onDeleted: () => void;
  onOpenMarketplaceForBot: () => void;
}) {
  const { bot } = detail;
  const [tab, setTab] = useState<ProfileTab>(initialTab);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [avatarEditorOpen, setAvatarEditorOpen] = useState(false);

  // Soul & Rules draft
  const [soulText, setSoulText] = useState(bot.soulMarkdown);
  const [useSoulVoice, setUseSoulVoice] = useState(bot.useSoulReplyStyle);
  const [rulesText, setRulesText] = useState(bot.permanentRules);
  const [instrText, setInstrText] = useState(bot.systemInstructions);

  // Connectors picker & Models
  const [allConnectors, setAllConnectors] = useState<ConnectorCatalogMini[]>([]);
  const [connSearch, setConnSearch] = useState("");
  const [availableModels, setAvailableModels] = useState<AvailableModelOption[]>([]);

  // Proactive & Schedules draft (multi-trigger + presets)
  const [newSchedTitle, setNewSchedTitle] = useState("");
  const [newSchedCron, setNewSchedCron] = useState("0 8 * * *");
  const [newSchedPrompt, setNewSchedPrompt] = useState("");
  const [newSchedTriggerKind, setNewSchedTriggerKind] = useState<
    "cron" | "exact_time" | "notification" | "web_poll" | "pr_watch"
  >("cron");
  const [newSchedSpecA, setNewSchedSpecA] = useState("");
  const [newSchedSpecB, setNewSchedSpecB] = useState("");
  const [newSchedSpecC, setNewSchedSpecC] = useState("");
  const [newSchedAutoDelete, setNewSchedAutoDelete] = useState(false);
  const [routinePresets, setRoutinePresets] = useState<RoutinePreset[]>([]);
  const [usageSavingTips, setUsageSavingTips] = useState<
    Array<{ scheduleId: string; title: string; tip: string }>
  >([]);

  // Memory draft + Edit + Send to Bot
  const [newMemTopic, setNewMemTopic] = useState("Preferences");
  const [newMemContent, setNewMemContent] = useState("");
  const [editingMemId, setEditingMemId] = useState<string | null>(null);
  const [editingMemTopic, setEditingMemTopic] = useState("");
  const [editingMemContent, setEditingMemContent] = useState("");
  const [sendTargetBotId, setSendTargetBotId] = useState("");
  const [lastSendJob, setLastSendJob] = useState<{ jobId: string; label: string } | null>(null);

  // Goals draft
  const [newGoalTitle, setNewGoalTitle] = useState("");
  const [newGoalMetric, setNewGoalMetric] = useState("");
  const [newGoalTarget, setNewGoalTarget] = useState("");

  // Library draft + filter/sort
  const [newLibTitle, setNewLibTitle] = useState("");
  const [newLibContent, setNewLibContent] = useState("");
  const [libSearch, setLibSearch] = useState("");
  const [libKindFilter, setLibKindFilter] = useState<string>("all");
  const [libSort, setLibSort] = useState<"newest" | "name">("newest");

  useEffect(() => {
    if (open) {
      setTab(initialTab);
      botsApi
        .listAvailableModels()
        .then((r) => setAvailableModels(r.models ?? []))
        .catch(() => {});
    }
  }, [open, initialTab]);

  useEffect(() => {
    if (!open || tab !== "schedules") return;
    botsApi
      .getRoutineSuggestions(bot.id)
      .then((res) => {
        setRoutinePresets(res.presets ?? []);
        setUsageSavingTips(res.usageSavingTips ?? []);
      })
      .catch(() => {});
  }, [open, tab, bot.id]);

  useEffect(() => {
    setSoulText(bot.soulMarkdown);
    setUseSoulVoice(bot.useSoulReplyStyle);
    setRulesText(bot.permanentRules);
    setInstrText(bot.systemInstructions);
  }, [bot.id, bot.soulMarkdown, bot.useSoulReplyStyle, bot.permanentRules, bot.systemInstructions]);

  useEffect(() => {
    if (!open || tab !== "apps") return;
    botsApi
      .listConnectorsCatalog()
      .then(setAllConnectors)
      .catch(() => {});
  }, [open, tab]);

  const flash = (msg: string) => {
    setStatusMsg(msg);
    setTimeout(() => setStatusMsg((cur) => (cur === msg ? null : cur)), 3200);
  };

  const handleSaveSoulAndRules = async () => {
    setBusy(true);
    try {
      await botsApi.updateSoul(bot.id, soulText, useSoulVoice);
      const next = await botsApi.update({
        botId: bot.id,
        permanentRules: rulesText,
        systemInstructions: instrText,
      });
      onDetailChange(next);
      flash("Saved Soul & Permanent Rules");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to save");
    } finally {
      setBusy(false);
    }
  };

  const handleToggleConnector = async (cid: string) => {
    const cur = new Set(bot.connectorIds);
    if (cur.has(cid)) cur.delete(cid);
    else cur.add(cid);
    setBusy(true);
    try {
      const next = await botsApi.update({
        botId: bot.id,
        connectorIds: Array.from(cur),
      });
      onDetailChange(next);
    } finally {
      setBusy(false);
    }
  };

  const handleUpdateProactive = async (patch: Record<string, unknown>) => {
    setBusy(true);
    try {
      const next = await botsApi.updateProactive({ botId: bot.id, ...patch });
      onDetailChange(next);
      flash("Updated proactive settings");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to update settings");
    } finally {
      setBusy(false);
    }
  };

  const handleCreateSchedule = async () => {
    if (!newSchedTitle.trim() || !newSchedPrompt.trim()) return;
    setBusy(true);
    try {
      const triggerSpec: Record<string, unknown> = {};
      if (newSchedTriggerKind === "notification") {
        if (newSchedSpecA.trim()) triggerSpec.packageFilter = newSchedSpecA.trim();
        if (newSchedSpecB.trim()) triggerSpec.keyword = newSchedSpecB.trim();
      } else if (newSchedTriggerKind === "web_poll") {
        if (newSchedSpecA.trim()) triggerSpec.url = newSchedSpecA.trim();
        triggerSpec.intervalMins = Number.parseInt(newSchedSpecB, 10) || 60;
      } else if (newSchedTriggerKind === "pr_watch") {
        if (newSchedSpecA.trim()) triggerSpec.owner = newSchedSpecA.trim();
        if (newSchedSpecB.trim()) triggerSpec.repo = newSchedSpecB.trim();
        if (newSchedSpecC.trim()) triggerSpec.prNumber = Number.parseInt(newSchedSpecC, 10) || 0;
      }
      const next = await botsApi.upsertSchedule({
        botId: bot.id,
        title: newSchedTitle.trim(),
        cronExpr: newSchedCron.trim() || "0 8 * * *",
        prompt: newSchedPrompt.trim(),
        triggerKind: newSchedTriggerKind,
        triggerSpec,
        autoDeleteOnCondition: newSchedAutoDelete,
        enabled: true,
      });
      setNewSchedTitle("");
      setNewSchedPrompt("");
      setNewSchedSpecA("");
      setNewSchedSpecB("");
      setNewSchedSpecC("");
      setNewSchedAutoDelete(false);
      onDetailChange(next);
      flash("Created routine & synced Android WorkManager");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to create routine");
    } finally {
      setBusy(false);
    }
  };

  const handleRunScheduleNow = async (scheduleId: string) => {
    setBusy(true);
    try {
      const next = await botsApi.runScheduleNow(bot.id, scheduleId);
      onDetailChange(next);
      if (next.runStatus === "skipped") {
        flash(`Skipped: ${next.runResult ?? "Bot is paused"}`);
      } else {
        flash("Routine finished & posted to chat");
      }
    } catch (e) {
      flash(e instanceof Error ? e.message : "Routine run failed");
    } finally {
      setBusy(false);
    }
  };

  const handleSetDnd = async (patch: Record<string, unknown>) => {
    setBusy(true);
    try {
      await botsApi.setDnd(patch);
      const next = await botsApi.get(bot.id);
      onDetailChange(next);
      flash("Updated Do Not Disturb");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to update DND");
    } finally {
      setBusy(false);
    }
  };

  const handleAddMemory = async () => {
    if (!newMemContent.trim()) return;
    setBusy(true);
    try {
      const next = await botsApi.saveMemory({
        botId: bot.id,
        topic: newMemTopic.trim() || "General",
        content: newMemContent.trim(),
        pinned: true,
        kind: "fact",
      });
      setNewMemContent("");
      onDetailChange(next);
      flash("Saved to bot memory");
    } finally {
      setBusy(false);
    }
  };

  const handleSendMemories = async () => {
    if (!sendTargetBotId) return;
    setBusy(true);
    try {
      const res = await botsApi.sendMemories(bot.id, sendTargetBotId);
      setLastSendJob({
        jobId: res.sendJobId,
        label: `Sent ${res.copied} memories to ${res.toBotName}`,
      });
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to send memories");
    } finally {
      setBusy(false);
    }
  };

  const handleUndoSendMemories = async () => {
    if (!lastSendJob) return;
    setBusy(true);
    try {
      const res = await botsApi.undoSendMemories(lastSendJob.jobId);
      setLastSendJob(null);
      flash(`Undid memory transfer (removed ${res.removed})`);
    } finally {
      setBusy(false);
    }
  };

  const handleAddGoal = async () => {
    if (!newGoalTitle.trim()) return;
    setBusy(true);
    try {
      const next = await botsApi.upsertGoal({
        botId: bot.id,
        title: newGoalTitle.trim(),
        metricLabel: newGoalMetric.trim(),
        currentValue: "0",
        targetValue: newGoalTarget.trim(),
      });
      setNewGoalTitle("");
      setNewGoalMetric("");
      setNewGoalTarget("");
      onDetailChange(next);
      flash("Added new goal");
    } finally {
      setBusy(false);
    }
  };

  const handleAddLibraryNote = async () => {
    if (!newLibTitle.trim() || !newLibContent.trim()) return;
    setBusy(true);
    try {
      const next = await botsApi.saveLibraryItem({
        botId: bot.id,
        kind: "note",
        title: newLibTitle.trim(),
        content: newLibContent.trim(),
      });
      setNewLibTitle("");
      setNewLibContent("");
      onDetailChange(next);
      flash("Saved to Bot Library");
    } finally {
      setBusy(false);
    }
  };

  const otherBots = allBots.filter((b) => b.id !== bot.id);

  const tabs: Array<{ id: ProfileTab; label: string; icon: ComponentType<{ className?: string }> }> = [
    { id: "soul", label: "Soul & Model", icon: SoulPersonaIcon },
    { id: "safety", label: "Safety & Vault", icon: ShieldCheck },
    { id: "skills", label: "Skills & Teach", icon: BotSkillsIcon },
    { id: "dashboard", label: "Live Page", icon: LayoutDashboard },
    { id: "apps", label: "Apps", icon: Plug2 },
    { id: "schedules", label: "Routines", icon: CalendarClock },
    { id: "memory", label: "Memory", icon: Brain },
    { id: "sessions", label: "Sessions", icon: BotSessionsIcon },
    { id: "goals", label: "Goals", icon: Target },
    { id: "library", label: "Library", icon: FolderOpen },
  ];

  const filteredConns = allConnectors
    .filter((c) => {
      const q = connSearch.trim().toLowerCase();
      if (!q) return true;
      return c.name.toLowerCase().includes(q) || c.category.toLowerCase().includes(q);
    })
    .sort((a, b) => {
      const aBound = bot.connectorIds.includes(a.id) ? 1 : 0;
      const bBound = bot.connectorIds.includes(b.id) ? 1 : 0;
      if (aBound !== bBound) return bBound - aBound;
      return Number(b.connected) - Number(a.connected);
    });

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="bot-profile-sheet"
          className="fixed inset-0 z-[132] flex flex-col bg-background"
          initial={{ opacity: 0, x: 28 }}
          animate={{ opacity: 1, x: 0 }}
          exit={{ opacity: 0, x: 24 }}
          transition={botSprings.sheet}
          data-testid="bots-profile-sheet"
        >
          {/* Clean Sleek Top Bar */}
          <div className="flex items-center justify-between gap-2 px-4 pt-3.5 pb-2.5">
            <div className="flex min-w-0 items-center gap-2.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={onClose}
                aria-label="Back to profile"
                data-testid="bots-profile-close"
                className="flex size-10 shrink-0 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
              >
                <ChevronLeft className="size-5" />
              </motion.button>
              <button
                type="button"
                onClick={() => setAvatarEditorOpen((v) => !v)}
                data-testid="bots-profile-avatar-edit-trigger"
                className="flex min-w-0 items-center gap-2.5 text-left"
              >
                <div className="relative shrink-0">
                  <BotMascotAvatar
                    botId={bot.id}
                    shape={bot.avatarShape}
                    color={bot.avatarColor}
                    imageUrl={bot.avatarImageUrl}
                    size={36}
                    mood="idle"
                    seed={bot.botKey}
                  />
                  <span className="absolute -right-1 -bottom-1 flex size-4 items-center justify-center rounded-full border border-background bg-card text-foreground shadow-xs">
                    <Pencil className="size-2.5" />
                  </span>
                </div>
                <h2 className="truncate text-[16px] font-semibold tracking-tight text-foreground">
                  {bot.name}
                </h2>
              </button>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={() => {
                  void navigator.clipboard?.writeText(bot.id);
                  flash("Copied Bot ID");
                }}
                aria-label="Copy Bot ID"
                data-testid="bots-profile-copy-id"
                className="flex size-9 items-center justify-center rounded-full border border-border/75 bg-card text-foreground-subtle hover:text-foreground shadow-xs"
              >
                <Copy className="size-4" />
              </motion.button>
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={async () => {
                  await botsApi.delete(bot.id);
                  onDeleted();
                }}
                aria-label="Delete bot"
                data-testid="bots-profile-delete-btn"
                className="flex size-9 items-center justify-center rounded-full border border-red-500/30 bg-red-500/10 text-red-500"
              >
                <Trash2 className="size-4" />
              </motion.button>
            </div>
          </div>

          {/* Horizontal Tab Strip */}
          <div className="flex gap-1.5 overflow-x-auto border-b border-border/60 px-3 py-2 no-scrollbar">
            {tabs.map((t) => {
              const Icon = t.icon;
              const active = tab === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setTab(t.id)}
                  data-testid={`bots-profile-tab-${t.id}`}
                  className={`flex shrink-0 items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold transition-colors ${
                    active
                      ? "border border-violet-500/35 bg-violet-600/12 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                      : "border border-border/70 bg-card text-foreground-subtle"
                  }`}
                >
                  <Icon className="size-3.5" />
                  {t.label}
                </button>
              );
            })}
          </div>

          {/* Flash Toast */}
          <AnimatePresence>
            {statusMsg ? (
              <motion.div
                initial={{ opacity: 0, y: -6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                className="mx-4 mt-2.5 rounded-xl border border-emerald-500/30 bg-emerald-500/12 px-3 py-2 text-xs font-medium text-emerald-500"
              >
                {statusMsg}
              </motion.div>
            ) : null}
          </AnimatePresence>

          {/* Tab Body */}
          <div className="flex-1 overflow-y-auto px-4 py-4 pb-10 space-y-4">
            {avatarEditorOpen ? (
              <AvatarFaceEditorCard
                detail={detail}
                onDetailChange={onDetailChange}
                onNotify={flash}
                onClose={() => setAvatarEditorOpen(false)}
              />
            ) : null}

            {/* TAB 1: SOUL & RULES */}
            {tab === "soul" ? (
              <>
                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                      <SoulPersonaIcon className="size-4 text-violet-500" />
                      Bot Soul
                    </span>
                    <span className="shrink-0 whitespace-nowrap font-mono text-[11px] text-foreground-subtle">
                      {soulText.length} / 4000
                    </span>
                  </div>
                  <textarea
                    value={soulText}
                    onChange={(e) => setSoulText(e.target.value)}
                    rows={4}
                    maxLength={4000}
                    placeholder="Define this bot's personality, tone, and style..."
                    data-testid="bots-soul-textarea"
                    className="w-full rounded-xl border border-border/80 bg-background p-3 text-sm text-foreground outline-none focus:border-foreground/40"
                  />
                  <label className="flex items-center justify-between gap-3 rounded-xl bg-surface/70 px-3 py-2.5 text-xs">
                    <div>
                      <div className="font-semibold text-foreground">
                        Use Soul voice instead of default reply style
                      </div>
                      <div className="text-foreground-subtle">
                        Prioritize this bot's Soul over the global reply style.
                      </div>
                    </div>
                    <input
                      type="checkbox"
                      checked={useSoulVoice}
                      onChange={(e) => setUseSoulVoice(e.target.checked)}
                      className="size-4 accent-violet-500"
                    />
                  </label>
                </div>

                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                      <Shield className="size-4 text-emerald-500" />
                      Permanent Rules (Top-Priority Guardrails)
                    </span>
                    <span className="shrink-0 whitespace-nowrap font-mono text-[11px] text-foreground-subtle">
                      {rulesText.length} / 4000
                    </span>
                  </div>
                  <textarea
                    value={rulesText}
                    onChange={(e) => setRulesText(e.target.value)}
                    rows={3}
                    maxLength={4000}
                    placeholder="e.g., Never send emails, delete files, or make payments without confirmation."
                    className="w-full rounded-xl border border-border/80 bg-background p-3 text-sm text-foreground outline-none focus:border-foreground/40"
                  />
                  <div>
                    <label className="mb-1 block text-xs font-semibold text-foreground-subtle">
                      System Instructions
                    </label>
                    <textarea
                      value={instrText}
                      onChange={(e) => setInstrText(e.target.value)}
                      rows={2}
                      className="w-full rounded-xl border border-border/80 bg-background p-3 text-sm text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.98 }}
                    disabled={busy}
                    onClick={() => void handleSaveSoulAndRules()}
                    data-testid="bots-soul-save"
                    className="w-full rounded-full bg-violet-600 py-2.5 text-sm font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                  >
                    {busy ? "Saving..." : "Save Soul & Rules"}
                  </motion.button>
                </div>

                <ModelBudgetVoiceCard
                  detail={detail}
                  models={availableModels}
                  onDetailChange={onDetailChange}
                  onNotify={flash}
                />

                <StartersAndBriefingCards
                  detail={detail}
                  onDetailChange={onDetailChange}
                  onNotify={flash}
                />
              </>
            ) : null}

            {/* TAB 1A: SAFETY, CUSTOM RULES & MEDIATED SECRET VAULT */}
            {tab === "safety" ? (
              <SafetyVaultRulesTabView
                detail={detail}
                onDetailChange={onDetailChange}
                onNotify={flash}
              />
            ) : null}

            {/* TAB 1A2: SKILLS & TEACH-A-TASK */}
            {tab === "skills" ? (
              <SkillsAndTeachTabView
                detail={detail}
                onDetailChange={onDetailChange}
                onNotify={flash}
              />
            ) : null}

            {/* TAB 1B: DYNAMIC HTML DASHBOARD (#5) */}
            {tab === "dashboard" ? (
              <DashboardTabView
                detail={detail}
                onDetailChange={onDetailChange}
                onNotify={flash}
              />
            ) : null}

            {/* TAB 2: APPS & GROK MARKETPLACE PLUGINS */}
            {tab === "apps" ? (
              <>
                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                      <Blocks className="size-4 text-violet-500" />
                      Grok Marketplace Plugins ({detail.boundPlugins.length})
                    </span>
                    <button
                      type="button"
                      onClick={onOpenMarketplaceForBot}
                      className="rounded-full bg-violet-600 px-3 py-1 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                    >
                      + Marketplace
                    </button>
                  </div>
                  {detail.boundPlugins.length === 0 ? (
                    <p className="text-xs text-foreground-subtle">
                      No Grok plugins attached. Open Marketplace to install plugins from xai-org/plugin-marketplace.
                    </p>
                  ) : (
                    <div className="space-y-2">
                      {detail.boundPlugins.map((p) => (
                        <div
                          key={p.id}
                          className="flex items-center justify-between rounded-xl border border-border/70 bg-background/70 px-3 py-2"
                        >
                          <div className="min-w-0">
                            <div className="text-xs font-semibold text-foreground">
                              {p.name}{" "}
                              <span className="font-normal text-foreground-subtle">
                                · {p.skillCount} skills
                              </span>
                            </div>
                            <div className="truncate text-[11px] text-foreground-subtle">
                              {p.description}
                            </div>
                          </div>
                          <button
                            type="button"
                            onClick={async () => {
                              await botsApi.marketplaceUninstall(p.id, bot.id);
                              onDetailChange(await botsApi.get(bot.id));
                            }}
                            className="ml-2 text-xs text-red-500"
                          >
                            Remove
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                      <Plug2 className="size-4 text-blue-500" />
                      App Connectors ({bot.connectorIds.length})
                    </span>
                  </div>
                  <input
                    type="text"
                    value={connSearch}
                    onChange={(e) => setConnSearch(e.target.value)}
                    placeholder="Filter 82 App Connectors (Gmail, Slack, Firecrawl, GitHub...)"
                    className="w-full rounded-xl border border-border/80 bg-background px-3 py-2 text-xs text-foreground outline-none"
                  />
                  <div className="grid grid-cols-1 gap-2 max-h-80 overflow-y-auto pr-1">
                    {filteredConns.slice(0, 40).map((c) => {
                      const bound = bot.connectorIds.includes(c.id);
                      return (
                        <button
                          key={c.id}
                          type="button"
                          onClick={() => void handleToggleConnector(c.id)}
                          className={`flex items-center gap-2.5 rounded-xl border px-3 py-2 text-left transition-colors ${
                            bound
                              ? "border-violet-500/60 bg-violet-500/10"
                              : "border-border/70 bg-background/70"
                          }`}
                        >
                          <ConnectorBrandIcon iconKey={iconKeyFor(c.id)} size="sm" />
                          <div className="min-w-0 flex-1">
                            <div className="truncate text-xs font-semibold text-foreground">
                              {c.name}
                            </div>
                            <div className="text-[10px] text-foreground-subtle">
                              {c.category} · {c.connected ? "Connected" : "Not connected"}
                            </div>
                          </div>
                          <span
                            className={`flex size-5 items-center justify-center rounded-full border ${
                              bound
                                ? "border-violet-500 bg-violet-500 text-white"
                                : "border-border"
                            }`}
                          >
                            {bound ? <Check className="size-3" /> : null}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <LinkedChannelsCard
                  detail={detail}
                  onDetailChange={onDetailChange}
                  onNotify={flash}
                />
              </>
            ) : null}

            {/* TAB 3: SCHEDULES, HEARTBEAT & DND */}
            {tab === "schedules" ? (
              <>
                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                      <Activity className="size-4 text-emerald-500" />
                      Heartbeat & Active Hours
                    </span>
                    <input
                      type="checkbox"
                      checked={bot.heartbeatEnabled}
                      onChange={(e) =>
                        void handleUpdateProactive({ heartbeatEnabled: e.target.checked })
                      }
                      className="size-4 accent-emerald-500"
                    />
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {[30, 60, 120, 240].map((mins) => (
                      <button
                        key={mins}
                        type="button"
                        onClick={() =>
                          void handleUpdateProactive({ heartbeatIntervalMins: mins })
                        }
                        className={`rounded-full px-3 py-1 text-xs font-medium ${
                          bot.heartbeatIntervalMins === mins
                            ? "bg-violet-600/12 text-violet-700 ring-1 ring-violet-500/35 dark:bg-violet-500/20 dark:text-violet-200"
                            : "border border-border bg-background text-foreground-subtle"
                        }`}
                      >
                        {mins < 60 ? `${mins}m` : `${mins / 60}h`}
                      </button>
                    ))}
                  </div>
                  <div className="grid grid-cols-2 gap-2.5 text-xs">
                    <label className="rounded-xl border border-border/70 bg-background p-2.5">
                      <span className="block text-[10px] text-foreground-subtle">Active from (hr)</span>
                      <input
                        type="number"
                        min={0}
                        max={23}
                        value={bot.activeFromHour}
                        onChange={(e) =>
                          void handleUpdateProactive({
                            activeFromHour: Number(e.target.value),
                            activeToHour: Math.max(Number(e.target.value) + 1, bot.activeToHour),
                          })
                        }
                        className="mt-1 w-full bg-transparent text-sm font-semibold text-foreground outline-none"
                      />
                    </label>
                    <label className="rounded-xl border border-border/70 bg-background p-2.5">
                      <span className="block text-[10px] text-foreground-subtle">Until (hr)</span>
                      <input
                        type="number"
                        min={1}
                        max={24}
                        value={bot.activeToHour}
                        onChange={(e) =>
                          void handleUpdateProactive({
                            activeToHour: Number(e.target.value),
                          })
                        }
                        className="mt-1 w-full bg-transparent text-sm font-semibold text-foreground outline-none"
                      />
                    </label>
                  </div>
                  <div className="grid grid-cols-3 gap-2 text-[11px]">
                    <button
                      type="button"
                      onClick={() =>
                        void handleUpdateProactive({
                          dailyCheckinEnabled: !bot.dailyCheckinEnabled,
                        })
                      }
                      className={`rounded-xl border px-2 py-2 font-medium ${
                        bot.dailyCheckinEnabled
                          ? "border-emerald-500/50 bg-emerald-500/12 text-emerald-500"
                          : "border-border bg-background text-foreground-subtle"
                      }`}
                    >
                      Daily Check-in
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void handleUpdateProactive({
                          weeklyReportEnabled: !bot.weeklyReportEnabled,
                        })
                      }
                      className={`rounded-xl border px-2 py-2 font-medium ${
                        bot.weeklyReportEnabled
                          ? "border-emerald-500/50 bg-emerald-500/12 text-emerald-500"
                          : "border-border bg-background text-foreground-subtle"
                      }`}
                    >
                      Weekly Report
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void handleUpdateProactive({
                          monthlyReviewEnabled: !bot.monthlyReviewEnabled,
                        })
                      }
                      className={`rounded-xl border px-2 py-2 font-medium ${
                        bot.monthlyReviewEnabled
                          ? "border-emerald-500/50 bg-emerald-500/12 text-emerald-500"
                          : "border-border bg-background text-foreground-subtle"
                      }`}
                    >
                      Monthly Review
                    </button>
                  </div>
                </div>

                {/* Cron Schedules & Multi-Triggers */}
                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                    <Clock className="size-4 text-blue-500" />
                    Routines & Multi-Triggers ({detail.schedules.length})
                  </span>

                  {/* Usage-Saving Advisor Tips */}
                  {usageSavingTips.length > 0 ? (
                    <div className="rounded-xl border border-amber-500/35 bg-amber-500/10 p-2.5 text-[11px] space-y-1">
                      <div className="font-semibold text-amber-500">Token & Battery Tips:</div>
                      {usageSavingTips.map((t) => (
                        <div key={t.scheduleId} className="text-foreground-subtle">
                          • <span className="font-semibold text-foreground">{t.title}</span>: {t.tip}
                        </div>
                      ))}
                    </div>
                  ) : null}

                  {/* 1-Tap Routine Presets */}
                  {routinePresets.length > 0 ? (
                    <div className="space-y-1.5">
                      <div className="text-[11px] font-semibold text-foreground-subtle">
                        1-Tap Routine Presets
                      </div>
                      <div className="flex gap-1.5 overflow-x-auto pb-1 no-scrollbar">
                        {routinePresets.map((p) => (
                          <button
                            key={p.id}
                            type="button"
                            disabled={busy}
                            onClick={async () => {
                              setBusy(true);
                              try {
                                const next = await botsApi.upsertSchedule({
                                  botId: bot.id,
                                  title: p.title,
                                  cronExpr: p.cronExpr,
                                  prompt: p.prompt,
                                  triggerKind: p.triggerKind,
                                  triggerSpec: p.triggerSpec,
                                  autoDeleteOnCondition: Boolean(p.autoDeleteOnCondition),
                                  enabled: true,
                                });
                                onDetailChange(next);
                                flash(`Added routine "${p.title}"`);
                              } finally {
                                setBusy(false);
                              }
                            }}
                            className="shrink-0 rounded-xl border border-primary/35 bg-primary/8 px-2.5 py-1.5 text-left text-[11px] text-foreground hover:bg-primary/15"
                          >
                            <div className="font-semibold">{p.title}</div>
                            <div className="text-[10px] text-foreground-subtle">{p.triggerKind}</div>
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : null}

                  {detail.schedules.map((s) => (
                    <div
                      key={s.id}
                      className="rounded-xl border border-border/70 bg-background/70 p-3 space-y-1.5"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate text-xs font-semibold text-foreground">
                              {s.title}
                            </span>
                            {s.triggerKind && s.triggerKind !== "cron" ? (
                              <span className="shrink-0 rounded-full bg-violet-500/15 px-1.5 py-0.5 text-[9.5px] font-semibold uppercase text-violet-500">
                                {s.triggerKind}
                              </span>
                            ) : null}
                            {s.autoDeleteOnCondition ? (
                              <span className="shrink-0 rounded-full bg-amber-500/15 px-1.5 py-0.5 text-[9.5px] font-semibold text-amber-500">
                                Auto-delete
                              </span>
                            ) : null}
                          </div>
                          <div className="font-mono text-[10px] text-foreground-subtle">
                            {s.cronExpr} · {s.cronDescriptionVi ? `${s.cronDescriptionVi} · ` : ""}{s.runCount} runs · {s.lastStatus}
                            {s.lastResult ? ` (${s.lastResult})` : ""}
                          </div>
                        </div>
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => void handleRunScheduleNow(s.id)}
                            className="rounded-full bg-violet-600 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                          >
                            Run now
                          </button>
                          <button
                            type="button"
                            onClick={async () =>
                              onDetailChange(await botsApi.deleteSchedule(bot.id, s.id))
                            }
                            className="text-red-500 p-1"
                          >
                            <Trash2 className="size-3.5" />
                          </button>
                        </div>
                      </div>
                      <p className="text-[11px] text-foreground-subtle">{s.prompt}</p>
                      {s.runHistory && s.runHistory.length > 0 ? (
                        <details className="rounded-lg bg-surface/60 px-2 py-1 text-[10.5px]">
                          <summary className="cursor-pointer font-medium text-foreground-subtle">
                            Recent runs ({s.runHistory.length})
                          </summary>
                          <div className="mt-1 space-y-1">
                            {s.runHistory.slice(0, 6).map((h, hIdx) => (
                              <div key={hIdx} className="flex items-center justify-between gap-2 text-foreground-subtle">
                                <span className="truncate">
                                  <strong className="text-foreground">{h.status}</strong>: {h.summary}
                                </span>
                                <span className="shrink-0 font-mono text-[9.5px]">
                                  {new Date(h.tsMs).toLocaleTimeString([], {
                                    hour: "2-digit",
                                    minute: "2-digit",
                                  })}
                                </span>
                              </div>
                            ))}
                          </div>
                        </details>
                      ) : null}
                    </div>
                  ))}
                  <div className="space-y-2 rounded-xl border border-dashed border-border p-3">
                    <div className="grid grid-cols-2 gap-2">
                      <input
                        type="text"
                        value={newSchedTitle}
                        onChange={(e) => setNewSchedTitle(e.target.value)}
                        placeholder="Routine name (e.g., Morning Brief)"
                        className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                      />
                      <BotCustomSelect
                        ariaLabel="Schedule trigger type"
                        title="Routine trigger"
                        testId="bots-schedule-trigger-kind"
                        variant="compact"
                        className="w-full"
                        value={newSchedTriggerKind}
                        onChange={(v) =>
                          setNewSchedTriggerKind(
                            v as
                              | "cron"
                              | "exact_time"
                              | "notification"
                              | "web_poll"
                              | "pr_watch",
                          )
                        }
                        options={[
                          { value: "cron", label: "5-field Cron", description: "Recurring schedule" },
                          { value: "exact_time", label: "Exact time (one-shot)" },
                          { value: "notification", label: "Android notification" },
                          { value: "web_poll", label: "Web page monitor" },
                          { value: "pr_watch", label: "GitHub PR watch" },
                        ]}
                      />
                    </div>
                    <input
                      type="text"
                      value={newSchedCron}
                      onChange={(e) => setNewSchedCron(e.target.value)}
                      placeholder="5-field cron (e.g., 0 8 * * 1-5)"
                      className="w-full rounded-lg border border-border/80 bg-background px-2.5 py-1.5 font-mono text-xs text-foreground outline-none"
                    />
                    {newSchedTriggerKind === "notification" ? (
                      <div className="grid grid-cols-2 gap-2">
                        <input
                          type="text"
                          value={newSchedSpecA}
                          onChange={(e) => setNewSchedSpecA(e.target.value)}
                          placeholder="App package (e.g., com.whatsapp)"
                          className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                        />
                        <input
                          type="text"
                          value={newSchedSpecB}
                          onChange={(e) => setNewSchedSpecB(e.target.value)}
                          placeholder="Keyword (e.g., urgent, invoice)"
                          className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                        />
                      </div>
                    ) : newSchedTriggerKind === "web_poll" ? (
                      <div className="grid grid-cols-3 gap-2">
                        <input
                          type="text"
                          value={newSchedSpecA}
                          onChange={(e) => setNewSchedSpecA(e.target.value)}
                          placeholder="HTTPS URL to monitor for changes"
                          className="col-span-2 rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                        />
                        <input
                          type="number"
                          value={newSchedSpecB}
                          onChange={(e) => setNewSchedSpecB(e.target.value)}
                          placeholder="Mins (60)"
                          className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                        />
                      </div>
                    ) : newSchedTriggerKind === "pr_watch" ? (
                      <div className="grid grid-cols-3 gap-2">
                        <input
                          type="text"
                          value={newSchedSpecA}
                          onChange={(e) => setNewSchedSpecA(e.target.value)}
                          placeholder="Owner"
                          className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                        />
                        <input
                          type="text"
                          value={newSchedSpecB}
                          onChange={(e) => setNewSchedSpecB(e.target.value)}
                          placeholder="Repo"
                          className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                        />
                        <input
                          type="number"
                          value={newSchedSpecC}
                          onChange={(e) => setNewSchedSpecC(e.target.value)}
                          placeholder="PR #"
                          className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                        />
                      </div>
                    ) : null}
                    <textarea
                      value={newSchedPrompt}
                      onChange={(e) => setNewSchedPrompt(e.target.value)}
                      rows={2}
                      placeholder="Instructions for the bot to run..."
                      className="w-full rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                    />
                    <label className="flex items-center gap-2 text-[11px] text-foreground-subtle">
                      <input
                        type="checkbox"
                        checked={newSchedAutoDelete}
                        onChange={(e) => setNewSchedAutoDelete(e.target.checked)}
                        className="size-3.5 accent-primary"
                      />
                      Auto-delete routine once triggered (one-shot / PR merged)
                    </label>
                    <button
                      type="button"
                      onClick={() => void handleCreateSchedule()}
                      className="flex items-center gap-1 rounded-full bg-violet-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                    >
                      <Plus className="size-3.5" /> Add Routine
                    </button>
                  </div>
                </div>

                {/* Gateway Do Not Disturb */}
                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                      <BellOff className="size-4 text-amber-500" />
                      Do Not Disturb
                    </span>
                    <span className="text-[11px] font-medium text-foreground-subtle">
                      {detail.dnd.active ? "Active" : "Off"}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(
                      [
                        ["off", "Off"],
                        ["1h", "1h"],
                        ["2h", "2h"],
                        ["until_8am", "Until 8 AM"],
                        ["manual", "Until turned off"],
                      ] as const
                    ).map(([preset, label]) => (
                      <button
                        key={preset}
                        type="button"
                        onClick={() => void handleSetDnd({ preset })}
                        className="rounded-full border border-border bg-background px-3 py-1.5 text-xs font-medium text-foreground"
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <label className="flex items-center justify-between text-xs text-foreground">
                    <span>Silence proactive bot chat notifications</span>
                    <input
                      type="checkbox"
                      checked={detail.dnd.silenceBotChats}
                      onChange={(e) =>
                        void handleSetDnd({ silenceBotChats: e.target.checked })
                      }
                      className="size-4 accent-amber-500"
                    />
                  </label>
                </div>

                <HooksAutonudgeWebhookCards
                  detail={detail}
                  onDetailChange={onDetailChange}
                  onNotify={flash}
                />
              </>
            ) : null}

            {/* TAB 4: MEMORY + MEMORY GRAPH + CROSS-BOT SEND */}
            {tab === "memory" ? (
              <>
                <BotMemoryGraph
                  graph={detail.memoryGraph}
                  onBatchAction={async (action, ids) => {
                    if (action === "send") {
                      const target = sendTargetBotId || otherBots[0]?.id;
                      if (!target) {
                        flash("Create another bot first to transfer memories");
                        return;
                      }
                      const res = await botsApi.sendMemories(bot.id, target, ids);
                      setLastSendJob({
                        jobId: res.sendJobId,
                        label: `Sent ${res.copied} memories to ${res.toBotName}`,
                      });
                      flash(`Sent ${res.copied} memories to ${res.toBotName}`);
                    } else {
                      const next = await botsApi.batchMemoryAction(bot.id, action, ids);
                      onDetailChange(next);
                      flash(`Applied "${action}" to ${ids.length} memories`);
                    }
                  }}
                />

                <MemoryExtControls
                  detail={detail}
                  onDetailChange={onDetailChange}
                  onNotify={flash}
                />

                {lastSendJob ? (
                  <div className="flex items-center justify-between rounded-2xl border border-violet-500/40 bg-violet-500/12 px-3.5 py-2.5 text-xs">
                    <span className="font-medium text-foreground">{lastSendJob.label}</span>
                    <button
                      type="button"
                      onClick={() => void handleUndoSendMemories()}
                      className="flex items-center gap-1 rounded-full bg-violet-500 px-2.5 py-1 text-[11px] font-semibold text-white"
                    >
                      <Undo2 className="size-3" /> Undo
                    </button>
                  </div>
                ) : null}

                {/* Add Memory */}
                <div className="rounded-2xl border border-border/80 bg-card p-3.5 space-y-2">
                  <div className="text-xs font-semibold text-foreground">Add Bot Memory</div>
                  <div className="flex gap-2">
                    <input
                      type="text"
                      value={newMemTopic}
                      onChange={(e) => setNewMemTopic(e.target.value)}
                      placeholder="Topic"
                      className="w-28 rounded-xl border border-border/80 bg-background px-2.5 py-2 text-xs text-foreground outline-none"
                    />
                    <input
                      type="text"
                      value={newMemContent}
                      onChange={(e) => setNewMemContent(e.target.value)}
                      placeholder="What should the bot remember..."
                      className="flex-1 rounded-xl border border-border/80 bg-background px-3 py-2 text-xs text-foreground outline-none"
                    />
                    <button
                      type="button"
                      onClick={() => void handleAddMemory()}
                      className="rounded-xl bg-violet-600 px-3 py-2 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                    >
                      Save
                    </button>
                  </div>
                </div>

                {/* Cross-Bot Memory Send */}
                {otherBots.length > 0 && detail.memories.length > 0 ? (
                  <div className="rounded-2xl border border-border/80 bg-card p-3.5 space-y-2">
                    <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
                      <Send className="size-3.5 text-violet-500" />
                      Send Memory to Another Bot (with Undo)
                    </div>
                    <div className="flex gap-2">
                      <BotCustomSelect
                        ariaLabel="Target bot"
                        title="Send memory to Bot"
                        className="flex-1"
                        value={sendTargetBotId}
                        onChange={setSendTargetBotId}
                        placeholder="Select target bot..."
                        options={[
                          { value: "", label: "Select target bot..." },
                          ...otherBots.map((ob) => ({ value: ob.id, label: ob.name })),
                        ]}
                      />
                      <button
                        type="button"
                        disabled={!sendTargetBotId || busy}
                        onClick={() => void handleSendMemories()}
                        className="rounded-xl bg-violet-600 px-3.5 py-2 text-xs font-semibold text-white disabled:opacity-40"
                      >
                        Send
                      </button>
                    </div>
                  </div>
                ) : null}

                {/* Memory List (with inline Edit & Lock/Unlock) */}
                <div className="space-y-2">
                  {detail.memories.map((m) => {
                    const isEditing = editingMemId === m.id;
                    return (
                      <div
                        key={m.id}
                        className="rounded-2xl border border-border/75 bg-card/85 p-3 space-y-2"
                      >
                        {isEditing ? (
                          <div className="space-y-2">
                            <input
                              type="text"
                              value={editingMemTopic}
                              onChange={(e) => setEditingMemTopic(e.target.value)}
                              className="w-full rounded-lg border border-border bg-background px-2.5 py-1 text-xs text-foreground"
                            />
                            <textarea
                              rows={2}
                              value={editingMemContent}
                              onChange={(e) => setEditingMemContent(e.target.value)}
                              className="w-full rounded-lg border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
                            />
                            <div className="flex justify-end gap-1.5">
                              <button
                                type="button"
                                onClick={() => setEditingMemId(null)}
                                className="rounded-full bg-surface px-3 py-1 text-xs text-foreground-subtle"
                              >
                                Cancel
                              </button>
                              <button
                                type="button"
                                onClick={async () => {
                                  const next = await botsApi.updateMemory({
                                    botId: bot.id,
                                    memoryId: m.id,
                                    topic: editingMemTopic.trim() || m.topic,
                                    content: editingMemContent.trim() || m.content,
                                  });
                                  onDetailChange(next);
                                  setEditingMemId(null);
                                  flash("Updated memory");
                                }}
                                className="rounded-full bg-violet-600 px-3 py-1 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                              >
                                Save
                              </button>
                            </div>
                          </div>
                        ) : (
                          <div className="flex items-start justify-between gap-2.5">
                            <div className="min-w-0 flex-1">
                              <div className="flex items-center gap-1.5 text-[11px] font-semibold text-foreground-subtle">
                                <span>{m.topic}</span>
                                <span>·</span>
                                <span className="uppercase">{m.kind}</span>
                                {m.locked ? (
                                  <span className="rounded-full bg-emerald-500/15 px-1.5 py-0.5 text-[9.5px] font-semibold text-emerald-500">
                                    Locked
                                  </span>
                                ) : null}
                              </div>
                              <p className="mt-0.5 text-xs text-foreground leading-relaxed">
                                {m.content}
                              </p>
                            </div>
                            <div className="flex items-center gap-0.5">
                              <button
                                type="button"
                                title={m.locked ? "Unlock memory" : "Lock (prevent bot edits)"}
                                onClick={async () =>
                                  onDetailChange(
                                    await botsApi.updateMemory({
                                      botId: bot.id,
                                      memoryId: m.id,
                                      locked: !m.locked,
                                    }),
                                  )
                                }
                                className={`rounded-full p-1.5 ${
                                  m.locked ? "bg-emerald-500/15 text-emerald-500" : "text-foreground-subtle"
                                }`}
                              >
                                {m.locked ? <Lock className="size-3.5" /> : <Unlock className="size-3.5" />}
                              </button>
                              <button
                                type="button"
                                title="Edit memory"
                                onClick={() => {
                                  setEditingMemId(m.id);
                                  setEditingMemTopic(m.topic);
                                  setEditingMemContent(m.content);
                                }}
                                className="rounded-full p-1.5 text-foreground-subtle hover:text-foreground"
                              >
                                <Pencil className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={async () =>
                                  onDetailChange(await botsApi.togglePinMemory(bot.id, m.id, !m.pinned))
                                }
                                className={`rounded-full p-1.5 ${
                                  m.pinned ? "bg-amber-500/15 text-amber-500" : "text-foreground-subtle"
                                }`}
                              >
                                <Pin className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                disabled={Boolean(m.locked)}
                                onClick={async () =>
                                  onDetailChange(await botsApi.deleteMemory(bot.id, m.id))
                                }
                                className="rounded-full p-1.5 text-red-500 disabled:opacity-30"
                              >
                                <Trash2 className="size-3.5" />
                              </button>
                            </div>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              </>
            ) : null}

            {/* TAB 5: GOALS & USAGE */}
            {tab === "goals" ? (
              <>
                {detail.canUndoRemovedGoal ? (
                  <div className="flex items-center justify-between rounded-2xl border border-amber-500/40 bg-amber-500/12 px-3.5 py-2.5 text-xs">
                    <span className="text-foreground">
                      Last goal removed (check-ins paused automatically).
                    </span>
                    <button
                      type="button"
                      onClick={async () =>
                        onDetailChange(await botsApi.undoDeleteGoal(bot.id))
                      }
                      className="flex items-center gap-1 rounded-full bg-amber-500 px-2.5 py-1 text-[11px] font-semibold text-white"
                    >
                      <Undo2 className="size-3" /> Undo
                    </button>
                  </div>
                ) : null}

                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
                  <div className="text-sm font-semibold text-foreground">
                    Goals & Metrics ({detail.goals.length})
                  </div>
                  {detail.goals.map((g) => (
                    <div
                      key={g.id}
                      className="flex items-center justify-between rounded-xl border border-border/70 bg-background/70 px-3 py-2.5"
                    >
                      <div>
                        <div className="text-xs font-semibold text-foreground">{g.title}</div>
                        {g.metricLabel || g.targetValue ? (
                          <div className="text-[11px] text-foreground-subtle">
                            {g.metricLabel}: {g.currentValue || "0"} / {g.targetValue}
                          </div>
                        ) : null}
                      </div>
                      <button
                        type="button"
                        onClick={async () =>
                          onDetailChange(await botsApi.deleteGoal(bot.id, g.id))
                        }
                        className="text-red-500 p-1"
                      >
                        <Trash2 className="size-3.5" />
                      </button>
                    </div>
                  ))}
                  <div className="space-y-2 rounded-xl border border-dashed border-border p-3">
                    <input
                      type="text"
                      value={newGoalTitle}
                      onChange={(e) => setNewGoalTitle(e.target.value)}
                      placeholder="New goal (e.g., Deliver weekly report on time)"
                      className="w-full rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                    />
                    <div className="grid grid-cols-2 gap-2">
                      <input
                        type="text"
                        value={newGoalMetric}
                        onChange={(e) => setNewGoalMetric(e.target.value)}
                        placeholder="Metric (e.g., Reports)"
                        className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                      />
                      <input
                        type="text"
                        value={newGoalTarget}
                        onChange={(e) => setNewGoalTarget(e.target.value)}
                        placeholder="Target (e.g., 4/mo)"
                        className="rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                      />
                    </div>
                    <button
                      type="button"
                      onClick={() => void handleAddGoal()}
                      className="rounded-full bg-violet-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                    >
                      + Add Goal
                    </button>
                  </div>
                </div>

                {/* Usage Card */}
                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-2.5">
                  <div className="text-sm font-semibold text-foreground">
                    Usage & Performance
                  </div>
                  <div className="grid grid-cols-3 gap-2 text-center">
                    <div className="rounded-xl bg-surface/80 p-2.5">
                      <div className="text-base font-bold text-foreground">
                        {detail.usage.totalRuns}
                      </div>
                      <div className="text-[10px] text-foreground-subtle">Total Runs</div>
                    </div>
                    <div className="rounded-xl bg-surface/80 p-2.5">
                      <div className="text-base font-bold text-foreground">
                        {detail.usage.scheduledRuns}
                      </div>
                      <div className="text-[10px] text-foreground-subtle">Scheduled</div>
                    </div>
                    <div className="rounded-xl bg-surface/80 p-2.5">
                      <div className="text-base font-bold text-foreground">
                        {(detail.usage.totalInputTokens + detail.usage.totalOutputTokens).toLocaleString()}
                      </div>
                      <div className="text-[10px] text-foreground-subtle">Tokens</div>
                    </div>
                  </div>
                  {detail.usage.byModel.length > 0 ? (
                    <div className="space-y-1 pt-1">
                      {detail.usage.byModel.map((m) => (
                        <div
                          key={m.model}
                          className="flex items-center justify-between text-xs text-foreground-subtle"
                        >
                          <span className="font-mono text-foreground">{m.model}</span>
                          <span>
                            {m.runs} runs · {(m.inputTokens + m.outputTokens).toLocaleString()} tok
                          </span>
                        </div>
                      ))}
                    </div>
                  ) : null}
                </div>

                <UsageWindowCard botId={bot.id} />

                {detail.suggestedGoals && detail.suggestedGoals.length > 0 ? (
                  <div className="rounded-2xl border border-border/75 bg-card p-3.5 space-y-2">
                    <div className="text-xs font-semibold text-foreground">
                      Suggested Goals for {bot.name}
                    </div>
                    <div className="space-y-1.5">
                      {detail.suggestedGoals.map((sg, idx) => (
                        <div
                          key={idx}
                          className="flex items-center justify-between gap-2 rounded-xl bg-surface/70 px-3 py-2 text-xs"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="font-semibold text-foreground">{sg.title}</div>
                            <div className="text-[10.5px] text-foreground-subtle">
                              {sg.metric_label}: {sg.target_value}
                            </div>
                          </div>
                          <button
                            type="button"
                            onClick={async () => {
                              const next = await botsApi.upsertGoal({
                                botId: bot.id,
                                title: sg.title,
                                metricLabel: sg.metric_label,
                                currentValue: "0",
                                targetValue: sg.target_value,
                              });
                              onDetailChange(next);
                              flash("Added suggested goal");
                            }}
                            className="shrink-0 rounded-full bg-primary/15 px-2.5 py-1 text-[10.5px] font-semibold text-primary"
                          >
                            + Add
                          </button>
                        </div>
                      ))}
                    </div>
                  </div>
                ) : null}
              </>
            ) : null}

            {/* TAB 5B: WORKER SESSIONS & HELD LIMITS (#6 + #11) */}
            {tab === "sessions" ? (
              <SessionsAndLimitsTabView
                detail={detail}
                onDetailChange={onDetailChange}
                onNotify={flash}
              />
            ) : null}

            {/* TAB 6: LIBRARY */}
            {tab === "library" ? (
              <>
                <div className="flex items-center justify-between">
                  <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                    <BookOpen className="size-4 text-blue-500" />
                    Output Library ({detail.library.length})
                  </span>
                  <button
                    type="button"
                    onClick={async () => {
                      const next = await botsApi.refreshLibrary(bot.id);
                      onDetailChange(next);
                      flash("Refreshed library from bot history");
                    }}
                    className="flex items-center gap-1 rounded-full border border-border bg-card px-3 py-1 text-xs font-medium text-foreground"
                  >
                    <RefreshCw className="size-3" /> Refresh
                  </button>
                </div>

                <div className="rounded-2xl border border-dashed border-border bg-card/60 p-3 space-y-2">
                  <input
                    type="text"
                    value={newLibTitle}
                    onChange={(e) => setNewLibTitle(e.target.value)}
                    placeholder="Document or note title..."
                    className="w-full rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                  />
                  <textarea
                    value={newLibContent}
                    onChange={(e) => setNewLibContent(e.target.value)}
                    rows={2}
                    placeholder="Content to save to Bot Library..."
                    className="w-full rounded-lg border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => void handleAddLibraryNote()}
                    className="rounded-full bg-violet-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                  >
                    + Save Note
                  </button>
                </div>

                <CrewmateZipCard
                  botId={bot.id}
                  onImported={(next) => {
                    onDetailChange(next);
                  }}
                  onNotify={flash}
                />

                {/* Library Filter, Search & Sort */}
                <div className="flex flex-wrap items-center gap-2">
                  <div className="flex min-w-[140px] flex-1 items-center gap-1.5 rounded-xl border border-border/80 bg-card px-2.5 py-1.5">
                    <Search className="size-3.5 text-foreground-subtle" />
                    <input
                      type="text"
                      value={libSearch}
                      onChange={(e) => setLibSearch(e.target.value)}
                      placeholder="Search library..."
                      className="min-w-0 flex-1 bg-transparent text-xs text-foreground outline-none"
                    />
                  </div>
                  <BotCustomSelect
                    ariaLabel="Library file type"
                    title="Filter by type"
                    variant="compact"
                    className="shrink-0"
                    value={libKindFilter}
                    onChange={setLibKindFilter}
                    options={[
                      { value: "all", label: "All types" },
                      { value: "report", label: "Report" },
                      { value: "note", label: "Note" },
                      { value: "file", label: "File" },
                      { value: "artifact", label: "Artifact" },
                    ]}
                  />
                  <BotCustomSelect
                    ariaLabel="Sort library"
                    title="Sort by"
                    variant="compact"
                    className="shrink-0"
                    value={libSort}
                    onChange={(v) => setLibSort(v as "newest" | "name")}
                    options={[
                      { value: "newest", label: "Newest" },
                      { value: "name", label: "Name A-Z" },
                    ]}
                  />
                </div>

                {detail.library.length === 0 ? (
                  <p className="py-6 text-center text-xs text-foreground-subtle">
                    Reports, code files, and docs generated by this bot are saved here automatically.
                  </p>
                ) : (
                  <div className="space-y-2.5">
                    {[...detail.library]
                      .filter((item) => {
                        if (libKindFilter !== "all" && item.kind !== libKindFilter) return false;
                        const q = libSearch.trim().toLowerCase();
                        if (!q) return true;
                        return (
                          item.title.toLowerCase().includes(q) ||
                          item.content.toLowerCase().includes(q)
                        );
                      })
                      .sort((a, b) => {
                        if (Boolean(b.pinned) !== Boolean(a.pinned)) {
                          return Number(Boolean(b.pinned)) - Number(Boolean(a.pinned));
                        }
                        if (libSort === "name") return a.title.localeCompare(b.title);
                        return b.createdAtMs - a.createdAtMs;
                      })
                      .map((item) => (
                        <div
                          key={item.id}
                          className={`rounded-2xl border p-3.5 space-y-1.5 ${
                            item.pinned
                              ? "border-amber-500/45 bg-amber-500/5"
                              : "border-border/75 bg-card"
                          }`}
                        >
                          <div className="flex items-center justify-between gap-2">
                            <div className="flex items-center gap-1.5 min-w-0">
                              <span className="rounded-full bg-surface px-2 py-0.5 text-[10px] font-semibold uppercase text-foreground-subtle">
                                {item.kind}
                              </span>
                              <span className="truncate text-xs font-semibold text-foreground">
                                {item.title}
                              </span>
                            </div>
                            <div className="flex items-center gap-1">
                              <button
                                type="button"
                                title={item.pinned ? "Unpin" : "Pin to top"}
                                onClick={async () =>
                                  onDetailChange(
                                    await botsApi.toggleLibraryPin(
                                      bot.id,
                                      item.id,
                                      !item.pinned,
                                    ),
                                  )
                                }
                                className={`p-1 ${
                                  item.pinned ? "text-amber-500" : "text-foreground-subtle"
                                }`}
                              >
                                <Pin className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={() => {
                                  void navigator.clipboard?.writeText(item.content);
                                  flash("Copied to clipboard");
                                }}
                                className="p-1 text-foreground-subtle"
                              >
                                <Copy className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={async () =>
                                  onDetailChange(await botsApi.deleteLibraryItem(bot.id, item.id))
                                }
                                className="p-1 text-red-500"
                              >
                                <Trash2 className="size-3.5" />
                              </button>
                            </div>
                          </div>
                          <p className="whitespace-pre-wrap text-xs text-foreground-subtle line-clamp-4">
                            {item.content}
                          </p>
                        </div>
                      ))}
                  </div>
                )}
              </>
            ) : null}
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
