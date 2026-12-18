/**
 * Single-Column Stacked Interactive In-App Notification Deck.
 *
 * Mounted at app root (`App.tsx`) so background Bot events (completion, permission/approval
 * requests, interactive questions, errors) surface cleanly everywhere inside AndroidCode:
 *  - Single-column stacked deck (newest on top, depth shells peeking underneath — never row 2/3).
 *  - Exact 15-second auto-dismiss TTL per card (pauses while dragging or expanded into session).
 *  - Swipe Left -> Right: dismisses front card and smoothly promotes the next card in the deck.
 *  - Swipe Right -> Left all the way: dismisses & mutes that Bot's notifications (BellOff reveal
 *    + Undo toast; re-enable anytime inside Bots Settings -> Notifications).
 *  - Compact "Clear all (N)" pill appears cleanly beneath the deck when 2+ cards are stacked.
 *  - Bottom horizontal grab handle (`─`):
 *      * Tap or drag down -> smoothly expands into an embedded Live Bot Session Sheet where you
 *        can read messages, approve permissions, or reply inline without leaving your screen.
 *      * Below the expanded grab bar sits a softly pulsing upward chevron (`ChevronUp`) inviting
 *        the user to swipe up or tap to collapse back to the compact banner.
 *      * Dragging all the way down (>= 56% viewport) smoothly opens the full-screen Bot Chat.
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowRight,
  ArrowUp,
  BellOff,
  Check,
  ChevronUp,
  ShieldAlert,
  Trash2,
  X,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import {
  botsApi,
  type BotDetailResponse,
  type BotSummary,
  type MascotShape,
} from "./botsRpc.js";
import { setBotEmotion } from "./botEmotionStore.js";
import {
  isBotNotificationsMuted,
  loadBotSoundPrefs,
  muteBotNotifications,
  playAppNotificationCue,
  unmuteBotNotifications,
} from "./botSoundEffects.js";
import {
  BotApprovalPermissionCard,
  BotQuestionFormCard,
  extractInteractiveForms,
  stripStructuredCardBlocks,
} from "./BotInteractiveForms.js";

export type BotNotificationKind = "finished" | "approval" | "question" | "error";

export interface BotCompletionNotice {
  id: string;
  botId: string;
  botKey: string;
  botName: string;
  avatarShape: MascotShape;
  avatarColor: string;
  avatarImageUrl?: string;
  kind: BotNotificationKind;
  title?: string;
  preview: string;
  createdAtMs: number;
  remainingMs: number;
  /** Optional live approval target for 1-tap inline Allow / Deny right inside the notification */
  approvalOfferId?: string;
  approvalCardId?: string;
  approvalToolName?: string;
  approvalConnectorId?: string;
  /** Optional quick options for inline question replies */
  quickOptions?: string[];
  /** Optional code-mode callback when notification originated outside Bots */
  source?: "bot" | "code";
}

const NOTIF_TTL_MS = 15_000;
const DECK_Y = [0, 7, 14];
const DECK_SCALE = [1, 0.96, 0.92];
const SWIPE_RIGHT_DISMISS_PX = 86;
const SWIPE_LEFT_MUTE_PX = 132;
const PULL_EXPAND_THRESHOLD_PX = 40;
const COLLAPSE_SWIPE_UP_PX = 48;

/** Unhurried, silky liquid spring calibrated for calm mobile notification gestures. */
const CALM_SPRING = {
  type: "spring" as const,
  stiffness: 215,
  damping: 29,
  mass: 0.96,
};

const ACTIVE_STATES = new Set([
  "thinking",
  "working",
  "searching",
  "reading",
  "coding",
  "running",
  "computing",
  "controlling",
  "writing",
  "streaming",
  "sending",
]);

function isViewingBot(botId: string): boolean {
  if (typeof window === "undefined") return false;
  const win = window as unknown as {
    __androidCodeViewingBotId?: string | null;
    __androidCodeViewingGroupBotIds?: string[] | null;
  };
  if (win.__androidCodeViewingBotId === botId) return true;
  if (Array.isArray(win.__androidCodeViewingGroupBotIds) && win.__androidCodeViewingGroupBotIds.includes(botId)) {
    return true;
  }
  return false;
}

function cleanSnippet(raw: string): string {
  return stripStructuredCardBlocks(raw)
    .replace(/```[\s\S]*?```/g, "")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/^#+\s*/gm, "")
    .replace(/\s+/g, " ")
    .trim();
}

export function emitBotTurnFinishedNotice(bot: {
  id: string;
  botKey: string;
  name: string;
  avatarShape: MascotShape;
  avatarColor: string;
  avatarImageUrl?: string;
  preview?: string;
  status?: "finished" | "needs_input" | "approval" | "question" | "error";
  approvalOfferId?: string;
  approvalCardId?: string;
  approvalToolName?: string;
  approvalConnectorId?: string;
  quickOptions?: string[];
}): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(
    new CustomEvent("androidcode:bot-turn-finished", {
      detail: bot,
    }),
  );
}

export function emitInAppBotNotification(
  notice: Omit<BotCompletionNotice, "id" | "createdAtMs" | "remainingMs">,
): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(
    new CustomEvent("androidcode:in-app-notify", {
      detail: notice,
    }),
  );
}

export function triggerBotCompletionPopupPreview(multiStack = false): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(
    new CustomEvent("androidcode:bot-completion-preview", {
      detail: { multiStack },
    }),
  );
}

function statusPillMeta(kind: BotNotificationKind): { label: string; cls: string } {
  switch (kind) {
    case "approval":
      return {
        label: "Permission",
        cls: "bg-amber-500/15 text-amber-600 dark:text-amber-400",
      };
    case "question":
      return {
        label: "Question",
        cls: "bg-blue-500/15 text-blue-600 dark:text-blue-400",
      };
    case "error":
      return {
        label: "Needs review",
        cls: "bg-rose-500/15 text-rose-600 dark:text-rose-400",
      };
    default:
      return {
        label: "Finished",
        cls: "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400",
      };
  }
}

export function BotCompletionBannerHost() {
  const [queue, setQueue] = useState<BotCompletionNotice[]>([]);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [expandedDetail, setExpandedDetail] = useState<BotDetailResponse | null>(null);
  const [expandedLoading, setExpandedLoading] = useState(false);
  const [inlineDraft, setInlineDraft] = useState("");
  const [inlineSending, setInlineSending] = useState(false);
  const [actionBusyId, setActionBusyId] = useState<string | null>(null);
  const [muteUndoToast, setMuteUndoToast] = useState<{
    botId: string;
    botName: string;
  } | null>(null);
  const muteUndoTimerRef = useRef<number | null>(null);

  // Smooth interactive gesture state on the front card
  const [dragX, setDragX] = useState(0);
  const [dragY, setDragY] = useState(0);
  const [isDragging, setIsDragging] = useState(false);
  const [exitDirection, setExitDirection] = useState<"right" | "left" | "up">("up");
  const gestureRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    axis: "x" | "y" | null;
    fromExpandedHandle: boolean;
    muteHapticFired: boolean;
  } | null>(null);
  const didSwipeRef = useRef(false);

  const prevStateRef = useRef<
    Map<string, { runtime: string; lastMsgAt: number; approvals: number }>
  >(new Map());
  const lastNotifiedRef = useRef<Map<string, number>>(new Map());
  const hasActiveRef = useRef(false);
  const expandedTimelineRef = useRef<HTMLDivElement | null>(null);

  const frontNotice = queue[0] ?? null;
  const isExpanded = Boolean(frontNotice && expandedId === frontNotice.id);

  // Load real Bot session when user taps/pulls down the grab bar
  useEffect(() => {
    if (
      !isExpanded ||
      !frontNotice ||
      frontNotice.botId === "preview-bot" ||
      frontNotice.source === "code"
    ) {
      if (!isExpanded) {
        setExpandedDetail(null);
        setInlineDraft("");
      }
      return;
    }
    let cancelled = false;
    setExpandedLoading(true);
    void botsApi
      .get(frontNotice.botId)
      .then((detail) => {
        if (!cancelled) {
          setExpandedDetail(detail);
          requestAnimationFrame(() => {
            const el = expandedTimelineRef.current;
            if (el) el.scrollTop = el.scrollHeight;
          });
        }
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setExpandedLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [isExpanded, frontNotice?.id, frontNotice?.botId]);

  const enqueueNotice = useCallback(
    (item: BotCompletionNotice, forceShow = false) => {
      if (!forceShow && /^HEARTBEAT_KEEP$/i.test((item.preview || "").trim())) {
        return;
      }
      const prefs = loadBotSoundPrefs();
      if (!forceShow && isBotNotificationsMuted(item.botId)) {
        return;
      }
      const now = Date.now();
      const dedupeKey = `${item.botId}:${item.kind}`;
      const prevAt = lastNotifiedRef.current.get(dedupeKey) ?? 0;
      if (!forceShow && now - prevAt < 2200) {
        return;
      }
      lastNotifiedRef.current.set(dedupeKey, now);

      if (item.botId && item.botId !== "preview-bot") {
        setBotEmotion(
          item.botId,
          item.kind === "approval" || item.kind === "question" ? "waiting" : "notifying",
          {
            activeVoice: false,
            statusLabel:
              item.kind === "approval"
                ? "Needs approval"
                : item.kind === "question"
                  ? "Asked a question"
                  : "Finished",
          },
        );
      }

      playAppNotificationCue();

      if (!forceShow && !prefs.backgroundPopupEnabled) {
        return;
      }

      setExitDirection("up");
      setQueue((prev) => {
        // Place newest card on top of the single stacked deck (cap 8 items)
        const filtered = prev.filter(
          (existing) =>
            !(
              existing.botId === item.botId &&
              existing.kind === item.kind &&
              existing.approvalOfferId === item.approvalOfferId
            ),
        );
        return [item, ...filtered].slice(0, 8);
      });
    },
    [],
  );

  // Exact 15-second TTL tick for ALL queued cards (pauses cleanly while dragging or expanded!)
  useEffect(() => {
    if (queue.length === 0) return;
    if (isDragging || isExpanded) return;

    const timer = window.setInterval(() => {
      setQueue((prev) => {
        let changed = false;
        const next: BotCompletionNotice[] = [];
        for (const item of prev) {
          const left = item.remainingMs - 250;
          if (left > 0) {
            next.push({ ...item, remainingMs: left });
            changed = true;
          } else {
            changed = true;
          }
        }
        return changed ? next : prev;
      });
    }, 250);

    return () => window.clearInterval(timer);
  }, [queue.length, isDragging, isExpanded]);

  const dismissCard = useCallback(
    (id: string, dir: "right" | "left" | "up" = "right") => {
      setExitDirection(dir);
      if (expandedId === id) {
        setExpandedId(null);
      }
      setQueue((prev) => prev.filter((item) => item.id !== id));
    },
    [expandedId],
  );

  const clearAllNotifications = useCallback(() => {
    setExitDirection("up");
    setExpandedId(null);
    setQueue([]);
  }, []);

  const muteAndDismissBot = useCallback(
    (item: BotCompletionNotice) => {
      setExitDirection("left");
      if (item.botId && item.botId !== "preview-bot") {
        muteBotNotifications(item.botId);
      if (item.source !== "code") {
        void botsApi.setBotNotifications(item.botId, false).catch(() => {});
      }
      }
      if (expandedId === item.id) {
        setExpandedId(null);
      }
      setQueue((prev) => prev.filter((entry) => entry.botId !== item.botId && entry.id !== item.id));
      setMuteUndoToast({ botId: item.botId, botName: item.botName });
      if (muteUndoTimerRef.current !== null) {
        window.clearTimeout(muteUndoTimerRef.current);
      }
      muteUndoTimerRef.current = window.setTimeout(() => {
        setMuteUndoToast(null);
        muteUndoTimerRef.current = null;
      }, 4500);
    },
    [expandedId],
  );

  const openBotFullScreen = useCallback(
    (item: BotCompletionNotice) => {
      setExitDirection("up");
      setExpandedId(null);
      setQueue((prev) => prev.filter((entry) => entry.id !== item.id));
      if (item.source === "code") {
        window.dispatchEvent(new CustomEvent("androidcode:close-bots"));
        return;
      }
      window.dispatchEvent(new CustomEvent("androidcode:open-bots"));
      if (item.botId && item.botId !== "preview-bot") {
        window.setTimeout(() => {
          window.dispatchEvent(
            new CustomEvent("androidcode:open-bot-by-id", { detail: { botId: item.botId } }),
          );
        }, 60);
      }
    },
    [],
  );

  // Instant event path + Preview trigger (supports multi-card stack preview!)
  useEffect(() => {
    const onTurnFinished = (e: Event) => {
      const detail = (
        e as CustomEvent<{
          id: string;
          botKey: string;
          name: string;
          avatarShape: MascotShape;
          avatarColor: string;
          avatarImageUrl?: string;
          preview?: string;
          status?: "finished" | "needs_input" | "approval" | "question" | "error";
          approvalOfferId?: string;
          approvalCardId?: string;
          approvalToolName?: string;
          approvalConnectorId?: string;
          quickOptions?: string[];
        }>
      ).detail;
      if (!detail?.id || isViewingBot(detail.id)) return;
      const mappedKind: BotNotificationKind =
        detail.status === "approval" || detail.status === "needs_input"
          ? "approval"
          : detail.status === "question"
            ? "question"
            : detail.status === "error"
              ? "error"
              : "finished";
      enqueueNotice({
        id: `notice_${detail.id}_${Date.now()}`,
        botId: detail.id,
        botKey: detail.botKey || "bot",
        botName: detail.name || "Bot",
        avatarShape: detail.avatarShape || "circle",
        avatarColor: detail.avatarColor || "#7C3AED",
        avatarImageUrl: detail.avatarImageUrl,
        kind: mappedKind,
        preview: cleanSnippet(detail.preview || "Task completed — pull down or tap Open."),
        createdAtMs: Date.now(),
        remainingMs: NOTIF_TTL_MS,
        approvalOfferId: detail.approvalOfferId,
        approvalCardId: detail.approvalCardId,
        approvalToolName: detail.approvalToolName,
        approvalConnectorId: detail.approvalConnectorId,
        quickOptions: detail.quickOptions,
        source: "bot",
      });
    };

    const onGenericNotify = (e: Event) => {
      const detail = (
        e as CustomEvent<Omit<BotCompletionNotice, "id" | "createdAtMs" | "remainingMs">>
      ).detail;
      if (!detail) return;
      if (detail.botId && isViewingBot(detail.botId)) return;
      enqueueNotice({
        ...detail,
        id: `notice_evt_${detail.botId || "app"}_${Date.now()}_${Math.random().toString(36).slice(2, 5)}`,
        createdAtMs: Date.now(),
        remainingMs: NOTIF_TTL_MS,
      });
    };

    const onPreview = async (e: Event) => {
      const multiStack = Boolean(
        (e as CustomEvent<{ multiStack?: boolean }>).detail?.multiStack,
      );
      let realBots: BotSummary[] = [];
      try {
        const res = await botsApi.list();
        realBots = res.bots ?? [];
      } catch {
        realBots = [];
      }
      const primary =
        realBots.find((b) => b.isPrimary || b.botKey === "androidcode-assistant") ?? realBots[0];
      const others = realBots.filter((b) => b.id !== primary?.id);
      const second = others.find((b) => b.botKey === "chief-of-staff") ?? others[0];
      const third = others.find((b) => b.id !== second?.id) ?? others[1];

      if (multiStack) {
        const now = Date.now();
        // Front card (index 0) is on top; older items peek underneath in one stacked column.
        const demoItems: BotCompletionNotice[] = [
          {
            id: `preview_1_${now}`,
            botId: primary?.id ?? "preview-bot",
            botKey: primary?.botKey ?? "androidcode-assistant",
            botName: primary?.name ?? "AndroidCode",
            avatarShape: primary?.avatarShape ?? "circle",
            avatarColor: primary?.avatarColor ?? "#7C3AED",
            avatarImageUrl: primary?.avatarImageUrl,
            kind: "finished",
            preview:
              "Finished your background task. Pull down the bar to open session or swipe left/right.",
            createdAtMs: now,
            remainingMs: NOTIF_TTL_MS,
            source: "bot",
          },
          {
            id: `preview_2_${now}`,
            botId: second?.id ?? primary?.id ?? "preview-bot-2",
            botKey: second?.botKey ?? "chief-of-staff",
            botName: second?.name ?? "Chief of Staff",
            avatarShape: second?.avatarShape ?? "clover",
            avatarColor: second?.avatarColor ?? "#10B981",
            kind: "approval",
            preview: "Requesting permission to run workspace sync on Google Calendar.",
            approvalToolName: "calendar_sync",
            createdAtMs: now - 100,
            remainingMs: NOTIF_TTL_MS,
            source: "bot",
          },
          {
            id: `preview_3_${now}`,
            botId: third?.id ?? primary?.id ?? "preview-bot-3",
            botKey: third?.botKey ?? "docs-auditor",
            botName: third?.name ?? "Docs Auditor",
            avatarShape: third?.avatarShape ?? "cloud",
            avatarColor: third?.avatarColor ?? "#0EA5E9",
            kind: "question",
            preview: "Should I apply the layout update to both release flavors?",
            quickOptions: ["Both flavors", "Sideload only"],
            createdAtMs: now - 200,
            remainingMs: NOTIF_TTL_MS,
            source: "bot",
          },
        ];
        playAppNotificationCue();
        setExitDirection("up");
        setQueue(demoItems);
        return;
      }

      enqueueNotice(
        {
          id: `notice_preview_${Date.now()}`,
          botId: primary?.id ?? "preview-bot",
          botKey: primary?.botKey ?? "androidcode-assistant",
          botName: primary?.name ?? "AndroidCode",
          avatarShape: primary?.avatarShape ?? "circle",
          avatarColor: primary?.avatarColor ?? "#7C3AED",
          avatarImageUrl: primary?.avatarImageUrl,
          kind: "finished",
          preview:
            "Finished your background task. Pull down the bar to open session or swipe left to mute.",
          createdAtMs: Date.now(),
          remainingMs: NOTIF_TTL_MS,
          source: "bot",
        },
        true,
      );
    };

    window.addEventListener("androidcode:bot-turn-finished", onTurnFinished);
    window.addEventListener("androidcode:in-app-notify", onGenericNotify);
    window.addEventListener("androidcode:bot-completion-preview", onPreview);
    return () => {
      window.removeEventListener("androidcode:bot-turn-finished", onTurnFinished);
      window.removeEventListener("androidcode:in-app-notify", onGenericNotify);
      window.removeEventListener("androidcode:bot-completion-preview", onPreview);
    };
  }, [enqueueNotice]);

  // Background polling path: detects completions, new approval/permission requests & questions!
  useEffect(() => {
    let cancelled = false;
    let timer: number | null = null;

    const inspectBotForInteractiveDetails = async (
      bot: BotSummary,
      fallbackKind: BotNotificationKind,
    ) => {
      try {
        const detail = await botsApi.get(bot.id);
        if (cancelled) return;
        const pendingOffer = (detail.heldOffers ?? []).find((o) => o.status === "pending");
        if (pendingOffer) {
          enqueueNotice({
            id: `notice_offer_${pendingOffer.id}`,
            botId: bot.id,
            botKey: bot.botKey,
            botName: bot.name,
            avatarShape: bot.avatarShape,
            avatarColor: bot.avatarColor,
            avatarImageUrl: bot.avatarImageUrl,
            kind: "approval",
            preview: `Allow ${pendingOffer.toolName.replace(/_/g, " ")}? ${pendingOffer.reason}`,
            createdAtMs: Date.now(),
            remainingMs: NOTIF_TTL_MS,
            approvalOfferId: pendingOffer.id,
            approvalToolName: pendingOffer.toolName,
            approvalConnectorId: pendingOffer.connectorId,
            source: "bot",
          });
          return;
        }
        const pendingCard = (detail.changeCards ?? []).find((c) => c.status === "pending");
        if (pendingCard) {
          enqueueNotice({
            id: `notice_card_${pendingCard.id}`,
            botId: bot.id,
            botKey: bot.botKey,
            botName: bot.name,
            avatarShape: bot.avatarShape,
            avatarColor: bot.avatarColor,
            avatarImageUrl: bot.avatarImageUrl,
            kind: "approval",
            preview: `${pendingCard.title}: ${pendingCard.summary || "Approve change request?"}`,
            createdAtMs: Date.now(),
            remainingMs: NOTIF_TTL_MS,
            approvalCardId: pendingCard.id,
            source: "bot",
          });
          return;
        }
        const latestMsg = [...(detail.messages ?? [])]
          .reverse()
          .find((m) => m.role === "assistant");
        if (latestMsg) {
          const parsedForms = extractInteractiveForms(latestMsg.id, latestMsg.content);
          const qForm = parsedForms.questions[0];
          if (qForm && qForm.steps[0]) {
            enqueueNotice({
              id: `notice_q_${latestMsg.id}`,
              botId: bot.id,
              botKey: bot.botKey,
              botName: bot.name,
              avatarShape: bot.avatarShape,
              avatarColor: bot.avatarColor,
              avatarImageUrl: bot.avatarImageUrl,
              kind: "question",
              preview: qForm.steps[0].question,
              quickOptions: qForm.steps[0].options.slice(0, 2).map((o) => o.label),
              createdAtMs: Date.now(),
              remainingMs: NOTIF_TTL_MS,
              source: "bot",
            });
            return;
          }
        }
      } catch {
        // fall through to summary notice
      }

      enqueueNotice({
        id: `notice_${bot.id}_${Date.now()}`,
        botId: bot.id,
        botKey: bot.botKey,
        botName: bot.name,
        avatarShape: bot.avatarShape,
        avatarColor: bot.avatarColor,
        avatarImageUrl: bot.avatarImageUrl,
        kind: fallbackKind,
        preview:
          cleanSnippet(bot.lastMessagePreview || "") ||
          (fallbackKind === "approval" ? "Waiting for your permission." : "Finished running."),
        createdAtMs: Date.now(),
        remainingMs: NOTIF_TTL_MS,
        source: "bot",
      });
    };

    const tick = async () => {
      try {
        const res = await botsApi.list();
        if (cancelled) return;
        let anyActive = false;
        const prevMap = prevStateRef.current;
        const seeded = prevMap.size > 0;

        for (const bot of res.bots) {
          const rt = (bot.runtimeState || "idle").trim();
          const lastMsgAt = bot.lastMessageAtMs || 0;
          const approvals = bot.pendingApprovalsCount || 0;
          if (ACTIVE_STATES.has(rt)) {
            anyActive = true;
          }
          const prev = prevMap.get(bot.id);
          if (seeded && prev && !isViewingBot(bot.id) && !isBotNotificationsMuted(bot.id)) {
            const wasActive = ACTIVE_STATES.has(prev.runtime);
            const justFinished = wasActive && !ACTIVE_STATES.has(rt);
            const newApproval = approvals > prev.approvals || (prev.runtime !== "blocked" && rt === "blocked");
            const backgroundMsgArrived =
              !wasActive && lastMsgAt > prev.lastMsgAt && Boolean(bot.isUnread);

            if (newApproval) {
              void inspectBotForInteractiveDetails(bot, "approval");
            } else if (justFinished || backgroundMsgArrived) {
              void inspectBotForInteractiveDetails(bot, "finished");
            }
          }
          prevMap.set(bot.id, { runtime: rt, lastMsgAt, approvals });
        }
        hasActiveRef.current = anyActive;
      } catch {
        // daemon still booting
      } finally {
        if (!cancelled) {
          timer = window.setTimeout(() => void tick(), hasActiveRef.current ? 1800 : 5200);
        }
      }
    };

    timer = window.setTimeout(() => void tick(), 2200);
    return () => {
      cancelled = true;
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [enqueueNotice]);

  // Inline Approval Allow / Deny right inside the floating notification!
  const handleInlineApproval = async (item: BotCompletionNotice, allow: boolean) => {
    setActionBusyId(item.id);
    try {
      if (item.botId !== "preview-bot" && !item.botId.startsWith("preview-bot")) {
        if (item.approvalOfferId) {
          const next = await botsApi.resolveHeldOffer(item.botId, item.approvalOfferId, allow);
          if (expandedId === item.id) setExpandedDetail(next);
        } else if (item.approvalCardId) {
          const next = allow
            ? await botsApi.applyChangeCard(item.botId, item.approvalCardId)
            : await botsApi.dismissChangeCard(item.botId, item.approvalCardId);
          if (expandedId === item.id) setExpandedDetail(next);
        }
      }
      dismissCard(item.id, "right");
    } catch {
      dismissCard(item.id, "right");
    } finally {
      setActionBusyId(null);
    }
  };

  // Inline Quick Option Answer right inside the notification!
  const handleInlineQuickReply = async (item: BotCompletionNotice, text: string) => {
    if (!text.trim()) return;
    setActionBusyId(item.id);
    try {
      if (item.botId !== "preview-bot" && !item.botId.startsWith("preview-bot")) {
        await botsApi.sendMessage(item.botId, text.trim());
      }
      dismissCard(item.id, "right");
    } finally {
      setActionBusyId(null);
    }
  };

  // Send message directly inside the Expanded Embedded Bot Session Drawer
  const handleExpandedSend = async () => {
    if (!frontNotice || !inlineDraft.trim() || inlineSending) return;
    const text = inlineDraft.trim();
    setInlineDraft("");
    setInlineSending(true);
    try {
      if (frontNotice.botId !== "preview-bot" && !frontNotice.botId.startsWith("preview-bot")) {
        const next = await botsApi.sendMessage(frontNotice.botId, text);
        setExpandedDetail(next);
        requestAnimationFrame(() => {
          const el = expandedTimelineRef.current;
          if (el) el.scrollTop = el.scrollHeight;
        });
      }
    } finally {
      setInlineSending(false);
    }
  };

  // Unified 2-axis Pointer Gesture Handler (Left/Right swipe on compact card + Pull down/up on handle)
  const beginGesture = (
    e: ReactPointerEvent<HTMLElement>,
    fromExpandedHandle: boolean,
  ) => {
    if (e.button !== 0 && e.pointerType === "mouse") return;
    if (
      !fromExpandedHandle &&
      (e.target as HTMLElement)?.closest("input, textarea")
    ) {
      return;
    }
    didSwipeRef.current = false;
    if (fromExpandedHandle) {
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // ignore
      }
      setIsDragging(true);
    }
    gestureRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      axis: fromExpandedHandle ? "y" : null,
      fromExpandedHandle,
      muteHapticFired: false,
    };
    setDragX(0);
    setDragY(0);
  };

  const moveGesture = (e: ReactPointerEvent<HTMLElement>) => {
    const g = gestureRef.current;
    if (!g || g.pointerId !== e.pointerId) return;
    const dx = e.clientX - g.startX;
    const dy = e.clientY - g.startY;

    if (!g.axis) {
      if (Math.abs(dx) < 10 && Math.abs(dy) < 10) return;
      g.axis = Math.abs(dx) >= Math.abs(dy) ? "x" : "y";
      didSwipeRef.current = true;
      try {
        e.currentTarget.setPointerCapture(e.pointerId);
      } catch {
        // ignore
      }
      setIsDragging(true);
    }

    if (g.axis === "x" && !isExpanded) {
      // Gentle elastic tension past full mute threshold
      const clampedX =
        dx < -SWIPE_LEFT_MUTE_PX
          ? -SWIPE_LEFT_MUTE_PX + (dx + SWIPE_LEFT_MUTE_PX) * 0.35
          : dx;
      setDragX(clampedX);
      setDragY(0);
      if (dx <= -SWIPE_LEFT_MUTE_PX && !g.muteHapticFired) {
        g.muteHapticFired = true;
        try {
          navigator.vibrate?.(16);
        } catch {
          // ignore
        }
      } else if (dx > -SWIPE_LEFT_MUTE_PX + 12) {
        g.muteHapticFired = false;
      }
    } else if (g.axis === "y") {
      setDragX(0);
      if (!isExpanded) {
        // Allow pulling DOWN smoothly to expand session or full-screen
        setDragY(Math.max(-24, dy));
      } else {
        // Expanded: drag UP to collapse back OR drag DOWN further to open Full-Screen!
        setDragY(dy);
      }
    }
  };

  const endGesture = (e: ReactPointerEvent<HTMLElement>) => {
    const g = gestureRef.current;
    if (!g || g.pointerId !== e.pointerId || !frontNotice) return;
    gestureRef.current = null;
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }

    const dx = e.clientX - g.startX;
    const dy = e.clientY - g.startY;
    const vh = typeof window !== "undefined" ? window.innerHeight || 800 : 800;

    setIsDragging(false);
    setDragX(0);
    setDragY(0);
    if (didSwipeRef.current) {
      window.setTimeout(() => {
        didSwipeRef.current = false;
      }, 120);
    }

    if (g.axis === "x" && !isExpanded) {
      if (dx >= SWIPE_RIGHT_DISMISS_PX) {
        dismissCard(frontNotice.id, "right");
      } else if (dx <= -SWIPE_LEFT_MUTE_PX) {
        muteAndDismissBot(frontNotice);
      }
      return;
    }

    if (g.axis === "y") {
      if (!isExpanded) {
        if (dy >= vh * 0.52) {
          // Pulled all the way down -> jump straight to Full Screen Bot Chat!
          openBotFullScreen(frontNotice);
        } else if (dy >= PULL_EXPAND_THRESHOLD_PX) {
          // Pulled down moderately -> expand into embedded Bot Session Drawer!
          setExpandedId(frontNotice.id);
        }
      } else {
        if (dy <= -COLLAPSE_SWIPE_UP_PX) {
          // Swiped UP -> smoothly fold back to compact notification!
          setExpandedId(null);
        } else if (dy >= vh * 0.22) {
          // Pulled expanded drawer further down to bottom -> open Full Screen!
          openBotFullScreen(frontNotice);
        }
      }
    }
  };

  const visibleDeck = useMemo(() => queue.slice(0, 3), [queue]);
  const frontMuteProgress = Math.min(1, Math.max(0, -dragX / SWIPE_LEFT_MUTE_PX));
  const frontMuteLocked = dragX <= -SWIPE_LEFT_MUTE_PX;
  const frontDismissProgress = Math.min(1, Math.max(0, dragX / SWIPE_RIGHT_DISMISS_PX));

  if (typeof document === "undefined") return null;

  return createPortal(
    <>
      <AnimatePresence>
        {visibleDeck.length > 0 && frontNotice ? (
          <div
            data-testid="bot-notification-deck"
            data-deck-count={queue.length}
            className="pointer-events-none fixed inset-x-3 top-2.5 z-[260] mx-auto max-w-[430px]"
            style={{ paddingTop: "env(safe-area-inset-top, 0px)" }}
          >
            {/* Single-Column Stacked Deck Container (no row 2 / row 3!) */}
            <div className="relative pointer-events-auto">
              {/* Background Reveal Trays behind Front Card during Horizontal Swipe */}
              {!isExpanded && isDragging && dragX !== 0 ? (
                <div className="pointer-events-none absolute inset-0 z-0 overflow-hidden rounded-[22px]">
                  {dragX > 0 ? (
                    <div
                      className="flex h-full items-center justify-start bg-surface/95 pl-5 text-[13px] font-semibold text-foreground-subtle"
                      style={{ opacity: Math.min(1, frontDismissProgress * 1.1) }}
                    >
                      <Check className="mr-1.5 size-4" />
                      Dismiss
                    </div>
                  ) : (
                    <div
                      className={`flex h-full items-center justify-end pr-4 text-[13px] font-semibold transition-colors duration-200 ${
                        frontMuteLocked
                          ? "bg-rose-500 text-white"
                          : "bg-rose-500/15 text-rose-600 dark:text-rose-400"
                      }`}
                      style={{ opacity: Math.min(1, 0.25 + frontMuteProgress * 0.75) }}
                    >
                      <div
                        className="flex items-center gap-1.5 transition-transform duration-150"
                        style={{
                          transform: `scale(${0.86 + frontMuteProgress * 0.18})`,
                        }}
                      >
                        <BellOff className="size-4.5 shrink-0" />
                        <span>
                          {frontMuteLocked ? `Mute ${frontNotice.botName}` : "Keep swiping to mute"}
                        </span>
                      </div>
                    </div>
                  )}
                </div>
              ) : null}

              <AnimatePresence initial={false} mode="popLayout">
                {visibleDeck.map((item, idx) => {
                  const isFront = idx === 0;
                  const isDeckShell = idx > 0;
                  if (isDeckShell && isExpanded) return null;

                  const pill = statusPillMeta(item.kind);
                  const ttlPct = Math.max(0, Math.min(100, (item.remainingMs / NOTIF_TTL_MS) * 100));

                  const cardExit =
                    exitDirection === "right"
                      ? {
                          x: 420,
                          opacity: 0,
                          transition: { duration: 0.34, ease: [0.22, 1, 0.36, 1] as const },
                        }
                      : exitDirection === "left"
                        ? {
                            x: -420,
                            opacity: 0,
                            transition: { duration: 0.34, ease: [0.22, 1, 0.36, 1] as const },
                          }
                        : {
                            y: -24,
                            opacity: 0,
                            scale: 0.95,
                            transition: { duration: 0.28, ease: [0.22, 1, 0.36, 1] as const },
                          };

                  return (
                    <motion.div
                      key={item.id}
                      layout="position"
                      initial={{ opacity: 0, y: -26, scale: 0.94 }}
                      animate={{
                        opacity: 1,
                        x: isFront ? dragX : 0,
                        y: isDeckShell
                          ? DECK_Y[idx] ?? 14
                          : isFront && !isExpanded && dragY > 0
                            ? Math.min(dragY * 0.18, 24)
                            : 0,
                        scale: isDeckShell ? DECK_SCALE[idx] ?? 0.92 : 1,
                      }}
                      exit={cardExit}
                      transition={
                        isFront && isDragging
                          ? { duration: 0 }
                          : CALM_SPRING
                      }
                      style={{
                        zIndex: 20 - idx,
                        transformOrigin: "50% 0%",
                        ...(isDeckShell
                          ? { position: "absolute", inset: 0, pointerEvents: "none" }
                          : { position: "relative" }),
                      }}
                      data-testid={isFront ? "bot-completion-popup" : `bot-notif-deck-shell-${idx}`}
                      data-expanded={isFront && isExpanded ? "true" : "false"}
                      className="rounded-[22px]"
                    >
                      {isDeckShell ? (
                        /* Depth-stacked peeking blank glass shell underneath front card */
                        <div className="h-full w-full rounded-[22px] border border-border/70 bg-card/85 shadow-[0_8px_24px_-10px_rgba(0,0,0,0.22)] backdrop-blur-md" />
                      ) : (
                        <div
                          onClickCapture={(e) => {
                            if (didSwipeRef.current) {
                              e.stopPropagation();
                              e.preventDefault();
                            }
                          }}
                          onPointerDown={(e) => {
                            if (!isExpanded) beginGesture(e, false);
                          }}
                          onPointerMove={moveGesture}
                          onPointerUp={endGesture}
                          onPointerCancel={endGesture}
                          style={{
                            touchAction: isExpanded ? "auto" : "none",
                          }}
                          className="relative overflow-hidden rounded-[22px] border border-border/80 bg-card/97 shadow-[0_14px_38px_-8px_rgba(0,0,0,0.26)] backdrop-blur-xl"
                        >
                          {/* Compact Header Row (always visible at top of card) */}
                          <div className="flex items-center gap-3 px-3.5 pt-2.5 pb-1.5">
                            <div className="shrink-0">
                              <BotMascotAvatar
                                botId={item.botId}
                                shape={item.avatarShape}
                                color={item.avatarColor}
                                imageUrl={item.avatarImageUrl}
                                size={36}
                                mood={
                                  item.kind === "approval"
                                    ? "curious"
                                    : item.kind === "question"
                                      ? "surprised"
                                      : item.kind === "error"
                                        ? "sad"
                                        : "happy"
                                }
                                seed={item.botKey}
                              />
                            </div>

                            <button
                              type="button"
                              onClick={() => openBotFullScreen(item)}
                              className="min-w-0 flex-1 text-left"
                            >
                              <div className="flex items-center gap-1.5">
                                <span className="truncate text-[13.5px] font-semibold text-foreground">
                                  {item.botName}
                                </span>
                                <span
                                  className={`shrink-0 rounded-full px-1.5 py-0.5 text-[10px] font-semibold ${pill.cls}`}
                                >
                                  {pill.label}
                                </span>
                                {queue.length > 1 && !isExpanded ? (
                                  <span className="ml-auto shrink-0 rounded-full bg-surface px-1.5 py-0.5 text-[10px] font-semibold text-foreground-subtle tabular-nums">
                                    1/{queue.length}
                                  </span>
                                ) : null}
                              </div>
                              <p className="mt-0.5 truncate text-[12.5px] text-foreground-subtle">
                                {item.preview}
                              </p>
                            </button>

                            <button
                              type="button"
                              onClick={() => openBotFullScreen(item)}
                              data-testid="bot-completion-popup-open"
                              className="inline-flex shrink-0 items-center gap-1 rounded-full bg-violet-600 px-3.5 py-1.5 text-[12px] font-semibold text-white shadow-xs transition-colors hover:bg-violet-700 active:scale-95"
                            >
                              <span>Open</span>
                              <ArrowRight className="size-3" />
                            </button>

                            <button
                              type="button"
                              onClick={() => dismissCard(item.id, "right")}
                              aria-label="Dismiss notification"
                              data-testid="bot-completion-popup-dismiss"
                              className="flex size-7 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                            >
                              <X className="size-3.5" />
                            </button>
                          </div>

                          {/* Inline Interactive Actions for Permission / Question right inside the compact card! */}
                          {!isExpanded && item.kind === "approval" ? (
                            <div className="flex items-center justify-end gap-2 px-3.5 pb-2 pt-0.5">
                              <button
                                type="button"
                                disabled={actionBusyId === item.id}
                                data-testid="bot-notif-inline-deny"
                                onClick={() => void handleInlineApproval(item, false)}
                                className="rounded-full border border-border/80 bg-surface px-3 py-1 text-[11.5px] font-semibold text-foreground active:scale-95 disabled:opacity-45"
                              >
                                Deny
                              </button>
                              <button
                                type="button"
                                disabled={actionBusyId === item.id}
                                data-testid="bot-notif-inline-allow"
                                onClick={() => void handleInlineApproval(item, true)}
                                className="inline-flex items-center gap-1 rounded-full bg-emerald-600 px-3 py-1 text-[11.5px] font-semibold text-white active:scale-95 disabled:opacity-45"
                              >
                                <ShieldAlert className="size-3" />
                                Allow
                              </button>
                            </div>
                          ) : null}

                          {!isExpanded &&
                          item.kind === "question" &&
                          item.quickOptions &&
                          item.quickOptions.length > 0 ? (
                            <div className="flex flex-wrap items-center justify-end gap-1.5 px-3.5 pb-2 pt-0.5">
                              {item.quickOptions.slice(0, 2).map((opt, oi) => (
                                <button
                                  key={oi}
                                  type="button"
                                  disabled={actionBusyId === item.id}
                                  data-testid={`bot-notif-quick-opt-${oi}`}
                                  onClick={() => void handleInlineQuickReply(item, opt)}
                                  className="rounded-full border border-border/80 bg-surface px-2.5 py-1 text-[11.5px] font-medium text-foreground hover:bg-surface-hover active:scale-95"
                                >
                                  {opt}
                                </button>
                              ))}
                            </div>
                          ) : null}

                          {/* Expanded Embedded Live Bot Session Drawer (Smoothly revealed via pull-down or handle tap!) */}
                          <AnimatePresence initial={false}>
                            {isExpanded ? (
                              <motion.div
                                key="notif-expanded-session"
                                initial={{ height: 0, opacity: 0 }}
                                animate={{
                                  height: Math.min(
                                    500,
                                    Math.max(
                                      280,
                                      Math.round((window.innerHeight || 800) * 0.56) +
                                        (isDragging ? Math.max(-140, Math.min(140, dragY)) : 0),
                                    ),
                                  ),
                                  opacity: 1,
                                }}
                                exit={{ height: 0, opacity: 0 }}
                                transition={isDragging ? { duration: 0 } : CALM_SPRING}
                                data-testid="bot-notif-expanded-session"
                                className="flex flex-col border-t border-border/65 bg-background/95"
                              >
                                <div
                                  ref={expandedTimelineRef}
                                  className="flex-1 overflow-y-auto px-3.5 py-3 space-y-2.5"
                                >
                                  {expandedLoading ? (
                                    <div className="py-8 text-center text-xs text-foreground-subtle">
                                      Loading live session...
                                    </div>
                                  ) : expandedDetail ? (
                                    <>
                                      {(expandedDetail.messages ?? []).slice(-10).map((m) => {
                                        const isUser = m.role === "user";
                                        const clean = cleanSnippet(m.content);
                                        if (!clean) return null;
                                        return (
                                          <div
                                            key={m.id}
                                            className={`flex ${isUser ? "justify-end" : "justify-start"}`}
                                          >
                                            <div
                                              className={`max-w-[85%] rounded-2xl px-3 py-2 text-[13.5px] leading-relaxed ${
                                                isUser
                                                  ? "bg-violet-600 text-white"
                                                  : "border border-border/70 bg-card text-foreground"
                                              }`}
                                            >
                                              {clean}
                                            </div>
                                          </div>
                                        );
                                      })}

                                      {(expandedDetail.heldOffers ?? [])
                                        .filter((o) => o.status === "pending")
                                        .map((offer) => (
                                          <BotApprovalPermissionCard
                                            key={offer.id}
                                            title={`Use ${offer.connectorId.split(".").pop() || offer.toolName}?`}
                                            description={`${offer.toolName} · ${offer.reason}`}
                                            icon="shield"
                                            status="pending"
                                            onAllow={async () => {
                                              const next = await botsApi.resolveHeldOffer(
                                                item.botId,
                                                offer.id,
                                                true,
                                              );
                                              setExpandedDetail(next);
                                            }}
                                            onAlwaysAllow={async () => {
                                              await botsApi.upsertCustomRule({
                                                botId: item.botId,
                                                effect: "allow_auto",
                                                naturalRule: `Always allow ${offer.toolName}`,
                                                toolPattern: offer.toolName,
                                                domainPattern: offer.connectorId,
                                              });
                                              const next = await botsApi.resolveHeldOffer(
                                                item.botId,
                                                offer.id,
                                                true,
                                              );
                                              setExpandedDetail(next);
                                            }}
                                            onDeny={async () => {
                                              const next = await botsApi.resolveHeldOffer(
                                                item.botId,
                                                offer.id,
                                                false,
                                              );
                                              setExpandedDetail(next);
                                            }}
                                          />
                                        ))}

                                      {(() => {
                                        const lastAssistant = [
                                          ...(expandedDetail.messages ?? []),
                                        ]
                                          .reverse()
                                          .find((m) => m.role === "assistant");
                                        if (!lastAssistant) return null;
                                        const forms = extractInteractiveForms(
                                          lastAssistant.id,
                                          lastAssistant.content,
                                        );
                                        return forms.questions.map((qf) => (
                                          <BotQuestionFormCard
                                            key={qf.id}
                                            form={qf}
                                            accentColor={item.avatarColor || "#7C3AED"}
                                            onSubmitAnswer={async (ans) => {
                                              const next = await botsApi.sendMessage(
                                                item.botId,
                                                ans,
                                              );
                                              setExpandedDetail(next);
                                            }}
                                          />
                                        ));
                                      })()}
                                    </>
                                  ) : (
                                    <div className="rounded-2xl border border-border/70 bg-card p-3 text-[13.5px] text-foreground">
                                      {item.preview}
                                    </div>
                                  )}
                                </div>

                                {/* Inline Quick Reply Composer inside the Expanded Notification Drawer */}
                                <div className="shrink-0 border-t border-border/60 bg-card/90 px-3 py-2">
                                  <div className="flex items-center gap-2 rounded-full border border-border/80 bg-background px-3 py-1.5">
                                    <input
                                      type="text"
                                      value={inlineDraft}
                                      onChange={(e) => setInlineDraft(e.target.value)}
                                      onKeyDown={(e) => {
                                        if (e.key === "Enter" && !e.shiftKey) {
                                          e.preventDefault();
                                          void handleExpandedSend();
                                        }
                                      }}
                                      placeholder={`Reply to ${item.botName}...`}
                                      data-testid="bot-notif-inline-input"
                                      className="min-w-0 flex-1 bg-transparent text-[13.5px] text-foreground outline-none placeholder:text-foreground-subtle/75"
                                    />
                                    <button
                                      type="button"
                                      disabled={!inlineDraft.trim() || inlineSending}
                                      onClick={() => void handleExpandedSend()}
                                      data-testid="bot-notif-inline-send"
                                      className="flex size-7 shrink-0 items-center justify-center rounded-full bg-violet-600 text-white shadow-xs disabled:opacity-40"
                                    >
                                      <ArrowUp className="size-3.5" />
                                    </button>
                                  </div>
                                </div>
                              </motion.div>
                            ) : null}
                          </AnimatePresence>

                          {/* Bottom Horizontal Grab Pill (`─`) + Pulsing Upward Chevron when expanded! */}
                          <div
                            role="button"
                            tabIndex={0}
                            aria-label={
                              isExpanded
                                ? "Swipe up or tap to collapse session"
                                : "Pull down or tap to peek Bot session"
                            }
                            data-testid={
                              isExpanded ? "bot-notif-collapse-handle" : "bot-notif-grab-handle"
                            }
                            onPointerDown={(e) => {
                              if (isExpanded) {
                                beginGesture(e, true);
                              }
                            }}
                            onPointerMove={isExpanded ? moveGesture : undefined}
                            onPointerUp={isExpanded ? endGesture : undefined}
                            onPointerCancel={isExpanded ? endGesture : undefined}
                            onClick={(e) => {
                              e.stopPropagation();
                              setExpandedId((cur) => (cur === item.id ? null : item.id));
                            }}
                            style={{ touchAction: "none" }}
                            className="flex w-full cursor-pointer flex-col items-center justify-center gap-0.5 py-1.5 select-none active:bg-surface/60"
                          >
                            <span className="h-1 w-10 rounded-full bg-foreground/25" />
                            {isExpanded ? (
                              <ChevronUp
                                data-testid="bot-notif-pulsing-up-arrow"
                                className="bot-chevron-breathe-up size-3.5 text-foreground-subtle"
                                strokeWidth={2.4}
                              />
                            ) : null}
                          </div>

                          {/* Subtle 15-second TTL Progress Hairline */}
                          {!isExpanded ? (
                            <div className="h-[2px] w-full bg-border/35">
                              <div
                                className="h-full transition-[width] duration-250 ease-linear"
                                style={{
                                  width: `${ttlPct}%`,
                                  backgroundColor: item.avatarColor || "#7C3AED",
                                  opacity: 0.55,
                                }}
                              />
                            </div>
                          ) : null}
                        </div>
                      )}
                    </motion.div>
                  );
                })}
              </AnimatePresence>
            </div>

            {/* "Clear all (N)" Pill cleanly beneath the stack when multiple notifications are queued */}
            <AnimatePresence>
              {queue.length >= 2 && !isExpanded ? (
                <motion.div
                  key="bot-notif-clear-all-wrap"
                  initial={{ opacity: 0, y: -6 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -6 }}
                  transition={{ duration: 0.24, ease: [0.22, 1, 0.36, 1] }}
                  className="pointer-events-auto mt-5 flex justify-center"
                >
                  <button
                    type="button"
                    data-testid="bot-notif-clear-all"
                    onClick={clearAllNotifications}
                    className="inline-flex items-center gap-1.5 rounded-full border border-border/80 bg-card/94 px-3.5 py-1.5 text-[12px] font-semibold text-foreground-subtle shadow-md backdrop-blur-md transition-colors hover:text-foreground active:scale-95"
                  >
                    <Trash2 className="size-3.5" />
                    <span>Clear all ({queue.length})</span>
                  </button>
                </motion.div>
              ) : null}
            </AnimatePresence>
          </div>
        ) : null}
      </AnimatePresence>

      {/* Undo Mute Bot Toast after full Right-to-Left Mute Swipe */}
      <AnimatePresence>
        {muteUndoToast ? (
          <motion.div
            key="bot-mute-undo-toast"
            initial={{ opacity: 0, y: 16, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 12, scale: 0.96 }}
            transition={CALM_SPRING}
            data-testid="bot-notif-muted-toast"
            className="pointer-events-auto fixed bottom-20 left-1/2 z-[265] flex -translate-x-1/2 items-center gap-2.5 rounded-full border border-border/80 bg-card/96 px-4 py-2 text-[13px] font-medium text-foreground shadow-[0_14px_34px_-8px_rgba(0,0,0,0.2)] backdrop-blur-xl"
          >
            <BellOff className="size-3.5 shrink-0 text-rose-500" />
            <span className="whitespace-nowrap">Muted {muteUndoToast.botName}</span>
            <button
              type="button"
              data-testid="bot-notif-muted-undo"
              onClick={() => {
                unmuteBotNotifications(muteUndoToast.botId);
                void botsApi.setBotNotifications(muteUndoToast.botId, true).catch(() => {});
                setMuteUndoToast(null);
              }}
              className="rounded-full bg-violet-600/12 px-2.5 py-0.5 text-[12px] font-semibold text-violet-700 active:scale-95 dark:bg-violet-500/20 dark:text-violet-300"
            >
              Undo
            </button>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </>,
    document.body,
  );
}
