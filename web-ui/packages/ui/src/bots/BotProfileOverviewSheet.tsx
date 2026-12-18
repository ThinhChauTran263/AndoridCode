/**
 * Unified, Cohesive Bot Profile & Sub-Screens (Calm Apple/GrokBot Design Language):
 * - Overview: `<` | `[Share]` `[...]` (`Copy ID`, `Fresh start`, `Delete Bot`)
 *   - Hero: Living Bot Mascot + Bold Name + `[Edit]` pill
 *   - Group 1: `Library >` | `Memory >` (NO fake `Computer` row!)
 *   - Group 2 (`Bot configuration`):
 *       - `App Connectors >` (opens full 82-app Connectors sheet DIRECTLY in 1 tap!)
 *       - `Routines >` (clean toggle cards + `+` New Routine)
 *       - `Skills >` (clean cards + `+` popover -> New Skill / Skill Detail)
 *       - `Instructions & Model >` (clean cohesive Soul, Model & Guardrails screen)
 *       - `Safety & Limits >` (clean cohesive Approval mode, Drafts & Daily limits screen)
 *   - Group 3: `Notifications` toggle in Bot's color
 * - Edit Bot: `<` | `Edit Bot` | `[Done]`, centered avatar -> full-width frameless `Avatar` screen,
 *   Name input, Appearance -> Avatar, Voice call settings (Voice, Speed, Language).
 * - Avatar: Full-width frameless 27-shape + 12-color customizer (zero card box, big crisp mascots).
 */
import { useEffect, useMemo, useState, type ChangeEvent } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  BookOpen,
  Brain,
  Check,
  ChevronLeft,
  ChevronRight,
  Clock,
  Copy,
  FolderOpen,
  Hand,
  ImagePlus,
  MoreHorizontal,
  Pencil,
  Pin,
  Plug2,
  Plus,
  RotateCcw,
  Search,
  Share,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { BotCustomSelect } from "./BotCustomSelect.js";
import { SoulPersonaIcon } from "./BotCustomIcons.js";
import { BotModelAndEffortFields } from "./BotModelEffortPicker.js";
import {
  BotBlueSwitch,
  resolveSafeBlueOrBotAccent,
  useBotAppearancePrefs,
} from "./BotSettingsPrimitives.js";
import {
  muteBotNotifications,
  unmuteBotNotifications,
  useBotSoundPrefs,
} from "./botSoundEffects.js";
import {
  botsApi,
  MASCOT_COLORS,
  MASCOT_SHAPES,
  MASCOT_SHAPE_LABELS,
  type AvailableModelsCatalogResponse,
  type BotDetailResponse,
  type BotSkillItem,
  type MascotShape,
} from "./botsRpc.js";
import type { ProfileTab } from "./BotProfileSheet.js";
import {
  BOT_VOICE_LANGUAGES,
  BOT_VOICE_PERSONAS,
  BOT_VOICE_SPEED_OPTIONS,
  loadBotVoicePrefs,
  saveBotVoicePrefs,
} from "./botVoiceEngine.js";
import { botSprings } from "./motionTokens.js";

type ProfileSubView =
  | "overview"
  | "edit"
  | "avatar"
  | "instructions"
  | "memory"
  | "new_memory"
  | "safety"
  | "routines"
  | "new_routine"
  | "skills"
  | "new_skill"
  | "skill_detail";

const ROUTINE_SCHEDULE_PRESETS: Array<{ label: string; cron: string }> = [
  { label: "Every 10 min", cron: "*/10 * * * *" },
  { label: "Every hour", cron: "0 * * * *" },
  { label: "Daily 8:00 AM", cron: "0 8 * * *" },
  { label: "Weekdays 9:00 AM", cron: "0 9 * * 1-5" },
];

function formatCronLabel(cronExpr: string, desc?: string): string {
  if (desc && desc.trim()) return desc.trim();
  const c = cronExpr.trim();
  if (c === "*/10 * * * *") return "Every 10 minutes";
  if (c === "*/15 * * * *") return "Every 15 minutes";
  if (c === "*/30 * * * *") return "Every 30 minutes";
  if (c === "0 * * * *") return "Every hour";
  if (c === "0 8 * * *") return "Daily at 8:00 AM";
  if (c === "0 9 * * 1-5") return "Weekdays at 9:00 AM";
  return c;
}

function BotAccentSwitch({
  checked,
  accentColor,
  ariaLabel,
  testId,
  onToggle,
}: {
  checked: boolean;
  accentColor: string;
  ariaLabel: string;
  testId?: string;
  onToggle: () => void;
}) {
  const appearance = useBotAppearancePrefs();
  const safeAccent = resolveSafeBlueOrBotAccent(appearance.accentMode, accentColor);
  return (
    <BotBlueSwitch
      checked={checked}
      accentColor={safeAccent}
      ariaLabel={ariaLabel}
      testId={testId}
      onCheckedChange={onToggle}
    />
  );
}

export function BotProfileOverviewSheet({
  open,
  detail,
  onClose,
  onDetailChange,
  onOpenLibrary,
  onOpenConnectors,
  onOpenAdvancedTab,
  onRequestShareTemplate,
  onRequestDelete,
}: {
  open: boolean;
  detail: BotDetailResponse;
  onClose: () => void;
  onDetailChange: (next: BotDetailResponse) => void;
  onOpenLibrary: () => void;
  onOpenConnectors?: () => void;
  onOpenAdvancedTab: (tab: ProfileTab) => void;
  onRequestShareTemplate: () => void;
  onRequestDelete: () => void;
}) {
  const { bot } = detail;
  const [mode, setMode] = useState<ProfileSubView>("overview");
  const [moreOpen, setMoreOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [toast, setToast] = useState<string | null>(null);

  // Edit Bot form state
  const [nameDraft, setNameDraft] = useState(bot.name);
  const [voiceId, setVoiceId] = useState("Carina");
  const [voiceSpeed, setVoiceSpeed] = useState(1.0);
  const [voiceLang, setVoiceLang] = useState("auto");

  // Full-width frameless Avatar sub-screen state
  const [avatarShapeDraft, setAvatarShapeDraft] = useState<MascotShape>(bot.avatarShape);
  const [avatarColorDraft, setAvatarColorDraft] = useState(bot.avatarColor);
  const [avatarImageDraft, setAvatarImageDraft] = useState(bot.avatarImageUrl ?? "");

  // Instructions & Model sub-screen state
  const [modelsCatalog, setModelsCatalog] = useState<AvailableModelsCatalogResponse | null>(null);
  const [modelDraft, setModelDraft] = useState(bot.modelOverride || "");
  const [effortDraft, setEffortDraft] = useState(bot.effortLevel || "");
  const [soulDraft, setSoulDraft] = useState(bot.soulMarkdown || "");
  const [useSoulStyleDraft, setUseSoulStyleDraft] = useState(bot.useSoulReplyStyle !== false);
  const [rulesDraft, setRulesDraft] = useState(bot.permanentRules || "");

  // Memory sub-screen state
  const [memoryQuery, setMemoryQuery] = useState("");
  const [memTopicDraft, setMemTopicDraft] = useState("");
  const [memContentDraft, setMemContentDraft] = useState("");

  // Safety & Limits sub-screen state
  const [permissionsPickerOpen, setPermissionsPickerOpen] = useState(false);
  const [approvalModeDraft, setApprovalModeDraft] = useState<
    "auto_review" | "normal" | "trust_reads" | "run_everything"
  >(bot.approvalMode ?? "auto_review");
  const [requireWriteApprovalDraft, setRequireWriteApprovalDraft] = useState(
    bot.heldLimits?.requireApprovalForWrites ?? true,
  );
  const [draftsEnabledDraft, setDraftsEnabledDraft] = useState(bot.draftsEnabled !== false);
  const [maxToolCallsDraft, setMaxToolCallsDraft] = useState(
    String(bot.heldLimits?.maxToolCallsPerTurn ?? 6),
  );
  const [maxDailyRunsDraft, setMaxDailyRunsDraft] = useState(
    String(bot.heldLimits?.maxDailyRuns ?? 120),
  );

  // Skills sub-screen state
  const [skillAddMenuOpen, setSkillAddMenuOpen] = useState(false);
  const [skillNameDraft, setSkillNameDraft] = useState("");
  const [skillInstructionsDraft, setSkillInstructionsDraft] = useState("");
  const [activeSkillId, setActiveSkillId] = useState<string | null>(null);
  const [sharedSkills, setSharedSkills] = useState<BotSkillItem[]>([]);
  const [sharedPickerOpen, setSharedPickerOpen] = useState(false);

  // New Routine sub-screen state
  const [routineTitleDraft, setRoutineTitleDraft] = useState("");
  const [routineCronDraft, setRoutineCronDraft] = useState("*/10 * * * *");
  const [routinePromptDraft, setRoutinePromptDraft] = useState("");

  useEffect(() => {
    if (!open) return;
    setMode("overview");
    setMoreOpen(false);
    setSkillAddMenuOpen(false);
    setSharedPickerOpen(false);
    setActiveSkillId(null);
    setNameDraft(bot.name);
    setAvatarShapeDraft(bot.avatarShape);
    setAvatarColorDraft(bot.avatarColor);
    setAvatarImageDraft(bot.avatarImageUrl ?? "");
    setModelDraft(bot.modelOverride || "");
    setEffortDraft(bot.effortLevel || "");
    setSoulDraft(bot.soulMarkdown || "");
    setUseSoulStyleDraft(bot.useSoulReplyStyle !== false);
    setRulesDraft(bot.permanentRules || "");
    setApprovalModeDraft(bot.approvalMode ?? "normal");
    setRequireWriteApprovalDraft(bot.heldLimits?.requireApprovalForWrites ?? true);
    setDraftsEnabledDraft(bot.draftsEnabled !== false);
    setMaxToolCallsDraft(String(bot.heldLimits?.maxToolCallsPerTurn ?? 6));
    setMaxDailyRunsDraft(String(bot.heldLimits?.maxDailyRuns ?? 120));
    const prefs = loadBotVoicePrefs(bot.id, {
      voiceLocale: bot.voiceLocale,
      voiceRate: bot.voiceRate,
    });
    setVoiceId(prefs.voiceId);
    setVoiceSpeed(prefs.speed);
    setVoiceLang(prefs.language);
  }, [
    open,
    bot.id,
    bot.name,
    bot.avatarShape,
    bot.avatarColor,
    bot.avatarImageUrl,
    bot.modelOverride,
    bot.effortLevel,
    bot.soulMarkdown,
    bot.useSoulReplyStyle,
    bot.permanentRules,
    bot.approvalMode,
    bot.draftsEnabled,
    bot.heldLimits?.requireApprovalForWrites,
    bot.heldLimits?.maxToolCallsPerTurn,
    bot.heldLimits?.maxDailyRuns,
    bot.voiceLocale,
    bot.voiceRate,
  ]);

  useEffect(() => {
    if (!open || mode !== "skills") return;
    void botsApi
      .listSkills()
      .then((res) => setSharedSkills(res.skills ?? []))
      .catch(() => setSharedSkills([]));
  }, [open, mode]);

  useEffect(() => {
    if (!open || mode !== "instructions") return;
    void botsApi
      .listAvailableModels()
      .then((res) => setModelsCatalog(res))
      .catch(() => setModelsCatalog(null));
  }, [open, mode]);

  const flash = (msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 2400);
  };

  const soundPrefs = useBotSoundPrefs();
  const notificationsEnabled =
    bot.notificationsEnabled !== false && !soundPrefs.mutedBotIds.includes(bot.id);

  const permissionModes = [
    {
      value: "normal" as const,
      label: "Ask before changes",
      shortLabel: "Ask before changes",
      description: "Ask before file changes.",
      Icon: Hand,
    },
    {
      value: "auto_review" as const,
      label: "Autonomous mode",
      shortLabel: "Autonomous",
      description: "Ask when there's risk",
      Icon: ShieldCheck,
    },
    {
      value: "run_everything" as const,
      label: "Full access",
      shortLabel: "Full access",
      description: "Run with fewer confirmations.",
      Icon: ShieldAlert,
    },
  ];

  const normalizedApprovalMode: "normal" | "auto_review" | "run_everything" =
    approvalModeDraft === "normal"
      ? "normal"
      : approvalModeDraft === "run_everything"
        ? "run_everything"
        : "auto_review";

  const activePermissionMeta =
    permissionModes.find((m) => m.value === normalizedApprovalMode) ?? permissionModes[1]!;

  const handleQuickSelectPermissionMode = async (
    nextMode: "normal" | "auto_review" | "run_everything",
  ) => {
    setApprovalModeDraft(nextMode);
    setRequireWriteApprovalDraft(nextMode === "normal");
    setDraftsEnabledDraft(nextMode !== "run_everything");
    setSaving(true);
    try {
      const next = await botsApi.updateSurpassSettings({
        botId: bot.id,
        approvalMode: nextMode,
      });
      onDetailChange(next);
      setPermissionsPickerOpen(false);
      const label =
        permissionModes.find((m) => m.value === nextMode)?.label ?? "Autonomous mode";
      flash(`Permissions: ${label}`);
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to update permissions");
    } finally {
      setSaving(false);
    }
  };
  const schedules = detail.schedules ?? [];
  const activeSchedulesCount = schedules.filter((s) => s.enabled).length;
  const skills = detail.skills ?? [];
  const skillsCount = skills.length;
  const memories = detail.memories ?? [];
  const memoriesCount = memories.length;
  const connectedAppsCount = useMemo(
    () => (detail.boundConnectors ?? []).filter((c) => c.connected).length,
    [detail.boundConnectors],
  );

  const filteredMemories = useMemo(() => {
    const q = memoryQuery.trim().toLowerCase();
    if (!q) return memories;
    return memories.filter(
      (m) =>
        m.topic.toLowerCase().includes(q) || m.content.toLowerCase().includes(q),
    );
  }, [memories, memoryQuery]);

  const attachableSharedSkills = useMemo(() => {
    const existingSlugs = new Set(skills.map((s) => s.slug.toLowerCase()));
    const existingNames = new Set(skills.map((s) => s.name.toLowerCase()));
    return sharedSkills.filter(
      (s) =>
        s.botId !== bot.id &&
        !existingSlugs.has(s.slug.toLowerCase()) &&
        !existingNames.has(s.name.toLowerCase()),
    );
  }, [sharedSkills, skills, bot.id]);

  const activeSkill = useMemo(
    () => skills.find((s) => s.id === activeSkillId) ?? null,
    [skills, activeSkillId],
  );

  const handleToggleNotifications = async () => {
    const nextVal = !notificationsEnabled;
    if (nextVal) {
      unmuteBotNotifications(bot.id);
    } else {
      muteBotNotifications(bot.id);
    }
    try {
      const next = await botsApi.setBotNotifications(bot.id, nextVal);
      onDetailChange(next);
      flash(nextVal ? "Notifications enabled" : "Notifications muted");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to update notifications");
    }
  };

  const handleSaveEdit = async () => {
    setSaving(true);
    try {
      let latestDetail = detail;
      const trimmedName = nameDraft.trim();
      if (trimmedName && trimmedName !== bot.name) {
        latestDetail = await botsApi.rename(bot.id, trimmedName);
      }
      saveBotVoicePrefs(bot.id, {
        voiceId,
        speed: voiceSpeed,
        language: voiceLang,
      });
      latestDetail = await botsApi.updateSurpassSettings({
        botId: bot.id,
        voiceLocale: voiceLang,
        voiceRate: voiceSpeed,
      });
      onDetailChange(latestDetail);
      setMode("overview");
      flash("Saved Bot settings");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to save changes");
    } finally {
      setSaving(false);
    }
  };

  const handleAvatarUpload = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (file.size > 512 * 1024) {
      flash("Image must be under 512 KB");
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setAvatarImageDraft(reader.result);
      }
    };
    reader.readAsDataURL(file);
  };

  const handleSaveAvatar = async () => {
    setSaving(true);
    try {
      const next = await botsApi.updateAvatar({
        botId: bot.id,
        avatarShape: avatarShapeDraft,
        avatarColor: avatarColorDraft,
        avatarImageUrl: avatarImageDraft,
      });
      onDetailChange(next);
      setMode("edit");
      flash("Updated avatar");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to update avatar");
    } finally {
      setSaving(false);
    }
  };

  const handleSaveInstructions = async () => {
    setSaving(true);
    try {
      await botsApi.updateSoul(bot.id, soulDraft, useSoulStyleDraft);
      const next = await botsApi.update({
        botId: bot.id,
        permanentRules: rulesDraft,
        modelOverride: modelDraft,
        effortLevel: effortDraft,
      });
      onDetailChange(next);
      setMode("overview");
      flash("Saved instructions & model");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to save instructions");
    } finally {
      setSaving(false);
    }
  };

  const handleCreateMemory = async () => {
    const content = memContentDraft.trim();
    if (!content) return;
    setSaving(true);
    try {
      const next = await botsApi.saveMemory({
        botId: bot.id,
        topic: memTopicDraft.trim() || "General",
        content,
        pinned: false,
      });
      onDetailChange(next);
      setMemTopicDraft("");
      setMemContentDraft("");
      setMode("memory");
      flash("Saved memory");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to save memory");
    } finally {
      setSaving(false);
    }
  };

  const handleSaveSafety = async () => {
    setSaving(true);
    try {
      const maxTools = Math.max(1, Math.min(20, Number.parseInt(maxToolCallsDraft, 10) || 6));
      const maxRuns = Math.max(1, Math.min(1000, Number.parseInt(maxDailyRunsDraft, 10) || 120));
      await botsApi.updateSurpassSettings({
        botId: bot.id,
        approvalMode: approvalModeDraft,
        draftsEnabled: draftsEnabledDraft,
      });
      const next = await botsApi.updateHeldLimits({
        botId: bot.id,
        maxToolCallsPerTurn: maxTools,
        maxDailyRuns: maxRuns,
        requireApprovalForWrites: requireWriteApprovalDraft,
      });
      onDetailChange(next);
      setMode("overview");
      flash("Saved safety & limits");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to save safety settings");
    } finally {
      setSaving(false);
    }
  };

  const handleCreateSkill = async () => {
    const name = skillNameDraft.trim();
    const markdown = skillInstructionsDraft.trim();
    if (!name || !markdown) return;
    setSaving(true);
    try {
      const firstLine = markdown.split(/\r?\n/).find((l) => l.trim().length > 0) ?? "";
      await botsApi.saveSkill({
        botId: bot.id,
        name,
        description: firstLine.slice(0, 120),
        markdown,
        shared: false,
      });
      onDetailChange(await botsApi.get(bot.id));
      setSkillNameDraft("");
      setSkillInstructionsDraft("");
      setMode("skills");
      flash(`Added skill "${name}"`);
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to add skill");
    } finally {
      setSaving(false);
    }
  };

  const handleAttachSharedSkill = async (skill: BotSkillItem) => {
    setSaving(true);
    try {
      await botsApi.saveSkill({
        botId: bot.id,
        name: skill.name,
        description: skill.description,
        markdown: skill.markdown,
        shared: false,
      });
      onDetailChange(await botsApi.get(bot.id));
      setSharedPickerOpen(false);
      flash(`Added "${skill.name}"`);
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to attach skill");
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteSkill = async (skill: BotSkillItem) => {
    setSaving(true);
    try {
      await botsApi.deleteSkill(skill.id, bot.id);
      onDetailChange(await botsApi.get(bot.id));
      setActiveSkillId(null);
      setMode("skills");
      flash(`Removed "${skill.name}"`);
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to delete skill");
    } finally {
      setSaving(false);
    }
  };

  const handleCreateRoutine = async () => {
    const title = routineTitleDraft.trim();
    const prompt = routinePromptDraft.trim();
    if (!title || !prompt) return;
    setSaving(true);
    try {
      const next = await botsApi.upsertSchedule({
        botId: bot.id,
        title,
        cronExpr: routineCronDraft.trim() || "0 8 * * *",
        prompt,
        enabled: true,
      });
      onDetailChange(next);
      setRoutineTitleDraft("");
      setRoutinePromptDraft("");
      setMode("routines");
      flash(`Added routine "${title}"`);
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to create routine");
    } finally {
      setSaving(false);
    }
  };

  const skillsSummaryText =
    skillsCount === 0
      ? "None"
      : skillsCount === 1 && skills[0]
        ? skills[0].name
        : `${skillsCount} skills`;

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="bot-profile-overview-sheet"
          initial={{ opacity: 0, x: 28 }}
          animate={{ opacity: 1, x: 0 }}
          exit={{ opacity: 0, x: 24 }}
          transition={botSprings.sheet}
          data-testid="bots-profile-overview-sheet"
          className="fixed inset-0 z-[131] flex flex-col bg-background"
        >
          {/* Floating Feedback Toast */}
          <AnimatePresence>
            {toast ? (
              <motion.div
                initial={{ opacity: 0, y: -8 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -8 }}
                className="pointer-events-none fixed top-16 left-1/2 z-50 -translate-x-1/2 rounded-full border border-border/80 bg-card/96 px-4 py-2 text-xs font-medium text-foreground shadow-[0_12px_30px_-8px_rgba(0,0,0,0.18)] backdrop-blur-xl"
              >
                {toast}
              </motion.div>
            ) : null}
          </AnimatePresence>

          {mode === "overview" ? (
            /* ── CLEAN PROFILE OVERVIEW ─────────────────────────────────────── */
            <>
              <div className="relative flex items-center justify-between px-4 pt-3.5 pb-2">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={onClose}
                  aria-label="Back to chat"
                  data-testid="bots-overview-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>

                <div className="flex items-center gap-2">
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.92 }}
                    onClick={() => {
                      onClose();
                      onRequestShareTemplate();
                    }}
                    aria-label="Share as template"
                    data-testid="bots-overview-share-btn"
                    className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                  >
                    <Share className="size-[18px]" />
                  </motion.button>

                  <div className="relative">
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.92 }}
                      onClick={() => setMoreOpen((v) => !v)}
                      aria-label="More bot options"
                      data-testid="bots-overview-more-btn"
                      className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                    >
                      <MoreHorizontal className="size-5" />
                    </motion.button>

                    <AnimatePresence>
                      {moreOpen ? (
                        <>
                          <div
                            className="fixed inset-0 z-10"
                            onClick={() => setMoreOpen(false)}
                          />
                          <motion.div
                            initial={{ opacity: 0, scale: 0.94, y: -6 }}
                            animate={{ opacity: 1, scale: 1, y: 0 }}
                            exit={{ opacity: 0, scale: 0.94, y: -6 }}
                            transition={botSprings.snappy}
                            style={{ transformOrigin: "top right" }}
                            data-testid="bots-overview-more-menu"
                            className="absolute top-12 right-0 z-20 w-52 rounded-[22px] border border-border/80 bg-card p-1.5 shadow-2xl"
                          >
                            <button
                              type="button"
                              data-testid="bots-overview-copy-id"
                              onClick={() => {
                                setMoreOpen(false);
                                void navigator.clipboard?.writeText(bot.id);
                                flash("Copied Bot ID");
                              }}
                              className="flex w-full items-center gap-3 rounded-xl px-3.5 py-2.5 text-left text-[15px] font-medium text-foreground hover:bg-surface"
                            >
                              <Copy className="size-[18px] text-foreground-subtle" />
                              <span>Copy ID</span>
                            </button>
                            <button
                              type="button"
                              data-testid="bots-overview-fresh-start"
                              onClick={async () => {
                                setMoreOpen(false);
                                const next = await botsApi.freshStart(bot.id);
                                onDetailChange(next);
                                flash("Started fresh conversation");
                              }}
                              className="flex w-full items-center gap-3 rounded-xl px-3.5 py-2.5 text-left text-[15px] font-medium text-foreground hover:bg-surface"
                            >
                              <RotateCcw className="size-[18px] text-foreground-subtle" />
                              <span>Fresh start</span>
                            </button>
                            <button
                              type="button"
                              data-testid="bots-overview-delete-bot"
                              onClick={() => {
                                setMoreOpen(false);
                                onRequestDelete();
                              }}
                              className="flex w-full items-center gap-3 rounded-xl px-3.5 py-2.5 text-left text-[15px] font-medium text-red-500 hover:bg-red-500/10"
                            >
                              <Trash2 className="size-[18px]" />
                              <span>Delete Bot</span>
                            </button>
                          </motion.div>
                        </>
                      ) : null}
                    </AnimatePresence>
                  </div>
                </div>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pb-10">
                <div className="mx-auto max-w-md space-y-6 pt-3">
                  {/* Hero Mascot + Name + Edit Pill */}
                  <div className="flex flex-col items-center text-center">
                    <BotMascotAvatar
                      botId={bot.id}
                      shape={bot.avatarShape}
                      color={bot.avatarColor}
                      imageUrl={bot.avatarImageUrl}
                      size={88}
                      mood="idle"
                      seed={bot.botKey}
                      interactive
                    />
                    <h2 className="mt-4 text-[22px] font-bold tracking-tight text-foreground">
                      {bot.name}
                    </h2>
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.94 }}
                      onClick={() => setMode("edit")}
                      data-testid="bots-overview-edit-btn"
                      className="mt-3 rounded-full bg-surface px-5 py-1.5 text-[14px] font-semibold text-foreground hover:bg-surface/80"
                    >
                      Edit
                    </motion.button>
                  </div>

                  {/* Card Group 1: Library & Memory (clean — no fake Computer row) */}
                  <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
                    <button
                      type="button"
                      onClick={onOpenLibrary}
                      data-testid="bots-overview-row-library"
                      className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                    >
                      <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                        <FolderOpen className="size-5 text-foreground-subtle" />
                        Library
                      </span>
                      <ChevronRight className="size-4.5 text-foreground-subtle" />
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setMemoryQuery("");
                        setMode("memory");
                      }}
                      data-testid="bots-overview-row-memory"
                      className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                    >
                      <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                        <Brain className="size-5 text-foreground-subtle" />
                        Memory
                      </span>
                      <span className="flex items-center gap-1.5 text-[14.5px] text-foreground-subtle tabular-nums">
                        <span>
                          {memoriesCount > 0
                            ? `${memoriesCount} ${memoriesCount === 1 ? "item" : "items"}`
                            : "None"}
                        </span>
                        <ChevronRight className="size-4.5" />
                      </span>
                    </button>
                  </div>

                  {/* Card Group 2: Bot Configuration */}
                  <div>
                    <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                      Bot configuration
                    </div>
                    <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
                      {/* 1st row: Permissions (Ask before changes / Autonomous mode / Full access) */}
                      <button
                        type="button"
                        onClick={() => setPermissionsPickerOpen((v) => !v)}
                        data-testid="bots-overview-row-permissions"
                        className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                      >
                        <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                          <activePermissionMeta.Icon className="size-5 text-foreground-subtle" />
                          Permissions
                        </span>
                        <span className="flex items-center gap-1.5 text-[14px] text-foreground-subtle">
                          <span data-testid="bots-overview-permission-label">
                            {activePermissionMeta.shortLabel}
                          </span>
                          <ChevronRight
                            className={`size-4.5 transition-transform ${
                              permissionsPickerOpen ? "rotate-90" : ""
                            }`}
                          />
                        </span>
                      </button>

                      <AnimatePresence initial={false}>
                        {permissionsPickerOpen ? (
                          <motion.div
                            key="profile-permissions-picker"
                            initial={{ opacity: 0, height: 0 }}
                            animate={{ opacity: 1, height: "auto" }}
                            exit={{ opacity: 0, height: 0 }}
                            transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
                            data-testid="bots-profile-permissions-picker"
                            className="overflow-hidden bg-background/55 px-3 py-2.5 space-y-1.5"
                          >
                            {permissionModes.map((opt) => {
                              const OptIcon = opt.Icon;
                              const selected = normalizedApprovalMode === opt.value;
                              return (
                                <button
                                  key={opt.value}
                                  type="button"
                                  disabled={saving}
                                  data-testid={`bots-perm-mode-${opt.value}`}
                                  data-selected={selected ? "true" : "false"}
                                  onClick={() => void handleQuickSelectPermissionMode(opt.value)}
                                  className={`flex w-full items-start justify-between gap-3 rounded-2xl px-3.5 py-3 text-left transition-all active:scale-[0.99] ${
                                    selected
                                      ? "bg-card shadow-xs ring-1 ring-violet-500/35"
                                      : "hover:bg-card/70"
                                  }`}
                                >
                                  <div className="flex items-start gap-3 min-w-0">
                                    <OptIcon
                                      className={`mt-0.5 size-5 shrink-0 ${
                                        selected ? "text-violet-600 dark:text-violet-400" : "text-foreground-subtle"
                                      }`}
                                    />
                                    <div className="min-w-0">
                                      <div className="text-[14.5px] font-semibold text-foreground leading-snug">
                                        {opt.label}
                                      </div>
                                      <div className="text-[12.5px] text-foreground-subtle leading-snug">
                                        {opt.description}
                                      </div>
                                    </div>
                                  </div>
                                  {selected ? (
                                    <Check className="mt-0.5 size-4.5 shrink-0 text-violet-600 dark:text-violet-400" />
                                  ) : null}
                                </button>
                              );
                            })}
                          </motion.div>
                        ) : null}
                      </AnimatePresence>

                      {/* Opens 82-app Connectors sheet DIRECTLY in 1 tap */}
                      <button
                        type="button"
                        onClick={() => {
                          if (onOpenConnectors) {
                            onClose();
                            onOpenConnectors();
                          } else {
                            onOpenAdvancedTab("apps");
                          }
                        }}
                        data-testid="bots-overview-row-apps"
                        className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                      >
                        <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                          <Plug2 className="size-5 text-foreground-subtle" />
                          App Connectors
                        </span>
                        <span className="flex items-center gap-1.5 text-[14.5px] text-foreground-subtle tabular-nums">
                          {connectedAppsCount > 0 ? (
                            <span>{connectedAppsCount} connected</span>
                          ) : null}
                          <ChevronRight className="size-4.5" />
                        </span>
                      </button>

                      <button
                        type="button"
                        onClick={() => setMode("routines")}
                        data-testid="bots-overview-row-routines"
                        className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                      >
                        <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                          <Clock className="size-5 text-foreground-subtle" />
                          Routines
                        </span>
                        <span className="flex items-center gap-1.5 text-[14.5px] text-foreground-subtle tabular-nums">
                          <span>
                            {activeSchedulesCount > 0
                              ? `${activeSchedulesCount} active`
                              : "None"}
                          </span>
                          <ChevronRight className="size-4.5" />
                        </span>
                      </button>

                      <button
                        type="button"
                        onClick={() => setMode("skills")}
                        data-testid="bots-overview-row-skills"
                        className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                      >
                        <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                          <BookOpen className="size-5 text-foreground-subtle" />
                          Skills
                        </span>
                        <span className="flex max-w-[52%] items-center gap-1.5 text-[14.5px] text-foreground-subtle">
                          <span className="truncate">{skillsSummaryText}</span>
                          <ChevronRight className="size-4.5 shrink-0" />
                        </span>
                      </button>

                      <button
                        type="button"
                        onClick={() => setMode("instructions")}
                        data-testid="bots-overview-row-instructions"
                        className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                      >
                        <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                          <SoulPersonaIcon className="size-5 text-foreground-subtle" />
                          Instructions &amp; Model
                        </span>
                        <ChevronRight className="size-4.5 text-foreground-subtle" />
                      </button>

                      <button
                        type="button"
                        onClick={() => setMode("safety")}
                        data-testid="bots-overview-row-safety"
                        className="flex w-full items-center justify-between px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/40"
                      >
                        <span className="flex items-center gap-3 text-[15.5px] font-medium text-foreground">
                          <Shield className="size-5 text-foreground-subtle" />
                          Safety &amp; Limits
                        </span>
                        <ChevronRight className="size-4.5 text-foreground-subtle" />
                      </button>
                    </div>
                  </div>

                  {/* Card Group 3: Notifications Toggle */}
                  <div>
                    <div className="flex items-center justify-between rounded-[22px] border border-border/65 bg-card px-4 py-3.5">
                      <span className="text-[15.5px] font-medium text-foreground">
                        Notifications
                      </span>
                      <BotAccentSwitch
                        checked={notificationsEnabled}
                        accentColor={bot.avatarColor}
                        ariaLabel="Toggle bot notifications"
                        testId="bots-overview-notifications-toggle"
                        onToggle={() => void handleToggleNotifications()}
                      />
                    </div>
                    <p className="mt-2 px-3 text-[12.5px] leading-relaxed text-foreground-subtle">
                      Receive notifications when this Bot finishes or is waiting for you.
                    </p>
                  </div>
                </div>
              </div>
            </>
          ) : mode === "instructions" ? (
            /* ── CLEAN INSTRUCTIONS & MODEL SUB-SCREEN ──────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("overview")}
                  aria-label="Back to profile"
                  data-testid="bots-instructions-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <h2 className="text-[17px] font-semibold text-foreground">
                  Instructions &amp; Model
                </h2>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.94 }}
                  disabled={saving}
                  onClick={() => void handleSaveInstructions()}
                  data-testid="bots-instructions-save"
                  className="rounded-full bg-violet-600 px-5 py-2 text-[14.5px] font-semibold text-white shadow-xs disabled:opacity-40"
                >
                  {saving ? "..." : "Save"}
                </motion.button>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pt-3 pb-10">
                <div className="mx-auto max-w-md space-y-6">
                  {/* Model & Dynamic Effort Card */}
                  <div>
                    <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                      Model &amp; Effort
                    </div>
                    <BotModelAndEffortFields
                      catalog={modelsCatalog}
                      modelValue={modelDraft}
                      effortValue={effortDraft}
                      onModelChange={setModelDraft}
                      onEffortChange={setEffortDraft}
                      modelTestId="bots-instructions-model-select"
                      effortTestId="bots-instructions-effort-slider"
                      variant="card"
                    />
                  </div>

                  {/* Personality & Instructions Card */}
                  <div>
                    <div className="mb-2 flex items-center justify-between px-3 text-[13px] font-medium text-foreground-subtle">
                      <span>Instructions</span>
                      <span className="tabular-nums">{soulDraft.length} / 4000</span>
                    </div>
                    <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
                      <textarea
                        value={soulDraft}
                        onChange={(e) => setSoulDraft(e.target.value)}
                        rows={6}
                        maxLength={4000}
                        data-testid="bots-instructions-soul-input"
                        placeholder={`Describe ${bot.name}'s role, tone, and how it should respond...`}
                        className="w-full resize-none bg-transparent px-4 py-3.5 text-[15px] leading-relaxed text-foreground placeholder:text-foreground-subtle/60 outline-none"
                      />
                      <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                        <div className="min-w-0">
                          <div className="text-[15px] font-medium text-foreground">
                            Custom reply style
                          </div>
                          <div className="text-[12.5px] text-foreground-subtle">
                            Use this Bot&apos;s personality over the default style
                          </div>
                        </div>
                        <BotAccentSwitch
                          checked={useSoulStyleDraft}
                          accentColor={bot.avatarColor}
                          ariaLabel="Use custom reply style"
                          onToggle={() => setUseSoulStyleDraft((v) => !v)}
                        />
                      </div>
                    </div>
                  </div>

                  {/* Guardrails Card */}
                  <div>
                    <div className="mb-2 flex items-center justify-between px-3 text-[13px] font-medium text-foreground-subtle">
                      <span>Guardrails</span>
                      <span className="tabular-nums">{rulesDraft.length} / 4000</span>
                    </div>
                    <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card">
                      <textarea
                        value={rulesDraft}
                        onChange={(e) => setRulesDraft(e.target.value)}
                        rows={4}
                        maxLength={4000}
                        data-testid="bots-instructions-rules-input"
                        placeholder="e.g., Always ask before sending external messages or making changes."
                        className="w-full resize-none bg-transparent px-4 py-3.5 text-[15px] leading-relaxed text-foreground placeholder:text-foreground-subtle/60 outline-none"
                      />
                    </div>
                  </div>
                </div>
              </div>
            </>
          ) : mode === "memory" ? (
            /* ── CLEAN MEMORY SUB-SCREEN ────────────────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("overview")}
                  aria-label="Back to profile"
                  data-testid="bots-memory-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <h2 className="text-[17px] font-semibold text-foreground">Memory</h2>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => {
                    setMemTopicDraft("");
                    setMemContentDraft("");
                    setMode("new_memory");
                  }}
                  aria-label="Add memory"
                  data-testid="bots-memory-add-btn"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <Plus className="size-5" />
                </motion.button>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pt-2 pb-10">
                <div className="mx-auto max-w-md space-y-4">
                  {/* Search input */}
                  <div className="flex items-center gap-2.5 rounded-full border border-border/70 bg-card px-4 py-2.5">
                    <Search className="size-4 text-foreground-subtle" />
                    <input
                      type="text"
                      value={memoryQuery}
                      onChange={(e) => setMemoryQuery(e.target.value)}
                      placeholder="Search memories..."
                      className="min-w-0 flex-1 bg-transparent text-[15px] text-foreground placeholder:text-foreground-subtle/70 outline-none"
                    />
                  </div>

                  {/* Shared memory toggle */}
                  <div className="flex items-center justify-between rounded-[22px] border border-border/65 bg-card px-4 py-3.5">
                    <div>
                      <div className="text-[15px] font-medium text-foreground">
                        Shared memory
                      </div>
                      <div className="text-[12.5px] text-foreground-subtle">
                        Allow {bot.name} to read your cross-Bot facts
                      </div>
                    </div>
                    <BotAccentSwitch
                      checked={bot.readSharedMemory !== false}
                      accentColor={bot.avatarColor}
                      ariaLabel="Toggle shared memory"
                      onToggle={async () => {
                        const next = await botsApi.updateSurpassSettings({
                          botId: bot.id,
                          readSharedMemory: bot.readSharedMemory === false,
                        });
                        onDetailChange(next);
                      }}
                    />
                  </div>

                  {filteredMemories.length === 0 ? (
                    <div className="flex flex-col items-center rounded-[24px] border border-border/65 bg-card px-6 py-12 text-center">
                      <div className="flex size-14 items-center justify-center rounded-2xl bg-surface text-foreground-subtle">
                        <Brain className="size-6" />
                      </div>
                      <h3 className="mt-4 text-[16px] font-semibold text-foreground">
                        {memoryQuery ? "No matching memories" : "No memories yet"}
                      </h3>
                      <p className="mt-1.5 text-[13.5px] text-foreground-subtle">
                        {bot.name} remembers preferences, project context, and facts you save here.
                      </p>
                      {!memoryQuery ? (
                        <button
                          type="button"
                          onClick={() => setMode("new_memory")}
                          className="mt-5 rounded-full bg-violet-600 px-5 py-2.5 text-[14px] font-semibold text-white shadow-xs"
                        >
                          Add Memory
                        </button>
                      ) : null}
                    </div>
                  ) : (
                    <div className="space-y-2.5">
                      {filteredMemories.map((mem) => (
                        <div
                          key={mem.id}
                          className="rounded-[20px] border border-border/65 bg-card px-4 py-3.5 space-y-1.5"
                        >
                          <div className="flex items-center justify-between gap-2">
                            <span className="rounded-full bg-surface px-2.5 py-0.5 text-[11.5px] font-semibold text-foreground-subtle">
                              {mem.topic || "Note"}
                            </span>
                            <div className="flex items-center gap-1">
                              <button
                                type="button"
                                aria-label={mem.pinned ? "Unpin memory" : "Pin memory"}
                                onClick={async () => {
                                  const next = await botsApi.togglePinMemory(
                                    bot.id,
                                    mem.id,
                                    !mem.pinned,
                                  );
                                  onDetailChange(next);
                                }}
                                className={`flex size-8 items-center justify-center rounded-full ${
                                  mem.pinned
                                    ? "text-amber-500 bg-amber-500/10"
                                    : "text-foreground-subtle hover:bg-surface"
                                }`}
                              >
                                <Pin className="size-3.5" />
                              </button>
                              <button
                                type="button"
                                aria-label="Delete memory"
                                onClick={async () => {
                                  const next = await botsApi.deleteMemory(bot.id, mem.id);
                                  onDetailChange(next);
                                }}
                                className="flex size-8 items-center justify-center rounded-full text-foreground-subtle hover:bg-red-500/10 hover:text-red-500"
                              >
                                <Trash2 className="size-3.5" />
                              </button>
                            </div>
                          </div>
                          <p className="text-[14.5px] leading-relaxed text-foreground">
                            {mem.content}
                          </p>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </>
          ) : mode === "new_memory" ? (
            /* ── NEW MEMORY SUB-SCREEN ──────────────────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("memory")}
                  aria-label="Back to memory"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <div className="size-10" />
              </div>

              <div className="flex-1 overflow-y-auto px-5 pb-6">
                <div className="mx-auto max-w-md space-y-5 pt-2">
                  <div className="flex flex-col items-center text-center">
                    <div className="flex size-16 items-center justify-center rounded-[20px] bg-surface text-foreground">
                      <Brain className="size-7" strokeWidth={1.9} />
                    </div>
                    <h2 className="mt-4 text-[22px] font-bold tracking-tight text-foreground">
                      New Memory
                    </h2>
                    <p className="mt-1.5 max-w-[290px] text-[14px] text-foreground-subtle">
                      Save a fact or preference for {bot.name} to remember
                    </p>
                  </div>

                  <div>
                    <div className="mb-2 px-1 text-[13px] font-medium text-foreground-subtle">
                      Topic
                    </div>
                    <input
                      type="text"
                      value={memTopicDraft}
                      onChange={(e) => setMemTopicDraft(e.target.value)}
                      placeholder="e.g., Preferences, Project"
                      className="w-full rounded-[18px] border border-border/65 bg-card px-4 py-3.5 text-[16px] text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>

                  <div>
                    <div className="mb-2 px-1 text-[13px] font-medium text-foreground-subtle">
                      Detail
                    </div>
                    <textarea
                      value={memContentDraft}
                      onChange={(e) => setMemContentDraft(e.target.value)}
                      rows={6}
                      placeholder={`What should ${bot.name} remember?`}
                      className="w-full resize-none rounded-[18px] border border-border/65 bg-card px-4 py-3.5 text-[15.5px] leading-relaxed text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>
                </div>
              </div>

              <div className="px-5 pt-2 pb-6">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.98 }}
                  disabled={saving || !memContentDraft.trim()}
                  onClick={() => void handleCreateMemory()}
                  className="w-full rounded-full bg-violet-600 py-3.5 text-[15.5px] font-semibold text-white shadow-xs disabled:bg-surface disabled:text-foreground-subtle"
                >
                  {saving ? "Saving..." : "Add Memory"}
                </motion.button>
              </div>
            </>
          ) : mode === "safety" ? (
            /* ── CLEAN SAFETY & LIMITS SUB-SCREEN ───────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("overview")}
                  aria-label="Back to profile"
                  data-testid="bots-safety-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <h2 className="text-[17px] font-semibold text-foreground">
                  Safety &amp; Limits
                </h2>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.94 }}
                  disabled={saving}
                  onClick={() => void handleSaveSafety()}
                  data-testid="bots-safety-save"
                  className="rounded-full bg-violet-600 px-5 py-2 text-[14.5px] font-semibold text-white shadow-xs disabled:opacity-40"
                >
                  {saving ? "..." : "Save"}
                </motion.button>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pt-3 pb-10">
                <div className="mx-auto max-w-md space-y-6">
                  {/* Permissions Group — 3 crisp modes matching Code Mode & KiroCrew */}
                  <div>
                    <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                      Permissions
                    </div>
                    <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
                      <div className="p-2.5 space-y-1.5">
                        {permissionModes.map((opt) => {
                          const OptIcon = opt.Icon;
                          const selected = normalizedApprovalMode === opt.value;
                          return (
                            <button
                              key={opt.value}
                              type="button"
                              data-testid={`bots-safety-perm-${opt.value}`}
                              onClick={() => {
                                setApprovalModeDraft(opt.value);
                                setRequireWriteApprovalDraft(opt.value === "normal");
                                setDraftsEnabledDraft(opt.value !== "run_everything");
                              }}
                              className={`flex w-full items-start justify-between gap-3 rounded-2xl px-3.5 py-3 text-left transition-all ${
                                selected
                                  ? "bg-violet-600/10 ring-1 ring-violet-500/35 dark:bg-violet-500/18"
                                  : "hover:bg-surface/65"
                              }`}
                            >
                              <div className="flex items-start gap-3 min-w-0">
                                <OptIcon
                                  className={`mt-0.5 size-5 shrink-0 ${
                                    selected
                                      ? "text-violet-600 dark:text-violet-400"
                                      : "text-foreground-subtle"
                                  }`}
                                />
                                <div className="min-w-0">
                                  <div className="text-[14.5px] font-semibold text-foreground leading-snug">
                                    {opt.label}
                                  </div>
                                  <div className="text-[12.5px] text-foreground-subtle leading-snug">
                                    {opt.description}
                                  </div>
                                </div>
                              </div>
                              {selected ? (
                                <Check className="mt-0.5 size-4.5 shrink-0 text-violet-600 dark:text-violet-400" />
                              ) : null}
                            </button>
                          );
                        })}
                      </div>

                      <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                        <div className="min-w-0">
                          <div className="text-[15.5px] font-medium text-foreground">
                            Confirm writes
                          </div>
                          <div className="text-[12.5px] text-foreground-subtle">
                            Ask before modifying files or sending externally
                          </div>
                        </div>
                        <BotAccentSwitch
                          checked={requireWriteApprovalDraft}
                          accentColor={bot.avatarColor}
                          ariaLabel="Confirm writes"
                          onToggle={() => setRequireWriteApprovalDraft((v) => !v)}
                        />
                      </div>

                      <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                        <div className="min-w-0">
                          <div className="text-[15.5px] font-medium text-foreground">
                            Draft messages first
                          </div>
                          <div className="text-[12.5px] text-foreground-subtle">
                            Show editable preview cards before sending emails or chats
                          </div>
                        </div>
                        <BotAccentSwitch
                          checked={draftsEnabledDraft}
                          accentColor={bot.avatarColor}
                          ariaLabel="Draft messages first"
                          onToggle={() => setDraftsEnabledDraft((v) => !v)}
                        />
                      </div>
                    </div>
                  </div>

                  {/* Daily Limits Group */}
                  <div>
                    <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                      Daily limits
                    </div>
                    <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
                      <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                        <span className="text-[15.5px] font-medium text-foreground">
                          Max tool calls per turn
                        </span>
                        <input
                          type="number"
                          min={1}
                          max={20}
                          value={maxToolCallsDraft}
                          onChange={(e) => setMaxToolCallsDraft(e.target.value)}
                          className="w-20 rounded-full border border-border/75 bg-surface/70 px-3 py-1.5 text-center text-[15px] font-semibold text-foreground tabular-nums outline-none focus:border-foreground/40"
                        />
                      </div>
                      <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                        <span className="text-[15.5px] font-medium text-foreground">
                          Max runs per day
                        </span>
                        <input
                          type="number"
                          min={1}
                          max={1000}
                          value={maxDailyRunsDraft}
                          onChange={(e) => setMaxDailyRunsDraft(e.target.value)}
                          className="w-20 rounded-full border border-border/75 bg-surface/70 px-3 py-1.5 text-center text-[15px] font-semibold text-foreground tabular-nums outline-none focus:border-foreground/40"
                        />
                      </div>
                    </div>
                    <p className="mt-2 px-3 text-[12.5px] leading-relaxed text-foreground-subtle">
                      Hard OTP protection is always active — verification codes and secrets are never shared.
                    </p>
                  </div>
                </div>
              </div>
            </>
          ) : mode === "routines" ? (
            /* ── CLEAN ROUTINES SUB-SCREEN ──────────────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("overview")}
                  aria-label="Back to profile"
                  data-testid="bots-routines-sub-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <h2 className="text-[17px] font-semibold text-foreground">Routines</h2>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => {
                    setRoutineTitleDraft("");
                    setRoutineCronDraft("*/10 * * * *");
                    setRoutinePromptDraft("");
                    setMode("new_routine");
                  }}
                  aria-label="New routine"
                  data-testid="bots-routines-sub-add"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <Plus className="size-5" />
                </motion.button>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pt-3 pb-10">
                <div className="mx-auto max-w-md space-y-3">
                  {schedules.length === 0 ? (
                    <div className="flex flex-col items-center rounded-[24px] border border-border/65 bg-card px-6 py-12 text-center">
                      <div className="flex size-14 items-center justify-center rounded-2xl bg-surface text-foreground-subtle">
                        <Clock className="size-6" />
                      </div>
                      <h3 className="mt-4 text-[16px] font-semibold text-foreground">
                        No routines yet
                      </h3>
                      <p className="mt-1.5 text-[13.5px] text-foreground-subtle">
                        Schedule {bot.name} to run checks, summaries, or automations automatically.
                      </p>
                      <button
                        type="button"
                        onClick={() => setMode("new_routine")}
                        className="mt-5 rounded-full bg-violet-600 px-5 py-2.5 text-[14px] font-semibold text-white shadow-xs"
                      >
                        Add Routine
                      </button>
                    </div>
                  ) : (
                    schedules.map((sched) => (
                      <div
                        key={sched.id}
                        data-testid={`bots-routine-card-${sched.id}`}
                        className="flex items-center justify-between gap-3 rounded-[22px] border border-border/65 bg-card px-4 py-4 shadow-2xs"
                      >
                        <div className="flex min-w-0 items-center gap-3.5">
                          <Clock className="size-5 shrink-0 text-foreground-subtle" />
                          <div className="min-w-0">
                            <div className="truncate text-[16px] font-medium text-foreground">
                              {sched.title}
                            </div>
                            <div className="mt-0.5 truncate text-[13px] text-foreground-subtle">
                              {formatCronLabel(sched.cronExpr, sched.cronDescriptionVi)}
                            </div>
                          </div>
                        </div>
                        <BotAccentSwitch
                          checked={sched.enabled}
                          accentColor={bot.avatarColor}
                          ariaLabel={`Toggle ${sched.title}`}
                          onToggle={async () => {
                            try {
                              const next = await botsApi.toggleSchedule(
                                bot.id,
                                sched.id,
                                !sched.enabled,
                              );
                              onDetailChange(next);
                            } catch (e) {
                              flash(e instanceof Error ? e.message : "Failed to toggle routine");
                            }
                          }}
                        />
                      </div>
                    ))
                  )}
                </div>
              </div>
            </>
          ) : mode === "new_routine" ? (
            /* ── NEW ROUTINE SUB-SCREEN ─────────────────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("routines")}
                  aria-label="Back to routines"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <div className="size-10" />
              </div>

              <div className="flex-1 overflow-y-auto px-5 pb-6">
                <div className="mx-auto max-w-md space-y-5 pt-2">
                  <div className="flex flex-col items-center text-center">
                    <div className="flex size-16 items-center justify-center rounded-[20px] bg-surface text-foreground">
                      <Clock className="size-7" strokeWidth={1.9} />
                    </div>
                    <h2 className="mt-4 text-[22px] font-bold tracking-tight text-foreground">
                      New Routine
                    </h2>
                    <p className="mt-1.5 text-[14px] text-foreground-subtle">
                      Routines run {bot.name} automatically on your schedule
                    </p>
                  </div>

                  <div>
                    <div className="mb-2 px-1 text-[13px] font-medium text-foreground-subtle">
                      Name
                    </div>
                    <input
                      type="text"
                      value={routineTitleDraft}
                      onChange={(e) => setRoutineTitleDraft(e.target.value)}
                      placeholder="e.g., Morning briefing"
                      data-testid="bots-new-routine-title"
                      className="w-full rounded-[18px] border border-border/65 bg-card px-4 py-3.5 text-[15.5px] text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>

                  <div>
                    <div className="mb-2 px-1 text-[13px] font-medium text-foreground-subtle">
                      Schedule
                    </div>
                    <div className="flex flex-wrap gap-1.5 mb-2">
                      {ROUTINE_SCHEDULE_PRESETS.map((p) => (
                        <button
                          key={p.cron}
                          type="button"
                          onClick={() => setRoutineCronDraft(p.cron)}
                          className={`rounded-full px-3 py-1.5 text-xs font-medium transition-colors ${
                            routineCronDraft === p.cron
                              ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                              : "border border-border/75 bg-card text-foreground-subtle"
                          }`}
                        >
                          {p.label}
                        </button>
                      ))}
                    </div>
                    <input
                      type="text"
                      value={routineCronDraft}
                      onChange={(e) => setRoutineCronDraft(e.target.value)}
                      placeholder="Cron expression (e.g. 0 8 * * *)"
                      className="w-full rounded-[18px] border border-border/65 bg-card px-4 py-3 font-mono text-[13.5px] text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>

                  <div>
                    <div className="mb-2 px-1 text-[13px] font-medium text-foreground-subtle">
                      Instructions
                    </div>
                    <textarea
                      value={routinePromptDraft}
                      onChange={(e) => setRoutinePromptDraft(e.target.value)}
                      rows={5}
                      placeholder={`What should ${bot.name} do each time this routine runs?`}
                      data-testid="bots-new-routine-prompt"
                      className="w-full resize-none rounded-[18px] border border-border/65 bg-card px-4 py-3.5 text-[15px] leading-relaxed text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>
                </div>
              </div>

              <div className="px-5 pt-2 pb-6">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.98 }}
                  disabled={saving || !routineTitleDraft.trim() || !routinePromptDraft.trim()}
                  onClick={() => void handleCreateRoutine()}
                  data-testid="bots-new-routine-submit"
                  className="w-full rounded-full bg-violet-600 py-3.5 text-[15.5px] font-semibold text-white shadow-xs disabled:bg-surface disabled:text-foreground-subtle"
                >
                  {saving ? "Adding..." : "Add Routine"}
                </motion.button>
              </div>
            </>
          ) : mode === "skills" ? (
            /* ── CLEAN SKILLS SUB-SCREEN ────────────────────────────────────── */
            <>
              <div className="relative flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => {
                    setSkillAddMenuOpen(false);
                    setSharedPickerOpen(false);
                    setMode("overview");
                  }}
                  aria-label="Back to profile"
                  data-testid="bots-skills-sub-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>

                <h2 className="text-[17px] font-semibold text-foreground">Skills</h2>

                <div className="relative">
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.92 }}
                    onClick={() => setSkillAddMenuOpen((v) => !v)}
                    aria-label="Add skill"
                    data-testid="bots-skills-sub-add-btn"
                    className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                  >
                    <Plus className="size-5" />
                  </motion.button>

                  <AnimatePresence>
                    {skillAddMenuOpen ? (
                      <>
                        <div
                          className="fixed inset-0 z-10"
                          onClick={() => setSkillAddMenuOpen(false)}
                        />
                        <motion.div
                          initial={{ opacity: 0, scale: 0.94, y: -6 }}
                          animate={{ opacity: 1, scale: 1, y: 0 }}
                          exit={{ opacity: 0, scale: 0.94, y: -6 }}
                          transition={botSprings.snappy}
                          style={{ transformOrigin: "top right" }}
                          data-testid="bots-skills-add-popover"
                          className="absolute top-12 right-0 z-20 w-[290px] rounded-[24px] border border-border/80 bg-card p-2 shadow-2xl"
                        >
                          <button
                            type="button"
                            data-testid="bots-skills-write-new-btn"
                            onClick={() => {
                              setSkillAddMenuOpen(false);
                              setSkillNameDraft("");
                              setSkillInstructionsDraft("");
                              setMode("new_skill");
                            }}
                            className="flex w-full items-center gap-3.5 rounded-2xl px-3.5 py-3 text-left text-[15.5px] font-medium text-foreground hover:bg-surface"
                          >
                            <Pencil className="size-[19px] shrink-0 text-foreground-subtle" />
                            <span>Write a new skill</span>
                          </button>
                          <button
                            type="button"
                            disabled={attachableSharedSkills.length === 0}
                            onClick={() => {
                              setSkillAddMenuOpen(false);
                              setSharedPickerOpen(true);
                            }}
                            className="flex w-full items-start gap-3.5 rounded-2xl px-3.5 py-3 text-left hover:bg-surface disabled:opacity-45"
                          >
                            <BookOpen className="mt-0.5 size-[19px] shrink-0 text-foreground-subtle" />
                            <div>
                              <div className="text-[15.5px] font-medium text-foreground">
                                Add from your skills
                              </div>
                              <div className="mt-0.5 text-[12px] text-foreground-subtle">
                                {attachableSharedSkills.length > 0
                                  ? `${attachableSharedSkills.length} reusable skills available`
                                  : "All your skills are already on this Bot"}
                              </div>
                            </div>
                          </button>
                        </motion.div>
                      </>
                    ) : null}
                  </AnimatePresence>
                </div>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pt-3 pb-10">
                <div className="mx-auto max-w-md space-y-3">
                  {sharedPickerOpen && attachableSharedSkills.length > 0 ? (
                    <div className="rounded-[22px] border border-border/75 bg-card p-3 space-y-2">
                      <div className="flex items-center justify-between px-1">
                        <span className="text-xs font-semibold text-foreground-subtle uppercase">
                          Your reusable skills
                        </span>
                        <button
                          type="button"
                          onClick={() => setSharedPickerOpen(false)}
                          className="text-xs font-medium text-foreground-subtle"
                        >
                          Done
                        </button>
                      </div>
                      {attachableSharedSkills.map((sk) => (
                        <button
                          key={sk.id}
                          type="button"
                          disabled={saving}
                          onClick={() => void handleAttachSharedSkill(sk)}
                          className="flex w-full items-center justify-between rounded-2xl bg-surface/65 px-3.5 py-3 text-left hover:bg-surface"
                        >
                          <div className="min-w-0 pr-2">
                            <div className="truncate text-[14.5px] font-semibold text-foreground">
                              {sk.name}
                            </div>
                            <div className="truncate text-[12px] text-foreground-subtle">
                              {sk.description || sk.markdown.slice(0, 80)}
                            </div>
                          </div>
                          <Plus className="size-4 shrink-0 text-foreground" />
                        </button>
                      ))}
                    </div>
                  ) : null}

                  {skills.length === 0 ? (
                    <div className="flex flex-col items-center rounded-[24px] border border-border/65 bg-card px-6 py-12 text-center">
                      <div className="flex size-14 items-center justify-center rounded-2xl bg-surface text-foreground-subtle">
                        <BookOpen className="size-6" />
                      </div>
                      <h3 className="mt-4 text-[16px] font-semibold text-foreground">
                        No skills yet
                      </h3>
                      <p className="mt-1.5 text-[13.5px] text-foreground-subtle">
                        Skills teach {bot.name} how to handle tasks you repeat.
                      </p>
                      <button
                        type="button"
                        onClick={() => {
                          setSkillNameDraft("");
                          setSkillInstructionsDraft("");
                          setMode("new_skill");
                        }}
                        className="mt-5 rounded-full bg-violet-600 px-5 py-2.5 text-[14px] font-semibold text-white shadow-xs"
                      >
                        Write a new skill
                      </button>
                    </div>
                  ) : (
                    skills.map((sk) => (
                      <button
                        key={sk.id}
                        type="button"
                        data-testid={`bots-skill-card-${sk.id}`}
                        onClick={() => {
                          setActiveSkillId(sk.id);
                          setMode("skill_detail");
                        }}
                        className="flex w-full items-center justify-between gap-3 rounded-[22px] border border-border/65 bg-card px-4 py-4 text-left shadow-2xs transition-colors active:bg-surface hover:bg-surface/40"
                      >
                        <div className="flex min-w-0 items-center gap-3.5">
                          <BookOpen className="size-5 shrink-0 text-foreground-subtle" />
                          <div className="min-w-0">
                            <div className="truncate text-[16px] font-medium text-foreground">
                              {sk.name || sk.slug}
                            </div>
                            <div className="mt-0.5 truncate text-[13px] text-foreground-subtle">
                              {sk.description || sk.markdown.slice(0, 90)}
                            </div>
                          </div>
                        </div>
                        <ChevronRight className="size-4.5 shrink-0 text-foreground-subtle" />
                      </button>
                    ))
                  )}
                </div>
              </div>
            </>
          ) : mode === "new_skill" ? (
            /* ── NEW SKILL SUB-SCREEN ───────────────────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("skills")}
                  aria-label="Back to skills"
                  data-testid="bots-new-skill-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <div className="size-10" />
              </div>

              <div className="flex-1 overflow-y-auto px-5 pb-6">
                <div className="mx-auto max-w-md space-y-5 pt-2">
                  <div className="flex flex-col items-center text-center">
                    <div className="flex size-16 items-center justify-center rounded-[20px] bg-surface text-foreground">
                      <BookOpen className="size-7" strokeWidth={1.9} />
                    </div>
                    <h2 className="mt-4 text-[22px] font-bold tracking-tight text-foreground">
                      New Skill
                    </h2>
                    <p className="mt-1.5 max-w-[290px] text-[14px] leading-relaxed text-foreground-subtle">
                      Skills teach this Bot how to handle tasks you repeat
                    </p>
                  </div>

                  <div>
                    <div className="mb-2 px-1 text-[13px] font-medium text-foreground-subtle">
                      Name
                    </div>
                    <input
                      type="text"
                      value={skillNameDraft}
                      onChange={(e) => setSkillNameDraft(e.target.value)}
                      placeholder="Skill name"
                      data-testid="bots-new-skill-name"
                      className="w-full rounded-[18px] border border-border/65 bg-card px-4 py-3.5 text-[16px] text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>

                  <div>
                    <div className="mb-2 px-1 text-[13px] font-medium text-foreground-subtle">
                      Instructions
                    </div>
                    <textarea
                      value={skillInstructionsDraft}
                      onChange={(e) => setSkillInstructionsDraft(e.target.value)}
                      rows={8}
                      placeholder={`How ${bot.name} should do this, step by step`}
                      data-testid="bots-new-skill-instructions"
                      className="w-full resize-none rounded-[18px] border border-border/65 bg-card px-4 py-3.5 text-[15.5px] leading-relaxed text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>
                </div>
              </div>

              <div className="px-5 pt-2 pb-6">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.98 }}
                  disabled={saving || !skillNameDraft.trim() || !skillInstructionsDraft.trim()}
                  onClick={() => void handleCreateSkill()}
                  data-testid="bots-new-skill-submit"
                  className="w-full rounded-full bg-violet-600 py-3.5 text-[15.5px] font-semibold text-white shadow-xs disabled:bg-surface disabled:text-foreground-subtle"
                >
                  {saving ? "Adding..." : "Add Skill"}
                </motion.button>
              </div>
            </>
          ) : mode === "skill_detail" && activeSkill ? (
            /* ── SKILL DETAIL SUB-SCREEN ────────────────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("skills")}
                  aria-label="Back to skills"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <h2 className="truncate px-3 text-[17px] font-semibold text-foreground">
                  {activeSkill.name || activeSkill.slug}
                </h2>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  disabled={saving}
                  onClick={() => void handleDeleteSkill(activeSkill)}
                  aria-label="Delete skill"
                  className="flex size-10 items-center justify-center rounded-full border border-red-500/30 bg-red-500/10 text-red-500"
                >
                  <Trash2 className="size-4" />
                </motion.button>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pt-3 pb-8">
                <div className="mx-auto max-w-md rounded-[22px] border border-border/65 bg-card p-5 space-y-3">
                  {activeSkill.description ? (
                    <p className="text-[13.5px] font-medium text-foreground-subtle">
                      {activeSkill.description}
                    </p>
                  ) : null}
                  <div className="whitespace-pre-wrap text-[14.5px] leading-relaxed text-foreground">
                    {activeSkill.markdown}
                  </div>
                </div>
              </div>

              <div className="px-5 pt-2 pb-6">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.98 }}
                  onClick={() => {
                    void navigator.clipboard?.writeText(activeSkill.markdown);
                    flash("Copied skill instructions");
                  }}
                  className="w-full rounded-full bg-violet-600 py-3.5 text-[15.5px] font-semibold text-white shadow-xs"
                >
                  Copy Skill
                </motion.button>
              </div>
            </>
          ) : mode === "avatar" ? (
            /* ── FULL-WIDTH FRAMELESS AVATAR CUSTOMIZER ─────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => {
                    setAvatarShapeDraft(bot.avatarShape);
                    setAvatarColorDraft(bot.avatarColor);
                    setAvatarImageDraft(bot.avatarImageUrl ?? "");
                    setMode("edit");
                  }}
                  aria-label="Back to Edit Bot"
                  data-testid="bots-avatar-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>

                <h2 className="text-[17px] font-semibold text-foreground">Avatar</h2>

                <motion.button
                  type="button"
                  whileTap={{ scale: 0.94 }}
                  disabled={saving}
                  onClick={() => void handleSaveAvatar()}
                  data-testid="bots-avatar-done-btn"
                  className="rounded-full bg-violet-600 px-5 py-2 text-[14.5px] font-semibold text-white shadow-xs disabled:opacity-40"
                >
                  {saving ? "..." : "Done"}
                </motion.button>
              </div>

              <div
                className="flex-1 overflow-y-auto px-3 pb-10"
                data-testid="bots-avatar-frameless-editor"
              >
                <div className="mx-auto w-full max-w-md pt-4">
                  {/* Large Living Hero Preview */}
                  <div className="flex flex-col items-center">
                    <BotMascotAvatar
                      shape={avatarShapeDraft}
                      color={avatarColorDraft}
                      imageUrl={avatarImageDraft}
                      size={112}
                      mood="happy"
                      seed={bot.botKey}
                      interactive
                    />
                    <div className="mt-4 flex items-center gap-2">
                      <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-surface px-4 py-1.5 text-[13px] font-medium text-foreground hover:bg-surface/80">
                        <ImagePlus className="size-3.5" />
                        Upload photo
                        <input
                          type="file"
                          accept="image/png,image/jpeg,image/webp"
                          onChange={handleAvatarUpload}
                          className="hidden"
                        />
                      </label>
                      {avatarImageDraft ? (
                        <button
                          type="button"
                          onClick={() => setAvatarImageDraft("")}
                          className="rounded-full bg-surface px-3.5 py-1.5 text-[13px] font-medium text-foreground-subtle hover:text-foreground"
                        >
                          Use Mascot
                        </button>
                      ) : null}
                    </div>
                  </div>

                  {/* Full-Width Frameless 27 Shapes (6 per row, last 3 centered, fluid edge-to-edge) */}
                  <div
                    className="mt-7 w-full space-y-2.5"
                    data-testid="avatar-editor-shape-grid"
                  >
                    {Array.from({ length: Math.ceil(MASCOT_SHAPES.length / 6) }, (_, rowIdx) =>
                      MASCOT_SHAPES.slice(rowIdx * 6, rowIdx * 6 + 6),
                    ).map((rowShapes, rowIdx) => (
                      <div
                        key={rowIdx}
                        className="flex w-full items-center justify-center gap-1.5"
                      >
                        {rowShapes.map((s) => {
                          const active = !avatarImageDraft && avatarShapeDraft === s;
                          const label = MASCOT_SHAPE_LABELS[s] ?? s;
                          return (
                            <motion.button
                              key={s}
                              type="button"
                              whileTap={{ scale: 0.88 }}
                              title={label}
                              aria-label={`Shape ${label}`}
                              data-testid={`avatar-shape-${s}`}
                              onClick={() => {
                                setAvatarImageDraft("");
                                setAvatarShapeDraft(s);
                              }}
                              className="relative flex aspect-square w-[calc((100%-30px)/6)] max-w-[60px] shrink-0 items-center justify-center rounded-2xl"
                            >
                              {active ? (
                                <motion.span
                                  layoutId="edit-avatar-shape-ring"
                                  transition={botSprings.snappy}
                                  className="pointer-events-none absolute inset-0 rounded-[18px] border-2 border-foreground/45 bg-foreground/[0.04]"
                                />
                              ) : null}
                              <BotMascotAvatar
                                shape={s}
                                color={avatarColorDraft}
                                size={44}
                                mood="still"
                                seed={`ed-${s}`}
                              />
                            </motion.button>
                          );
                        })}
                      </div>
                    ))}
                  </div>

                  {/* Full-Width Frameless 12 Palette Colors (2 centered rows of 6) */}
                  <div
                    className="mt-8 w-full space-y-3.5"
                    data-testid="avatar-editor-color-grid"
                  >
                    {[MASCOT_COLORS.slice(0, 6), MASCOT_COLORS.slice(6, 12)].map((row, rIdx) => (
                      <div
                        key={rIdx}
                        className="flex w-full items-center justify-center gap-3"
                      >
                        {row.map((c) => {
                          const active =
                            !avatarImageDraft &&
                            avatarColorDraft.toUpperCase() === c.toUpperCase();
                          return (
                            <motion.button
                              key={c}
                              type="button"
                              whileTap={{ scale: 0.86 }}
                              aria-label={`Color ${c}`}
                              data-testid={`avatar-color-${c.replace("#", "")}`}
                              onClick={() => {
                                setAvatarImageDraft("");
                                setAvatarColorDraft(c);
                              }}
                              className="relative flex aspect-square w-[calc((100%-60px)/6)] max-w-[52px] shrink-0 items-center justify-center rounded-full"
                            >
                              {active ? (
                                <motion.span
                                  layoutId="edit-avatar-color-ring"
                                  transition={botSprings.snappy}
                                  className="pointer-events-none absolute inset-0 rounded-full border-2 border-foreground/55"
                                />
                              ) : null}
                              <span
                                className="size-[82%] rounded-full border border-black/12 shadow-inner"
                                style={{ backgroundColor: c }}
                              />
                            </motion.button>
                          );
                        })}
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            </>
          ) : (
            /* ── EDIT BOT SHEET ─────────────────────────────────────────────── */
            <>
              <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMode("overview")}
                  aria-label="Back to profile"
                  data-testid="bots-edit-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>

                <h2 className="text-[17px] font-semibold text-foreground">Edit Bot</h2>

                <motion.button
                  type="button"
                  whileTap={{ scale: 0.94 }}
                  disabled={saving || !nameDraft.trim()}
                  onClick={() => void handleSaveEdit()}
                  data-testid="bots-edit-done-btn"
                  className="rounded-full bg-violet-600 px-5 py-2 text-[14.5px] font-semibold text-white shadow-xs disabled:opacity-40"
                >
                  {saving ? "..." : "Done"}
                </motion.button>
              </div>

              <div className="flex-1 overflow-y-auto px-4 pb-10">
                <div className="mx-auto max-w-md space-y-6 pt-3">
                  {/* Centered Editable Avatar -> opens Full-Width Frameless Avatar screen */}
                  <div className="flex justify-center">
                    <button
                      type="button"
                      onClick={() => {
                        setAvatarShapeDraft(bot.avatarShape);
                        setAvatarColorDraft(bot.avatarColor);
                        setAvatarImageDraft(bot.avatarImageUrl ?? "");
                        setMode("avatar");
                      }}
                      data-testid="bots-edit-avatar-btn"
                      className="relative"
                    >
                      <BotMascotAvatar
                        botId={bot.id}
                        shape={bot.avatarShape}
                        color={bot.avatarColor}
                        imageUrl={bot.avatarImageUrl}
                        size={92}
                        mood="idle"
                        seed={bot.botKey}
                      />
                      <span className="absolute -right-1 -bottom-1 flex size-9 items-center justify-center rounded-full border border-border/70 bg-card text-foreground shadow-md">
                        <Pencil className="size-4" />
                      </span>
                    </button>
                  </div>

                  {/* Name Input */}
                  <div>
                    <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                      Name
                    </div>
                    <input
                      type="text"
                      value={nameDraft}
                      onChange={(e) => setNameDraft(e.target.value)}
                      data-testid="bots-edit-name-input"
                      placeholder="Bot name"
                      className="w-full rounded-[20px] border border-border/65 bg-card px-4 py-3.5 text-[16px] font-medium text-foreground outline-none focus:border-foreground/40"
                    />
                  </div>

                  {/* Appearance -> Avatar */}
                  <div>
                    <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                      Appearance
                    </div>
                    <button
                      type="button"
                      onClick={() => {
                        setAvatarShapeDraft(bot.avatarShape);
                        setAvatarColorDraft(bot.avatarColor);
                        setAvatarImageDraft(bot.avatarImageUrl ?? "");
                        setMode("avatar");
                      }}
                      data-testid="bots-edit-appearance-avatar"
                      className="flex w-full items-center justify-between rounded-[20px] border border-border/65 bg-card px-4 py-4 text-left text-[15.5px] font-medium text-foreground active:bg-surface hover:bg-surface/40"
                    >
                      <span>Avatar</span>
                      <ChevronRight className="size-4.5 text-foreground-subtle" />
                    </button>
                  </div>

                  {/* Voice Call Settings Card */}
                  <div>
                    <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                      Voice call
                    </div>
                    <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
                      <div className="flex items-center justify-between px-4 py-3">
                        <span className="text-[15.5px] font-medium text-foreground">Voice</span>
                        <BotCustomSelect
                          ariaLabel="Voice persona"
                          title="Voice"
                          testId="bots-edit-voice-select"
                          variant="pill"
                          value={voiceId}
                          onChange={setVoiceId}
                          options={BOT_VOICE_PERSONAS.map((v) => ({
                            value: v.id,
                            label: v.label,
                            description: v.tagline,
                          }))}
                        />
                      </div>
                      <div className="flex items-center justify-between px-4 py-3">
                        <span className="text-[15.5px] font-medium text-foreground">Speed</span>
                        <BotCustomSelect
                          ariaLabel="Voice speed"
                          title="Speed"
                          testId="bots-edit-speed-select"
                          variant="pill"
                          value={String(voiceSpeed)}
                          onChange={(v) => setVoiceSpeed(Number.parseFloat(v) || 1.0)}
                          options={BOT_VOICE_SPEED_OPTIONS.map((sp) => ({
                            value: String(sp.value),
                            label: sp.label,
                          }))}
                        />
                      </div>
                      <div className="flex items-center justify-between px-4 py-3">
                        <span className="text-[15.5px] font-medium text-foreground">Language</span>
                        <BotCustomSelect
                          ariaLabel="Voice language"
                          title="Language"
                          testId="bots-edit-language-select"
                          variant="pill"
                          value={voiceLang}
                          onChange={setVoiceLang}
                          options={BOT_VOICE_LANGUAGES.map((l) => ({
                            value: l.code,
                            label: l.label,
                          }))}
                        />
                      </div>
                    </div>
                  </div>
                </div>
              </div>
            </>
          )}
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
