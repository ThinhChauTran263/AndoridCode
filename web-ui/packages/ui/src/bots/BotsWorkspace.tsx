/**
 * AndroidCode Bots Workspace — Airy Minimalist Mobile Surface modeled after Grok Bot:
 * - Clean Top Bar: Left `<` Back + `B` Workspace Hub pill (houses DND, Teams filter,
 *   Crew Wizard, Shared Memory, Group Chats, Pause All & Quick Theme switch) | Right `+` New Bot
 * - Zero stacked chip strips or row button clutter: full-width Bot Name, subtle timestamp,
 *   1-line preview & living KiroCrew-motion mascot avatar (long-press any row for Quick Actions)
 * - Unified list seamlessly integrates Multi-Bot Group Chats using twin-mascot avatars
 * - Bottom Floating Bar: Left circular Marketplace button + Right pill Search (`⌘K` global FTS5)
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  BellOff,
  Brain,
  CalendarClock,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  Eye,
  EyeOff,
  FileText,
  MessageSquareDot,
  MessagesSquare,
  Monitor,
  Moon,
  MoreHorizontal,
  Pin,
  PinOff,
  Plug2,
  Plus,
  Search,
  Share,
  ShieldCheck,
  SquarePen,
  Star,
  Sun,
  Trash2,
  Users,
  X,
} from "lucide-react";
import { useZCodeStore } from "../store/StoreProvider.js";
import type { Theme } from "../useTheme.js";
import { AppConnectorsSection } from "../settings/AppConnectorsSection.js";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import {
  BotAppsGridPlusIcon,
  BotCrewIcon,
  BotHubSlidersIcon,
  BotSettingsCogIcon,
} from "./BotCustomIcons.js";
import { BotSettingsSheet } from "./BotSettingsSheet.js";
import { BotVaultSecureFormModal } from "./BotVaultSecureFormModal.js";
import { useBotSoundPrefs } from "./botSoundEffects.js";
import { BotCustomSelect } from "./BotCustomSelect.js";
import {
  setBotEmotion,
  useBotEmotion,
  type BotExpressionState,
} from "./botEmotionStore.js";
import {
  pokeBotEngine,
  refreshOccludedBotCanvases,
  setBotGaze,
} from "./botBieuCamRenderer.js";
import {
  botsApi,
  formatRelativeTimeVi,
  type BotDetailResponse,
  type BotGroupChatDetail,
  type BotListResponse,
  type BotSummary,
  type TemplateExportResponse,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";
import { CreateBotSheet } from "./CreateBotSheet.js";
import { BotChatView } from "./BotChatView.js";
import { BotProfileSheet, type ProfileTab } from "./BotProfileSheet.js";
import { BotMarketplaceSheet } from "./BotMarketplaceSheet.js";
import { BotGroupChatView } from "./BotGroupChatView.js";
import { BotTeamWizardSheet } from "./BotTeamWizardSheet.js";
import { BotCommandPalette } from "./BotCommandPalette.js";
import {
  clearLiveVoiceTelemetry,
  formatCallDuration,
  stopBotListening,
  stopBotSpeech,
} from "./botVoiceEngine.js";
import { BotVoiceActiveBadge } from "./BotVoiceCallOverlay.js";

function cleanPreviewText(raw: string): string {
  return raw
    .replace(
      /```(?:form:(?:question|approval|secret|bank_card|fields|email_draft|x_draft)|card:(?:weather|place|places|product|products|flight|hotel|car_rental|restaurant|cart|order|call|x_post|chart|diagram|video|file))\s*\n[\s\S]*?```/gi,
      "",
    )
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/<decision[\s\S]*?<\/decision>/gi, "")
    .replace(/^#+\s*/gm, "")
    .trim();
}

function isOfficialAndroidCodeBot(bot: BotSummary): boolean {
  return (
    bot.botKey === "androidcode-assistant" ||
    bot.templateSource === "builtin:starter" ||
    Boolean(bot.isPrimary && bot.name.trim().toLowerCase() === "androidcode")
  );
}

function isLiveWorkingState(state?: string): boolean {
  return (
    state === "thinking" ||
    state === "working" ||
    state === "searching" ||
    state === "reading" ||
    state === "coding" ||
    state === "running" ||
    state === "computing" ||
    state === "controlling" ||
    state === "writing" ||
    state === "streaming" ||
    state === "speaking" ||
    state === "listening" ||
    state === "dictating" ||
    state === "connecting"
  );
}

function resolveHomeEffectiveState(
  bot: BotSummary,
  emotionState: BotExpressionState,
): BotExpressionState {
  if (bot.paused) return "paused";
  if (emotionState !== "idle") return emotionState;
  const rt = (bot.runtimeState || "").trim();
  if (rt && rt !== "idle") return rt as BotExpressionState;
  return "idle";
}

function resolveHomeActiveLabel(
  bot: BotSummary,
  emotion: { state: BotExpressionState; statusLabel?: string },
): string {
  if (bot.runtimeStatusLabel?.trim()) return bot.runtimeStatusLabel.trim();
  if (emotion.statusLabel?.trim()) return emotion.statusLabel.trim();
  const state = emotion.state !== "idle" ? emotion.state : bot.runtimeState || "";
  if (state === "searching") return "Searching";
  if (state === "working" || state === "coding" || state === "running") return "Working";
  if (state === "speaking") return "Speaking";
  if (state === "listening") return "Listening";
  return "Replying";
}

function PinnedBotShowcaseTile({
  bot,
  idx,
  totalPinned,
  isPreviewActive,
  voiceCallElapsedSecs,
  onStartTouchPress,
  onMoveTouchPress,
  onEndTouchPress,
  onHoverEnter,
  onHoverLeave,
  onOpenActions,
  onClick,
}: {
  bot: BotSummary;
  idx: number;
  totalPinned: number;
  isPreviewActive: boolean;
  voiceCallElapsedSecs: number | null;
  onStartTouchPress: (el: HTMLElement, x: number, y: number) => void;
  onMoveTouchPress: (x: number, y: number) => void;
  onEndTouchPress: () => void;
  onHoverEnter: (el: HTMLElement) => void;
  onHoverLeave: () => void;
  onOpenActions: (el: HTMLElement) => void;
  onClick: () => void;
}) {
  const emotion = useBotEmotion(bot.id);
  const pendingTotal =
    (bot.pendingDraftsCount ?? 0) + (bot.pendingApprovalsCount ?? 0);
  const hasUnreadDot = Boolean(bot.isUnread) && pendingTotal === 0;
  const officialPrimary = isOfficialAndroidCodeBot(bot);
  const homeMood = resolveHomeEffectiveState(bot, emotion.state);
  const isLiveActive = isLiveWorkingState(homeMood);

  // Adaptive horizontal budget: show the full name whenever space permits, and auto-ellipsis
  // (`truncate`) only when multiple pinned tiles share a narrow mobile row.
  const widthClass =
    totalPinned <= 1
      ? "w-auto min-w-[120px] max-w-[min(86vw,320px)] px-3"
      : totalPinned === 2
        ? "w-[47%] max-w-[200px] px-2"
        : "w-[31.5%] max-w-[126px] px-1";

  return (
    <motion.button
      type="button"
      initial={{ opacity: 0, scale: 0.92 }}
      animate={{ opacity: 1, scale: 1 }}
      transition={{
        ...botSprings.snappy,
        delay: Math.min(idx * 0.03, 0.14),
      }}
      data-testid={`bots-pinned-item-${bot.botKey}`}
      data-bot-touch-id={bot.id}
      data-bot-live-active={isLiveActive ? "true" : "false"}
      onPointerEnter={(e) => {
        // Only desktop mouse hover triggers pointer-enter preview; prevents synthetic
        // touch mouseenter from firing right after a mobile tap & leaking onto chat view!
        if (e.pointerType === "mouse") {
          onHoverEnter(e.currentTarget);
        }
      }}
      onPointerLeave={(e) => {
        if (e.pointerType === "mouse") {
          onEndTouchPress();
          onHoverLeave();
        }
      }}
      onPointerDown={(e) => {
        pokeBotEngine(bot.id, "nod", 1);
        if (e.pointerType !== "mouse") {
          onStartTouchPress(e.currentTarget, e.clientX, e.clientY);
        }
      }}
      onPointerMove={(e) => {
        if (e.pointerType !== "mouse") {
          onMoveTouchPress(e.clientX, e.clientY);
        }
      }}
      onPointerUp={onEndTouchPress}
      onPointerCancel={onEndTouchPress}
      onContextMenu={(e) => {
        e.preventDefault();
        onEndTouchPress();
        onOpenActions(e.currentTarget);
      }}
      onClick={onClick}
      className={`flex shrink-0 flex-col items-center rounded-2xl py-2 transition-all active:scale-95 select-none ${widthClass} ${
        isPreviewActive ? "bg-surface/95 shadow-2xs" : "hover:bg-surface/70"
      }`}
    >
      <div className="relative flex items-center justify-center">
        <BotMascotAvatar
          botId={bot.id}
          shape={bot.avatarShape}
          color={bot.avatarColor}
          imageUrl={bot.avatarImageUrl}
          size={74}
          mood={homeMood}
          preferThinkingMorph
          seed={bot.botKey}
        />
        {officialPrimary ? (
          <span
            aria-label="Official AndroidCode Bot"
            data-testid={`bots-official-star-${bot.botKey}`}
            className={`absolute -right-0.5 bottom-0 flex size-6 items-center justify-center rounded-full bg-amber-500 text-white ring-[2.5px] ring-background shadow-xs transition-all duration-200 ${
              isLiveActive ? "scale-75 opacity-0 pointer-events-none" : "scale-100 opacity-100"
            }`}
          >
            <Star className="size-3.5 fill-current" />
          </span>
        ) : null}
        {pendingTotal > 0 ? (
          <span className="absolute -top-0.5 -right-0.5 flex size-5 items-center justify-center rounded-full bg-[#1E88E5] text-[10px] font-semibold text-white ring-2 ring-background">
            {pendingTotal}
          </span>
        ) : null}
      </div>
      <div className="mt-2 flex w-full items-center justify-center gap-1.5 px-0.5">
        <span className="truncate text-[13.5px] font-medium tracking-[-0.006em] text-foreground">
          {bot.name}
        </span>
        {hasUnreadDot ? (
          <span
            aria-label="Unread messages"
            data-testid={`bots-pinned-unread-dot-${bot.botKey}`}
            className="size-2 shrink-0 rounded-full bg-[#1E88E5]"
          />
        ) : null}
      </div>
      {voiceCallElapsedSecs !== null ? (
        <div className="mt-1 flex items-center justify-center">
          <BotVoiceActiveBadge
            botId={bot.id}
            elapsedSecs={voiceCallElapsedSecs}
            variant="pinned"
            testId={`bots-pinned-voice-badge-${bot.botKey}`}
          />
        </div>
      ) : null}
    </motion.button>
  );
}

function RegularBotListRow({
  bot,
  idx,
  voiceCallElapsedSecs,
  onStartLongPress,
  onClearLongPress,
  onOpenActions,
  onClick,
}: {
  bot: BotSummary;
  idx: number;
  voiceCallElapsedSecs: number | null;
  onStartLongPress: (el: HTMLElement) => void;
  onClearLongPress: () => void;
  onOpenActions: (el: HTMLElement) => void;
  onClick: () => void;
}) {
  const emotion = useBotEmotion(bot.id);
  const pendingTotal =
    (bot.pendingDraftsCount ?? 0) + (bot.pendingApprovalsCount ?? 0);
  const officialPrimary = isOfficialAndroidCodeBot(bot);
  const homeMood = resolveHomeEffectiveState(bot, emotion.state);
  const isLiveActive = isLiveWorkingState(homeMood);
  const liveLabel = isLiveActive ? resolveHomeActiveLabel(bot, emotion) : "";

  return (
    <motion.button
      type="button"
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{
        ...botSprings.snappy,
        delay: Math.min(idx * 0.025, 0.16),
      }}
      data-testid={`bots-list-item-${bot.botKey}`}
      data-bot-touch-id={bot.id}
      data-bot-live-active={isLiveActive ? "true" : "false"}
      onPointerDown={(e) => {
        pokeBotEngine(bot.id, "nod", 1);
        onStartLongPress(e.currentTarget);
      }}
      onPointerUp={onClearLongPress}
      onPointerLeave={onClearLongPress}
      onPointerCancel={onClearLongPress}
      onContextMenu={(e) => {
        e.preventDefault();
        onClearLongPress();
        onOpenActions(e.currentTarget);
      }}
      onClick={onClick}
      className="flex w-full items-center gap-4 rounded-2xl px-2.5 py-3 text-left transition-colors active:bg-surface hover:bg-surface/70 select-none"
    >
      <div className="relative shrink-0">
        <BotMascotAvatar
          botId={bot.id}
          shape={bot.avatarShape}
          color={bot.avatarColor}
          imageUrl={bot.avatarImageUrl}
          size={48}
          mood={homeMood}
          preferThinkingMorph
          seed={bot.botKey}
        />
        {officialPrimary ? (
          <span
            aria-label="Official AndroidCode Bot"
            data-testid={`bots-official-star-${bot.botKey}`}
            className={`absolute -right-0.5 -bottom-0.5 flex size-[18px] items-center justify-center rounded-full bg-amber-500 text-white ring-2 ring-background shadow-xs transition-all duration-200 ${
              isLiveActive ? "scale-75 opacity-0 pointer-events-none" : "scale-100 opacity-100"
            }`}
          >
            <Star className="size-2.5 fill-current" />
          </span>
        ) : null}
      </div>

      <div className="min-w-0 flex-1">
        <div className="flex items-center justify-between gap-2.5">
          <div className="flex min-w-0 items-center gap-1.5">
            <span className="truncate text-[15px] font-medium tracking-[-0.01em] text-foreground">
              {bot.name}
            </span>
            {bot.paused ? (
              <span className="shrink-0 text-[11px] font-medium text-amber-500">
                Paused
              </span>
            ) : null}
          </div>
          {voiceCallElapsedSecs !== null ? (
            <BotVoiceActiveBadge
              botId={bot.id}
              elapsedSecs={voiceCallElapsedSecs}
              variant="row"
              testId={`bots-row-voice-badge-${bot.botKey}`}
            />
          ) : (
            <span className="shrink-0 text-[12px] text-foreground-subtle/75 tabular-nums">
              {formatRelativeTimeVi(bot.lastMessageAtMs || bot.updatedAtMs)}
            </span>
          )}
        </div>

        <div className="mt-0.5 flex items-center justify-between gap-2">
          {isLiveActive ? (
            <p
              data-testid={`bots-row-live-status-${bot.botKey}`}
              className="bot-shimmer-subtle min-w-0 flex-1 truncate text-[13.5px] font-medium leading-snug"
            >
              {liveLabel}
            </p>
          ) : (
            <p className="min-w-0 flex-1 truncate text-[13.5px] leading-snug text-foreground-subtle">
              {cleanPreviewText(
                bot.lastMessagePreview || bot.description || "Start chatting...",
              )}
            </p>
          )}
          {pendingTotal > 0 ? (
            <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-[#1E88E5] text-[10px] font-semibold text-white">
              {pendingTotal}
            </span>
          ) : bot.isUnread ? (
            <span
              aria-label="Unread messages"
              data-testid={`bots-row-unread-dot-${bot.botKey}`}
              className="size-[9px] shrink-0 rounded-full bg-[#1E88E5]"
            />
          ) : null}
        </div>
      </div>
    </motion.button>
  );
}

type BotSearchCategory = "all" | "messages" | "bots" | "groups" | "files" | "routines";

const BOT_SEARCH_CATEGORIES: Array<{ id: BotSearchCategory; label: string }> = [
  { id: "all", label: "All" },
  { id: "messages", label: "Messages" },
  { id: "bots", label: "Bots" },
  { id: "groups", label: "Group Chats" },
  { id: "files", label: "Files" },
  { id: "routines", label: "Routines" },
];

export function BotsWorkspace({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const theme = useZCodeStore((s) => s.theme);
  const setTheme = useZCodeStore((s) => s.setTheme);

  const [listData, setListData] = useState<BotListResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [search, setSearch] = useState("");
  const [searchModeOpen, setSearchModeOpen] = useState(false);
  const [searchCategory, setSearchCategory] = useState<BotSearchCategory>("all");
  const [searchLoading, setSearchLoading] = useState(false);
  const [searchResults, setSearchResults] = useState<{
    bots: Array<{
      id: string;
      botKey?: string;
      name: string;
      description: string;
      avatarShape: BotSummary["avatarShape"];
      avatarColor: string;
      paused: boolean;
    }>;
    groups: Array<{
      id: string;
      title: string;
      memberBotIds: string[];
      updatedAtMs: number;
    }>;
    messages: Array<{
      msgId: string;
      botId: string;
      botName: string;
      avatarShape?: BotSummary["avatarShape"];
      avatarColor?: string;
      role: string;
      snippet: string;
      createdAtMs: number;
    }>;
    files: Array<{
      id: string;
      botId: string;
      botName: string;
      kind: string;
      title: string;
      pathOrRef: string;
      summary: string;
      createdAtMs: number;
    }>;
    schedules: Array<{
      id: string;
      botId: string;
      botName: string;
      title: string;
      cronExpr: string;
      enabled?: boolean;
    }>;
  }>({ bots: [], groups: [], messages: [], files: [], schedules: [] });
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const searchResultsRef = useRef<HTMLDivElement | null>(null);
  const [activeDetail, setActiveDetail] = useState<BotDetailResponse | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [profileState, setProfileState] = useState<{ open: boolean; tab: ProfileTab }>({
    open: false,
    tab: "soul",
  });
  const [marketplaceOpen, setMarketplaceOpen] = useState(false);
  const [connectorsOpen, setConnectorsOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsInitialSection, setSettingsInitialSection] = useState<
    "general" | "bot" | "vault"
  >("general");

  useEffect(() => {
    const onOpenVault = () => {
      setSettingsInitialSection("vault");
      setSettingsOpen(true);
    };
    window.addEventListener("androidcode:open-vault", onOpenVault);
    return () => window.removeEventListener("androidcode:open-vault", onOpenVault);
  }, []);
  const botSoundPrefs = useBotSoundPrefs();
  const [marketplaceTargetBot, setMarketplaceTargetBot] = useState<{
    id: string;
    name: string;
  } | null>(null);

  // Organized Hub Sheet (replaces crowded header buttons & stacked filter strips)
  const [hubOpen, setHubOpen] = useState(false);
  const [activeTeamFilter, setActiveTeamFilter] = useState<string>("all"); // "all" | "starred" | teamId
  const [teamDialogOpen, setTeamDialogOpen] = useState(false);
  const [teamName, setTeamName] = useState("");
  const [teamEmoji, setTeamEmoji] = useState("⚡");
  const [teamMemberIds, setTeamMemberIds] = useState<string[]>([]);

  // GrokBot 2-Page Long-Press Context Menu + Pinned Bot floating session preview popover
  const [actionMenu, setActionMenu] = useState<{
    bot: BotSummary;
    left: number;
    top: number;
    page: "main" | "more";
  } | null>(null);
  const [pinnedPreview, setPinnedPreview] = useState<{
    bot: BotSummary;
    left: number;
    top: number;
    width: number;
  } | null>(null);
  const [homeToast, setHomeToast] = useState<string | null>(null);
  const [homeRenameTarget, setHomeRenameTarget] = useState<{
    bot: BotSummary;
    draft: string;
    busy: boolean;
  } | null>(null);
  const [homeDeleteTarget, setHomeDeleteTarget] = useState<{
    bot: BotSummary;
    busy: boolean;
  } | null>(null);
  const [homeShareData, setHomeShareData] = useState<{
    bot: BotSummary;
    data: TemplateExportResponse;
    copied: boolean;
  } | null>(null);
  const longPressTimerRef = useRef<number | null>(null);
  const longPressFiredRef = useRef(false);
  const previewHoldTimerRef = useRef<number | null>(null);
  const previewHoverOutTimerRef = useRef<number | null>(null);
  const previewHoldFiredRef = useRef(false);
  const pinnedPressOriginRef = useRef<{ x: number; y: number } | null>(null);
  const activeGlideBotIdsRef = useRef<string[]>([]);

  const flashHomeToast = useCallback((msg: string) => {
    setHomeToast(msg);
    window.setTimeout(() => setHomeToast((cur) => (cur === msg ? null : cur)), 2300);
  }, []);

  // Wave C-3: Multi-Bot Group Chat, Crew Wizard + Shared Memory, Global FTS5 Palette, Hidden Bots & Deep-Link Prompt
  const [activeGroup, setActiveGroup] = useState<BotGroupChatDetail | null>(null);
  const [groupDialogOpen, setGroupDialogOpen] = useState(false);
  const [groupTitle, setGroupTitle] = useState("");
  const [groupMemberIds, setGroupMemberIds] = useState<string[]>([]);
  const [groupCoordinatorId, setGroupCoordinatorId] = useState<string>("");
  const [wizardState, setWizardState] = useState<{
    open: boolean;
    tab: "wizard" | "shared_memory";
  }>({ open: false, tab: "wizard" });
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [showHiddenBots, setShowHiddenBots] = useState(false);
  const [pendingPromptText, setPendingPromptText] = useState<string | null>(null);
  const [activeVoiceCall, setActiveVoiceCall] = useState<{
    botId: string;
    startedAtMs: number;
  } | null>(null);
  const [voiceCallDetail, setVoiceCallDetail] = useState<BotDetailResponse | null>(null);
  const [voiceCallBadgeSecs, setVoiceCallBadgeSecs] = useState(0);

  useEffect(() => {
    if (!activeVoiceCall) {
      setVoiceCallBadgeSecs(0);
      return;
    }
    const tick = () =>
      setVoiceCallBadgeSecs(
        Math.max(0, Math.floor((Date.now() - activeVoiceCall.startedAtMs) / 1000)),
      );
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [activeVoiceCall]);

  useEffect(() => {
    if (activeVoiceCall && activeDetail && activeDetail.bot.id === activeVoiceCall.botId) {
      setVoiceCallDetail(activeDetail);
    } else if (!activeVoiceCall) {
      setVoiceCallDetail(null);
    }
  }, [activeVoiceCall, activeDetail]);

  useEffect(() => {
    if (!open && activeVoiceCall) {
      stopBotListening();
      stopBotSpeech();
      clearLiveVoiceTelemetry();
      setActiveVoiceCall(null);
      setVoiceCallDetail(null);
    }
  }, [open, activeVoiceCall]);

  const backendActiveBotIdsRef = useRef<Set<string>>(new Set());
  const activeDetailIdRef = useRef<string | null>(null);
  activeDetailIdRef.current = activeDetail?.bot.id ?? null;
  const lastListFingerprintRef = useRef<string>("");

  // Broadcast currently visible Bot chat so Cross-Bot Completion Banner suppresses redundant popups
  useEffect(() => {
    const viewingId = open && activeDetail ? activeDetail.bot.id : null;
    (window as unknown as { __androidCodeViewingBotId?: string | null }).__androidCodeViewingBotId =
      viewingId;
    return () => {
      if (
        (window as unknown as { __androidCodeViewingBotId?: string | null })
          .__androidCodeViewingBotId === viewingId
      ) {
        (window as unknown as { __androidCodeViewingBotId?: string | null })
          .__androidCodeViewingBotId = null;
      }
    };
  }, [open, activeDetail?.bot.id]);

  const computeListFingerprint = useCallback((res: BotListResponse): string => {
    const botsSig = (res.bots ?? [])
      .map(
        (b) =>
          `${b.id}|${b.updatedAtMs}|${b.lastMessageAtMs}|${b.runtimeState ?? ""}|${b.runtimeStatusLabel ?? ""}|${b.isUnread ? 1 : 0}|${b.manualUnread ? 1 : 0}|${b.isStarred ? 1 : 0}|${b.paused ? 1 : 0}|${b.hidden ? 1 : 0}|${b.avatarShape}|${b.avatarColor}|${b.name}|${b.lastMessagePreview}`,
      )
      .join(";");
    const groupsSig = (res.groups ?? [])
      .map((g) => `${g.id}|${g.updatedAtMs}|${g.title}|${g.memberBotIds.length}`)
      .join(";");
    const statsSig = `${res.stats?.total ?? 0}|${res.stats?.active ?? 0}|${res.stats?.installedPlugins ?? 0}|${res.stats?.sharedMemoriesCount ?? 0}`;
    return `${res.dnd?.active ? 1 : 0}#${statsSig}#${botsSig}#${groupsSig}`;
  }, []);

  const refreshList = useCallback(
    async (silent = false) => {
      if (!silent) setLoading(true);
      try {
        const res = await botsApi.list();
        const fp = computeListFingerprint(res);
        if (!silent || fp !== lastListFingerprintRef.current) {
          lastListFingerprintRef.current = fp;
          setListData(res);
        }
        // Synchronize backend live runtime states (thinking/searching/working) into shared
        // emotion store so Bots Home avatars morph into pulsing `● ● ●` dots in real time!
        const nextActiveIds = new Set<string>();
        for (const b of res.bots) {
          const rt = (b.runtimeState || "").trim();
          if (rt && rt !== "idle") {
            nextActiveIds.add(b.id);
            setBotEmotion(b.id, rt as BotExpressionState, {
              statusLabel: b.runtimeStatusLabel || "Replying",
            });
          } else if (backendActiveBotIdsRef.current.has(b.id)) {
            setBotEmotion(b.id, "finished", { activeVoice: false, statusLabel: "Done" });
          }
        }
        backendActiveBotIdsRef.current = nextActiveIds;
      } catch {
        // keep previous state gracefully
      } finally {
        if (!silent) setLoading(false);
      }
    },
    [computeListFingerprint],
  );

  useEffect(() => {
    if (open) {
      void refreshList();
    }
  }, [open, refreshList]);

  const anyOverlaySheetOpen =
    settingsOpen ||
    connectorsOpen ||
    marketplaceOpen ||
    createOpen ||
    hubOpen ||
    wizardState.open ||
    paletteOpen;

  const isHomeCoveredByFullSheet = settingsOpen || connectorsOpen || marketplaceOpen;

  useEffect(() => {
    const raf = requestAnimationFrame(() => refreshOccludedBotCanvases());
    return () => cancelAnimationFrame(raf);
  }, [isHomeCoveredByFullSheet, open, activeDetail?.bot.id, activeGroup?.group.id]);

  // Live background sync on Bots Home: paused completely while any modal/settings/connectors sheet
  // is open so full-screen overlays NEVER flicker or reload!
  const hasAnyBackendActiveBot = useMemo(
    () => (listData?.bots ?? []).some((b) => isLiveWorkingState(b.runtimeState)),
    [listData],
  );
  useEffect(() => {
    if (!open || activeDetail || activeGroup || anyOverlaySheetOpen) return;
    const ms = hasAnyBackendActiveBot ? 900 : 3500;
    const id = window.setInterval(() => {
      void refreshList(true);
    }, ms);
    return () => window.clearInterval(id);
  }, [open, activeDetail, activeGroup, anyOverlaySheetOpen, hasAnyBackendActiveBot, refreshList]);

  const settingsBots = useMemo(() => listData?.bots ?? [], [listData?.bots]);
  const handleToggleDndFromSettings = useCallback(
    (active: boolean) => {
      void botsApi
        .setDnd({ preset: active ? "manual" : "off" })
        .then(() => refreshList(true))
        .catch(() => {});
    },
    [refreshList],
  );
  const handleOpenConnectorsFromSettings = useCallback(() => {
    setSettingsOpen(false);
    setConnectorsOpen(true);
  }, []);
  const handleCloseSettings = useCallback(() => {
    setSettingsOpen(false);
    setSettingsInitialSection("general");
  }, []);

  const closeSearchMode = useCallback(() => {
    searchInputRef.current?.blur();
    setSearch("");
    setSearchCategory("all");
    setSearchModeOpen(false);
  }, []);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if (e.key === "Escape" && searchModeOpen) {
        e.preventDefault();
        closeSearchMode();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, searchModeOpen, closeSearchMode]);

  const clearLongPress = useCallback(() => {
    if (longPressTimerRef.current !== null) {
      window.clearTimeout(longPressTimerRef.current);
      longPressTimerRef.current = null;
    }
  }, []);

  const clearPinnedPreviewTimers = useCallback(() => {
    if (previewHoldTimerRef.current !== null) {
      window.clearTimeout(previewHoldTimerRef.current);
      previewHoldTimerRef.current = null;
    }
    if (previewHoverOutTimerRef.current !== null) {
      window.clearTimeout(previewHoverOutTimerRef.current);
      previewHoverOutTimerRef.current = null;
    }
  }, []);

  const dismissHomePopovers = useCallback(() => {
    clearLongPress();
    clearPinnedPreviewTimers();
    previewHoldFiredRef.current = false;
    longPressFiredRef.current = false;
    pinnedPressOriginRef.current = null;
    setPinnedPreview(null);
    setActionMenu(null);
  }, [clearLongPress, clearPinnedPreviewTimers]);

  useEffect(() => {
    if (activeDetail || activeGroup || searchModeOpen) {
      dismissHomePopovers();
    }
  }, [activeDetail, activeGroup, searchModeOpen, dismissHomePopovers]);

  const openBotChat = useCallback(
    async (botId: string) => {
      dismissHomePopovers();
      if (voiceCallDetail && voiceCallDetail.bot.id === botId) {
        setActiveGroup(null);
        setActiveDetail(voiceCallDetail);
      }
      try {
        void botsApi.markRead(botId).catch(() => {});
        const detail = await botsApi.get(botId);
        dismissHomePopovers();
        setActiveGroup(null);
        setActiveDetail(detail);
      } catch {
        // ignore
      }
    },
    [dismissHomePopovers, voiceCallDetail],
  );

  // Allow Cross-Bot Completion Popup (from anywhere in Code or Bots) to jump directly into a Bot chat
  useEffect(() => {
    const onOpenBotById = (e: Event) => {
      const detail = (e as CustomEvent<{ botId?: string }>).detail;
      if (!detail?.botId) return;
      void openBotChat(detail.botId);
    };
    window.addEventListener("androidcode:open-bot-by-id", onOpenBotById);
    return () => window.removeEventListener("androidcode:open-bot-by-id", onOpenBotById);
  }, [openBotChat]);

  const openGroupChat = useCallback(
    async (groupId: string) => {
      dismissHomePopovers();
      try {
        const grp = await botsApi.getGroupChat(groupId);
        dismissHomePopovers();
        setActiveDetail(null);
        setActiveGroup(grp);
      } catch {
        // ignore
      }
    },
    [dismissHomePopovers],
  );

  const openBotProfileTab = useCallback(
    async (botId: string, tab: ProfileTab) => {
      dismissHomePopovers();
      try {
        const detail = await botsApi.get(botId);
        dismissHomePopovers();
        setActiveGroup(null);
        setActiveDetail(detail);
        setProfileState({ open: true, tab });
      } catch {
        // ignore
      }
    },
    [dismissHomePopovers],
  );

  useEffect(() => {
    if (!open || !searchModeOpen) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      setSearchLoading(true);
      botsApi
        .globalSearch(search)
        .then((res) => {
          if (cancelled) return;
          setSearchResults({
            bots: res.bots ?? [],
            groups: res.groups ?? [],
            messages: res.messages ?? [],
            files: res.files ?? [],
            schedules: res.schedules ?? [],
          });
        })
        .catch(() => {})
        .finally(() => {
          if (!cancelled) setSearchLoading(false);
        });
    }, search.trim() ? 110 : 0);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [open, searchModeOpen, search]);

  useEffect(() => {
    if (!open && searchModeOpen) {
      setSearchModeOpen(false);
      setSearch("");
      setSearchCategory("all");
    }
  }, [open, searchModeOpen]);

  useEffect(() => {
    if (searchModeOpen && searchResultsRef.current) {
      searchResultsRef.current.scrollTop = 0;
    }
  }, [searchModeOpen, searchCategory]);

  // Android deep link (`androidcode://bot/*`), Share Sheet (`ACTION_SEND`) & Floating Popup Point & Chat
  useEffect(() => {
    const win = window as unknown as {
      __androidCodeOpenBotPrompt?: (payload: { botId?: string; text: string; source?: string }) => void;
      __androidCodePendingBotPrompt?: { botId?: string; text: string; source?: string } | null;
    };
    const handleIncomingPrompt = async (payload: {
      botId?: string;
      text: string;
      source?: string;
    }) => {
      const text = (payload?.text ?? "").trim();
      if (!text) return;
      if (!open) {
        window.dispatchEvent(new CustomEvent("androidcode:open-bots"));
      }
      try {
        const res = listData ?? (await botsApi.list());
        setListData(res);
        const bots = res.bots ?? [];
        const target =
          (payload.botId ? bots.find((b) => b.id === payload.botId || b.botKey === payload.botId) : null) ??
          bots.find((b) => b.isPrimary) ??
          bots[0];
        if (target) {
          setPendingPromptText(text);
          await openBotChat(target.id);
        }
      } catch {
        // ignore gracefully
      }
    };

    win.__androidCodeOpenBotPrompt = (payload) => {
      void handleIncomingPrompt(payload);
    };

    if (open && win.__androidCodePendingBotPrompt) {
      const queued = win.__androidCodePendingBotPrompt;
      win.__androidCodePendingBotPrompt = null;
      void handleIncomingPrompt(queued);
    }
  }, [open, listData, openBotChat]);

  const botsById = useMemo(() => {
    const map = new Map<string, BotSummary>();
    for (const b of listData?.bots ?? []) {
      map.set(b.id, b);
    }
    return map;
  }, [listData]);

  const activeFilterLabel = useMemo(() => {
    if (activeTeamFilter === "all") return null;
    if (activeTeamFilter === "starred") return "Pinned";
    const t = (listData?.teams ?? []).find((x) => x.id === activeTeamFilter);
    return t ? `${t.emoji} ${t.name}` : null;
  }, [activeTeamFilter, listData]);

  const { visibleBots, pinnedBots, regularBots, hiddenBots, filteredGroups } = useMemo(() => {
    let bots = listData?.bots ?? [];
    let groups = listData?.groups ?? [];
    if (activeTeamFilter === "starred") {
      bots = bots.filter((b) => b.isStarred);
      groups = [];
    } else if (activeTeamFilter !== "all") {
      const team = (listData?.teams ?? []).find((t) => t.id === activeTeamFilter);
      if (team) {
        const set = new Set(team.memberBotIds);
        bots = bots.filter((b) => set.has(b.id));
        groups = groups.filter((g) => g.memberBotIds.some((id) => set.has(id)));
      }
    }
    const q = search.trim().toLowerCase();
    if (q) {
      bots = bots.filter(
        (b) =>
          b.name.toLowerCase().includes(q) ||
          b.description.toLowerCase().includes(q) ||
          (b.sectionName ?? "").toLowerCase().includes(q) ||
          b.lastMessagePreview.toLowerCase().includes(q),
      );
      groups = groups.filter((g) => g.title.toLowerCase().includes(q));
    }
    const activeVisible = bots.filter((b) => !b.hidden);
    return {
      visibleBots: activeVisible,
      pinnedBots: activeVisible.filter((b) => Boolean(b.isStarred)),
      regularBots: activeVisible.filter((b) => !b.isStarred),
      hiddenBots: bots.filter((b) => Boolean(b.hidden)),
      filteredGroups: groups,
    };
  }, [listData, search, activeTeamFilter]);

  const openActionMenuForElement = useCallback((bot: BotSummary, el: HTMLElement | null) => {
    clearLongPress();
    clearPinnedPreviewTimers();
    setPinnedPreview(null);
    const vw = typeof window !== "undefined" ? window.innerWidth : 412;
    const vh = typeof window !== "undefined" ? window.innerHeight : 840;
    const menuWidth = Math.min(252, vw - 24);
    const estimatedHeight = 316;
    if (!el) {
      setActionMenu({
        bot,
        left: Math.round((vw - menuWidth) / 2),
        top: Math.round(Math.max(80, (vh - estimatedHeight) / 2)),
        page: "main",
      });
      return;
    }
    const r = el.getBoundingClientRect();
    const preferredLeft = r.left + r.width / 2 - menuWidth / 2;
    const left = Math.max(12, Math.min(vw - menuWidth - 12, preferredLeft));
    let top = r.bottom + 8;
    if (top + estimatedHeight > vh - 16) {
      top = Math.max(16, r.top - estimatedHeight - 8);
    }
    setActionMenu({ bot, left, top, page: "main" });
  }, [clearLongPress, clearPinnedPreviewTimers]);

  const startRowLongPress = useCallback(
    (bot: BotSummary, el: HTMLElement) => {
      longPressFiredRef.current = false;
      clearLongPress();
      longPressTimerRef.current = window.setTimeout(() => {
        longPressFiredRef.current = true;
        openActionMenuForElement(bot, el);
      }, 480);
    },
    [clearLongPress, openActionMenuForElement],
  );

  const openPinnedPreviewForElement = useCallback((bot: BotSummary, el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    const vw = typeof window !== "undefined" ? window.innerWidth : 390;
    const vh = typeof window !== "undefined" ? window.innerHeight : 800;
    const cardWidth = Math.min(288, Math.max(228, vw - 32));
    // Desktop / tablet: float cleanly right beside the pinned tile;
    // Compact mobile: float centered below the pinned tile clamped cleanly inside viewport.
    let left: number;
    let top: number;
    if (vw >= 640 && r.right + 12 + cardWidth <= vw - 12) {
      left = r.right + 10;
      top = Math.max(12, Math.min(vh - 140, r.top + 4));
    } else {
      left = Math.max(12, Math.min(vw - cardWidth - 12, r.left + r.width / 2 - cardWidth / 2));
      top = Math.min(vh - 145, r.bottom + 8);
    }
    setPinnedPreview({ bot, left, top, width: cardWidth });
  }, []);

  const handlePinnedHoverEnter = useCallback(
    (bot: BotSummary, el: HTMLElement) => {
      clearPinnedPreviewTimers();
      previewHoldTimerRef.current = window.setTimeout(() => {
        pokeBotEngine(bot.id, "nod", 1);
        openPinnedPreviewForElement(bot, el);
      }, 150);
    },
    [clearPinnedPreviewTimers, openPinnedPreviewForElement],
  );

  const handlePinnedHoverLeave = useCallback(() => {
    clearPinnedPreviewTimers();
    previewHoverOutTimerRef.current = window.setTimeout(() => {
      setPinnedPreview(null);
    }, 180);
  }, [clearPinnedPreviewTimers]);

  // Distinct 3-gesture pinned touch controller:
  // 1) Quick tap (<150ms) -> opens chat cleanly (zero preview flash or overlap!)
  // 2) Brief touch/rest (150ms..519ms) OR glide across pinned tiles -> shows preview card cleanly
  // 3) Stationary long-press (>=520ms) -> opens GrokBot 2-Page Context Menu!
  const handlePinnedTouchStart = useCallback(
    (bot: BotSummary, el: HTMLElement, clientX: number, clientY: number) => {
      previewHoldFiredRef.current = false;
      longPressFiredRef.current = false;
      pinnedPressOriginRef.current = { x: clientX, y: clientY };
      clearPinnedPreviewTimers();
      clearLongPress();
      previewHoldTimerRef.current = window.setTimeout(() => {
        previewHoldFiredRef.current = true;
        pokeBotEngine(bot.id, "bounce", 1);
        openPinnedPreviewForElement(bot, el);
      }, 150);
      longPressTimerRef.current = window.setTimeout(() => {
        longPressFiredRef.current = true;
        previewHoldFiredRef.current = true;
        openActionMenuForElement(bot, el);
      }, 520);
    },
    [clearLongPress, clearPinnedPreviewTimers, openActionMenuForElement, openPinnedPreviewForElement],
  );

  const handlePinnedTouchMove = useCallback(
    (clientX: number, clientY: number) => {
      const origin = pinnedPressOriginRef.current;
      if (!origin) return;
      const dist = Math.hypot(clientX - origin.x, clientY - origin.y);
      if (dist > 10) {
        clearLongPress();
        clearPinnedPreviewTimers();
      }
    },
    [clearLongPress, clearPinnedPreviewTimers],
  );

  const handlePinnedTouchEnd = useCallback(() => {
    pinnedPressOriginRef.current = null;
    clearLongPress();
    if (previewHoldTimerRef.current !== null) {
      window.clearTimeout(previewHoldTimerRef.current);
      previewHoldTimerRef.current = null;
    }
  }, [clearLongPress]);

  const releaseGlideGaze = useCallback(() => {
    for (const prevId of activeGlideBotIdsRef.current) {
      setBotGaze(prevId, null);
    }
    activeGlideBotIdsRef.current = [];
  }, []);

  const handleListTouchOrHoverMove = useCallback(
    (clientX: number, clientY: number, isTouchGlide = false) => {
      if (typeof document === "undefined") return;
      const target = document.elementFromPoint(clientX, clientY) as HTMLElement | null;
      const host = target?.closest<HTMLElement>("[data-bot-touch-id]");
      const rawIds = host?.getAttribute("data-bot-touch-id")?.trim();
      const nextIds = rawIds ? rawIds.split(",").filter(Boolean) : [];
      const prevIds = activeGlideBotIdsRef.current;

      // Clear gaze on bots the finger/cursor moved away from
      for (const pid of prevIds) {
        if (!nextIds.includes(pid)) {
          setBotGaze(pid, null);
        }
      }

      if (host && nextIds.length > 0) {
        const r = host.getBoundingClientRect();
        // Target gaze relative to the avatar area (left side on rows, center on pinned tiles)
        const isPinnedTile = Boolean(host.getAttribute("data-testid")?.startsWith("bots-pinned-"));
        const anchorX = isPinnedTile ? r.left + r.width / 2 : r.left + 36;
        const anchorY = r.top + r.height / 2;
        const gx = Math.max(-1, Math.min(1, (clientX - anchorX) / 90));
        const gy = Math.max(-1, Math.min(1, -(clientY - anchorY) / 70));

        for (const id of nextIds) {
          setBotGaze(id, [gx, gy]);
          if (!prevIds.includes(id)) {
            pokeBotEngine(id, isPinnedTile ? "bounce" : "nod", 1);
            // Touch-gliding onto a pinned bot tile shows its quick preview card live!
            if (isPinnedTile && isTouchGlide) {
              const matched = botsById.get(id);
              if (matched) {
                previewHoldFiredRef.current = true;
                openPinnedPreviewForElement(matched, host);
              }
            }
          }
        }
      }
      activeGlideBotIdsRef.current = nextIds;
    },
    [botsById, openPinnedPreviewForElement],
  );

  useEffect(() => {
    return () => {
      clearLongPress();
      clearPinnedPreviewTimers();
      releaseGlideGaze();
    };
  }, [releaseGlideGaze]);

  if (!open) return null;

  return (
    <motion.div
      initial={{ opacity: 0, y: 18 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 18 }}
      transition={botSprings.sheet}
      className="fixed inset-0 z-[120] flex flex-col bg-background text-foreground"
      data-testid="bots-workspace"
    >
      {/* Stable keyed BotChatView slot: keeps an active voice-call Bot mounted in the
          background (without remounting or dropping its mic loop/transcript) while the user
          browses Bots Home, another Bot, or a Group Chat. */}
      {(() => {
        const mountedChats: BotDetailResponse[] = [];
        if (activeVoiceCall && voiceCallDetail && voiceCallDetail.bot.id === activeVoiceCall.botId) {
          mountedChats.push(voiceCallDetail);
        }
        if (activeDetail && !mountedChats.some((d) => d.bot.id === activeDetail.bot.id)) {
          mountedChats.push(activeDetail);
        }
        const activeVoiceBotSummary = activeVoiceCall
          ? (listData?.bots ?? []).find((b) => b.id === activeVoiceCall.botId) ??
            voiceCallDetail?.bot ??
            null
          : null;
        return mountedChats.map((chatDetail) => {
          const isVisible = !activeGroup && activeDetail?.bot.id === chatDetail.bot.id;
          const isOtherVoice = Boolean(
            activeVoiceCall &&
              activeVoiceBotSummary &&
              activeVoiceCall.botId !== chatDetail.bot.id,
          );
          return (
            <div
              key={`chat-${chatDetail.bot.id}`}
              data-bot-canvas-paused={isVisible ? undefined : "true"}
              aria-hidden={isVisible ? undefined : true}
              className={
                isVisible
                  ? "absolute inset-0 z-10 h-full w-full"
                  : "pointer-events-none fixed inset-0 -z-10 hidden h-full w-full"
              }
            >
              <BotChatView
                detail={chatDetail}
                isBackgroundVoiceHost={!isVisible}
                onBack={() => {
                  setActiveDetail(null);
                  void refreshList(true);
                }}
                onDetailChange={(next) => {
                  if (activeVoiceCall?.botId === next.bot.id) {
                    setVoiceCallDetail(next);
                  }
                  if (activeDetailIdRef.current === next.bot.id) {
                    setActiveDetail(next);
                    void refreshList(true);
                  } else {
                    void botsApi
                      .markUnread(next.bot.id)
                      .catch(() => {})
                      .finally(() => {
                        void refreshList(true);
                      });
                  }
                }}
                onSendStarted={() => {
                  void refreshList(true);
                }}
                onOpenProfile={(tab) => setProfileState({ open: true, tab })}
                onOpenConnectors={() => setConnectorsOpen(true)}
                onDeleted={() => {
                  if (activeVoiceCall?.botId === chatDetail.bot.id) {
                    stopBotListening();
                    stopBotSpeech();
                    clearLiveVoiceTelemetry(chatDetail.bot.id);
                    setActiveVoiceCall(null);
                    setVoiceCallDetail(null);
                  }
                  if (activeDetailIdRef.current === chatDetail.bot.id) {
                    setActiveDetail(null);
                  }
                  setProfileState({ open: false, tab: "soul" });
                  void refreshList();
                }}
                initialDraft={isVisible ? pendingPromptText : null}
                onInitialDraftConsumed={() => setPendingPromptText(null)}
                activeVoiceCallStartedAt={
                  activeVoiceCall?.botId === chatDetail.bot.id
                    ? activeVoiceCall.startedAtMs
                    : null
                }
                otherActiveVoiceCall={
                  isOtherVoice && activeVoiceCall && activeVoiceBotSummary
                    ? {
                        bot: activeVoiceBotSummary,
                        startedAtMs: activeVoiceCall.startedAtMs,
                        elapsedSecs: voiceCallBadgeSecs,
                      }
                    : null
                }
                onReturnToVoiceCall={
                  activeVoiceCall ? () => void openBotChat(activeVoiceCall.botId) : undefined
                }
                onVoiceCallStateChange={(botId, startedAtMs) => {
                  if (startedAtMs) {
                    setActiveVoiceCall({ botId, startedAtMs });
                    if (activeDetailIdRef.current === botId && activeDetail) {
                      setVoiceCallDetail(activeDetail);
                    }
                  } else {
                    setActiveVoiceCall((cur) => (cur && cur.botId === botId ? null : cur));
                  }
                }}
              />
            </div>
          );
        });
      })()}

      {/* Active Group Chat OR Clean Bots Home List (hidden when a BotChatView is visible) */}
      <AnimatePresence mode="wait">
        {activeGroup ? (
          <motion.div
            key={`group-${activeGroup.group.id}`}
            initial={{ opacity: 0, x: 24 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: 24 }}
            transition={botSprings.sheet}
            className="h-full w-full"
          >
            <BotGroupChatView
              detail={activeGroup}
              onBack={() => {
                setActiveGroup(null);
                void refreshList();
              }}
              onDetailChange={(next) => setActiveGroup(next)}
              onDeleted={() => {
                setActiveGroup(null);
                void refreshList();
              }}
              onOpenConnectors={() => setConnectorsOpen(true)}
              onOpenCoordinatorSkills={(botId) => {
                void openBotProfileTab(botId, "skills");
              }}
              otherActiveVoiceCall={
                activeVoiceCall
                  ? (() => {
                      const vb =
                        (listData?.bots ?? []).find((b) => b.id === activeVoiceCall.botId) ??
                        voiceCallDetail?.bot;
                      return vb
                        ? {
                            bot: vb,
                            startedAtMs: activeVoiceCall.startedAtMs,
                            elapsedSecs: voiceCallBadgeSecs,
                          }
                        : null;
                    })()
                  : null
              }
              onReturnToVoiceCall={
                activeVoiceCall ? () => void openBotChat(activeVoiceCall.botId) : undefined
              }
            />
          </motion.div>
        ) : activeDetail ? null : (
          <motion.div
            key="bots-home-list"
            initial={{ opacity: 0, x: -16 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -16 }}
            transition={botSprings.sheet}
            className="relative flex h-full w-full flex-col"
            data-testid="bots-home-list"
            data-android-ime-stage="true"
            data-bot-canvas-paused={isHomeCoveredByFullSheet ? "true" : undefined}
          >
            {/* Top Bar: switches seamlessly between Search Category Filter Pills and Bots Home Header */}
            {searchModeOpen ? (
              <div
                data-testid="bots-search-categories"
                className="flex shrink-0 items-center gap-2 overflow-x-auto px-4 pt-3 pb-2.5 no-scrollbar"
              >
                {BOT_SEARCH_CATEGORIES.map((cat) => {
                  const active = searchCategory === cat.id;
                  return (
                    <motion.button
                      key={cat.id}
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={() => setSearchCategory(cat.id)}
                      data-testid={`bots-search-cat-${cat.id}`}
                      className={`shrink-0 whitespace-nowrap rounded-full px-4 py-2 text-[14.5px] font-medium transition-colors ${
                        active
                          ? "border border-violet-500/30 bg-violet-600/12 text-violet-700 shadow-2xs dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                          : "bg-surface/90 text-foreground hover:bg-surface"
                      }`}
                    >
                      {cat.label}
                    </motion.button>
                  );
                })}
              </div>
            ) : (
              <div className="flex shrink-0 items-center justify-between px-4 pt-3 pb-2.5">
                <div className="flex items-center gap-2 min-w-0">
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.92 }}
                    onClick={onClose}
                    aria-label="Back to AndroidCode"
                    data-testid="bots-home-close"
                    className="flex size-10 shrink-0 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,0.05)]"
                  >
                    <ChevronLeft className="size-5" />
                  </motion.button>

                  {activeFilterLabel ? (
                    <button
                      type="button"
                      onClick={() => setActiveTeamFilter("all")}
                      className="ml-1 inline-flex max-w-[175px] items-center gap-1.5 truncate rounded-full border border-border/80 bg-card px-3 py-1.5 text-xs font-semibold text-foreground"
                    >
                      <span className="truncate">{activeFilterLabel}</span>
                      <X className="size-3 shrink-0 text-foreground-subtle" />
                    </button>
                  ) : null}
                </div>

                <div className="flex items-center gap-2 shrink-0">
                  {activeVoiceCall &&
                  !pinnedBots.some((b) => b.id === activeVoiceCall.botId) &&
                  !regularBots.some((b) => b.id === activeVoiceCall.botId) ? (
                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.92 }}
                      onClick={() => void openBotChat(activeVoiceCall.botId)}
                      aria-label="Return to active voice chat"
                      data-testid="bots-home-active-call-pill"
                      className="flex h-10 items-center justify-center rounded-full bg-emerald-600 px-3.5 text-[14px] font-semibold text-white shadow-sm tabular-nums"
                    >
                      {formatCallDuration(voiceCallBadgeSecs)}
                    </motion.button>
                  ) : null}

                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.9 }}
                    onClick={() => setCreateOpen(true)}
                    aria-label="New Bot"
                    data-testid="bots-home-create-btn"
                    className="flex size-10 shrink-0 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,0.05)]"
                  >
                    <Plus className="size-5" />
                  </motion.button>

                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.9 }}
                    onClick={() => setConnectorsOpen(true)}
                    aria-label="App Connectors"
                    data-testid="bots-home-connectors-btn"
                    className="flex size-10 shrink-0 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,0.05)]"
                  >
                    <Plug2 className="size-[19px]" />
                  </motion.button>

                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.9 }}
                    onClick={() => setHubOpen(true)}
                    aria-label="Workspace Hub & Filters"
                    data-testid="bots-dnd-pill"
                    className={`relative flex size-10 shrink-0 items-center justify-center rounded-full border shadow-[0_1px_3px_rgba(0,0,0,0.05)] ${
                      listData?.dnd.active
                        ? "border-amber-500/45 bg-amber-500/12 text-amber-500"
                        : "border-border/75 bg-card text-foreground"
                    }`}
                  >
                    {listData?.dnd.active ? (
                      <BellOff className="size-[18px]" />
                    ) : (
                      <BotHubSlidersIcon className="size-[19px]" />
                    )}
                    {activeTeamFilter !== "all" ? (
                      <span className="absolute -top-0.5 -right-0.5 size-2.5 rounded-full bg-violet-500 ring-2 ring-background" />
                    ) : null}
                  </motion.button>

                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.9 }}
                    onClick={() => setSettingsOpen(true)}
                    aria-label="Bots Settings"
                    data-testid="bots-home-settings-btn"
                    className="relative flex size-10 shrink-0 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,0.05)]"
                  >
                    <BotSettingsCogIcon className="size-[19px]" />
                    {botSoundPrefs.mutedBotIds.length > 0 ? (
                      <span
                        data-testid="bots-home-settings-muted-dot"
                        className="absolute -top-0.5 -right-0.5 size-2.5 rounded-full bg-rose-500 ring-2 ring-background"
                      />
                    ) : null}
                  </motion.button>
                </div>
              </div>
            )}

            {/* Main Scrollable Content: Categorized Search Results OR Bots Home List */}
            {searchModeOpen ? (
              <div
                ref={searchResultsRef}
                data-testid="bots-search-results"
                className="flex-1 overflow-y-auto px-4 pt-1 pb-24"
                onPointerMove={(e) => handleListTouchOrHoverMove(e.clientX, e.clientY)}
                onTouchMove={(e) => {
                  const t = e.touches[0];
                  if (t) handleListTouchOrHoverMove(t.clientX, t.clientY);
                }}
                onPointerLeave={releaseGlideGaze}
                onTouchEnd={releaseGlideGaze}
                onTouchCancel={releaseGlideGaze}
              >
                {(() => {
                  const q = search.trim().toLowerCase();
                  const localBots = (listData?.bots ?? []).filter(
                    (b) =>
                      !b.hidden &&
                      (!q ||
                        b.name.toLowerCase().includes(q) ||
                        b.description.toLowerCase().includes(q) ||
                        b.botKey.toLowerCase().includes(q)),
                  );
                  const botsToShow =
                    searchResults.bots.length > 0 && q
                      ? searchResults.bots.map((rb) => {
                          const full = botsById.get(rb.id);
                          return {
                            id: rb.id,
                            botKey: full?.botKey ?? rb.botKey ?? rb.id,
                            name: rb.name,
                            description: rb.description,
                            avatarShape: rb.avatarShape,
                            avatarColor: rb.avatarColor,
                            avatarImageUrl: full?.avatarImageUrl,
                            paused: rb.paused,
                          };
                        })
                      : localBots.map((b) => ({
                          id: b.id,
                          botKey: b.botKey,
                          name: b.name,
                          description: b.description,
                          avatarShape: b.avatarShape,
                          avatarColor: b.avatarColor,
                          avatarImageUrl: b.avatarImageUrl,
                          paused: b.paused,
                        }));

                  const groupsToShow =
                    searchResults.groups.length > 0
                      ? searchResults.groups
                      : (listData?.groups ?? []).filter(
                          (g) => !q || g.title.toLowerCase().includes(q),
                        );

                  const showBots = searchCategory === "all" || searchCategory === "bots";
                  const showGroups = searchCategory === "all" || searchCategory === "groups";
                  const showMessages =
                    searchCategory === "messages" || (searchCategory === "all" && q.length > 0);
                  const showFiles =
                    searchCategory === "files" || (searchCategory === "all" && q.length > 0);
                  const showRoutines =
                    searchCategory === "routines" || (searchCategory === "all" && q.length > 0);

                  const totalItems =
                    (showBots ? botsToShow.length : 0) +
                    (showGroups ? groupsToShow.length : 0) +
                    (showMessages ? searchResults.messages.length : 0) +
                    (showFiles ? searchResults.files.length : 0) +
                    (showRoutines ? searchResults.schedules.length : 0);

                  if (totalItems === 0 && !searchLoading) {
                    const emptyLabel =
                      searchCategory === "messages"
                        ? "No matching messages"
                        : searchCategory === "groups"
                          ? "No group chats found"
                          : searchCategory === "files"
                            ? "No files found"
                            : searchCategory === "routines"
                              ? "No routines found"
                              : "No results found";
                    return (
                      <div className="flex flex-col items-center justify-center py-16 text-center">
                        <Search className="size-8 text-foreground-subtle/40" />
                        <p className="mt-3 text-sm font-medium text-foreground-subtle">
                          {emptyLabel}
                        </p>
                        {q ? (
                          <p className="mt-1 text-xs text-foreground-subtle/70">
                            Try a different keyword or switch category above.
                          </p>
                        ) : null}
                      </div>
                    );
                  }

                  return (
                    <div className="space-y-1">
                      {/* Bots rows: [Living Mascot] [Name] ... [Bot] */}
                      {showBots
                        ? botsToShow.map((b) => (
                            <button
                              key={`s-bot-${b.id}`}
                              type="button"
                              data-testid={`bots-search-item-bot-${b.botKey}`}
                              data-bot-touch-id={b.id}
                              onClick={() => {
                                closeSearchMode();
                                void openBotChat(b.id);
                              }}
                              className="flex w-full items-center gap-4 rounded-2xl px-1.5 py-3 text-left transition-colors active:bg-surface hover:bg-surface/70"
                            >
                              <div className="shrink-0">
                                <BotMascotAvatar
                                  botId={b.id}
                                  shape={b.avatarShape}
                                  color={b.avatarColor}
                                  imageUrl={b.avatarImageUrl}
                                  size={46}
                                  mood={b.paused ? "paused" : "idle"}
                                  seed={b.botKey}
                                />
                              </div>
                              <div className="min-w-0 flex-1">
                                <div className="truncate text-[16px] font-medium tracking-[-0.01em] text-foreground">
                                  {b.name}
                                </div>
                                {q && b.description ? (
                                  <div className="mt-0.5 truncate text-[13px] text-foreground-subtle">
                                    {b.description}
                                  </div>
                                ) : null}
                              </div>
                              <span className="shrink-0 text-[13.5px] font-normal text-foreground-subtle/65">
                                Bot
                              </span>
                            </button>
                          ))
                        : null}

                      {/* Group Chats rows */}
                      {showGroups
                        ? groupsToShow.map((g) => {
                            const firstTwo = g.memberBotIds
                              .map((id) => botsById.get(id))
                              .filter((m): m is BotSummary => Boolean(m))
                              .slice(0, 2);
                            return (
                              <button
                                key={`s-grp-${g.id}`}
                                type="button"
                                data-testid={`bots-search-item-group-${g.id}`}
                                onClick={() => {
                                  closeSearchMode();
                                  void openGroupChat(g.id);
                                }}
                                className="flex w-full items-center gap-4 rounded-2xl px-1.5 py-3 text-left transition-colors active:bg-surface hover:bg-surface/70"
                              >
                                <div className="relative flex size-[46px] shrink-0 items-center justify-center">
                                  {firstTwo.length >= 2 && firstTwo[0] && firstTwo[1] ? (
                                    <>
                                      <div className="absolute top-0 left-0">
                                        <BotMascotAvatar
                                          botId={firstTwo[0].id}
                                          shape={firstTwo[0].avatarShape}
                                          color={firstTwo[0].avatarColor}
                                          size={28}
                                          mood={firstTwo[0].paused ? "paused" : "idle"}
                                          seed={`sgrp-${g.id}-0`}
                                        />
                                      </div>
                                      <div className="absolute right-0 bottom-0">
                                        <BotMascotAvatar
                                          botId={firstTwo[1].id}
                                          shape={firstTwo[1].avatarShape}
                                          color={firstTwo[1].avatarColor}
                                          size={28}
                                          mood={firstTwo[1].paused ? "paused" : "idle"}
                                          seed={`sgrp-${g.id}-1`}
                                        />
                                      </div>
                                    </>
                                  ) : (
                                    <div className="flex size-11 items-center justify-center rounded-full bg-surface text-foreground-subtle">
                                      <MessagesSquare className="size-5" />
                                    </div>
                                  )}
                                </div>
                                <div className="min-w-0 flex-1">
                                  <div className="truncate text-[16px] font-medium tracking-[-0.01em] text-foreground">
                                    {g.title}
                                  </div>
                                  <div className="mt-0.5 truncate text-[13px] text-foreground-subtle">
                                    {firstTwo.map((m) => m.name).join(", ") ||
                                      `${g.memberBotIds.length} bots`}
                                  </div>
                                </div>
                                <span className="shrink-0 text-[13.5px] font-normal text-foreground-subtle/65">
                                  Group
                                </span>
                              </button>
                            );
                          })
                        : null}

                      {/* Messages rows */}
                      {showMessages
                        ? searchResults.messages.map((m) => {
                            const matchedBot = botsById.get(m.botId);
                            return (
                              <button
                                key={`s-msg-${m.msgId}`}
                                type="button"
                                data-testid={`bots-search-item-msg-${m.msgId}`}
                                onClick={() => {
                                  closeSearchMode();
                                  void openBotChat(m.botId);
                                }}
                                className="flex w-full items-center gap-3.5 rounded-2xl px-1.5 py-3 text-left transition-colors active:bg-surface hover:bg-surface/70"
                              >
                                <div className="shrink-0">
                                  <BotMascotAvatar
                                    botId={m.botId}
                                    shape={matchedBot?.avatarShape ?? m.avatarShape ?? "circle"}
                                    color={matchedBot?.avatarColor ?? m.avatarColor ?? "#8B5CF6"}
                                    imageUrl={matchedBot?.avatarImageUrl}
                                    size={40}
                                    mood="still"
                                    seed={`smsg-${m.botId}`}
                                  />
                                </div>
                                <div className="min-w-0 flex-1">
                                  <div className="flex items-center gap-2">
                                    <span className="truncate text-[15px] font-medium text-foreground">
                                      {m.botName || matchedBot?.name || "Bot"}
                                    </span>
                                    <span className="shrink-0 text-[11.5px] text-foreground-subtle/70 tabular-nums">
                                      {formatRelativeTimeVi(m.createdAtMs)}
                                    </span>
                                  </div>
                                  <div className="mt-0.5 truncate text-[13.5px] text-foreground-subtle">
                                    {cleanPreviewText(m.snippet)}
                                  </div>
                                </div>
                                <span className="shrink-0 text-[13.5px] font-normal text-foreground-subtle/65">
                                  Message
                                </span>
                              </button>
                            );
                          })
                        : null}

                      {/* Files / Library Artifacts rows */}
                      {showFiles
                        ? searchResults.files.map((f) => (
                            <button
                              key={`s-file-${f.id}`}
                              type="button"
                              data-testid={`bots-search-item-file-${f.id}`}
                              onClick={() => {
                                closeSearchMode();
                                void openBotProfileTab(f.botId, "library");
                              }}
                              className="flex w-full items-center gap-3.5 rounded-2xl px-1.5 py-3 text-left transition-colors active:bg-surface hover:bg-surface/70"
                            >
                              <div className="flex size-11 shrink-0 items-center justify-center rounded-2xl border border-border/70 bg-surface text-foreground-subtle">
                                <FileText className="size-5" />
                              </div>
                              <div className="min-w-0 flex-1">
                                <div className="truncate text-[15px] font-medium text-foreground">
                                  {f.title || f.pathOrRef || "Untitled file"}
                                </div>
                                <div className="mt-0.5 truncate text-[13px] text-foreground-subtle">
                                  {f.botName}
                                  {f.summary ? ` · ${f.summary}` : ""}
                                </div>
                              </div>
                              <span className="shrink-0 text-[13.5px] font-normal text-foreground-subtle/65">
                                File
                              </span>
                            </button>
                          ))
                        : null}

                      {/* Routines / Schedules rows */}
                      {showRoutines
                        ? searchResults.schedules.map((s) => (
                            <button
                              key={`s-sched-${s.id}`}
                              type="button"
                              data-testid={`bots-search-item-routine-${s.id}`}
                              onClick={() => {
                                closeSearchMode();
                                void openBotProfileTab(s.botId, "schedules");
                              }}
                              className="flex w-full items-center gap-3.5 rounded-2xl px-1.5 py-3 text-left transition-colors active:bg-surface hover:bg-surface/70"
                            >
                              <div className="flex size-11 shrink-0 items-center justify-center rounded-2xl border border-border/70 bg-surface text-foreground-subtle">
                                <CalendarClock className="size-5" />
                              </div>
                              <div className="min-w-0 flex-1">
                                <div className="truncate text-[15px] font-medium text-foreground">
                                  {s.title}
                                </div>
                                <div className="mt-0.5 truncate text-[13px] text-foreground-subtle">
                                  {s.botName} · <span className="font-mono text-[12px]">{s.cronExpr}</span>
                                </div>
                              </div>
                              <span className="shrink-0 text-[13.5px] font-normal text-foreground-subtle/65">
                                Routine
                              </span>
                            </button>
                          ))
                        : null}
                    </div>
                  );
                })()}
              </div>
            ) : (
            <div
              className="flex-1 overflow-y-auto px-3 pt-1 pb-28"
              data-v4-timeline-scroll="true"
              onScroll={() => {
                if (pinnedPreview) setPinnedPreview(null);
              }}
              onPointerMove={(e) => handleListTouchOrHoverMove(e.clientX, e.clientY, false)}
              onTouchMove={(e) => {
                const t = e.touches[0];
                if (t) {
                  clearLongPress();
                  handlePinnedTouchMove(t.clientX, t.clientY);
                  handleListTouchOrHoverMove(t.clientX, t.clientY, true);
                }
              }}
              onPointerLeave={releaseGlideGaze}
              onTouchEnd={releaseGlideGaze}
              onTouchCancel={releaseGlideGaze}
            >
              {visibleBots.length === 0 && filteredGroups.length === 0 && !loading ? (
                <div className="mx-auto mt-16 flex max-w-xs flex-col items-center text-center">
                  <BotMascotAvatar
                    shape="starburst"
                    color="#8B5CF6"
                    size={84}
                    mood="idle"
                    interactive
                  />
                  <h3 className="mt-4 text-base font-semibold text-foreground">
                    {search.trim()
                      ? "No matching bots found"
                      : activeFilterLabel
                        ? `No bots in ${activeFilterLabel}`
                        : "Create your first Bot"}
                  </h3>
                  <p className="mt-1 text-xs text-foreground-subtle leading-relaxed">
                    Combine custom Soul, long-term memory, App Connectors, and Marketplace plugins.
                  </p>
                  <div className="mt-5 flex gap-2">
                    <button
                      type="button"
                      onClick={() => setCreateOpen(true)}
                      className="rounded-full bg-violet-600 px-4 py-2 text-xs font-semibold text-white shadow-xs"
                    >
                      + New Bot
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setMarketplaceTargetBot(null);
                        setMarketplaceOpen(true);
                      }}
                      className="rounded-full border border-border bg-card px-4 py-2 text-xs font-semibold text-foreground"
                    >
                      Browse Templates
                    </button>
                  </div>
                </div>
              ) : (
                <div className="space-y-0.5">
                  {/* Pinned Bots Large Top Showcase Grid (adaptive width so full name shows when space allows) */}
                  {pinnedBots.length > 0 ? (
                    <div
                      data-testid="bots-pinned-showcase"
                      className="flex flex-wrap items-start justify-center gap-x-2 gap-y-4 px-2 pt-2 pb-4"
                    >
                      {pinnedBots.map((bot, idx) => (
                        <PinnedBotShowcaseTile
                          key={bot.id}
                          bot={bot}
                          idx={idx}
                          totalPinned={pinnedBots.length}
                          isPreviewActive={
                            pinnedPreview?.bot.id === bot.id ||
                            actionMenu?.bot.id === bot.id
                          }
                          voiceCallElapsedSecs={
                            activeVoiceCall?.botId === bot.id ? voiceCallBadgeSecs : null
                          }
                          onStartTouchPress={(el, x, y) => handlePinnedTouchStart(bot, el, x, y)}
                          onMoveTouchPress={handlePinnedTouchMove}
                          onEndTouchPress={handlePinnedTouchEnd}
                          onHoverEnter={(el) => handlePinnedHoverEnter(bot, el)}
                          onHoverLeave={handlePinnedHoverLeave}
                          onOpenActions={(el) => openActionMenuForElement(bot, el)}
                          onClick={() => {
                            if (longPressFiredRef.current) {
                              longPressFiredRef.current = false;
                              previewHoldFiredRef.current = false;
                              return;
                            }
                            if (previewHoldFiredRef.current) {
                              previewHoldFiredRef.current = false;
                              return;
                            }
                            dismissHomePopovers();
                            void openBotChat(bot.id);
                          }}
                        />
                      ))}
                    </div>
                  ) : null}

                  {/* Regular Bot Rows */}
                  {regularBots.map((bot, idx) => (
                    <RegularBotListRow
                      key={bot.id}
                      bot={bot}
                      idx={idx}
                      voiceCallElapsedSecs={
                        activeVoiceCall?.botId === bot.id ? voiceCallBadgeSecs : null
                      }
                      onStartLongPress={(el) => startRowLongPress(bot, el)}
                      onClearLongPress={clearLongPress}
                      onOpenActions={(el) => openActionMenuForElement(bot, el)}
                      onClick={() => {
                        if (longPressFiredRef.current) {
                          longPressFiredRef.current = false;
                          return;
                        }
                        dismissHomePopovers();
                        void openBotChat(bot.id);
                      }}
                    />
                  ))}

                  {/* Multi-Bot Group Chats integrated cleanly in the same calm list rhythm */}
                  {filteredGroups.length > 0 ? (
                    <div className="pt-3">
                      <div className="px-3 pb-1.5 text-[11px] font-semibold tracking-wider text-foreground-subtle/70 uppercase">
                        Group Chats
                      </div>
                      {filteredGroups.map((g) => {
                        const firstTwo = g.memberBotIds
                          .map((id) => botsById.get(id))
                          .filter((b): b is BotSummary => Boolean(b))
                          .slice(0, 2);
                        return (
                          <button
                            key={g.id}
                            type="button"
                            onClick={() => void openGroupChat(g.id)}
                            data-testid={`bots-group-pill-${g.id}`}
                            data-bot-touch-id={firstTwo.map((b) => b.id).join(",")}
                            className="flex w-full items-center gap-4 rounded-2xl px-2.5 py-3 text-left transition-colors active:bg-surface hover:bg-surface/70"
                          >
                            <div className="relative flex size-12 shrink-0 items-center justify-center">
                              {firstTwo.length >= 2 && firstTwo[0] && firstTwo[1] ? (
                                <>
                                  <div className="absolute top-0 left-0">
                                    <BotMascotAvatar
                                      botId={firstTwo[0].id}
                                      shape={firstTwo[0].avatarShape}
                                      color={firstTwo[0].avatarColor}
                                      size={30}
                                      mood={firstTwo[0].paused ? "paused" : "idle"}
                                      seed={`grp-${g.id}-0`}
                                    />
                                  </div>
                                  <div className="absolute right-0 bottom-0">
                                    <BotMascotAvatar
                                      botId={firstTwo[1].id}
                                      shape={firstTwo[1].avatarShape}
                                      color={firstTwo[1].avatarColor}
                                      size={30}
                                      mood={firstTwo[1].paused ? "paused" : "idle"}
                                      seed={`grp-${g.id}-1`}
                                    />
                                  </div>
                                </>
                              ) : (
                                <div className="flex size-11 items-center justify-center rounded-full bg-surface text-foreground-subtle">
                                  <MessagesSquare className="size-5" />
                                </div>
                              )}
                            </div>
                            <div className="min-w-0 flex-1">
                              <div className="flex items-baseline justify-between gap-2">
                                <span className="truncate text-[15px] font-medium tracking-[-0.01em] text-foreground">
                                  {g.title}
                                </span>
                                <span className="shrink-0 text-[12px] text-foreground-subtle/75 tabular-nums">
                                  {g.memberBotIds.length} bots
                                </span>
                              </div>
                              <p className="mt-0.5 truncate text-[13.5px] text-foreground-subtle">
                                {firstTwo.map((b) => b.name).join(", ") || "Multi-Bot room"}
                              </p>
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  ) : null}

                  {/* Hidden Bots Collapsible Drawer */}
                  {hiddenBots.length > 0 ? (
                    <div className="pt-3 px-1">
                      <button
                        type="button"
                        onClick={() => setShowHiddenBots((v) => !v)}
                        className="flex w-full items-center justify-between rounded-2xl border border-dashed border-border/75 bg-card/50 px-3.5 py-2.5 text-xs font-medium text-foreground-subtle"
                      >
                        <span className="flex items-center gap-1.5">
                          <EyeOff className="size-3.5" /> Hidden bots ({hiddenBots.length})
                        </span>
                        <ChevronDown
                          className={`size-4 transition-transform ${showHiddenBots ? "rotate-180" : ""}`}
                        />
                      </button>
                      {showHiddenBots ? (
                        <div className="mt-1.5 space-y-1">
                          {hiddenBots.map((hb) => (
                            <button
                              key={hb.id}
                              type="button"
                              onClick={() => void openBotChat(hb.id)}
                              className="flex w-full items-center gap-3 rounded-2xl px-3 py-2 text-left opacity-80 hover:bg-surface hover:opacity-100"
                            >
                              <BotMascotAvatar
                                shape={hb.avatarShape}
                                color={hb.avatarColor}
                                size={36}
                                mood={hb.paused ? "paused" : "idle"}
                                seed={hb.botKey}
                              />
                              <div className="min-w-0 flex-1">
                                <div className="truncate text-sm font-semibold text-foreground">
                                  {hb.name}
                                </div>
                                <div className="truncate text-xs text-foreground-subtle">
                                  {hb.description || "Hidden bot"}
                                </div>
                              </div>
                            </button>
                          ))}
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </div>
              )}
            </div>
            )}

            {/* Bottom Floating Bar: stays mounted & focused across Bots Home <-> Search Mode so Gboard glides cleanly */}
            <div
              data-v4-composer-dock="true"
              data-ac-ime-glide="true"
              className="pointer-events-none absolute inset-x-0 bottom-0 z-20 bg-gradient-to-t from-background via-background/95 to-transparent px-4 pt-4 pb-3.5"
            >
              <div className="pointer-events-auto flex items-center gap-2">
                {!searchModeOpen ? (
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.9 }}
                    onClick={() => {
                      setMarketplaceTargetBot(null);
                      setMarketplaceOpen(true);
                    }}
                    aria-label="Open Bot Marketplace"
                    data-testid="bots-home-marketplace-btn"
                    className="flex size-12 shrink-0 items-center justify-center rounded-full border border-border/80 bg-card text-foreground shadow-[0_2px_10px_rgba(0,0,0,0.06)]"
                  >
                    <BotAppsGridPlusIcon className="size-[22px]" />
                  </motion.button>
                ) : null}

                <div className="relative flex h-12 flex-1 items-center rounded-full border border-border/80 bg-card/98 px-4 shadow-[0_2px_10px_rgba(0,0,0,0.06)] backdrop-blur-md">
                  <Search
                    className="mr-2.5 size-[19px] shrink-0 text-foreground"
                    strokeWidth={2.1}
                  />
                  <input
                    ref={searchInputRef}
                    type="text"
                    enterKeyHint="search"
                    value={search}
                    onFocus={() => setSearchModeOpen(true)}
                    onClick={() => setSearchModeOpen(true)}
                    onChange={(e) => {
                      if (!searchModeOpen) setSearchModeOpen(true);
                      setSearch(e.target.value);
                    }}
                    onKeyDown={(e) => {
                      if (e.key === "Escape" && searchModeOpen) {
                        e.preventDefault();
                        closeSearchMode();
                      }
                    }}
                    placeholder="Search"
                    data-testid="bots-home-search-input"
                    className="min-w-0 flex-1 bg-transparent text-[16px] text-foreground placeholder:text-foreground-subtle/75 outline-none"
                  />
                  {search ? (
                    <button
                      type="button"
                      onClick={() => {
                        setSearch("");
                        searchInputRef.current?.focus();
                      }}
                      aria-label="Clear search"
                      className="ml-1.5 flex size-6 items-center justify-center rounded-full bg-surface text-foreground-subtle hover:text-foreground"
                    >
                      <X className="size-3.5" />
                    </button>
                  ) : null}
                </div>

                {searchModeOpen ? (
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.9 }}
                    onClick={closeSearchMode}
                    aria-label="Close search"
                    data-testid="bots-search-close-btn"
                    className="flex size-12 shrink-0 items-center justify-center rounded-full border border-border/80 bg-card text-foreground shadow-[0_2px_10px_rgba(0,0,0,0.06)]"
                  >
                    <X className="size-5" strokeWidth={2} />
                  </motion.button>
                ) : null}
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Organized Workspace Hub Sheet (opens when tapping `B` avatar circle) */}
      <AnimatePresence>
        {hubOpen ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[138] flex items-end justify-center bg-black/45 p-3 sm:items-center backdrop-blur-xs"
            onClick={() => setHubOpen(false)}
          >
            <motion.div
              initial={{ opacity: 0, y: 24, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 18, scale: 0.97 }}
              transition={botSprings.snappy}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-hub-sheet"
              className="w-full max-w-md max-h-[82vh] overflow-y-auto rounded-3xl border border-border bg-card p-4 shadow-xl space-y-4"
            >
              <div className="flex items-center justify-between">
                <div>
                  <h3 className="text-[16px] font-semibold text-foreground">Bots Hub</h3>
                  <p className="text-xs text-foreground-subtle">
                    {listData
                      ? `${listData.stats.active} active · ${listData.stats.installedPlugins} installed plugins`
                      : "Loading..."}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setHubOpen(false)}
                  aria-label="Close hub"
                  className="flex size-8 items-center justify-center rounded-full bg-surface text-foreground-subtle"
                >
                  <X className="size-4" />
                </button>
              </div>

              {/* Filter by View / Team */}
              <div className="space-y-2">
                <div className="text-[11px] font-semibold tracking-wider text-foreground-subtle uppercase">
                  View & Teams
                </div>
                <div className="flex flex-wrap gap-1.5">
                  <button
                    type="button"
                    onClick={() => {
                      setActiveTeamFilter("all");
                      setHubOpen(false);
                    }}
                    className={`rounded-full px-3 py-1.5 text-xs font-medium ${
                      activeTeamFilter === "all"
                        ? "border border-violet-500/30 bg-violet-600/12 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                        : "border border-border bg-background text-foreground"
                    }`}
                  >
                    All ({listData?.bots.length ?? 0})
                  </button>
                  <button
                    type="button"
                    data-testid="bots-filter-starred"
                    onClick={() => {
                      setActiveTeamFilter("starred");
                      setHubOpen(false);
                    }}
                    className={`inline-flex items-center gap-1 rounded-full px-3 py-1.5 text-xs font-medium ${
                      activeTeamFilter === "starred"
                        ? "bg-amber-500 text-white"
                        : "border border-border bg-background text-foreground"
                    }`}
                  >
                    <Star className="size-3" /> Pinned
                  </button>
                  {(listData?.teams ?? []).map((t) => (
                    <button
                      key={t.id}
                      type="button"
                      onClick={() => {
                        setActiveTeamFilter(t.id);
                        setHubOpen(false);
                      }}
                      className={`inline-flex items-center gap-1 rounded-full px-3 py-1.5 text-xs font-medium ${
                        activeTeamFilter === t.id
                          ? "border border-violet-500/30 bg-violet-600/12 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                          : "border border-border bg-background text-foreground"
                      }`}
                    >
                      <span>{t.emoji}</span>
                      <span>{t.name}</span>
                      <span className="opacity-65">({t.memberBotIds.length})</span>
                    </button>
                  ))}
                  <button
                    type="button"
                    data-testid="bots-create-team-btn"
                    onClick={() => {
                      setHubOpen(false);
                      setTeamName("");
                      setTeamEmoji("⚡");
                      setTeamMemberIds([]);
                      setTeamDialogOpen(true);
                    }}
                    className="inline-flex items-center gap-1 rounded-full border border-dashed border-border px-3 py-1.5 text-xs font-medium text-foreground-subtle hover:text-foreground"
                  >
                    <Users className="size-3" /> New Team
                  </button>
                </div>
              </div>

              {/* Workspace Tools (Wave C-3 capabilities organized cleanly) */}
              <div className="space-y-2">
                <div className="text-[11px] font-semibold tracking-wider text-foreground-subtle uppercase">
                  Tools & Crews
                </div>
                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    data-testid="bots-team-wizard-btn"
                    onClick={() => {
                      setHubOpen(false);
                      setWizardState({ open: true, tab: "wizard" });
                    }}
                    className="flex items-center gap-2.5 rounded-2xl border border-border/80 bg-background px-3 py-2.5 text-left text-xs font-semibold text-foreground hover:bg-surface"
                  >
                    <BotCrewIcon className="size-4 shrink-0 text-violet-500" />
                    <span>Crew Wizard</span>
                  </button>
                  <button
                    type="button"
                    data-testid="bots-shared-memory-btn"
                    onClick={() => {
                      setHubOpen(false);
                      setWizardState({ open: true, tab: "shared_memory" });
                    }}
                    className="flex items-center gap-2.5 rounded-2xl border border-border/80 bg-background px-3 py-2.5 text-left text-xs font-semibold text-foreground hover:bg-surface"
                  >
                    <Brain className="size-4 shrink-0 text-blue-500" />
                    <span>Shared Memory</span>
                  </button>
                  <button
                    type="button"
                    data-testid="bots-create-group-btn"
                    onClick={() => {
                      setHubOpen(false);
                      setGroupTitle("");
                      setGroupMemberIds((listData?.bots ?? []).slice(0, 2).map((b) => b.id));
                      setGroupCoordinatorId(
                        listData?.bots.find((b) => b.isPrimary)?.id ?? listData?.bots[0]?.id ?? "",
                      );
                      setGroupDialogOpen(true);
                    }}
                    className="flex items-center gap-2.5 rounded-2xl border border-border/80 bg-background px-3 py-2.5 text-left text-xs font-semibold text-foreground hover:bg-surface"
                  >
                    <MessagesSquare className="size-4 shrink-0 text-emerald-500" />
                    <span>New Group Chat</span>
                  </button>
                  <button
                    type="button"
                    data-testid="bots-hub-connectors-btn"
                    onClick={() => {
                      setHubOpen(false);
                      setConnectorsOpen(true);
                    }}
                    className="flex items-center gap-2.5 rounded-2xl border border-border/80 bg-background px-3 py-2.5 text-left text-xs font-semibold text-foreground hover:bg-surface"
                  >
                    <Plug2 className="size-4 shrink-0 text-primary" />
                    <span>App Connectors</span>
                  </button>
                  <button
                    type="button"
                    data-testid="bots-open-command-palette"
                    onClick={() => {
                      setHubOpen(false);
                      setPaletteOpen(true);
                    }}
                    className="col-span-2 flex items-center justify-center gap-2 rounded-2xl border border-border/80 bg-background px-3 py-2.5 text-xs font-semibold text-foreground hover:bg-surface"
                  >
                    <Search className="size-3.5 text-foreground-subtle" />
                    <span>Global Search (Messages, Schedules &amp; Memory)</span>
                  </button>
                </div>
              </div>

              {/* Do Not Disturb */}
              <div className="space-y-2">
                <div className="flex items-center justify-between text-[11px] font-semibold tracking-wider text-foreground-subtle uppercase">
                  <span>Do Not Disturb</span>
                  {listData?.dnd.active ? (
                    <span className="text-amber-500 normal-case">Active</span>
                  ) : null}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {(
                    [
                      ["off", "Off"],
                      ["1h", "1h"],
                      ["2h", "2h"],
                      ["until_8am", "Until 8 AM"],
                      ["manual", "Manual"],
                    ] as const
                  ).map(([preset, label]) => (
                    <button
                      key={preset}
                      type="button"
                      onClick={async () => {
                        await botsApi.setDnd({ preset });
                        await refreshList();
                        setHubOpen(false);
                      }}
                      className="rounded-full border border-border bg-background px-3 py-1.5 text-xs font-medium text-foreground hover:bg-surface"
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Quick Theme Switcher (Light / Dark / System — synced with Settings -> Appearance) */}
              <div className="space-y-2 border-t border-border/60 pt-3">
                <div className="text-[11px] font-semibold tracking-wider text-foreground-subtle uppercase">
                  Appearance
                </div>
                <div className="grid grid-cols-3 gap-1.5 rounded-2xl bg-surface p-1">
                  {(
                    [
                      ["zai-light", "Light", Sun],
                      ["zai-dark", "Dark", Moon],
                      ["system", "System", Monitor],
                    ] as const
                  ).map(([mode, label, Icon]) => {
                    const active =
                      theme === mode ||
                      (mode === "zai-light" && theme === "light") ||
                      (mode === "zai-dark" && theme === "dark");
                    return (
                      <button
                        key={mode}
                        type="button"
                        data-testid={`bots-hub-theme-${label.toLowerCase()}`}
                        onClick={() => setTheme(mode as Theme)}
                        className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-xs font-semibold transition-colors ${
                          active
                            ? "bg-card text-foreground shadow-2xs ring-1 ring-border/70"
                            : "text-foreground-subtle"
                        }`}
                      >
                        <Icon className="size-3.5" />
                        {label}
                      </button>
                    );
                  })}
                </div>
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Floating Home Feedback Toast */}
      <AnimatePresence>
        {homeToast ? (
          <motion.div
            key="bots-home-toast"
            initial={{ opacity: 0, y: -10, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -8, scale: 0.96 }}
            transition={botSprings.snappy}
            data-testid="bots-home-toast"
            className="pointer-events-none fixed top-16 left-1/2 z-[160] -translate-x-1/2 rounded-full border border-border/80 bg-card/96 px-4 py-2 text-[13px] font-medium text-foreground shadow-[0_12px_30px_-8px_rgba(0,0,0,0.18)] backdrop-blur-xl"
          >
            {homeToast}
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Pinned Bot Floating Session Preview Popover — Strictly Scoped to Bots Home (NEVER overlaps open chat!) */}
      <AnimatePresence>
        {!activeDetail && !activeGroup && !searchModeOpen && pinnedPreview ? (
          <>
            <div
              className="fixed inset-0 z-[134]"
              onClick={() => {
                previewHoldFiredRef.current = false;
                setPinnedPreview(null);
              }}
            />
            <motion.div
              key={`pinned-preview-${pinnedPreview.bot.id}`}
              initial={{ opacity: 0, y: -6, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -4, scale: 0.96 }}
              transition={botSprings.snappy}
              data-testid="bots-pinned-preview-popover"
              style={{
                left: pinnedPreview.left,
                top: pinnedPreview.top,
                width: pinnedPreview.width,
              }}
              onPointerEnter={(e) => {
                if (e.pointerType === "mouse") clearPinnedPreviewTimers();
              }}
              onPointerLeave={(e) => {
                if (e.pointerType === "mouse") handlePinnedHoverLeave();
              }}
              onClick={() => {
                const targetId = pinnedPreview.bot.id;
                dismissHomePopovers();
                void openBotChat(targetId);
              }}
              className="fixed z-[135] cursor-pointer rounded-2xl border border-border/80 bg-card/98 p-3.5 shadow-[0_12px_30px_-6px_rgba(20,20,19,0.16)] backdrop-blur-md space-y-1.5"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2">
                  <BotMascotAvatar
                    botId={pinnedPreview.bot.id}
                    shape={pinnedPreview.bot.avatarShape}
                    color={pinnedPreview.bot.avatarColor}
                    imageUrl={pinnedPreview.bot.avatarImageUrl}
                    size={18}
                    mood={pinnedPreview.bot.paused ? "paused" : "idle"}
                    seed={pinnedPreview.bot.botKey}
                  />
                  <span className="truncate text-[13.5px] font-medium tracking-[-0.01em] text-foreground">
                    {pinnedPreview.bot.name}
                  </span>
                </div>
                <button
                  type="button"
                  aria-label="Bot options"
                  data-testid="bots-pinned-preview-options"
                  onClick={(e) => {
                    e.stopPropagation();
                    const target = pinnedPreview.bot;
                    const anchor = e.currentTarget.closest<HTMLElement>("[data-testid='bots-pinned-preview-popover']");
                    openActionMenuForElement(target, anchor);
                  }}
                  className="flex size-6 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                >
                  <MoreHorizontal className="size-3.5" />
                </button>
              </div>
              <p className="line-clamp-2 text-[13px] leading-[1.48] text-foreground-subtle">
                {cleanPreviewText(
                  pinnedPreview.bot.lastMessagePreview ||
                    pinnedPreview.bot.description ||
                    "Tap to start chatting...",
                )}
              </p>
            </motion.div>
          </>
        ) : null}
      </AnimatePresence>

      {/* GrokBot 2-Page Long-Press Floating Context Menu (Page 1: Mark unread / Unpin / Share / Rename / Hide / More -> Page 2: Copy ID / Delete) */}
      <AnimatePresence>
        {!activeDetail && !activeGroup && !searchModeOpen && actionMenu ? (
          <>
            <motion.div
              key="bots-context-menu-backdrop"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.14 }}
              className="fixed inset-0 z-[138] bg-black/15 backdrop-blur-[1px]"
              onClick={() => setActionMenu(null)}
            />
            <motion.div
              key={`bots-context-menu-${actionMenu.bot.id}`}
              initial={{ opacity: 0, y: -8, scale: 0.94 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -6, scale: 0.94 }}
              transition={botSprings.snappy}
              data-testid="bots-context-menu"
              style={{
                left: actionMenu.left,
                top: actionMenu.top,
              }}
              onClick={(e) => e.stopPropagation()}
              className="fixed z-[139] w-[252px] overflow-hidden rounded-[24px] border border-border/75 bg-card/98 p-1.5 text-foreground shadow-[0_20px_52px_-12px_rgba(0,0,0,0.24)] backdrop-blur-xl"
            >
              {actionMenu.page === "main" ? (
                <div className="space-y-0.5" data-testid="bots-context-menu-main">
                  {/* 1. Mark as unread / Mark as read */}
                  <button
                    type="button"
                    data-testid="bots-ctx-mark-unread"
                    onClick={async () => {
                      const target = actionMenu.bot;
                      setActionMenu(null);
                      try {
                        if (target.isUnread) {
                          await botsApi.markRead(target.id);
                          flashHomeToast("Marked as read");
                        } else {
                          await botsApi.markUnread(target.id);
                          flashHomeToast("Marked as unread");
                        }
                        await refreshList();
                      } catch {
                        flashHomeToast("Failed to update status");
                      }
                    }}
                    className="flex min-h-[44px] w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal text-foreground transition-colors hover:bg-surface active:bg-surface"
                  >
                    <MessageSquareDot className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                    <span>{actionMenu.bot.isUnread ? "Mark as read" : "Mark as unread"}</span>
                  </button>

                  {/* 2. Unpin / Pin */}
                  <button
                    type="button"
                    data-testid="bots-ctx-toggle-pin"
                    onClick={async () => {
                      const target = actionMenu.bot;
                      setActionMenu(null);
                      const next = await botsApi.toggleStar(target.id, !target.isStarred);
                      setListData(next);
                      flashHomeToast(target.isStarred ? "Unpinned" : "Pinned to top");
                    }}
                    className="flex min-h-[44px] w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal text-foreground transition-colors hover:bg-surface active:bg-surface"
                  >
                    {actionMenu.bot.isStarred ? (
                      <PinOff className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                    ) : (
                      <Pin className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                    )}
                    <span>{actionMenu.bot.isStarred ? "Unpin" : "Pin"}</span>
                  </button>

                  {/* 3. Share as template... */}
                  <button
                    type="button"
                    data-testid="bots-ctx-share-template"
                    onClick={async () => {
                      const target = actionMenu.bot;
                      setActionMenu(null);
                      try {
                        const data = await botsApi.exportTemplate(target.id);
                        setHomeShareData({ bot: target, data, copied: false });
                      } catch {
                        flashHomeToast("Failed to export template");
                      }
                    }}
                    className="flex min-h-[44px] w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal text-foreground transition-colors hover:bg-surface active:bg-surface"
                  >
                    <Share className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                    <span>Share as template...</span>
                  </button>

                  {/* 4. Rename */}
                  <button
                    type="button"
                    data-testid="bots-ctx-rename"
                    onClick={() => {
                      const target = actionMenu.bot;
                      setActionMenu(null);
                      setHomeRenameTarget({ bot: target, draft: target.name, busy: false });
                    }}
                    className="flex min-h-[44px] w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal text-foreground transition-colors hover:bg-surface active:bg-surface"
                  >
                    <SquarePen className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                    <span>Rename</span>
                  </button>

                  {/* 5. Hide (Red destructive style matching screenshot) */}
                  <button
                    type="button"
                    data-testid="bots-ctx-hide"
                    onClick={async () => {
                      const target = actionMenu.bot;
                      setActionMenu(null);
                      try {
                        await botsApi.updateSurpassSettings({
                          botId: target.id,
                          hidden: !target.hidden,
                        });
                        await refreshList();
                        flashHomeToast(target.hidden ? "Bot restored" : "Bot hidden");
                      } catch {
                        flashHomeToast("Failed to update visibility");
                      }
                    }}
                    className={`flex min-h-[44px] w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal transition-colors ${
                      actionMenu.bot.hidden
                        ? "text-foreground hover:bg-surface active:bg-surface"
                        : "text-red-500 hover:bg-red-500/8 active:bg-red-500/12"
                    }`}
                  >
                    {actionMenu.bot.hidden ? (
                      <Eye className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                    ) : (
                      <EyeOff className="size-[19px] shrink-0 text-red-500" strokeWidth={1.8} />
                    )}
                    <span>{actionMenu.bot.hidden ? "Unhide" : "Hide"}</span>
                  </button>

                  {/* 6. More -> Page 2 */}
                  <button
                    type="button"
                    data-testid="bots-ctx-more"
                    onClick={() =>
                      setActionMenu((cur) => (cur ? { ...cur, page: "more" } : null))
                    }
                    className="flex min-h-[44px] w-full items-center justify-between gap-3 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal text-foreground transition-colors hover:bg-surface active:bg-surface"
                  >
                    <span className="flex items-center gap-3.5">
                      <MoreHorizontal className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                      <span>More</span>
                    </span>
                    <ChevronRight className="size-4 shrink-0 text-foreground-subtle/75" />
                  </button>
                </div>
              ) : (
                <div className="space-y-0.5" data-testid="bots-context-menu-more">
                  {/* Back Header: < More */}
                  <button
                    type="button"
                    data-testid="bots-ctx-more-back"
                    onClick={() =>
                      setActionMenu((cur) => (cur ? { ...cur, page: "main" } : null))
                    }
                    className="flex min-h-[44px] w-full items-center gap-3 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-medium text-foreground transition-colors hover:bg-surface active:bg-surface"
                  >
                    <ChevronLeft className="size-[18px] shrink-0 text-foreground-subtle" />
                    <span>More</span>
                  </button>

                  <div className="mx-2.5 my-1 h-px bg-border/60" />

                  {/* 1. Copy ID */}
                  <button
                    type="button"
                    data-testid="bots-ctx-copy-id"
                    onClick={() => {
                      const idToCopy = actionMenu.bot.id;
                      setActionMenu(null);
                      try {
                        void navigator.clipboard?.writeText(idToCopy);
                      } catch {
                        // fallback ignored
                      }
                      flashHomeToast("Copied Bot ID");
                    }}
                    className="flex min-h-[44px] w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal text-foreground transition-colors hover:bg-surface active:bg-surface"
                  >
                    <Copy className="size-[19px] shrink-0 text-foreground-subtle" strokeWidth={1.8} />
                    <span>Copy ID</span>
                  </button>

                  {/* 2. Delete (Red destructive) */}
                  <button
                    type="button"
                    data-testid="bots-ctx-delete"
                    onClick={() => {
                      const target = actionMenu.bot;
                      setActionMenu(null);
                      setHomeDeleteTarget({ bot: target, busy: false });
                    }}
                    className="flex min-h-[44px] w-full items-center gap-3.5 rounded-2xl px-3.5 py-2.5 text-left text-[15.5px] font-normal text-red-500 transition-colors hover:bg-red-500/8 active:bg-red-500/12"
                  >
                    <Trash2 className="size-[19px] shrink-0 text-red-500" strokeWidth={1.8} />
                    <span>Delete</span>
                  </button>
                </div>
              )}
            </motion.div>
          </>
        ) : null}
      </AnimatePresence>

      {/* Home Rename Bot Modal */}
      <AnimatePresence>
        {homeRenameTarget ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[150] flex items-center justify-center bg-black/45 p-5 backdrop-blur-xs"
            onClick={() => {
              if (!homeRenameTarget.busy) setHomeRenameTarget(null);
            }}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94, y: 12 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94 }}
              transition={botSprings.snappy}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-home-rename-modal"
              className="w-full max-w-sm rounded-3xl border border-border bg-card p-5 shadow-2xl space-y-4"
            >
              <div>
                <h3 className="text-base font-semibold text-foreground">Rename Bot</h3>
                <p className="mt-1 text-xs text-foreground-subtle">
                  Memories, routines, and chat history stay intact.
                </p>
              </div>
              <input
                type="text"
                autoFocus
                value={homeRenameTarget.draft}
                onChange={(e) =>
                  setHomeRenameTarget((cur) => (cur ? { ...cur, draft: e.target.value } : null))
                }
                onKeyDown={async (e) => {
                  if (e.key === "Enter" && homeRenameTarget.draft.trim() && !homeRenameTarget.busy) {
                    setHomeRenameTarget((cur) => (cur ? { ...cur, busy: true } : null));
                    try {
                      await botsApi.rename(homeRenameTarget.bot.id, homeRenameTarget.draft.trim());
                      setHomeRenameTarget(null);
                      await refreshList();
                      flashHomeToast("Renamed Bot");
                    } catch {
                      setHomeRenameTarget((cur) => (cur ? { ...cur, busy: false } : null));
                      flashHomeToast("Failed to rename Bot");
                    }
                  }
                }}
                data-testid="bots-home-rename-input"
                className="w-full rounded-2xl border border-border bg-background px-3.5 py-2.5 text-sm text-foreground outline-none focus:border-foreground/50"
              />
              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  disabled={homeRenameTarget.busy}
                  onClick={() => setHomeRenameTarget(null)}
                  className="rounded-full px-4 py-2 text-xs font-medium text-foreground-subtle"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={homeRenameTarget.busy || !homeRenameTarget.draft.trim()}
                  onClick={async () => {
                    const trimmed = homeRenameTarget.draft.trim();
                    if (!trimmed) return;
                    setHomeRenameTarget((cur) => (cur ? { ...cur, busy: true } : null));
                    try {
                      await botsApi.rename(homeRenameTarget.bot.id, trimmed);
                      setHomeRenameTarget(null);
                      await refreshList();
                      flashHomeToast("Renamed Bot");
                    } catch {
                      setHomeRenameTarget((cur) => (cur ? { ...cur, busy: false } : null));
                      flashHomeToast("Failed to rename Bot");
                    }
                  }}
                  data-testid="bots-home-rename-confirm"
                  className="rounded-full bg-violet-600 px-4 py-2 text-xs font-semibold text-white hover:bg-violet-700 disabled:opacity-40 dark:bg-violet-500"
                >
                  Save name
                </button>
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Home Delete Bot Confirmation Modal */}
      <AnimatePresence>
        {homeDeleteTarget ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[150] flex items-center justify-center bg-black/45 px-6 backdrop-blur-[2px]"
            onClick={() => {
              if (!homeDeleteTarget.busy) setHomeDeleteTarget(null);
            }}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94, y: 10 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94, y: 8 }}
              transition={botSprings.snappy}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-home-delete-modal"
              className="w-full max-w-[330px] rounded-[28px] border border-border/75 bg-card p-6 shadow-2xl"
            >
              <h3 className="text-[19px] font-semibold tracking-tight text-foreground">
                Delete {homeDeleteTarget.bot.name}?
              </h3>
              <p className="mt-2.5 text-[14.5px] leading-[1.52] text-foreground-subtle">
                This permanently deletes this Bot along with its conversation history, memories, and routines.
              </p>
              <div className="mt-6 flex items-center justify-end gap-5">
                <button
                  type="button"
                  disabled={homeDeleteTarget.busy}
                  onClick={() => setHomeDeleteTarget(null)}
                  data-testid="bots-home-delete-cancel"
                  className="text-[15px] font-medium text-foreground-subtle hover:text-foreground"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={homeDeleteTarget.busy}
                  onClick={async () => {
                    const target = homeDeleteTarget.bot;
                    setHomeDeleteTarget((cur) => (cur ? { ...cur, busy: true } : null));
                    try {
                      await botsApi.delete(target.id);
                      setHomeDeleteTarget(null);
                      await refreshList();
                      flashHomeToast(`Deleted ${target.name}`);
                    } catch {
                      setHomeDeleteTarget((cur) => (cur ? { ...cur, busy: false } : null));
                      flashHomeToast("Failed to delete Bot");
                    }
                  }}
                  data-testid="bots-home-delete-confirm"
                  className="text-[15px] font-semibold text-red-500 hover:opacity-80 disabled:opacity-40"
                >
                  {homeDeleteTarget.busy ? "Deleting..." : "Delete"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Home Share as Template Modal */}
      <AnimatePresence>
        {homeShareData ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[150] flex items-end sm:items-center justify-center bg-black/55 p-4 backdrop-blur-xs"
            onClick={() => setHomeShareData(null)}
          >
            <motion.div
              initial={{ opacity: 0, y: 24, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 16 }}
              transition={botSprings.sheet}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-home-share-modal"
              className="w-full max-w-md rounded-3xl border border-border bg-card p-5 shadow-2xl space-y-3.5"
            >
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <ShieldCheck className="size-5 text-emerald-500" />
                  <h3 className="text-base font-semibold text-foreground">
                    Share {homeShareData.bot.name} as template
                  </h3>
                </div>
                <button
                  type="button"
                  onClick={() => setHomeShareData(null)}
                  className="rounded-full p-1 text-foreground-subtle"
                >
                  <X className="size-4" />
                </button>
              </div>
              <p className="text-xs text-foreground-subtle leading-relaxed">
                Exports only the Bot blueprint (Instructions, Rules, Apps/Plugins, and routines). Chat history, private memories, and tokens are stripped automatically.
              </p>
              <pre className="max-h-44 overflow-auto rounded-2xl border border-border/70 bg-background p-3 font-mono text-[11px] text-foreground-subtle">
                {homeShareData.data.shareJson}
              </pre>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(homeShareData.data.shareJson);
                    setHomeShareData((cur) => (cur ? { ...cur, copied: true } : null));
                  }}
                  className="flex w-full items-center justify-center gap-2 rounded-full bg-violet-600 py-2.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                >
                  <Copy className="size-3.5" />
                  {homeShareData.copied ? "Copied JSON!" : "Copy JSON"}
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const res = await botsApi.exportCrewmateZip(homeShareData.bot.id);
                      const bin = atob(res.base64Zip);
                      const bytes = new Uint8Array(bin.length);
                      for (let i = 0; i < bin.length; i += 1) bytes[i] = bin.charCodeAt(i);
                      const blob = new Blob([bytes], { type: "application/zip" });
                      const url = URL.createObjectURL(blob);
                      const a = document.createElement("a");
                      a.href = url;
                      a.download = res.filename;
                      document.body.appendChild(a);
                      a.click();
                      document.body.removeChild(a);
                      setTimeout(() => URL.revokeObjectURL(url), 1000);
                    } catch {
                      flashHomeToast("Failed to export ZIP");
                    }
                  }}
                  className="flex w-full items-center justify-center gap-2 rounded-full bg-primary py-2.5 text-xs font-semibold text-primary-foreground"
                >
                  <Download className="size-3.5" />
                  Download .crewmate ZIP
                </button>
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Create / Manage Bot Team Dialog */}
      <AnimatePresence>
        {teamDialogOpen ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[140] flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs"
            onClick={() => setTeamDialogOpen(false)}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94, y: 12 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94 }}
              transition={botSprings.snappy}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-team-dialog"
              className="w-full max-w-sm rounded-3xl border border-border bg-card p-5 shadow-xl space-y-3.5"
            >
              <div className="flex items-center justify-between">
                <h3 className="text-base font-semibold text-foreground">Create Bot Team</h3>
                <button
                  type="button"
                  onClick={() => setTeamDialogOpen(false)}
                  className="rounded-full p-1 text-foreground-subtle"
                >
                  <X className="size-4" />
                </button>
              </div>
              <div className="flex gap-2">
                <input
                  value={teamEmoji}
                  onChange={(e) => setTeamEmoji(e.target.value)}
                  className="w-14 rounded-2xl border border-border bg-background px-2 py-2 text-center text-base"
                />
                <input
                  value={teamName}
                  onChange={(e) => setTeamName(e.target.value)}
                  placeholder="Team name (e.g., Research, DevOps)"
                  className="min-w-0 flex-1 rounded-2xl border border-border bg-background px-3 py-2 text-sm outline-none"
                />
              </div>
              <div className="max-h-40 space-y-1.5 overflow-y-auto">
                {(listData?.bots ?? []).map((b) => {
                  const checked = teamMemberIds.includes(b.id);
                  return (
                    <label
                      key={b.id}
                      className="flex cursor-pointer items-center justify-between rounded-xl bg-surface/70 px-3 py-2 text-xs"
                    >
                      <span className="font-medium text-foreground">{b.name}</span>
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={(e) =>
                          setTeamMemberIds((prev) =>
                            e.target.checked ? [...prev, b.id] : prev.filter((id) => id !== b.id),
                          )
                        }
                        className="size-4 accent-primary"
                      />
                    </label>
                  );
                })}
              </div>
              {(listData?.teams ?? []).length > 0 ? (
                <div className="border-t border-border/60 pt-2 space-y-1">
                  <div className="text-[11px] font-semibold text-foreground-subtle">Existing teams</div>
                  {(listData?.teams ?? []).map((t) => (
                    <div key={t.id} className="flex items-center justify-between text-xs">
                      <span>
                        {t.emoji} {t.name} ({t.memberBotIds.length})
                      </span>
                      <button
                        type="button"
                        onClick={async () => {
                          await botsApi.deleteTeam(t.id);
                          setActiveTeamFilter("all");
                          await refreshList();
                        }}
                        className="text-red-500"
                      >
                        <Trash2 className="size-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              ) : null}
              <button
                type="button"
                disabled={!teamName.trim()}
                onClick={async () => {
                  await botsApi.upsertTeam({
                    name: teamName.trim(),
                    emoji: teamEmoji || "⚡",
                    memberBotIds: teamMemberIds,
                  });
                  setTeamDialogOpen(false);
                  await refreshList();
                }}
                className="w-full rounded-full bg-violet-600 py-2.5 text-sm font-semibold text-white hover:bg-violet-700 disabled:opacity-40 dark:bg-violet-500"
              >
                Save team
              </button>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Create Multi-Bot Group Chat Dialog */}
      <AnimatePresence>
        {groupDialogOpen ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[142] flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs"
            onClick={() => setGroupDialogOpen(false)}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94, y: 12 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94 }}
              transition={botSprings.snappy}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-group-dialog"
              className="w-full max-w-sm rounded-3xl border border-border bg-card p-5 shadow-xl space-y-3.5"
            >
              <div className="flex items-center justify-between">
                <h3 className="flex items-center gap-1.5 text-base font-semibold text-foreground">
                  <MessagesSquare className="size-4 text-primary" />
                  New Multi-Bot Group Chat
                </h3>
                <button
                  type="button"
                  onClick={() => setGroupDialogOpen(false)}
                  className="rounded-full p-1 text-foreground-subtle"
                >
                  <X className="size-4" />
                </button>
              </div>
              <input
                value={groupTitle}
                onChange={(e) => setGroupTitle(e.target.value)}
                placeholder="Group chat name (e.g., Strategy Room, DevOps)"
                className="w-full rounded-2xl border border-border bg-background px-3 py-2 text-sm outline-none"
              />
              <div className="space-y-1">
                <div className="text-[11px] font-semibold text-foreground-subtle">
                  Select member bots ({groupMemberIds.length})
                </div>
                <div className="max-h-36 space-y-1.5 overflow-y-auto">
                  {(listData?.bots ?? []).map((b) => {
                    const checked = groupMemberIds.includes(b.id);
                    return (
                      <label
                        key={b.id}
                        className="flex cursor-pointer items-center justify-between rounded-xl bg-surface/70 px-3 py-2 text-xs"
                      >
                        <span className="font-medium text-foreground">{b.name}</span>
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) =>
                            setGroupMemberIds((prev) =>
                              e.target.checked ? [...prev, b.id] : prev.filter((id) => id !== b.id),
                            )
                          }
                          className="size-4 accent-primary"
                        />
                      </label>
                    );
                  })}
                </div>
              </div>
              {groupMemberIds.length > 0 ? (
                <div className="space-y-1">
                  <div className="text-[11px] font-semibold text-foreground-subtle">
                    Coordinator bot (responds when no @mention is used)
                  </div>
                  <BotCustomSelect
                    ariaLabel="Coordinator bot"
                    title="Group coordinator bot"
                    value={groupCoordinatorId}
                    onChange={setGroupCoordinatorId}
                    options={(listData?.bots ?? [])
                      .filter((b) => groupMemberIds.includes(b.id))
                      .map((b) => ({ value: b.id, label: b.name }))}
                  />
                </div>
              ) : null}
              <button
                type="button"
                disabled={!groupTitle.trim() || groupMemberIds.length === 0}
                onClick={async () => {
                  const grp = await botsApi.createGroupChat({
                    title: groupTitle.trim(),
                    memberBotIds: groupMemberIds,
                    coordinatorBotId: groupCoordinatorId || groupMemberIds[0],
                    allowBotToBot: true,
                  });
                  setGroupDialogOpen(false);
                  setActiveGroup(grp);
                  void refreshList();
                }}
                className="w-full rounded-full bg-violet-600 py-2.5 text-sm font-semibold text-white hover:bg-violet-700 disabled:opacity-40 dark:bg-violet-500"
              >
                Create & Open Group Chat
              </button>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Crew Setup Wizard & Shared User Memory Sheet */}
      <BotTeamWizardSheet
        open={wizardState.open}
        initialTab={wizardState.tab}
        onClose={() => setWizardState((s) => ({ ...s, open: false }))}
        onTeamLaunched={(next, createdGroupId) => {
          setListData(next);
          if (createdGroupId) {
            void openGroupChat(createdGroupId);
          }
        }}
      />

      {/* Global Offline FTS5 Search & Command Palette (Cmd/Ctrl+K) */}
      <BotCommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        onSelectBot={(botId) => {
          setPaletteOpen(false);
          void openBotChat(botId);
        }}
        onOpenCreate={() => {
          setPaletteOpen(false);
          setCreateOpen(true);
        }}
        onOpenWizard={() => {
          setPaletteOpen(false);
          setWizardState({ open: true, tab: "wizard" });
        }}
        onOpenGroupDialog={() => {
          setPaletteOpen(false);
          setGroupTitle("");
          setGroupMemberIds((listData?.bots ?? []).slice(0, 2).map((b) => b.id));
          setGroupDialogOpen(true);
        }}
      />

      {/* Create Bot Sheet ("New Bot") */}
      <CreateBotSheet
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        onCreated={(detail) => {
          setCreateOpen(false);
          setBotEmotion(detail.bot.id, "spawning", { statusLabel: "Waking up" });
          setActiveDetail(detail);
          void refreshList();
        }}
      />

      {/* Bot Profile Sheet ("View profile") */}
      {activeDetail ? (
        <BotProfileSheet
          open={profileState.open}
          initialTab={profileState.tab}
          detail={activeDetail}
          allBots={listData?.bots ?? []}
          onClose={() => setProfileState((s) => ({ ...s, open: false }))}
          onDetailChange={(next) => setActiveDetail(next)}
          onDeleted={() => {
            setProfileState({ open: false, tab: "soul" });
            setActiveDetail(null);
            void refreshList();
          }}
          onOpenMarketplaceForBot={() => {
            setMarketplaceTargetBot({
              id: activeDetail.bot.id,
              name: activeDetail.bot.name,
            });
            setMarketplaceOpen(true);
          }}
        />
      ) : null}

      {/* Full 82-App Connectors Sheet integrated directly inside Bots */}
      <AnimatePresence>
        {connectorsOpen ? (
          <motion.div
            key="bots-connectors-sheet"
            initial={{ opacity: 0, y: 24 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 20 }}
            transition={botSprings.sheet}
            data-testid="bots-connectors-sheet"
            className="fixed inset-0 z-[136] flex flex-col bg-background text-foreground"
          >
            <div className="flex shrink-0 items-center justify-between border-b border-border/60 px-4 pt-3 pb-2.5">
              <div className="flex items-center gap-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => {
                    setConnectorsOpen(false);
                    void refreshList();
                  }}
                  aria-label="Back to Bots"
                  data-testid="bots-connectors-close"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <span className="text-[16px] font-semibold text-foreground">App Connectors</span>
              </div>
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={() => {
                  setConnectorsOpen(false);
                  void refreshList();
                }}
                aria-label="Close App Connectors"
                className="flex size-9 items-center justify-center rounded-full border border-border/75 bg-card text-foreground-subtle hover:text-foreground"
              >
                <X className="size-4" />
              </motion.button>
            </div>
            <div className="flex-1 overflow-y-auto px-4 py-3 pb-10">
              <AppConnectorsSection />
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Dedicated Bots Settings Sheet (General + Bot Personalization + Hardware-Encrypted Vault) */}
      <BotSettingsSheet
        open={settingsOpen}
        initialSection={settingsInitialSection}
        bots={settingsBots}
        dndActive={Boolean(listData?.dnd.active)}
        onToggleDnd={handleToggleDndFromSettings}
        onOpenConnectors={handleOpenConnectorsFromSettings}
        onClose={handleCloseSettings}
      />

      {/* Global In-Chat Hardware-Encrypted Vault Secure Form (triggered by Bot tool calls) */}
      <BotVaultSecureFormModal />

      {/* Bot & Plugin Marketplace Sheet */}
      <BotMarketplaceSheet
        open={marketplaceOpen}
        targetBotId={marketplaceTargetBot?.id}
        targetBotName={marketplaceTargetBot?.name}
        onClose={() => setMarketplaceOpen(false)}
        onClonedBot={(detail) => {
          setMarketplaceOpen(false);
          setActiveDetail(detail);
          void refreshList();
        }}
        onPluginChanged={() => {
          if (activeDetail) {
            void botsApi.get(activeDetail.bot.id).then(setActiveDetail).catch(() => {});
          }
          void refreshList();
        }}
      />
    </motion.div>
  );
}
