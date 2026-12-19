/**
 * Multi-Bot Omni-Capable Group Chat Room — 100% Parity with 1-on-1 Bots:
 * - Floating glass header pill with clustered living Bot mascots & Room Members sheet
 * - Full Voice Chat (`BotVoiceTopPill` + `BotVoiceFullScreenSheet` + start/end chimes + live STT/TTS loop)
 * - Voice Dictation Mic button (`listenForSpeech` voice commands into composer)
 * - `+` Attach Menu (`Attach files` all formats, `Photos & Images`, `Paste from clipboard`, `@Mention`)
 * - Direct Clipboard Paste (`onPaste`) for screenshots, images, files & text + Image Markup Pencil
 * - Universal File & Image Viewer (`BotUniversalFileViewerModal` with Preview/Source/Info + Open in Browser)
 * - Full Emoji Reactions + Long-Press Context Menu (`BotMessageContextMenu`, 1-emoji rule, SQLite persisted)
 * - Action strip matching 1-on-1 Bot Chat (`♡`, `Reply`, `👍`, `👎`, `Copy`, `Read Aloud TTS`, `...`)
 * - Optimistic user bubble + progressive 900ms live polling + real Bot-to-Bot Coordinator handoffs
 * - Executes Bot `clientActions` (`open_bot_file`, `open_in_app_browser`, `open_native_terminal`)
 * - IME-safe flex bottom-anchored composer (zero Android keyboard overlap)
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type ClipboardEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  ArrowUp,
  AtSign,
  Check,
  ChevronLeft,
  ClipboardPaste,
  Copy,
  CornerDownRight,
  Crown,
  Heart,
  ImagePlus,
  Mic,
  MoreHorizontal,
  Paperclip,
  Pencil,
  Plus,
  Reply,
  Square,
  ThumbsDown,
  ThumbsUp,
  Trash2,
  Users,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { renderBotFormattedText, renderBotInlineText } from "./BotChatView.js";
import { BotOtherVoiceCallPill } from "./BotVoiceCallOverlay.js";
import { VoiceWaveActionIcon } from "./BotCustomIcons.js";
import {
  BotMentionChip,
  BotPlusActionMenu,
  BotSlashCommandMenu,
  buildRoomSlashCommands,
  filterSlashCommands,
  renderTextWithBotMentions,
  type BotSlashCommandItem,
} from "./BotComposerMenus.js";
import { useBotAppearancePrefs } from "./BotSettingsPrimitives.js";
import { BotTypingDotsBubble } from "./BotInteractiveForms.js";
import { BotImageMarkupModal } from "./BotImageMarkupModal.js";
import {
  BotMessageContextMenu,
  copyTextReliably,
  type MessageContextTarget,
} from "./BotMessageContextMenu.js";
import {
  BotAttachmentFileCard,
  BotUniversalFileViewerModal,
  type BotViewerFileTarget,
} from "./BotUniversalFileViewerModal.js";
import {
  BotVoiceFullScreenSheet,
  BotVoiceTopPill,
  type VoiceCallPhase,
} from "./BotVoiceCallOverlay.js";
import {
  executeBotClientActions,
  extractFilesFromClipboardData,
  ingestFilesAsBotAttachments,
  readClipboardAttachmentsOrText,
} from "./botAttachmentUpload.js";
import type { VaultSecureFormResolution } from "./BotVaultSecureFormModal.js";
import { playVoiceEndCue, playVoiceStartCue } from "./botSoundEffects.js";
import {
  findVoicePersona,
  listenForSpeech,
  loadBotVoicePrefs,
  saveBotVoicePrefs,
  speakBotText,
  stopBotListening,
  stopBotSpeech,
  type BotVoicePrefs,
  type VoiceCallTurn,
} from "./botVoiceEngine.js";
import {
  botsApi,
  formatChatTimestampVi,
  type BotGroupChatDetail,
  type BotGroupMessage,
  type BotMessage,
  type BotMessageAttachment,
  type BotSummary,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

interface QueuedGroupTask {
  id: string;
  text: string;
  attachments: BotMessageAttachment[];
  replyTo: { id: string; sender: string; snippet: string } | null;
  createdAtMs: number;
}

function isExplicitStopAndSwitchCommand(text: string): boolean {
  const t = text.trim().toLowerCase();
  return (
    /\b(stop|cancel|abort|halt)\b.{0,30}\b(current|now|switch|instead|do)\b/i.test(t) ||
    /^(dừng|ngừng|hủy|thôi)\b/i.test(t)
  );
}

function isVoiceProgressQuestion(text: string): boolean {
  const t = text.trim().toLowerCase();
  return (
    /(tiến độ|tới đâu|đến đâu|xong chưa|đang làm gì|status|progress|how.*going|are you done|update me)/i.test(
      t,
    ) && t.length <= 120
  );
}

function toSyntheticBotMessage(m: BotGroupMessage, roomBotId: string): BotMessage {
  return {
    id: m.id,
    botId: m.senderKind === "bot" ? m.senderId : roomBotId,
    role: m.senderKind === "user" ? "user" : m.senderKind === "system" ? "system" : "assistant",
    content: m.content,
    modelUsed: "",
    toolChips: [],
    createdAtMs: m.createdAtMs,
    parentMsgId: m.replyToId,
    reactions: m.reactions ?? [],
    attachments: m.attachments ?? [],
  };
}

export function BotGroupChatView({
  detail,
  onBack,
  onDetailChange,
  onDeleted,
  onOpenConnectors,
  onOpenCoordinatorSkills,
  otherActiveVoiceCall,
  onReturnToVoiceCall,
}: {
  detail: BotGroupChatDetail;
  onBack: () => void;
  onDetailChange: (next: BotGroupChatDetail) => void;
  onDeleted: () => void;
  onOpenConnectors?: () => void;
  onOpenCoordinatorSkills?: (botId: string) => void;
  otherActiveVoiceCall?: {
    bot: import("./botsRpc.js").BotSummary;
    startedAtMs: number;
    elapsedSecs: number;
  } | null;
  onReturnToVoiceCall?: () => void;
}) {
  const { group, members, messages } = detail;
  const appearance = useBotAppearancePrefs();
  const [input, setInput] = useState("");
  const [selectedMentions, setSelectedMentions] = useState<
    Array<{ id: string; key: string; everyone?: boolean }>
  >([]);
  const [slashActiveIdx, setSlashActiveIdx] = useState(0);
  const [localHelpBanner, setLocalHelpBanner] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const sendingRef = useRef(false);
  const [queuedTasks, setQueuedTasks] = useState<QueuedGroupTask[]>([]);
  const queuedTasksRef = useRef<QueuedGroupTask[]>([]);
  const [optimisticUserMsg, setOptimisticUserMsg] = useState<BotGroupMessage | null>(null);
  const [activeMentionFilter, setActiveMentionFilter] = useState("");
  const [copiedMsgId, setCopiedMsgId] = useState<string | null>(null);
  const [replyTo, setReplyTo] = useState<{ id: string; sender: string; snippet: string } | null>(
    null,
  );
  const [attachments, setAttachments] = useState<BotMessageAttachment[]>([]);
  const [markupDraft, setMarkupDraft] = useState<{
    dataUrl: string;
    fileName: string;
    replaceIndex?: number;
  } | null>(null);
  const [viewerFile, setViewerFile] = useState<BotViewerFileTarget | null>(null);
  const [attachMenuOpen, setAttachMenuOpen] = useState(false);
  const [showMentions, setShowMentions] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [membersSheetOpen, setMembersSheetOpen] = useState(false);
  const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [toastMsg, setToastMsg] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  // Reactions, Long-Press Context Menu & TTS Read Aloud
  const [contextMenuTarget, setContextMenuTarget] = useState<MessageContextTarget | null>(null);
  const [optimisticReactions, setOptimisticReactions] = useState<Record<string, string[]>>({});
  const [exitingReactions, setExitingReactions] = useState<Record<string, string[]>>({});
  const [bumpingRxKey, setBumpingRxKey] = useState<string | null>(null);
  const [speakingMsgId, setSpeakingMsgId] = useState<string | null>(null);
  const longPressTimerRef = useRef<number | null>(null);
  const longPressOriginRef = useRef<{ x: number; y: number } | null>(null);

  // Voice Dictation (STT command) & Live Voice Chat Call Overlay
  const coordinatorMember = useMemo(
    () => members.find((m) => m.id === group.coordinatorBotId) ?? members[0],
    [members, group.coordinatorBotId],
  );
  const storageBotId = coordinatorMember?.id ?? group.memberBotIds[0] ?? group.id;

  const roomBotSummary = useMemo<BotSummary>(
    () => ({
      id: storageBotId,
      botKey: coordinatorMember?.botKey ?? "room",
      name: group.title,
      description: `${members.length}-bot collaborative room`,
      avatarShape: coordinatorMember?.avatarShape ?? "circle",
      avatarColor: coordinatorMember?.avatarColor ?? "#7C3AED",
      avatarPose: "idle",
      avatarImageUrl: coordinatorMember?.avatarImageUrl ?? undefined,
      soulMarkdown: "",
      useSoulReplyStyle: false,
      permanentRules: "",
      systemInstructions: "",
      briefingMarkdown: "",
      modelOverride: "",
      connectorIds: [],
      pluginIds: [],
      heartbeatEnabled: false,
      heartbeatIntervalMins: 0,
      activeFromHour: 0,
      activeToHour: 24,
      dailyCheckinEnabled: false,
      weeklyReportEnabled: false,
      monthlyReviewEnabled: false,
      workerCap: 1,
      paused: false,
      pausedAtMs: null,
      primarySessionId: null,
      templateSource: "",
      lastMessagePreview: "",
      lastMessageAtMs: group.updatedAtMs,
      createdAtMs: group.createdAtMs,
      updatedAtMs: group.updatedAtMs,
    }),
    [storageBotId, coordinatorMember, group, members.length],
  );

  const [listeningVoice, setListeningVoice] = useState(false);
  const [voicePrefs, setVoicePrefs] = useState<BotVoicePrefs>(() => loadBotVoicePrefs(group.id));
  const voicePrefsRef = useRef(voicePrefs);
  voicePrefsRef.current = voicePrefs;
  const [voiceCallActive, setVoiceCallActive] = useState(false);
  const [voiceCallStartedAt, setVoiceCallStartedAt] = useState<number | null>(null);
  const [voiceCallElapsedSecs, setVoiceCallElapsedSecs] = useState(0);
  const [voiceFullScreenMode, setVoiceFullScreenMode] = useState<
    null | "conversation" | "settings"
  >(null);
  const [voicePhase, setVoicePhase] = useState<VoiceCallPhase>("idle");
  const [voiceMuted, setVoiceMuted] = useState(false);
  const [micLevel, setMicLevel] = useState(0);
  const [partialTranscript, setPartialTranscript] = useState("");
  const [voiceStatusHint, setVoiceStatusHint] = useState<string | null>(null);
  const [liveVoiceTurns, setLiveVoiceTurns] = useState<VoiceCallTurn[]>([]);
  const voiceCallActiveRef = useRef(false);
  const voiceMutedRef = useRef(false);
  const voiceLoopIdRef = useRef(0);
  const voiceTransitionTimerRef = useRef<number | null>(null);
  const voiceEndingRef = useRef(false);

  const listRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const imageInputRef = useRef<HTMLInputElement>(null);
  const onDetailChangeRef = useRef(onDetailChange);
  onDetailChangeRef.current = onDetailChange;

  const showToast = useCallback((msg: string) => {
    setToastMsg(msg);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToastMsg(null);
      toastTimerRef.current = null;
    }, 2200);
  }, []);

  // Merge optimistic user bubble cleanly until persisted message arrives from polling/RPC
  const displayedMessages = useMemo(() => {
    if (!optimisticUserMsg) return messages;
    const alreadyPersisted = messages.some(
      (m) =>
        m.senderKind === "user" &&
        m.content.trim() === optimisticUserMsg.content.trim() &&
        Math.abs(m.createdAtMs - optimisticUserMsg.createdAtMs) < 15_000,
    );
    return alreadyPersisted ? messages : [...messages, optimisticUserMsg];
  }, [messages, optimisticUserMsg]);

  const syntheticViewerMessages = useMemo(
    () => displayedMessages.map((m) => toSyntheticBotMessage(m, storageBotId)),
    [displayedMessages, storageBotId],
  );

  const messageMap = useMemo(
    () => new Map(displayedMessages.map((m) => [m.id, m])),
    [displayedMessages],
  );
  const memberMap = useMemo(() => new Map(members.map((m) => [m.id, m])), [members]);

  useEffect(() => {
    const el = listRef.current;
    if (el) {
      el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
    }
  }, [displayedMessages.length, sending, queuedTasks.length]);

  // Register active Group Room member IDs so BotCompletionBannerHost suppresses redundant
  // "Finished" banners for Bots you are already actively watching collaborate right here!
  useEffect(() => {
    const win = window as unknown as { __androidCodeViewingGroupBotIds?: string[] | null };
    win.__androidCodeViewingGroupBotIds = members.map((m) => m.id);
    return () => {
      win.__androidCodeViewingGroupBotIds = null;
    };
  }, [members]);

  // Progressive 900ms polling while a multi-bot turn is running so each Bot's reply streams live
  useEffect(() => {
    if (!sending) return;
    let alive = true;
    const timer = window.setInterval(() => {
      void botsApi
        .getGroupChat(group.id)
        .then((live) => {
          if (alive) onDetailChangeRef.current(live);
        })
        .catch(() => {});
    }, 900);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [sending, group.id]);

  // Live voice call elapsed clock
  useEffect(() => {
    if (!voiceCallActive || !voiceCallStartedAt) {
      setVoiceCallElapsedSecs(0);
      return;
    }
    const tick = () =>
      setVoiceCallElapsedSecs(Math.max(0, Math.floor((Date.now() - voiceCallStartedAt) / 1000)));
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [voiceCallActive, voiceCallStartedAt]);

  // Cleanup voice loops on unmount
  useEffect(() => {
    return () => {
      voiceLoopIdRef.current += 1;
      voiceCallActiveRef.current = false;
      if (voiceTransitionTimerRef.current !== null) {
        window.clearTimeout(voiceTransitionTimerRef.current);
      }
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
      stopBotListening();
      stopBotSpeech();
    };
  }, []);

  const collaboratingLabel = useMemo(() => {
    const prompt = optimisticUserMsg?.content.toLowerCase() ?? "";
    if (prompt.includes("@everyone") || prompt.includes("@all")) {
      return `${Math.min(members.length, 4)} bots are collaborating...`;
    }
    const tagged = members.filter(
      (m) =>
        prompt.includes(`@${m.botKey.toLowerCase()}`) ||
        prompt.includes(`@${m.name.toLowerCase()}`),
    );
    if (tagged.length === 1) {
      return `${tagged[0]!.name} is thinking...`;
    }
    if (tagged.length > 1) {
      return `${tagged.map((m) => m.name).slice(0, 2).join(" & ")} are collaborating...`;
    }
    return coordinatorMember
      ? `${coordinatorMember.name} is thinking...`
      : "Bots are collaborating...";
  }, [optimisticUserMsg, members, coordinatorMember]);

  const allRoomSlashCommands = useMemo(() => buildRoomSlashCommands(), []);

  const activeSlashQuery = useMemo(() => {
    const trimmed = input.trimStart();
    if (selectedMentions.length > 0 || !trimmed.startsWith("/") || /\s/.test(trimmed)) {
      return null;
    }
    return trimmed.slice(1);
  }, [input, selectedMentions.length]);

  const filteredSlashCommands = useMemo(() => {
    if (activeSlashQuery === null) return [];
    return filterSlashCommands(allRoomSlashCommands, activeSlashQuery);
  }, [allRoomSlashCommands, activeSlashQuery]);

  const showSlashMenu = activeSlashQuery !== null && filteredSlashCommands.length > 0;

  const filteredMentionMembers = useMemo(() => {
    const q = activeMentionFilter.trim().toLowerCase();
    if (!q) return members;
    return members.filter(
      (m) => m.name.toLowerCase().includes(q) || m.botKey.toLowerCase().includes(q),
    );
  }, [members, activeMentionFilter]);

  const addMentionChip = useCallback(
    (handle: string) => {
      const clean = handle.trim().toLowerCase();
      if (!clean) return;
      if (clean === "everyone" || clean === "all") {
        setSelectedMentions((prev) =>
          prev.some((x) => x.everyone)
            ? prev
            : [...prev, { id: "__everyone__", key: "everyone", everyone: true }],
        );
        return;
      }
      const matched = members.find(
        (m) => m.botKey.toLowerCase() === clean || m.name.toLowerCase() === clean,
      );
      if (!matched) return;
      setSelectedMentions((prev) =>
        prev.some((x) => x.id === matched.id)
          ? prev
          : [...prev, { id: matched.id, key: matched.botKey }],
      );
    },
    [members],
  );

  const handleInputChange = (val: string) => {
    setSlashActiveIdx(0);
    // Auto-convert `@bot-key ` or `@everyone ` typed with trailing space into a living synchronized Bot chip!
    const completedMention = val.match(/(?:^|\s)@([^\s@]+)\s$/);
    if (completedMention) {
      const token = (completedMention[1] ?? "").toLowerCase();
      const matched =
        token === "everyone" || token === "all"
          ? "everyone"
          : members.find(
              (m) =>
                m.botKey.toLowerCase() === token ||
                m.name.toLowerCase() === token,
            )?.botKey;
      if (matched) {
        addMentionChip(matched);
        const stripped = val.slice(0, val.length - completedMention[0].length);
        setInput(stripped ? `${stripped} ` : "");
        setActiveMentionFilter("");
        setShowMentions(false);
        return;
      }
    }

    setInput(val);
    if (val.trimStart().startsWith("/")) {
      setAttachMenuOpen(false);
      setShowMentions(false);
      setActiveMentionFilter("");
      return;
    }
    const lastToken = val.split(/\s+/).pop() ?? "";
    if (lastToken.startsWith("@")) {
      setActiveMentionFilter(lastToken.slice(1));
      setShowMentions(true);
      setAttachMenuOpen(false);
    } else {
      setActiveMentionFilter("");
      setShowMentions(false);
    }
  };

  const insertMention = (handle: string) => {
    addMentionChip(handle);
    // Strip the trailing partial `@...` token the user typed to trigger the mention picker
    const stripped = input.replace(/(?:^|\s)@[^\s@]*$/, "").trimEnd();
    setInput(stripped ? `${stripped} ` : "");
    setActiveMentionFilter("");
    setShowMentions(false);
    inputRef.current?.focus();
  };

  const openAttachmentInViewer = useCallback(
    (att: BotMessageAttachment) => {
      setViewerFile({
        name: att.name,
        mimeType: att.mimeType,
        sizeBytes: att.sizeBytes,
        workspacePath: att.workspacePath,
        storageBotId: att.storageBotId || storageBotId,
        absolutePath: att.absolutePath,
        dataUrl: att.dataUrl,
        textContent: att.textPreview,
      });
    },
    [storageBotId],
  );

  // ── Multi-File Upload & Direct Clipboard Paste ───────────────────────────
  const ingestSelectedFiles = useCallback(
    async (files: FileList | File[]) => {
      if (!files || files.length === 0) return;
      const { attachments: added, skippedReasons } = await ingestFilesAsBotAttachments(
        storageBotId,
        files,
      );
      if (added.length > 0) {
        setAttachments((prev) => [...prev, ...added]);
        showToast(
          added.length === 1
            ? `Attached ${added[0]!.name}`
            : `Attached ${added.length} files`,
        );
      }
      if (skippedReasons.length > 0) {
        showToast(skippedReasons[0]!);
      }
    },
    [storageBotId, showToast],
  );

  const handleFileAttach = (e: ChangeEvent<HTMLInputElement>) => {
    const picked = e.target.files ? Array.from(e.target.files) : [];
    e.target.value = "";
    if (picked.length === 0) return;
    void ingestSelectedFiles(picked);
  };

  const handleComposerPaste = (e: ClipboardEvent<HTMLInputElement>) => {
    const pastedFiles = extractFilesFromClipboardData(e.clipboardData);
    if (pastedFiles.length > 0) {
      e.preventDefault();
      void ingestSelectedFiles(pastedFiles);
    }
  };

  const handlePasteFromClipboardMenu = async () => {
    setAttachMenuOpen(false);
    const { files, text } = await readClipboardAttachmentsOrText();
    if (files.length > 0) {
      await ingestSelectedFiles(files);
      return;
    }
    if (text) {
      setInput((prev) => (prev ? `${prev} ${text}` : text));
      inputRef.current?.focus();
      showToast("Pasted text from clipboard");
      return;
    }
    showToast("Clipboard is empty — paste directly into the box");
  };

  // ── Copy / Read Aloud / Reactions / Long-Press Context Menu ──────────────
  const handleCopyMessage = useCallback(
    async (msgId: string, content: string) => {
      const ok = await copyTextReliably(content);
      setCopiedMsgId(msgId);
      window.setTimeout(() => {
        setCopiedMsgId((prev) => (prev === msgId ? null : prev));
      }, 1400);
      showToast(ok ? "Copied to clipboard" : "Unable to copy");
    },
    [showToast],
  );

  const handleToggleSpeak = useCallback((msgId: string, content: string) => {
    if (speakingMsgId === msgId) {
      stopBotSpeech();
      setSpeakingMsgId(null);
      return;
    }
    setSpeakingMsgId(msgId);
    void speakBotText(content, voicePrefsRef.current, {
      onEnd: () => {
        setSpeakingMsgId((cur) => (cur === msgId ? null : cur));
      },
    });
  }, [speakingMsgId]);

  const handleReactGroupMessage = useCallback(
    async (msg: BotGroupMessage, emoji: string) => {
      const cleanEmoji = emoji.trim();
      if (!cleanEmoji) return;
      const rxKey = `${msg.id}:${cleanEmoji}`;
      const currentReactions = optimisticReactions[msg.id] ?? msg.reactions ?? [];
      const alreadyHas = currentReactions.includes(cleanEmoji);
      const removedEmojis = alreadyHas
        ? [cleanEmoji]
        : currentReactions.filter((e) => e !== cleanEmoji);
      const nextOptimistic = alreadyHas ? [] : [cleanEmoji];

      setOptimisticReactions((prev) => ({ ...prev, [msg.id]: nextOptimistic }));
      if (!alreadyHas) {
        setBumpingRxKey(rxKey);
        window.setTimeout(() => setBumpingRxKey((cur) => (cur === rxKey ? null : cur)), 260);
      }
      if (removedEmojis.length > 0) {
        setExitingReactions((prev) => ({ ...prev, [msg.id]: removedEmojis }));
        window.setTimeout(() => {
          setExitingReactions((prev) => {
            if (!prev[msg.id]) return prev;
            const copy = { ...prev };
            delete copy[msg.id];
            return copy;
          });
        }, 230);
      }

      try {
        const next = await botsApi.reactGroupMessage({
          groupId: group.id,
          messageId: msg.id,
          emoji: cleanEmoji,
          singleMode: true,
        });
        setOptimisticReactions((prev) => {
          if (!(msg.id in prev)) return prev;
          const copy = { ...prev };
          delete copy[msg.id];
          return copy;
        });
        onDetailChangeRef.current(next);
      } catch (err) {
        setOptimisticReactions((prev) => {
          const copy = { ...prev };
          delete copy[msg.id];
          return copy;
        });
        setErrorMsg(err instanceof Error ? err.message : String(err));
      }
    },
    [group.id, optimisticReactions],
  );

  const cancelLongPress = () => {
    if (longPressTimerRef.current !== null) {
      window.clearTimeout(longPressTimerRef.current);
      longPressTimerRef.current = null;
    }
    longPressOriginRef.current = null;
  };

  const startLongPress = (
    e: ReactPointerEvent<HTMLElement>,
    msg: BotGroupMessage,
    kind: MessageContextTarget["kind"],
    att?: BotMessageAttachment,
  ) => {
    if (e.button === 2) return;
    cancelLongPress();
    longPressOriginRef.current = { x: e.clientX, y: e.clientY };
    longPressTimerRef.current = window.setTimeout(() => {
      longPressTimerRef.current = null;
      try {
        navigator.vibrate?.(14);
      } catch {
        // ignore unsupported haptics
      }
      setContextMenuTarget({
        kind,
        message: toSyntheticBotMessage(msg, storageBotId),
        cleanText: msg.content,
        attachment: att,
      });
    }, 420);
  };

  const moveLongPress = (e: ReactPointerEvent<HTMLElement>) => {
    const origin = longPressOriginRef.current;
    if (!origin) return;
    if (Math.hypot(e.clientX - origin.x, e.clientY - origin.y) > 10) {
      cancelLongPress();
    }
  };

  const handleCopyOrSaveImage = useCallback(
    async (att: BotMessageAttachment, mode: "copy" | "save") => {
      try {
        let dataUrl = att.dataUrl;
        if (!dataUrl && att.workspacePath) {
          const res = await botsApi.readWorkspaceFile(att.storageBotId || storageBotId, att.workspacePath);
          if (res.dataBase64) dataUrl = `data:${res.mimeType || "image/png"};base64,${res.dataBase64}`;
        }
        if (!dataUrl) {
          showToast("Image data unavailable");
          return;
        }
        if (mode === "save") {
          const a = document.createElement("a");
          a.href = dataUrl;
          a.download = att.name || "image.png";
          document.body.appendChild(a);
          a.click();
          document.body.removeChild(a);
          showToast(`Saved ${att.name}`);
          return;
        }
        const blob = await (await fetch(dataUrl)).blob();
        if (navigator.clipboard && typeof ClipboardItem !== "undefined") {
          await navigator.clipboard.write([new ClipboardItem({ [blob.type || "image/png"]: blob })]);
          showToast("Copied image");
          return;
        }
      } catch {
        // ignore fallback
      }
      showToast("Unable to copy image on this device");
    },
    [storageBotId, showToast],
  );

  const handleShareAttachment = useCallback(
    async (att: BotMessageAttachment) => {
      try {
        let blob: Blob | null = null;
        if (att.dataUrl) {
          blob = await (await fetch(att.dataUrl)).blob();
        } else if (att.workspacePath) {
          const res = await botsApi.readWorkspaceFile(att.storageBotId || storageBotId, att.workspacePath);
          if (res.textContent != null) {
            blob = new Blob([res.textContent], { type: res.mimeType || "text/plain" });
          } else if (res.dataBase64) {
            const bin = atob(res.dataBase64);
            const bytes = new Uint8Array(bin.length);
            for (let i = 0; i < bin.length; i += 1) bytes[i] = bin.charCodeAt(i);
            blob = new Blob([bytes], { type: res.mimeType || "application/octet-stream" });
          }
        }
        if (blob) {
          const f = new File([blob], att.name, { type: blob.type });
          if (navigator.share && navigator.canShare?.({ files: [f] })) {
            await navigator.share({ files: [f], title: att.name });
            return;
          }
          const url = URL.createObjectURL(blob);
          const a = document.createElement("a");
          a.href = url;
          a.download = att.name;
          document.body.appendChild(a);
          a.click();
          document.body.removeChild(a);
          window.setTimeout(() => URL.revokeObjectURL(url), 1500);
          showToast(`Downloaded ${att.name}`);
          return;
        }
      } catch {
        // ignore cancelled share
      }
      showToast("Unable to share file");
    },
    [storageBotId, showToast],
  );

  // ── Core Send & True FIFO Sequential Queue (Text + Attachments + Voice) ──
  const executeGroupTurn = useCallback(
    async (task: QueuedGroupTask): Promise<BotGroupChatDetail | null> => {
      const resolvedDisplayText =
        task.text ||
        (task.attachments.length > 0
          ? `Attached: ${task.attachments.map((a) => a.name).slice(0, 3).join(", ")}`
          : "");
      if (!resolvedDisplayText && task.attachments.length === 0) return null;

      const optimistic: BotGroupMessage = {
        id: `optimistic_${Date.now()}`,
        groupId: group.id,
        senderKind: "user",
        senderId: "user",
        senderName: "You",
        content: resolvedDisplayText,
        replyToId: task.replyTo?.id ?? null,
        mentions: [],
        attachments: task.attachments.length > 0 ? task.attachments : undefined,
        reactions: [],
        trusted: true,
        createdAtMs: Date.now(),
      };
      sendingRef.current = true;
      setSending(true);
      setOptimisticUserMsg(optimistic);
      setErrorMsg(null);
      try {
        const next = await botsApi.sendGroupMessage({
          groupId: group.id,
          text: resolvedDisplayText,
          replyToId: task.replyTo?.id,
          attachments: task.attachments.length > 0 ? task.attachments : undefined,
        });
        setOptimisticUserMsg(null);
        onDetailChangeRef.current(next);
        if (Array.isArray(next.clientActions) && next.clientActions.length > 0) {
          executeBotClientActions(next.clientActions, (target) => setViewerFile(target));
        }
        return next;
      } catch (e) {
        setOptimisticUserMsg(null);
        setErrorMsg(e instanceof Error ? e.message : String(e));
        return null;
      } finally {
        setOptimisticUserMsg(null);
        const nextQueued = queuedTasksRef.current[0];
        if (nextQueued) {
          const remaining = queuedTasksRef.current.slice(1);
          queuedTasksRef.current = remaining;
          setQueuedTasks(remaining);
          void executeGroupTurn(nextQueued);
        } else {
          sendingRef.current = false;
          setSending(false);
        }
      }
    },
    [group.id],
  );

  const handleStopRoomRun = useCallback(async () => {
    try {
      await Promise.allSettled(members.map((m) => botsApi.cancelActiveRun(m.id)));
      if (queuedTasksRef.current.length === 0) {
        sendingRef.current = false;
        setSending(false);
        setOptimisticUserMsg(null);
      }
      showToast("Stopping active room run…");
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : "Unable to stop active room run");
    }
  }, [members, showToast]);

  const handleRunQueuedNow = useCallback(
    async (taskId: string) => {
      const idx = queuedTasksRef.current.findIndex((t) => t.id === taskId);
      if (idx < 0) return;
      const [picked] = queuedTasksRef.current.splice(idx, 1);
      if (!picked) return;
      queuedTasksRef.current = [picked, ...queuedTasksRef.current];
      setQueuedTasks([...queuedTasksRef.current]);
      showToast("Stopping current task — running selected next");
      await Promise.allSettled(members.map((m) => botsApi.cancelActiveRun(m.id)));
    },
    [members, showToast],
  );

  const handleRemoveQueuedTask = useCallback((taskId: string) => {
    const remaining = queuedTasksRef.current.filter((t) => t.id !== taskId);
    queuedTasksRef.current = remaining;
    setQueuedTasks(remaining);
  }, []);

  const tryHandleRoomSlashCommand = useCallback(
    async (rawText: string): Promise<string | null> => {
      const trimmed = rawText.trim();
      if (!trimmed.startsWith("/")) return rawText;
      const spaceIdx = trimmed.indexOf(" ");
      const cmdName = (spaceIdx === -1 ? trimmed.slice(1) : trimmed.slice(1, spaceIdx)).toLowerCase();
      const arg = spaceIdx === -1 ? "" : trimmed.slice(spaceIdx + 1).trim();

      if (cmdName === "help") {
        setLocalHelpBanner(
          allRoomSlashCommands.map((c) => `/${c.name} — ${c.description}`).join("\n"),
        );
        showToast("Showing room slash commands");
        return null;
      }
      if (cmdName === "members") {
        setMembersSheetOpen(true);
        return null;
      }
      if (cmdName === "skills") {
        if (onOpenCoordinatorSkills && storageBotId) {
          onOpenCoordinatorSkills(storageBotId);
        } else {
          showToast("Open a member Bot profile to manage skills");
        }
        return null;
      }
      if (cmdName === "connectors") {
        if (onOpenConnectors) {
          onOpenConnectors();
        } else {
          showToast("Open App Connectors from Bots Home");
        }
        return null;
      }
      if (cmdName === "vault") {
        window.dispatchEvent(new Event("androidcode:open-vault"));
        return null;
      }
      if (cmdName === "export") {
        const md = [
          `# ${group.title} — Group Room Transcript`,
          "",
          ...messages.map(
            (m) =>
              `### ${m.senderName} (${formatChatTimestampVi(m.createdAtMs)})\n\n${m.content.replace(/<sources>[\s\S]*?<\/sources>/gi, "").trim()}\n`,
          ),
        ].join("\n");
        const ok = await copyTextReliably(md);
        try {
          const blob = new Blob([md], { type: "text/markdown;charset=utf-8" });
          const url = URL.createObjectURL(blob);
          const a = document.createElement("a");
          a.href = url;
          a.download = `${group.title.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-transcript.md`;
          document.body.appendChild(a);
          a.click();
          document.body.removeChild(a);
          window.setTimeout(() => URL.revokeObjectURL(url), 1200);
        } catch {
          // clipboard copy already succeeded
        }
        showToast(ok ? "Exported & copied room transcript" : "Exported room transcript");
        return null;
      }
      if (cmdName === "remember") {
        if (!arg) {
          setInput("/remember ");
          inputRef.current?.focus();
          showToast("Type a fact after /remember");
          return null;
        }
        const [topicRaw, contentRaw] = arg.includes(":")
          ? arg.split(/:(.+)/).map((s) => s.trim())
          : ["Room Memory", arg];
        try {
          await botsApi.saveMemory({
            botId: storageBotId,
            topic: topicRaw || "Room Memory",
            content: contentRaw || arg,
            pinned: true,
          });
          await botsApi
            .saveSharedMemory({
              topic: topicRaw || "Room Memory",
              content: contentRaw || arg,
              category: "room",
            })
            .catch(() => {});
          showToast(`Pinned to room memory: ${(topicRaw || "Room Memory").slice(0, 28)}`);
        } catch (e) {
          setErrorMsg(e instanceof Error ? e.message : "Unable to save room memory");
        }
        return null;
      }
      if (cmdName === "goal") {
        if (!arg) {
          setInput("/goal ");
          inputRef.current?.focus();
          showToast("Type the shared goal after /goal");
          return null;
        }
        try {
          await botsApi.upsertGoal({
            botId: storageBotId,
            title: arg,
            metricLabel: "Team Progress",
            currentValue: "0",
            targetValue: "Done",
          });
          showToast(`Shared goal pinned: ${arg.slice(0, 38)}`);
        } catch {
          // continue dispatching goal to room
        }
        return `Team goal — collaborate and execute step-by-step until done: ${arg}`;
      }
      if (cmdName === "compact") {
        return "Summarize our room discussion so far into a concise structured brief (Decisions, Ownership, Next Steps).";
      }
      if (cmdName === "plan") {
        return arg
          ? `Collaborate as a team to plan step-by-step before executing: ${arg}`
          : "Collaborate as a team to draft a step-by-step plan for our current task.";
      }
      if (cmdName === "browser") {
        return arg
          ? `Use AndroidCode built-in Browser to open and inspect: ${arg}`
          : "Open AndroidCode built-in Browser and share what is currently loaded.";
      }
      if (cmdName === "whatsnew") {
        return "Summarize the latest AndroidCode Bots & Group Room capabilities in 5 crisp bullet points.";
      }
      return rawText;
    },
    [
      allRoomSlashCommands,
      group.title,
      messages,
      onOpenConnectors,
      onOpenCoordinatorSkills,
      showToast,
      storageBotId,
    ],
  );

  const sendGroupTurn = useCallback(
    async (
      customText?: string,
      extraAtts?: BotMessageAttachment[],
    ): Promise<BotGroupChatDetail | null> => {
      const mentionPrefix =
        !customText && selectedMentions.length > 0
          ? selectedMentions.map((m) => `@${m.key}`).join(" ")
          : "";
      const typed = (customText ?? input).trim();
      const rawCombined = [mentionPrefix, typed].filter(Boolean).join(" ").trim();
      const effectiveAtts = extraAtts ?? attachments;
      if (!rawCombined && effectiveAtts.length === 0) return null;
      const pendingReply = replyTo;

      if (!customText) {
        setInput("");
        setSelectedMentions([]);
      }
      if (!extraAtts) setAttachments([]);
      setReplyTo(null);
      setActiveMentionFilter("");
      setShowMentions(false);
      setAttachMenuOpen(false);
      setLocalHelpBanner(null);

      let text = rawCombined;
      if (rawCombined.startsWith("/")) {
        const resolved = await tryHandleRoomSlashCommand(rawCombined);
        if (resolved === null) return null;
        text = resolved;
      }

      const task: QueuedGroupTask = {
        id: `gq_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
        text,
        attachments: effectiveAtts,
        replyTo: pendingReply,
        createdAtMs: Date.now(),
      };

      if (sendingRef.current) {
        if (isExplicitStopAndSwitchCommand(text)) {
          queuedTasksRef.current = [task, ...queuedTasksRef.current];
          setQueuedTasks([...queuedTasksRef.current]);
          showToast("Stopping current task and switching…");
          await Promise.allSettled(members.map((m) => botsApi.cancelActiveRun(m.id)));
          return null;
        }
        const nextQueue = [...queuedTasksRef.current, task];
        queuedTasksRef.current = nextQueue;
        setQueuedTasks(nextQueue);
        showToast("Queued · runs next");
        return null;
      }

      return await executeGroupTurn(task);
    },
    [
      input,
      selectedMentions,
      attachments,
      replyTo,
      members,
      executeGroupTurn,
      showToast,
      tryHandleRoomSlashCommand,
    ],
  );

  const handleSelectRoomSlashCommand = (cmd: BotSlashCommandItem) => {
    setSlashActiveIdx(0);
    setShowMentions(false);
    setAttachMenuOpen(false);
    if (cmd.takesArgs) {
      setInput(cmd.insertTemplate ?? `/${cmd.name} `);
      inputRef.current?.focus();
      return;
    }
    setInput("");
    void sendGroupTurn(`/${cmd.name}`);
  };

  // ── Voice Dictation Mic (Ra lệnh bằng giọng nói) ─────────────────────────
  const handleVoiceDictation = async () => {
    if (listeningVoice) {
      stopBotListening();
      setListeningVoice(false);
      return;
    }
    setListeningVoice(true);
    setAttachMenuOpen(false);
    try {
      const res = await listenForSpeech(voicePrefsRef.current.language);
      if (res.transcript && res.transcript.trim()) {
        setInput((prev) =>
          prev.trim() ? `${prev.trim()} ${res.transcript!.trim()}` : res.transcript!.trim(),
        );
        inputRef.current?.focus();
      } else if (res.error === "permission_denied") {
        showToast("Microphone permission denied");
      }
    } finally {
      setListeningVoice(false);
    }
  };

  // ── Live Voice Chat Call inside Group Room ───────────────────────────────
  const appendVoiceTurn = (role: "user" | "assistant", text: string) => {
    const trimmed = text.trim();
    if (!trimmed) return;
    setLiveVoiceTurns((prev) => [
      ...prev,
      { id: `rvt_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`, role, text: trimmed, timestampMs: Date.now() },
    ]);
  };

  const speakLatestRoomReply = async (next: BotGroupChatDetail) => {
    const latestBot = [...next.messages]
      .reverse()
      .find((m) => m.senderKind === "bot" && m.content.trim().length > 0);
    if (!latestBot) return;
    appendVoiceTurn("assistant", `${latestBot.senderName}: ${latestBot.content}`);
    setVoicePhase("speaking");
    setVoiceStatusHint(null);
    await speakBotText(latestBot.content, voicePrefsRef.current, {
      onStart: () => setVoicePhase("speaking"),
      onEnd: () => {
        if (voiceCallActiveRef.current) {
          setVoicePhase(voiceMutedRef.current ? "idle" : "listening");
        } else {
          setVoicePhase("idle");
        }
      },
    });
  };

  const runVoiceListenLoop = async (loopId: number) => {
    let consecutiveSilent = 0;
    while (voiceCallActiveRef.current && voiceLoopIdRef.current === loopId) {
      if (voiceMutedRef.current) {
        setVoicePhase("idle");
        setMicLevel(0);
        setPartialTranscript("");
        return;
      }
      setVoicePhase("listening");
      setVoiceStatusHint(null);
      setPartialTranscript("");

      const res = await listenForSpeech(voicePrefsRef.current.language, {
        onLevel: (lvl) => {
          if (voiceLoopIdRef.current === loopId) setMicLevel(lvl);
        },
        onPartial: (text) => {
          if (voiceLoopIdRef.current === loopId) setPartialTranscript(text);
        },
      });

      if (!voiceCallActiveRef.current || voiceLoopIdRef.current !== loopId) return;
      setMicLevel(0);
      setPartialTranscript("");

      if (res.transcript && res.transcript.trim()) {
        consecutiveSilent = 0;
        const spoken = res.transcript.trim();
        appendVoiceTurn("user", spoken);

        if (sendingRef.current) {
          // Room is currently running a task: either report live progress aloud or queue the follow-up command!
          if (isVoiceProgressQuestion(spoken)) {
            const qCount = queuedTasksRef.current.length;
            const progressReply =
              qCount > 0
                ? `${collaboratingLabel} There ${qCount === 1 ? "is 1 follow-up task" : `are ${qCount} follow-up tasks`} queued right behind it.`
                : `${collaboratingLabel} I'll announce the result as soon as it finishes.`;
            appendVoiceTurn("assistant", progressReply);
            setVoicePhase("speaking");
            await speakBotText(progressReply, voicePrefsRef.current);
            continue;
          }
          await sendGroupTurn(spoken);
          if (!voiceCallActiveRef.current || voiceLoopIdRef.current !== loopId) return;
          const ack = "Got it — queued right after the current task.";
          appendVoiceTurn("assistant", ack);
          setVoicePhase("speaking");
          await speakBotText(ack, voicePrefsRef.current);
          continue;
        }

        setVoicePhase("thinking");
        const next = await sendGroupTurn(spoken);
        if (!voiceCallActiveRef.current || voiceLoopIdRef.current !== loopId) return;
        if (next) {
          await speakLatestRoomReply(next);
        } else {
          setVoicePhase("idle");
          return;
        }
        continue;
      }

      if (res.error === "stt_unavailable" || res.error === "permission_denied") {
        setVoicePhase("idle");
        setVoiceStatusHint(
          res.error === "permission_denied"
            ? "Microphone permission denied — type below and Bots will speak back"
            : "Tap Mic to retry or type below — Bots speak replies aloud",
        );
        return;
      }
      if (res.error === "cancelled") {
        setVoicePhase("idle");
        return;
      }
      consecutiveSilent += 1;
      if (consecutiveSilent >= 2) {
        setVoicePhase("idle");
        setVoiceStatusHint("Tap Mic to speak, or type below");
        return;
      }
    }
  };

  const handleStartVoiceCall = () => {
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    if (voiceTransitionTimerRef.current !== null) {
      window.clearTimeout(voiceTransitionTimerRef.current);
      voiceTransitionTimerRef.current = null;
    }
    voiceEndingRef.current = false;
    stopBotSpeech();
    stopBotListening();
    const now = Date.now();
    setVoiceCallActive(true);
    setVoiceCallStartedAt(now);
    setVoiceMuted(false);
    setVoicePhase("connecting");
    setLiveVoiceTurns([]);
    voiceCallActiveRef.current = true;
    voiceMutedRef.current = false;
    setVoiceStatusHint(null);
    playVoiceStartCue();
    const loopId = voiceLoopIdRef.current + 1;
    voiceLoopIdRef.current = loopId;
    // Let the native harmonic start chime finish completely (~520ms) before opening STT listener
    voiceTransitionTimerRef.current = window.setTimeout(() => {
      voiceTransitionTimerRef.current = null;
      if (voiceCallActiveRef.current && voiceLoopIdRef.current === loopId) {
        void runVoiceListenLoop(loopId);
      }
    }, 920);
  };

  const handleEndVoiceCall = () => {
    if (voiceEndingRef.current) return;
    voiceEndingRef.current = true;
    voiceLoopIdRef.current += 1;
    if (voiceTransitionTimerRef.current !== null) {
      window.clearTimeout(voiceTransitionTimerRef.current);
      voiceTransitionTimerRef.current = null;
    }
    stopBotListening();
    stopBotSpeech();
    setMicLevel(0);
    setPartialTranscript("");
    setVoiceStatusHint(null);
    setVoicePhase("ending");
    // Wait for Android SpeechRecognizer mic-close mute window (450ms) to finish before playing end chime
    window.setTimeout(() => playVoiceEndCue(), 480);
    voiceTransitionTimerRef.current = window.setTimeout(() => {
      voiceTransitionTimerRef.current = null;
      voiceEndingRef.current = false;
      setVoiceCallActive(false);
      setVoiceCallStartedAt(null);
      setVoiceFullScreenMode(null);
      setVoicePhase("idle");
      voiceCallActiveRef.current = false;
    }, 1060);
  };

  const handleToggleVoiceMute = () => {
    if (!voiceCallActive) return;
    if (voiceMuted || voicePhase === "idle") {
      setVoiceMuted(false);
      voiceMutedRef.current = false;
      const loopId = voiceLoopIdRef.current + 1;
      voiceLoopIdRef.current = loopId;
      void runVoiceListenLoop(loopId);
    } else {
      voiceLoopIdRef.current += 1;
      stopBotListening();
      stopBotSpeech();
      setVoiceMuted(true);
      voiceMutedRef.current = true;
      setVoicePhase("idle");
      setMicLevel(0);
      setPartialTranscript("");
    }
  };

  const handleUpdateVoicePrefs = (next: BotVoicePrefs) => {
    setVoicePrefs(next);
    voicePrefsRef.current = next;
    saveBotVoicePrefs(group.id, next);
  };

  const handlePreviewVoice = (prefsToTest: BotVoicePrefs) => {
    const persona = findVoicePersona(prefsToTest.voiceId);
    void speakBotText(
      `Hi, I'm ${persona.label}, ready to collaborate in ${group.title}.`,
      prefsToTest,
    );
  };

  const handleSend = async () => {
    const typedText = input.trim();
    const next = await sendGroupTurn();
    if (next && voiceCallActiveRef.current) {
      if (typedText) appendVoiceTurn("user", typedText);
      await speakLatestRoomReply(next);
      if (voiceCallActiveRef.current && !voiceMutedRef.current) {
        const loopId = voiceLoopIdRef.current + 1;
        voiceLoopIdRef.current = loopId;
        void runVoiceListenLoop(loopId);
      }
    }
  };

  const sendGroupTurnRef = useRef(sendGroupTurn);
  sendGroupTurnRef.current = sendGroupTurn;

  useEffect(() => {
    const onVaultFormResolved = (ev: Event) => {
      const detail = (ev as CustomEvent<VaultSecureFormResolution>).detail;
      if (!detail || !detail.botNotificationText) return;
      const matchesGroup =
        detail.groupId === group.id ||
        (!detail.groupId && !!detail.botId && members.some((m) => m.id === detail.botId));
      if (!matchesGroup) return;
      void sendGroupTurnRef.current(detail.botNotificationText);
    };
    window.addEventListener("androidcode:vault-secure-form-resolved", onVaultFormResolved);
    return () =>
      window.removeEventListener("androidcode:vault-secure-form-resolved", onVaultFormResolved);
  }, [group.id, members]);

  const handleDeleteGroup = async () => {
    setDeleting(true);
    try {
      await botsApi.deleteGroupChat(group.id);
      setDeleteConfirmOpen(false);
      onDeleted();
    } catch (e) {
      setErrorMsg(e instanceof Error ? e.message : "Failed to delete room");
    } finally {
      setDeleting(false);
    }
  };

  const hasSendablePayload = input.trim().length > 0 || attachments.length > 0;

  return (
    <div
      className="relative flex h-full w-full flex-col bg-background text-foreground"
      data-testid="bots-group-chat-view"
      data-android-ime-stage="true"
    >
      {/* Subtle top gradient scrim so scrolled messages fade cleanly under the floating pill */}
      <div className="pointer-events-none absolute inset-x-0 top-0 z-10 h-20 bg-gradient-to-b from-background via-background/85 to-transparent" />

      {/* Floating Airy Header matching BotChatView */}
      <div className="pointer-events-none absolute inset-x-0 top-0 z-20 flex flex-col">
        <div className="flex items-center justify-between gap-2 px-3.5 pt-3 pb-2">
          <motion.button
            type="button"
            whileTap={{ scale: 0.92 }}
            onClick={onBack}
            aria-label="Back to Bots"
            data-testid="bots-group-back"
            className="pointer-events-auto flex size-10 shrink-0 items-center justify-center rounded-full border border-border/75 bg-card/92 text-foreground shadow-[0_2px_10px_rgba(0,0,0,0.06)] backdrop-blur-xl"
          >
            <ChevronLeft className="size-5" />
          </motion.button>

          {/* Centered Frosted Room Pill — tap to inspect members & mention */}
          <motion.button
            type="button"
            whileTap={{ scale: 0.97 }}
            onClick={() => setMembersSheetOpen(true)}
            data-testid="bots-group-header-pill"
            className={`pointer-events-auto flex min-w-0 items-center gap-2 rounded-full border border-border/75 bg-card/94 py-1.5 pr-3.5 pl-2 shadow-[0_4px_18px_-4px_rgba(0,0,0,0.09)] backdrop-blur-xl ${
              otherActiveVoiceCall && !voiceCallActive ? "max-w-[46%] sm:max-w-[58%]" : "max-w-[66%]"
            }`}
          >
            <div className="flex shrink-0 -space-x-2">
              {members.slice(0, 3).map((m) => (
                <div key={m.id} className="shrink-0">
                  <BotMascotAvatar
                    botId={m.id}
                    shape={m.avatarShape}
                    color={m.avatarColor}
                    imageUrl={m.avatarImageUrl ?? undefined}
                    size={24}
                    mood={sending ? "working" : voiceCallActive ? "listening" : "idle"}
                    seed={m.botKey}
                  />
                </div>
              ))}
            </div>
            <div className="min-w-0 text-left">
              <div className="truncate text-[14.5px] font-semibold leading-tight text-foreground">
                {group.title}
              </div>
              <div className="truncate text-[10.5px] font-medium text-foreground-subtle">
                {members.length} {members.length === 1 ? "bot" : "bots"}
              </div>
            </div>
          </motion.button>

          {/* Other Active Voice Call Pill + Overflow Menu Button */}
          <div className="pointer-events-auto relative flex shrink-0 items-center gap-1.5">
            {otherActiveVoiceCall && !voiceCallActive && onReturnToVoiceCall ? (
              <BotOtherVoiceCallPill
                bot={otherActiveVoiceCall.bot}
                elapsedSecs={otherActiveVoiceCall.elapsedSecs}
                onClick={onReturnToVoiceCall}
              />
            ) : null}
            <motion.button
              type="button"
              whileTap={{ scale: 0.92 }}
              onClick={() => setMenuOpen((v) => !v)}
              aria-label="Room options"
              data-testid="bots-group-overflow-btn"
              className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card/92 text-foreground shadow-[0_2px_10px_rgba(0,0,0,0.06)] backdrop-blur-xl"
            >
              <MoreHorizontal className="size-5" />
            </motion.button>

            <AnimatePresence>
              {menuOpen ? (
                <>
                  <div className="fixed inset-0 z-20" onClick={() => setMenuOpen(false)} />
                  <motion.div
                    initial={{ opacity: 0, scale: 0.94, y: -4 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.94, y: -4 }}
                    transition={botSprings.snappy}
                    data-testid="bots-group-overflow-menu"
                    className="absolute top-12 right-0 z-30 w-52 overflow-hidden rounded-[20px] border border-border/80 bg-card/98 p-1.5 shadow-[0_14px_34px_-6px_rgba(0,0,0,0.18)] backdrop-blur-xl"
                  >
                    <button
                      type="button"
                      onClick={() => {
                        setMenuOpen(false);
                        setMembersSheetOpen(true);
                      }}
                      className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-foreground hover:bg-surface"
                    >
                      <Users className="size-4 text-foreground-subtle" />
                      Room Members ({members.length})
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setMenuOpen(false);
                        insertMention("everyone");
                      }}
                      className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-foreground hover:bg-surface"
                    >
                      <AtSign className="size-4 text-violet-600 dark:text-violet-400" />
                      Mention @everyone
                    </button>
                    <div className="my-1 border-t border-border/60" />
                    <button
                      type="button"
                      data-testid="bots-group-delete-trigger"
                      onClick={() => {
                        setMenuOpen(false);
                        setDeleteConfirmOpen(true);
                      }}
                      className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-rose-600 hover:bg-rose-500/10 dark:text-rose-400"
                    >
                      <Trash2 className="size-4" />
                      Delete Room
                    </button>
                  </motion.div>
                </>
              ) : null}
            </AnimatePresence>
          </div>
        </div>

        {/* Floating Live Voice Call Top Pill when Voice Chat is active in this Room */}
        <AnimatePresence>
          {voiceCallActive && !viewerFile ? (
            <BotVoiceTopPill
              bot={roomBotSummary}
              phase={voicePhase}
              muted={voiceMuted}
              micLevel={micLevel}
              partialTranscript={partialTranscript}
              statusHint={voiceStatusHint}
              turns={liveVoiceTurns}
              prefs={voicePrefs}
              onUpdatePrefs={handleUpdateVoicePrefs}
              onPreviewVoice={handlePreviewVoice}
              onExpandFullScreen={() => setVoiceFullScreenMode("conversation")}
              onToggleMute={handleToggleVoiceMute}
              onEndCall={handleEndVoiceCall}
            />
          ) : null}
        </AnimatePresence>
      </div>

      {/* Messages Timeline */}
      <div
        ref={listRef}
        data-v4-timeline-scroll="true"
        data-ac-ime-glide="true"
        className={`flex-1 overflow-y-auto px-4 pb-4 space-y-3.5 ${
          voiceCallActive && !viewerFile ? "pt-38" : "pt-20"
        }`}
      >
        {displayedMessages.length === 0 ? (
          <div className="mx-auto mt-12 flex max-w-sm flex-col items-center text-center space-y-4">
            {/* Clustered Living Mascot Stage */}
            <div className="flex items-center justify-center -space-x-3">
              {members.slice(0, 4).map((m, idx) => (
                <div key={m.id} style={{ zIndex: 10 - idx }} className="transition-transform">
                  <BotMascotAvatar
                    botId={m.id}
                    shape={m.avatarShape}
                    color={m.avatarColor}
                    imageUrl={m.avatarImageUrl ?? undefined}
                    size={idx === 0 ? 58 : 48}
                    mood="happy"
                    seed={m.botKey}
                  />
                </div>
              ))}
            </div>
            <div className="space-y-1">
              <h3 className="text-[18px] font-semibold tracking-tight text-foreground">
                {group.title}
              </h3>
              <p className="text-[13px] leading-relaxed text-foreground-subtle">
                {members.length}-bot collaborative room. Attach files or images, talk by voice,
                tag a teammate with <span className="font-mono text-foreground">@bot</span>, or
                broadcast to{" "}
                <span className="font-mono text-violet-600 dark:text-violet-400">@everyone</span>.
              </p>
            </div>
            {/* Clean Quick-Mention Starter Chips */}
            <div className="flex flex-wrap justify-center gap-1.5 pt-1">
              <button
                type="button"
                data-testid="bots-group-starter-everyone"
                onClick={() => insertMention("everyone")}
                className="inline-flex items-center gap-1 rounded-full border border-violet-500/30 bg-violet-600/10 px-3 py-1.5 text-[12px] font-semibold text-violet-700 active:scale-95 dark:bg-violet-500/18 dark:text-violet-200"
              >
                <AtSign className="size-3" />
                everyone
              </button>
              {members.map((m) => {
                const isCoord = group.coordinatorBotId === m.id;
                return (
                  <button
                    key={m.id}
                    type="button"
                    data-testid={`bots-group-starter-${m.botKey}`}
                    onClick={() => insertMention(m.botKey)}
                    className="inline-flex items-center gap-1.5 rounded-full border border-border/75 bg-card px-3 py-1.5 text-[12px] font-medium text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.03)] active:scale-95"
                  >
                    {isCoord ? <Crown className="size-3 text-amber-500" /> : null}
                    <span>@{m.name}</span>
                  </button>
                );
              })}
            </div>
          </div>
        ) : null}

        {displayedMessages.map((m) => {
          const isUser = m.senderKind === "user";
          const botMember = memberMap.get(m.senderId);
          const quotedMsg = m.replyToId ? messageMap.get(m.replyToId) : undefined;
          const isHandoffReply =
            !isUser && quotedMsg !== undefined && quotedMsg.senderKind === "bot";
          const showQuotedCard = quotedMsg !== undefined && (isUser || isHandoffReply);
          const msgAttachments = m.attachments ?? [];
          const activeReactions = optimisticReactions[m.id] ?? m.reactions ?? [];
          const exitingRx = (exitingReactions[m.id] ?? []).filter(
            (e) => !activeReactions.includes(e),
          );
          const hasHeart = activeReactions.includes("❤️") || activeReactions.includes("❤");
          const hasThumbUp = activeReactions.includes("👍");
          const hasThumbDown = activeReactions.includes("👎");

          return (
            <div
              key={m.id}
              data-testid={`bots-group-msg-${m.senderKind}`}
              data-group-msg-id={m.id}
              data-sender-id={m.senderId}
              className={`bot-msg-rise flex flex-col gap-1 ${isUser ? "items-end" : "items-start"}`}
            >
              {!isUser ? (
                <div
                  data-testid="bots-group-msg-header"
                  className="flex w-full max-w-[92%] flex-col gap-1 pl-1"
                >
                  <div className="flex min-w-0 items-center gap-1.5 text-[12px] leading-tight">
                    {botMember ? (
                      <div className="shrink-0">
                        <BotMascotAvatar
                          botId={botMember.id}
                          shape={botMember.avatarShape}
                          color={botMember.avatarColor}
                          imageUrl={botMember.avatarImageUrl ?? undefined}
                          size={20}
                          mood="idle"
                          seed={botMember.botKey}
                        />
                      </div>
                    ) : null}
                    <span className="min-w-0 truncate font-semibold text-foreground/95">
                      {m.senderName}
                    </span>
                    {group.coordinatorBotId === m.senderId ? (
                      <span className="inline-flex shrink-0 items-center gap-0.5 whitespace-nowrap rounded-full bg-amber-500/15 px-1.5 py-0.5 text-[9.5px] font-semibold text-amber-600 dark:text-amber-400">
                        <Crown className="size-2.5" />
                        Coordinator
                      </span>
                    ) : null}
                    <span className="shrink-0 whitespace-nowrap text-[11px] font-normal text-foreground-subtle/75">
                      · {formatChatTimestampVi(m.createdAtMs)}
                    </span>
                  </div>
                  {isHandoffReply && quotedMsg ? (
                    <div className="pl-[26px]">
                      <span
                        data-testid="bots-group-handoff-badge"
                        className="inline-flex max-w-full items-center gap-1 rounded-full bg-violet-500/12 px-2 py-0.5 text-[10.5px] font-medium leading-tight text-violet-600 dark:bg-violet-500/18 dark:text-violet-300"
                      >
                        <CornerDownRight className="size-2.5 shrink-0" />
                        <span className="truncate">Handoff from {quotedMsg.senderName}</span>
                      </span>
                    </div>
                  ) : null}
                </div>
              ) : null}

              <div className="group relative max-w-[88%]">
                {/* Bubble with Long-Press Context Menu */}
                <div
                  onPointerDown={(e) =>
                    startLongPress(e, m, isUser ? "user-text" : "assistant-text")
                  }
                  onPointerMove={moveLongPress}
                  onPointerUp={cancelLongPress}
                  onPointerCancel={cancelLongPress}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setContextMenuTarget({
                      kind: isUser ? "user-text" : "assistant-text",
                      message: toSyntheticBotMessage(m, storageBotId),
                      cleanText: m.content,
                    });
                  }}
                  className={`rounded-[20px] px-4 py-2.5 text-[14.5px] leading-relaxed select-text ${
                    isUser
                      ? "whitespace-pre-wrap rounded-br-[6px] bg-violet-600 text-white shadow-[0_4px_14px_-4px_rgba(124,58,237,0.4)]"
                      : "bot-bubble-specular space-y-1.5 rounded-bl-[6px] border border-border/75 bg-card text-foreground shadow-[0_2px_10px_rgba(0,0,0,0.03)]"
                  }`}
                >
                  {showQuotedCard && quotedMsg ? (
                    <div
                      data-testid="bots-group-quoted-preview"
                      className={`mb-2 rounded-xl border-l-2 px-2.5 py-1.5 text-[12px] leading-snug ${
                        isUser
                          ? "border-white/60 bg-white/14 text-white/90"
                          : "border-violet-500/55 bg-surface/80 text-foreground-subtle"
                      }`}
                    >
                      <div className="font-semibold text-[11px] opacity-90">
                        {isHandoffReply
                          ? `Handoff · ${quotedMsg.senderName}`
                          : `Replying to ${quotedMsg.senderName}`}
                      </div>
                      <div className="line-clamp-2 opacity-85">{quotedMsg.content}</div>
                    </div>
                  ) : null}

                  {/* Message Attachments (Images + Universal Clickable File Cards) */}
                  {msgAttachments.length > 0 ? (
                    <div className="mb-2 flex flex-col gap-1.5">
                      {msgAttachments.map((att, aIdx) => {
                        const isImg =
                          Boolean(att.dataUrl) &&
                          (att.mimeType?.startsWith("image/") ||
                            att.dataUrl!.startsWith("data:image/"));
                        if (isImg) {
                          return (
                            <button
                              key={`${m.id}-att-${aIdx}`}
                              type="button"
                              data-testid={`bots-group-msg-image-${aIdx}`}
                              onClick={() => openAttachmentInViewer(att)}
                              onPointerDown={(e) => {
                                e.stopPropagation();
                                startLongPress(e, m, "image", att);
                              }}
                              onPointerMove={moveLongPress}
                              onPointerUp={cancelLongPress}
                              onPointerCancel={cancelLongPress}
                              className="overflow-hidden rounded-2xl border border-black/10 text-left"
                            >
                              <img
                                src={att.dataUrl}
                                alt={att.name}
                                className="max-h-56 w-full object-cover"
                              />
                            </button>
                          );
                        }
                        return (
                          <div
                            key={`${m.id}-att-${aIdx}`}
                            data-testid={`bots-group-msg-file-${aIdx}`}
                            onPointerDown={(e) => {
                              e.stopPropagation();
                              startLongPress(e, m, "file", att);
                            }}
                            onPointerMove={moveLongPress}
                            onPointerUp={cancelLongPress}
                            onPointerCancel={cancelLongPress}
                          >
                            <BotAttachmentFileCard
                              attachment={att}
                              inverted={isUser}
                              compact
                              onClick={() => openAttachmentInViewer(att)}
                            />
                          </div>
                        );
                      })}
                    </div>
                  ) : null}

                  {isUser
                    ? renderBotInlineText(m.content, undefined, false, members, {
                        surface: "on-bubble-dark",
                        accentMode: appearance.accentMode,
                      })
                    : renderBotFormattedText(
                        m.content.replace(/<sources>[\s\S]*?<\/sources>/gi, "").trim(),
                        undefined,
                        false,
                        members,
                        {
                          surface: "inline",
                          accentMode: appearance.accentMode,
                        },
                      )}
                </div>

                {/* Active & Exiting Emoji Reaction Pills (1-reaction replacement animation!) */}
                {activeReactions.length > 0 || exitingRx.length > 0 ? (
                  <div
                    data-testid={`bots-group-msg-reactions-${m.id}`}
                    className={`mt-1 flex flex-wrap items-center gap-1 px-1 ${
                      isUser ? "justify-end" : "justify-start"
                    }`}
                  >
                    {activeReactions.map((emo) => {
                      const isBumping = bumpingRxKey === `${m.id}:${emo}`;
                      return (
                        <button
                          key={emo}
                          type="button"
                          onClick={() => void handleReactGroupMessage(m, emo)}
                          className={`inline-flex items-center gap-1 rounded-full border border-violet-500/35 bg-violet-600/12 px-2 py-0.5 text-[12.5px] leading-none text-foreground shadow-2xs transition-transform active:scale-90 dark:bg-violet-500/20 ${
                            isBumping ? "bot-rx-pop" : ""
                          }`}
                        >
                          <span>{emo}</span>
                        </button>
                      );
                    })}
                    {exitingRx.map((emo) => (
                      <span
                        key={`exit-${emo}`}
                        className="bot-rx-exit inline-flex items-center rounded-full border border-border/70 bg-card px-2 py-0.5 text-[12.5px] leading-none"
                      >
                        {emo}
                      </span>
                    ))}
                  </div>
                ) : null}

                {/* Full Action Strip matching 1-on-1 Bot Chat */}
                <div
                  className={`mt-1 flex items-center gap-0.5 px-1 ${
                    isUser ? "justify-end" : "justify-start"
                  }`}
                >
                  {!isUser ? (
                    <button
                      type="button"
                      title="Love"
                      data-testid={`bots-group-msg-heart-${m.id}`}
                      onClick={() => void handleReactGroupMessage(m, "❤️")}
                      className={`rounded-full p-1 transition-transform active:scale-125 ${
                        hasHeart
                          ? "text-rose-500"
                          : "text-foreground-subtle/75 hover:text-rose-500"
                      }`}
                    >
                      <Heart className={`size-3.5 ${hasHeart ? "fill-rose-500" : ""}`} />
                    </button>
                  ) : null}

                  <button
                    type="button"
                    title="Reply"
                    data-testid="bots-group-msg-reply"
                    onClick={() => {
                      setReplyTo({
                        id: m.id,
                        sender: m.senderName,
                        snippet: m.content.slice(0, 80),
                      });
                      inputRef.current?.focus();
                    }}
                    className="rounded-full p-1 text-foreground-subtle/75 hover:bg-surface hover:text-foreground"
                  >
                    <Reply className="size-3.5" />
                  </button>

                  {!isUser ? (
                    <>
                      <button
                        type="button"
                        title="Thumbs up"
                        data-testid={`bots-group-msg-up-${m.id}`}
                        onClick={() => void handleReactGroupMessage(m, "👍")}
                        className={`rounded-full p-1 transition-transform active:scale-125 ${
                          hasThumbUp
                            ? "text-emerald-500"
                            : "text-foreground-subtle/75 hover:text-emerald-500"
                        }`}
                      >
                        <ThumbsUp
                          className={`size-3.5 ${hasThumbUp ? "fill-emerald-500/25" : ""}`}
                        />
                      </button>
                      <button
                        type="button"
                        title="Thumbs down"
                        data-testid={`bots-group-msg-down-${m.id}`}
                        onClick={() => void handleReactGroupMessage(m, "👎")}
                        className={`rounded-full p-1 transition-transform active:scale-125 ${
                          hasThumbDown
                            ? "text-rose-500"
                            : "text-foreground-subtle/75 hover:text-rose-500"
                        }`}
                      >
                        <ThumbsDown
                          className={`size-3.5 ${hasThumbDown ? "fill-rose-500/25" : ""}`}
                        />
                      </button>
                    </>
                  ) : null}

                  <button
                    type="button"
                    title="Copy"
                    data-testid="bots-group-msg-copy"
                    onClick={() => void handleCopyMessage(m.id, m.content)}
                    className={`rounded-full p-1 transition-colors ${
                      copiedMsgId === m.id
                        ? "text-emerald-500"
                        : "text-foreground-subtle/75 hover:bg-surface hover:text-foreground"
                    }`}
                  >
                    {copiedMsgId === m.id ? (
                      <Check className="size-3.5" />
                    ) : (
                      <Copy className="size-3.5" />
                    )}
                  </button>

                  {!isUser ? (
                    <button
                      type="button"
                      title={speakingMsgId === m.id ? "Stop speaking" : "Read aloud (TTS)"}
                      data-testid={`bots-group-msg-tts-${m.id}`}
                      onClick={() => handleToggleSpeak(m.id, m.content)}
                      className={`rounded-full p-1 ${
                        speakingMsgId === m.id
                          ? "text-violet-600 dark:text-violet-400"
                          : "text-foreground-subtle/75 hover:text-foreground"
                      }`}
                    >
                      {speakingMsgId === m.id ? (
                        <VolumeX className="size-3.5" />
                      ) : (
                        <Volume2 className="size-3.5" />
                      )}
                    </button>
                  ) : null}

                  <button
                    type="button"
                    title="More reactions & actions"
                    data-testid={`bots-group-msg-more-${m.id}`}
                    onClick={() =>
                      setContextMenuTarget({
                        kind: isUser ? "user-text" : "assistant-text",
                        message: toSyntheticBotMessage(m, storageBotId),
                        cleanText: m.content,
                      })
                    }
                    className="rounded-full p-1 text-foreground-subtle/75 hover:bg-surface hover:text-foreground"
                  >
                    <MoreHorizontal className="size-3.5" />
                  </button>
                </div>
              </div>
            </div>
          );
        })}

        {sending ? (
          <div
            data-testid="bots-group-collaborating-status"
            className="bot-msg-rise flex items-center gap-2.5 pl-1 pt-1"
          >
            <div className="flex shrink-0 -space-x-1.5">
              {members.slice(0, 3).map((m) => (
                <BotMascotAvatar
                  key={m.id}
                  botId={m.id}
                  shape={m.avatarShape}
                  color={m.avatarColor}
                  imageUrl={m.avatarImageUrl ?? undefined}
                  size={22}
                  mood="working"
                  seed={m.botKey}
                />
              ))}
            </div>
            <BotTypingDotsBubble noEnterAnim />
            <span className="bot-shimmer-subtle text-[13px] font-medium">
              {collaboratingLabel}
            </span>
          </div>
        ) : null}

        {/* Sequential FIFO Queued Follow-Up Tasks (run automatically after current room turn!) */}
        {queuedTasks.map((qt, qIdx) => (
          <div
            key={qt.id}
            data-testid={`bots-group-queued-task-${qIdx}`}
            className="bot-msg-rise flex flex-col items-end gap-1 pt-2"
          >
            <div className="relative max-w-[84%]">
              <span
                title="Room queued your follow-up task"
                className="bot-rx-pill bot-rx-pop absolute -top-3.5 right-3 z-10 text-[12.5px] leading-none"
              >
                👀
              </span>
              <div className="rounded-[20px] rounded-br-[6px] bg-violet-600/85 px-4 py-2 text-[14.5px] leading-relaxed text-white shadow-xs">
                {qt.text || `Attached ${qt.attachments.length} file(s)`}
              </div>
            </div>
            <div className="flex items-center gap-2 pr-1 text-[11px] font-medium text-foreground-subtle">
              <span>Queued #{qIdx + 1} · Runs after current</span>
              <button
                type="button"
                data-testid={`bots-group-queued-run-now-${qIdx}`}
                onClick={() => void handleRunQueuedNow(qt.id)}
                className="rounded-full bg-surface px-2 py-0.5 text-[10.5px] font-semibold text-foreground hover:bg-surface/80"
              >
                Run now
              </button>
              <button
                type="button"
                data-testid={`bots-group-queued-remove-${qIdx}`}
                onClick={() => handleRemoveQueuedTask(qt.id)}
                className="rounded-full px-1.5 py-0.5 text-[10.5px] text-foreground-subtle hover:text-rose-500"
              >
                Cancel
              </button>
            </div>
          </div>
        ))}

        {errorMsg ? (
          <div className="rounded-2xl border border-rose-500/35 bg-rose-500/10 px-3.5 py-2.5 text-xs text-rose-600 dark:text-rose-400">
            {errorMsg}
          </div>
        ) : null}
      </div>

      {/* Hidden Universal Multi-File & Image Pickers (ALL formats supported!) */}
      <input
        ref={fileInputRef}
        type="file"
        accept="*/*"
        multiple
        data-testid="bots-group-file-input"
        onChange={handleFileAttach}
        className="hidden"
      />
      <input
        ref={imageInputRef}
        type="file"
        accept="image/*"
        multiple
        data-testid="bots-group-image-input"
        onChange={handleFileAttach}
        className="hidden"
      />

      {/* Bottom IME-Safe Flex Composer Container */}
      <div
        data-v4-composer-dock="true"
        data-ac-ime-glide="true"
        className="relative shrink-0 bg-gradient-to-t from-background via-background/96 to-background/60 px-3.5 pt-2 pb-4"
      >
        {/* Inline /help Quick Reference Card */}
        <AnimatePresence>
          {localHelpBanner ? (
            <motion.div
              key="room-slash-help-card"
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 6 }}
              data-testid="bots-group-help-card"
              className="mb-1.5 max-h-[34vh] overflow-y-auto rounded-[18px] border border-border/80 bg-card/98 p-3 text-[12px] leading-relaxed text-foreground shadow-lg backdrop-blur-xl"
            >
              <div className="mb-1.5 flex items-center justify-between">
                <span className="text-[12.5px] font-semibold text-foreground">
                  Room slash commands
                </span>
                <button
                  type="button"
                  onClick={() => setLocalHelpBanner(null)}
                  className="rounded-full p-1 text-foreground-subtle hover:bg-surface hover:text-foreground"
                >
                  <X className="size-3.5" />
                </button>
              </div>
              <pre className="whitespace-pre-wrap font-sans text-[12px] text-foreground-subtle">
                {localHelpBanner}
              </pre>
            </motion.div>
          ) : null}
        </AnimatePresence>

        {/* Minimalist Vertical `/` Slash Command Menu (NO header, NO footer — identical to Bots 1-1) */}
        <BotSlashCommandMenu
          open={showSlashMenu}
          commands={filteredSlashCommands}
          activeIndex={slashActiveIdx}
          onSelect={handleSelectRoomSlashCommand}
          testId="bots-group-slash-menu"
        />

        {/* `@mention` Autocomplete Popover (clean synchronized `[BotMascotAvatar + Bot Name]`, zero slug clutter!) */}
        <AnimatePresence>
          {!showSlashMenu && showMentions ? (
            <motion.div
              initial={{ opacity: 0, y: 8, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 8, scale: 0.98 }}
              transition={botSprings.snappy}
              data-testid="bots-group-mention-popover"
              className="absolute right-3.5 bottom-full left-3.5 z-30 mb-2 max-h-[min(38vh,248px)] overflow-y-auto rounded-[20px] border border-border/80 bg-card/98 p-1.5 shadow-[0_14px_34px_-8px_rgba(0,0,0,0.18)] backdrop-blur-xl space-y-0.5"
            >
              {!activeMentionFilter || "everyone".includes(activeMentionFilter.toLowerCase()) ? (
                <button
                  type="button"
                  data-testid="bots-group-mention-opt-everyone"
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => insertMention("everyone")}
                  className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13.5px] font-semibold text-[#2563EB] hover:bg-surface dark:text-[#60A5FA]"
                >
                  <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-[#2563EB]/12 dark:bg-[#2563EB]/22">
                    <Users className="size-3.5" />
                  </span>
                  <span className="truncate">Everyone</span>
                  <span className="min-w-0 truncate text-[12px] font-normal text-foreground-subtle">
                    Ask the whole room
                  </span>
                </button>
              ) : null}
              {filteredMentionMembers.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  data-testid={`bots-group-mention-opt-${m.botKey}`}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => insertMention(m.botKey)}
                  className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13.5px] font-medium text-foreground hover:bg-surface active:bg-surface"
                >
                  <BotMascotAvatar
                    botId={m.id}
                    shape={m.avatarShape}
                    color={m.avatarColor}
                    imageUrl={m.avatarImageUrl ?? undefined}
                    size={24}
                    mood="idle"
                    seed={m.botKey}
                  />
                  <span className="min-w-0 flex-1 truncate font-semibold text-foreground">
                    {m.name}
                  </span>
                  {group.coordinatorBotId === m.id ? (
                    <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full bg-amber-500/15 px-2 py-0.5 text-[10.5px] font-semibold text-amber-600 dark:text-amber-400">
                      <Crown className="size-2.5 shrink-0" />
                      Coordinator
                    </span>
                  ) : null}
                </button>
              ))}
            </motion.div>
          ) : null}
        </AnimatePresence>

        {/* Quoted Reply Bar */}
        {replyTo ? (
          <div
            data-testid="bots-group-reply-bar"
            className="mb-2 flex items-center justify-between gap-2 rounded-2xl border border-border/75 bg-card/95 px-3.5 py-2 text-xs shadow-xs"
          >
            <span className="truncate text-foreground-subtle">
              Replying to <strong className="text-foreground">{replyTo.sender}</strong>:{" "}
              {replyTo.snippet}
            </span>
            <button
              type="button"
              onClick={() => setReplyTo(null)}
              className="flex size-5 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
            >
              <X className="size-3.5" />
            </button>
          </div>
        ) : null}

        {/* Attached Files & Images Preview Tray */}
        {attachments.length > 0 ? (
          <div
            data-testid="bots-group-attachments-tray"
            className="mb-2 flex gap-2 overflow-x-auto pb-0.5 no-scrollbar"
          >
            {attachments.map((att, aIdx) => {
              const isImg =
                Boolean(att.dataUrl) &&
                (att.mimeType?.startsWith("image/") || att.dataUrl!.startsWith("data:image/"));
              return (
                <div
                  key={`${att.name}-${aIdx}`}
                  className="relative flex shrink-0 items-center gap-1.5 rounded-xl border border-border/80 bg-card px-2 py-1 text-[11.5px] shadow-2xs"
                >
                  {isImg ? (
                    <button
                      type="button"
                      onClick={() => openAttachmentInViewer(att)}
                      aria-label={`Preview ${att.name}`}
                    >
                      <img
                        src={att.dataUrl}
                        alt={att.name}
                        className="size-7 rounded-lg object-cover"
                      />
                    </button>
                  ) : (
                    <button
                      type="button"
                      onClick={() => openAttachmentInViewer(att)}
                      aria-label={`Preview ${att.name}`}
                      className="flex items-center text-violet-600 dark:text-violet-400"
                    >
                      <Paperclip className="size-3.5" />
                    </button>
                  )}
                  <span className="max-w-[112px] truncate font-medium text-foreground">
                    {att.name}
                  </span>
                  {isImg ? (
                    <button
                      type="button"
                      aria-label={`Annotate ${att.name}`}
                      onClick={() =>
                        setMarkupDraft({
                          dataUrl: att.dataUrl!,
                          fileName: att.name,
                          replaceIndex: aIdx,
                        })
                      }
                      className="rounded-full p-0.5 text-foreground-subtle hover:bg-surface hover:text-violet-500"
                    >
                      <Pencil className="size-3" />
                    </button>
                  ) : null}
                  <button
                    type="button"
                    aria-label={`Remove ${att.name}`}
                    onClick={() => setAttachments((prev) => prev.filter((_, i) => i !== aIdx))}
                    className="text-foreground-subtle hover:text-rose-500"
                  >
                    <X className="size-3" />
                  </button>
                </div>
              );
            })}
          </div>
        ) : null}

        {/* Airy 2-Row Omni Composer Pill: Living @Mention Chips + Input (with onPaste) + Synchronized [+ @] + Right [Mic · Blue Voice Chat · Blue Send/Stop] */}
        <div className="relative rounded-[26px] border border-border/80 bg-card/98 px-3 pt-2.5 pb-2 shadow-[0_8px_28px_-8px_rgba(0,0,0,0.12)] backdrop-blur-xl">
          {/* Synchronized Compact Keyboard-Safe `+` Popover (identical to 1-on-1 Bots!) */}
          <BotPlusActionMenu
            open={attachMenuOpen}
            onClose={() => setAttachMenuOpen(false)}
            onAttachFiles={() => fileInputRef.current?.click()}
            onAttachImages={() => imageInputRef.current?.click()}
            onPasteClipboard={() => void handlePasteFromClipboardMenu()}
            onOpenSkills={
              onOpenCoordinatorSkills && storageBotId
                ? () => onOpenCoordinatorSkills(storageBotId)
                : undefined
            }
            onOpenConnectors={onOpenConnectors}
            testId="bots-group-attach-popover"
            itemPrefix="bots-group"
          />

          <div className="flex flex-wrap items-center gap-1.5 px-1 pb-1.5">
            {selectedMentions.map((chip) => {
              const botMember = chip.everyone ? undefined : memberMap.get(chip.id);
              return (
                <BotMentionChip
                  key={chip.id}
                  bot={botMember}
                  everyone={Boolean(chip.everyone)}
                  testId={`bots-group-composer-chip-${chip.key}`}
                  onRemove={() =>
                    setSelectedMentions((prev) => prev.filter((x) => x.id !== chip.id))
                  }
                />
              );
            })}
            <input
              ref={inputRef}
              type="text"
              spellCheck={appearance.spellCheck}
              value={input}
              onPaste={handleComposerPaste}
              onChange={(e) => handleInputChange(e.target.value)}
              onKeyDown={(e) => {
                if (showSlashMenu) {
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setSlashActiveIdx((i) => (i + 1) % filteredSlashCommands.length);
                    return;
                  }
                  if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setSlashActiveIdx(
                      (i) => (i - 1 + filteredSlashCommands.length) % filteredSlashCommands.length,
                    );
                    return;
                  }
                  if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
                    const picked = filteredSlashCommands[slashActiveIdx] ?? filteredSlashCommands[0];
                    if (picked) {
                      e.preventDefault();
                      handleSelectRoomSlashCommand(picked);
                      return;
                    }
                  }
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setInput("");
                    return;
                  }
                }
                if (e.key === "Backspace" && !input && selectedMentions.length > 0) {
                  e.preventDefault();
                  setSelectedMentions((prev) => prev.slice(0, -1));
                  return;
                }
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  void handleSend();
                }
              }}
              placeholder={
                listeningVoice
                  ? "Listening for voice command..."
                  : selectedMentions.length > 0
                    ? "Ask tagged bot..."
                    : sending
                      ? "Queue next command (runs after current)..."
                      : `Message ${group.title}...`
              }
              data-testid="bots-group-input"
              className="min-w-[120px] flex-1 bg-transparent text-[15px] text-foreground placeholder:text-foreground-subtle/75 outline-none"
            />
          </div>

          <div className="flex items-center justify-between gap-2 pt-0.5">
            <div className="flex min-w-0 items-center gap-1.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.9 }}
                onClick={() => {
                  setAttachMenuOpen((v) => !v);
                  setShowMentions(false);
                }}
                data-testid="bots-group-attach-btn"
                aria-label="Attach files or actions"
                className={`flex size-8.5 shrink-0 items-center justify-center rounded-full transition-colors ${
                  attachMenuOpen
                    ? "bg-[#2563EB]/14 text-[#2563EB] dark:text-[#60A5FA]"
                    : "bg-surface text-foreground hover:bg-surface/80"
                }`}
              >
                <Plus
                  className={`size-4 transition-transform duration-150 ${
                    attachMenuOpen ? "rotate-45" : ""
                  }`}
                />
              </motion.button>

              <button
                type="button"
                onClick={() => {
                  setShowMentions((v) => !v);
                  setAttachMenuOpen(false);
                }}
                data-testid="bots-group-mention-btn"
                className={`flex size-8.5 shrink-0 items-center justify-center rounded-full transition-colors ${
                  showMentions
                    ? "bg-[#2563EB]/14 text-[#2563EB] dark:text-[#60A5FA]"
                    : "text-foreground-subtle hover:bg-surface hover:text-foreground"
                }`}
                aria-label="Mention bot"
              >
                <AtSign className="size-4" />
              </button>
            </div>

            {/* Right Omni Controls: Mic Dictation + Vivid Blue Voice Chat ALWAYS accessible; rightmost flips Blue Send Arrow / Red-Square Running Stop */}
            <div className="flex shrink-0 items-center gap-1.5">
              {!voiceCallActive ? (
                <button
                  type="button"
                  onClick={() => void handleVoiceDictation()}
                  aria-label="Voice dictation"
                  data-testid="bots-group-mic-btn"
                  className={`flex size-8.5 shrink-0 items-center justify-center rounded-full transition-colors ${
                    listeningVoice
                      ? "bg-rose-500/15 text-rose-500 ring-2 ring-rose-500/35"
                      : "text-foreground-subtle hover:bg-surface hover:text-foreground"
                  }`}
                >
                  <Mic className="size-4.5" />
                </button>
              ) : null}

              {!voiceCallActive ? (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.9 }}
                  onClick={handleStartVoiceCall}
                  aria-label="Start group voice chat"
                  data-testid="bots-group-voice-call-btn"
                  className={`flex size-8.5 shrink-0 items-center justify-center rounded-full transition-colors ${
                    !hasSendablePayload && !sending
                      ? "bg-[#2563EB] text-white shadow-[0_3px_12px_-2px_rgba(37,99,235,0.45)] hover:bg-[#1D4ED8]"
                      : "border border-border/80 bg-surface text-foreground shadow-2xs hover:bg-surface/80 dark:bg-white/12"
                  }`}
                >
                  <VoiceWaveActionIcon className="size-[17px]" />
                </motion.button>
              ) : null}

              {hasSendablePayload ? (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => void handleSend()}
                  aria-label={sending ? "Queue next command" : "Send to room"}
                  data-testid="bots-group-send"
                  className="flex size-8.5 shrink-0 items-center justify-center rounded-full bg-[#2563EB] text-white shadow-[0_3px_12px_-2px_rgba(37,99,235,0.5)] transition-colors hover:bg-[#1D4ED8]"
                >
                  <ArrowUp className="size-4.5 stroke-[2.25]" />
                </motion.button>
              ) : sending ? (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.9 }}
                  onClick={() => void handleStopRoomRun()}
                  aria-label="Stop running room task"
                  data-testid="bots-group-stop"
                  className="flex size-8.5 shrink-0 items-center justify-center rounded-full border border-border/80 bg-surface shadow-2xs transition-colors hover:bg-rose-500/12 dark:bg-white/12"
                >
                  <Square className="size-3 rounded-[2px] fill-rose-500 text-rose-500" />
                </motion.button>
              ) : null}
            </div>
          </div>
        </div>
      </div>

      {/* Full-Screen Voice Conversation & Settings Sheet */}
      <BotVoiceFullScreenSheet
        open={voiceFullScreenMode !== null}
        initialMode={voiceFullScreenMode ?? "conversation"}
        bot={roomBotSummary}
        phase={voicePhase}
        elapsedSecs={voiceCallElapsedSecs}
        muted={voiceMuted}
        turns={liveVoiceTurns}
        partialTranscript={partialTranscript}
        prefs={voicePrefs}
        onUpdatePrefs={handleUpdateVoicePrefs}
        onPreviewVoice={handlePreviewVoice}
        onCollapse={() => setVoiceFullScreenMode(null)}
        onToggleMute={handleToggleVoiceMute}
        onEndCall={handleEndVoiceCall}
      />

      {/* Universal Rich File & Image Viewer (HTML, PDF, Excel, Word, PPTX, Code, Images + Open in Browser) */}
      <BotUniversalFileViewerModal
        file={viewerFile}
        galleryImages={displayedMessages.flatMap((m) =>
          (m.attachments ?? [])
            .filter(
              (a) =>
                Boolean(a.dataUrl) &&
                (a.mimeType?.startsWith("image/") || a.dataUrl!.startsWith("data:image/")),
            )
            .map((a) => ({ dataUrl: a.dataUrl!, name: a.name })),
        )}
        bot={roomBotSummary}
        messages={syntheticViewerMessages}
        sending={sending}
        voiceCallActive={voiceCallActive}
        voicePhase={voicePhase}
        voiceMuted={voiceMuted}
        micLevel={micLevel}
        voiceTurns={liveVoiceTurns}
        partialTranscript={partialTranscript}
        voicePrefs={voicePrefs}
        onSelectFile={(nextFile) => setViewerFile(nextFile)}
        onClose={() => setViewerFile(null)}
        onSendMessage={async (text, extraAtts) => {
          await sendGroupTurn(text, extraAtts);
        }}
        onStopRun={() => void handleStopRoomRun()}
        onStartVoiceCall={handleStartVoiceCall}
        onExpandVoiceFullScreen={() => {
          setViewerFile(null);
          setVoiceFullScreenMode("conversation");
        }}
        onToggleVoiceMute={handleToggleVoiceMute}
        onEndVoiceCall={handleEndVoiceCall}
        onAttachFile={() => fileInputRef.current?.click()}
      />

      {/* Image Markup & Region Pin Annotator */}
      <BotImageMarkupModal
        open={Boolean(markupDraft)}
        imageDataUrl={markupDraft?.dataUrl ?? ""}
        fileName={markupDraft?.fileName ?? "image.png"}
        onCancel={() => setMarkupDraft(null)}
        onDone={(annotatedDataUrl, pinNotes) => {
          const fname = markupDraft?.fileName ?? "image.png";
          const replaceIdx = markupDraft?.replaceIndex;
          setAttachments((prev) => {
            if (replaceIdx !== undefined && replaceIdx >= 0 && replaceIdx < prev.length) {
              return prev.map((item, idx) =>
                idx === replaceIdx
                  ? {
                      ...item,
                      name: fname,
                      mimeType: "image/png",
                      dataUrl: annotatedDataUrl,
                      markupNotes: pinNotes,
                    }
                  : item,
              );
            }
            return [
              ...prev,
              {
                name: fname,
                mimeType: "image/png",
                dataUrl: annotatedDataUrl,
                markupNotes: pinNotes,
              },
            ];
          });
          setMarkupDraft(null);
        }}
      />

      {/* Full Long-Press Context Menu + Floating Emoji Reaction Pill + 2-Page Emoji Picker */}
      <BotMessageContextMenu
        target={contextMenuTarget}
        botAccentColor={roomBotSummary.avatarColor || "#7C3AED"}
        onClose={() => setContextMenuTarget(null)}
        onReact={(msg, emo) => {
          const gm = messageMap.get(msg.id);
          if (gm) void handleReactGroupMessage(gm, emo);
        }}
        onReply={(target) => {
          const gm = messageMap.get(target.message.id);
          setReplyTo({
            id: target.message.id,
            sender: gm?.senderName ?? "Member",
            snippet: (target.cleanText || target.message.content).slice(0, 80),
          });
          window.setTimeout(() => inputRef.current?.focus(), 60);
        }}
        onMarkUnread={() => showToast("Room marked for follow-up")}
        onCopyText={(txt) => void handleCopyMessage(contextMenuTarget?.message.id ?? "", txt)}
        onCopyImage={(att) => void handleCopyOrSaveImage(att, "copy")}
        onSaveImage={(att) => void handleCopyOrSaveImage(att, "save")}
        onShareFile={(att) => void handleShareAttachment(att)}
        onCopyRequestId={(reqId) => {
          void copyTextReliably(reqId);
          showToast("Copied message ID");
        }}
        onReport={() => showToast("Feedback noted for this room")}
      />

      {/* Frosted Glass Action Toast Pill (harmonious in both Light & Dark Mode) */}
      <AnimatePresence>
        {toastMsg ? (
          <motion.div
            key="group-chat-toast"
            initial={{ opacity: 0, y: 12, scale: 0.95 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.95 }}
            data-testid="bots-group-toast"
            className="pointer-events-none fixed bottom-36 left-1/2 z-[195] max-w-[90vw] -translate-x-1/2 truncate whitespace-nowrap rounded-full border border-border/80 bg-card/96 px-4 py-2 text-[13px] font-medium text-foreground shadow-[0_12px_30px_-8px_rgba(0,0,0,0.18)] backdrop-blur-xl"
          >
            {toastMsg}
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Room Members & Info Bottom Sheet */}
      <AnimatePresence>
        {membersSheetOpen ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setMembersSheetOpen(false)}
            className="fixed inset-0 z-[150] flex items-end justify-center bg-black/40 p-3 backdrop-blur-[2px]"
          >
            <motion.div
              initial={{ opacity: 0, y: 24 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 20 }}
              transition={botSprings.sheet}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-group-members-sheet"
              className="w-full max-w-md rounded-[26px] border border-border/80 bg-card p-4 shadow-2xl space-y-3"
            >
              <div className="flex items-center justify-between">
                <div>
                  <h3 className="text-[16px] font-semibold text-foreground">{group.title}</h3>
                  <p className="text-[12px] text-foreground-subtle">
                    {members.length} Bots · Bot-to-bot handoffs{" "}
                    {group.allowBotToBot ? `ON (max ${group.maxBotHops} hops)` : "OFF"}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setMembersSheetOpen(false)}
                  className="flex size-8 items-center justify-center rounded-full bg-surface text-foreground-subtle"
                >
                  <X className="size-4" />
                </button>
              </div>
              <div className="max-h-[45vh] overflow-y-auto space-y-1.5">
                {members.map((m) => {
                  const isCoord = group.coordinatorBotId === m.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      data-testid={`bots-group-member-row-${m.botKey}`}
                      onClick={() => {
                        setMembersSheetOpen(false);
                        insertMention(m.botKey);
                      }}
                      className="flex w-full items-center gap-3 rounded-2xl border border-border/60 bg-background/70 px-3 py-2.5 text-left transition-colors hover:bg-surface active:scale-[0.99]"
                    >
                      <BotMascotAvatar
                        botId={m.id}
                        shape={m.avatarShape}
                        color={m.avatarColor}
                        imageUrl={m.avatarImageUrl ?? undefined}
                        size={32}
                        mood="idle"
                        seed={m.botKey}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span className="min-w-0 truncate text-[14px] font-semibold text-foreground">
                            {m.name}
                          </span>
                          {isCoord ? (
                            <span
                              data-testid="bots-group-member-coordinator-badge"
                              className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full bg-amber-500/15 px-2 py-0.5 text-[10.5px] font-semibold leading-none text-amber-600 dark:text-amber-400"
                            >
                              <Crown className="size-2.5 shrink-0" />
                              Coordinator
                            </span>
                          ) : null}
                        </div>
                        <div className="truncate text-[11.5px] text-foreground-subtle">
                          @{m.botKey}
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Confirm Delete Room Modal */}
      <AnimatePresence>
        {deleteConfirmOpen ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setDeleteConfirmOpen(false)}
            className="fixed inset-0 z-[155] flex items-center justify-center bg-black/45 px-6 backdrop-blur-[2px]"
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.94 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-xs rounded-[24px] border border-border/80 bg-card p-5 shadow-2xl space-y-4"
            >
              <div className="space-y-1">
                <h3 className="text-[16px] font-semibold text-foreground">
                  Delete &ldquo;{group.title}&rdquo;?
                </h3>
                <p className="text-[13px] text-foreground-subtle leading-relaxed">
                  This removes the group room history. Individual Bots and their personal memories
                  stay intact.
                </p>
              </div>
              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setDeleteConfirmOpen(false)}
                  className="rounded-full border border-border/75 bg-surface px-4 py-2 text-[13px] font-medium text-foreground"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={deleting}
                  onClick={() => void handleDeleteGroup()}
                  className="rounded-full bg-rose-600 px-4 py-2 text-[13px] font-semibold text-white disabled:opacity-50"
                >
                  {deleting ? "Deleting..." : "Delete"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}
