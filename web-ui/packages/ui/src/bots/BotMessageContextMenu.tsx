/**
 * Full-Featured Long-Press Message Context Menu, Floating Emoji Reaction Pill,
 * 2-Page Searchable Emoji Picker Sheet & Select-Text Modal for AndroidCode Bots.
 *
 * Works identically on EVERY item in conversation:
 *   1. User text messages (Reply, Mark as unread, Copy, Select text, Copy request ID)
 *   2. Assistant text messages (+ Report)
 *   3. Inline Images (Reply, Copy image, Save to Photos, Mark as unread, Copy request ID, Report)
 *   4. Inline File Cards (Share, Reply, Mark as unread, Copy request ID, Report)
 */
import { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { motion, AnimatePresence } from "motion/react";
import {
  ArrowDown,
  Check,
  ChevronLeft,
  Copy,
  CornerUpLeft,
  Flag,
  Image as ImageIcon,
  MessageSquareDot,
  Search,
  Share,
  SmilePlus,
  TextCursorInput,
  X,
} from "lucide-react";
import { BotAttachmentFileCard } from "./BotUniversalFileViewerModal.js";
import type { BotMessage, BotMessageAttachment } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

export type MessageContextTargetKind = "user-text" | "assistant-text" | "image" | "file";

export interface MessageContextTarget {
  kind: MessageContextTargetKind;
  message: BotMessage;
  cleanText: string;
  attachment?: BotMessageAttachment;
}

export async function copyTextReliably(text: string): Promise<boolean> {
  if (!text) return false;
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to execCommand fallback (common on Android WebView without HTTPS)
  }
  try {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.setAttribute("readonly", "");
    ta.style.position = "fixed";
    ta.style.top = "-9999px";
    ta.style.left = "-9999px";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.focus();
    ta.select();
    ta.setSelectionRange(0, text.length);
    const ok = document.execCommand("copy");
    document.body.removeChild(ta);
    return ok;
  } catch {
    return false;
  }
}

const QUICK_PILL_EMOJIS = ["👍", "👎", "❤️", "😂", "🎉", "😮"] as const;
const SHEET_ROW2_EMOJIS = ["🔥", "👀", "🙏", "😢", "💯"] as const;

interface EmojiEntry {
  emoji: string;
  keywords: string;
}

const EMOJI_CATEGORIES: Array<{ title: string; items: EmojiEntry[] }> = [
  {
    title: "Smileys & People",
    items: [
      { emoji: "😀", keywords: "grin smile happy vui" },
      { emoji: "😃", keywords: "smile happy joy" },
      { emoji: "😄", keywords: "laugh happy smile" },
      { emoji: "😁", keywords: "beaming grin" },
      { emoji: "😆", keywords: "laughing haha" },
      { emoji: "😅", keywords: "sweat smile relief" },
      { emoji: "🤣", keywords: "rofl laugh lol" },
      { emoji: "😂", keywords: "joy tears laugh lol cuoi" },
      { emoji: "🙂", keywords: "slightly smiling ok" },
      { emoji: "🙃", keywords: "upside down silly" },
      { emoji: "🫠", keywords: "melting" },
      { emoji: "😉", keywords: "wink" },
      { emoji: "😊", keywords: "blush warm smile" },
      { emoji: "😇", keywords: "angel halo" },
      { emoji: "🥰", keywords: "hearts love adore" },
      { emoji: "😍", keywords: "heart eyes love" },
      { emoji: "🤩", keywords: "star struck wow" },
      { emoji: "😘", keywords: "kiss" },
      { emoji: "🥲", keywords: "smiling tear" },
      { emoji: "😋", keywords: "yum delicious" },
      { emoji: "😛", keywords: "tongue playful" },
      { emoji: "😜", keywords: "wink tongue crazy" },
      { emoji: "🤪", keywords: "zany goofy" },
      { emoji: "🤑", keywords: "money rich" },
      { emoji: "🤗", keywords: "hug warm" },
      { emoji: "🤭", keywords: "giggle oops" },
      { emoji: "🫢", keywords: "gasp shock" },
      { emoji: "🫣", keywords: "peek shy" },
      { emoji: "🤫", keywords: "shush quiet secret" },
      { emoji: "🤔", keywords: "think thinking curious wonder ? suy nghi" },
      { emoji: "🫡", keywords: "salute yes sir roger" },
      { emoji: "🤐", keywords: "zipper mouth secret" },
      { emoji: "🤨", keywords: "skeptical raised eyebrow doubt ? nghi ngo" },
      { emoji: "😐", keywords: "neutral meh" },
      { emoji: "😑", keywords: "expressionless blank" },
      { emoji: "😏", keywords: "smirk" },
      { emoji: "😒", keywords: "unamused" },
      { emoji: "🙄", keywords: "eye roll" },
      { emoji: "😬", keywords: "grimace awkward" },
      { emoji: "😮‍💨", keywords: "sigh exhale relief" },
      { emoji: "😌", keywords: "relieved calm" },
      { emoji: "😔", keywords: "pensive sad buon" },
      { emoji: "😪", keywords: "sleepy" },
      { emoji: "😴", keywords: "sleeping zzz" },
      { emoji: "🤯", keywords: "mind blown shock wow" },
      { emoji: "🥳", keywords: "party celebrate birthday" },
      { emoji: "😎", keywords: "cool sunglasses" },
      { emoji: "🤓", keywords: "nerd geek code" },
      { emoji: "🧐", keywords: "monocle inspect analyze" },
      { emoji: "😮", keywords: "open mouth surprised wow ngac nhien" },
      { emoji: "😲", keywords: "astonished" },
      { emoji: "😳", keywords: "flushed" },
      { emoji: "🥺", keywords: "pleading puppy eyes" },
      { emoji: "🥹", keywords: "holding back tears touched" },
      { emoji: "😕", keywords: "confused unsure ? boi roi" },
      { emoji: "😢", keywords: "cry sad tear khoc" },
      { emoji: "😭", keywords: "sob crying loud" },
      { emoji: "😱", keywords: "scream fear shock" },
      { emoji: "😤", keywords: "huff annoyed frustrated" },
      { emoji: "😡", keywords: "angry mad gian" },
      { emoji: "😵‍💫", keywords: "dizzy spiral confused" },
    ],
  },
  {
    title: "Questions & Quick Reactions",
    items: [
      { emoji: "❓", keywords: "question ask what ? hoi thac mac" },
      { emoji: "❔", keywords: "question white ask ? hoi" },
      { emoji: "⁉️", keywords: "question exclamation surprised ?!" },
      { emoji: "👀", keywords: "eyes looking watching xem" },
      { emoji: "👍", keywords: "thumbs up like ok good yes dong y" },
      { emoji: "👎", keywords: "thumbs down dislike no bad khong thich" },
      { emoji: "❤️", keywords: "heart love red tim yeu" },
      { emoji: "🔥", keywords: "fire hot lit awesome lua" },
      { emoji: "💯", keywords: "100 perfect score" },
      { emoji: "🎉", keywords: "party celebrate tada congrats chuc mung" },
      { emoji: "🙏", keywords: "thanks please pray cam on" },
      { emoji: "✅", keywords: "check done yes complete xong" },
      { emoji: "❌", keywords: "cross no wrong cancel sai" },
    ],
  },
  {
    title: "Gestures, Hearts & Work",
    items: [
      { emoji: "👌", keywords: "ok hand perfect" },
      { emoji: "✌️", keywords: "peace victory" },
      { emoji: "🤞", keywords: "fingers crossed luck" },
      { emoji: "👏", keywords: "clap applause bravo" },
      { emoji: "🙌", keywords: "raising hands hooray" },
      { emoji: "🫶", keywords: "heart hands love" },
      { emoji: "🤝", keywords: "handshake deal agree" },
      { emoji: "💪", keywords: "muscle strong flex" },
      { emoji: "👋", keywords: "wave hello hi bye" },
      { emoji: "🧠", keywords: "brain smart idea" },
      { emoji: "💡", keywords: "bulb idea tip" },
      { emoji: "⚡", keywords: "zap fast lightning" },
      { emoji: "🚀", keywords: "rocket launch ship fast" },
      { emoji: "⭐", keywords: "star favorite" },
      { emoji: "✨", keywords: "sparkles magic shine" },
      { emoji: "🎯", keywords: "target bullseye goal" },
      { emoji: "🏆", keywords: "trophy win champion" },
      { emoji: "📌", keywords: "pin remember" },
      { emoji: "🛠️", keywords: "tools build fix" },
      { emoji: "💻", keywords: "laptop code dev" },
      { emoji: "📱", keywords: "phone mobile android" },
      { emoji: "🧡", keywords: "orange heart" },
      { emoji: "💛", keywords: "yellow heart" },
      { emoji: "💚", keywords: "green heart" },
      { emoji: "💙", keywords: "blue heart" },
      { emoji: "💜", keywords: "purple heart" },
      { emoji: "💔", keywords: "broken heart" },
      { emoji: "❗", keywords: "exclamation important alert" },
    ],
  },
];

function isLightHex(hex: string | undefined): boolean {
  if (!hex || !hex.startsWith("#")) return false;
  const h = hex.replace("#", "");
  if (h.length !== 6) return false;
  const r = Number.parseInt(h.slice(0, 2), 16);
  const g = Number.parseInt(h.slice(2, 4), 16);
  const b = Number.parseInt(h.slice(4, 6), 16);
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.68;
}

export function BotMessageContextMenu({
  target,
  botAccentColor,
  onClose,
  onReact,
  onReply,
  onMarkUnread,
  onCopyText,
  onCopyImage,
  onSaveImage,
  onShareFile,
  onCopyRequestId,
  onReport,
}: {
  target: MessageContextTarget | null;
  botAccentColor: string;
  onClose: () => void;
  onReact: (message: BotMessage, emoji: string) => void;
  onReply: (target: MessageContextTarget) => void;
  onMarkUnread: () => void;
  onCopyText: (text: string) => void;
  onCopyImage: (att: BotMessageAttachment) => void;
  onSaveImage: (att: BotMessageAttachment) => void;
  onShareFile: (att: BotMessageAttachment) => void;
  onCopyRequestId: (id: string) => void;
  onReport: (message: BotMessage) => void;
}) {
  // 0 = spotlight floating menu (Screenshots 5/8/9/10)
  // 1 = expanded 12-emoji + actions bottom sheet (Screenshot 6)
  // 2 = full searchable emoji picker bottom sheet (Screenshot 7)
  // 3 = selectable text modal
  const [sheetMode, setSheetMode] = useState<0 | 1 | 2 | 3>(0);
  const [emojiSearch, setEmojiSearch] = useState("");
  const [copiedInSelect, setCopiedInSelect] = useState(false);

  useEffect(() => {
    if (target) {
      setSheetMode(0);
      setEmojiSearch("");
      setCopiedInSelect(false);
      // Dismiss any background composer keyboard when opening the spotlight context menu
      const ae = document.activeElement;
      if (ae instanceof HTMLElement && (ae.tagName === "INPUT" || ae.tagName === "TEXTAREA")) {
        ae.blur();
      }
    }
  }, [target]);

  const activeReactions = useMemo(
    () => new Set(target?.message.reactions ?? []),
    [target?.message.reactions],
  );

  const filteredCategories = useMemo(() => {
    const q = emojiSearch.trim().toLowerCase();
    if (!q) return EMOJI_CATEGORIES;
    return EMOJI_CATEGORIES.map((cat) => ({
      title: cat.title,
      items: cat.items.filter(
        (it) => it.emoji.includes(q) || it.keywords.toLowerCase().includes(q),
      ),
    })).filter((c) => c.items.length > 0);
  }, [emojiSearch]);

  const buildActionGroups = (t: MessageContextTarget) => {
    if (t.kind === "image" && t.attachment) {
      return [
        [
          {
            id: "reply",
            label: "Reply",
            icon: CornerUpLeft,
            onClick: () => {
              onReply(t);
              onClose();
            },
          },
          {
            id: "copy-image",
            label: "Copy image",
            icon: ImageIcon,
            onClick: () => {
              onCopyImage(t.attachment!);
              onClose();
            },
          },
          {
            id: "save-image",
            label: "Save to Photos",
            icon: ArrowDown,
            onClick: () => {
              onSaveImage(t.attachment!);
              onClose();
            },
          },
          {
            id: "unread",
            label: "Mark as unread",
            icon: MessageSquareDot,
            onClick: () => {
              onMarkUnread();
              onClose();
            },
          },
        ],
        [
          {
            id: "copy-id",
            label: "Copy request ID",
            icon: Copy,
            onClick: () => {
              onCopyRequestId(t.message.id);
              onClose();
            },
          },
          ...(t.message.role !== "user"
            ? [
                {
                  id: "report",
                  label: "Report",
                  icon: Flag,
                  onClick: () => {
                    onReport(t.message);
                    onClose();
                  },
                },
              ]
            : []),
        ],
      ];
    }

    if (t.kind === "file" && t.attachment) {
      return [
        [
          {
            id: "share",
            label: "Share",
            icon: Share,
            onClick: () => {
              onShareFile(t.attachment!);
              onClose();
            },
          },
          {
            id: "reply",
            label: "Reply",
            icon: CornerUpLeft,
            onClick: () => {
              onReply(t);
              onClose();
            },
          },
          {
            id: "unread",
            label: "Mark as unread",
            icon: MessageSquareDot,
            onClick: () => {
              onMarkUnread();
              onClose();
            },
          },
        ],
        [
          {
            id: "copy-id",
            label: "Copy request ID",
            icon: Copy,
            onClick: () => {
              onCopyRequestId(t.message.id);
              onClose();
            },
          },
          ...(t.message.role !== "user"
            ? [
                {
                  id: "report",
                  label: "Report",
                  icon: Flag,
                  onClick: () => {
                    onReport(t.message);
                    onClose();
                  },
                },
              ]
            : []),
        ],
      ];
    }

    // Text bubble (User or Assistant)
    return [
      [
        {
          id: "reply",
          label: "Reply",
          icon: CornerUpLeft,
          onClick: () => {
            onReply(t);
            onClose();
          },
        },
        {
          id: "unread",
          label: "Mark as unread",
          icon: MessageSquareDot,
          onClick: () => {
            onMarkUnread();
            onClose();
          },
        },
      ],
      [
        {
          id: "copy",
          label: "Copy",
          icon: Copy,
          onClick: () => {
            onCopyText(t.cleanText || t.message.content);
            onClose();
          },
        },
        {
          id: "select-text",
          label: "Select text",
          icon: TextCursorInput,
          onClick: () => setSheetMode(3),
        },
        {
          id: "copy-id",
          label: "Copy request ID",
          icon: Copy,
          onClick: () => {
            onCopyRequestId(t.message.id);
            onClose();
          },
        },
      ],
      ...(t.kind === "assistant-text"
        ? [
            [
              {
                id: "report",
                label: "Report",
                icon: Flag,
                onClick: () => {
                  onReport(t.message);
                  onClose();
                },
              },
            ],
          ]
        : []),
    ];
  };

  const accentLight = isLightHex(botAccentColor);

  const overlayNode = (
    <AnimatePresence>
      {target ? (
        <motion.div
          key="bot-message-context-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          onClick={onClose}
          data-testid="bot-message-context-menu"
          className="fixed inset-0 z-[260] flex flex-col justify-end bg-background/72 backdrop-blur-md"
        >
          {/* MODE 0: Spotlighted Floating Emoji Pill + Item Preview + Action Card (Screenshot 3) */}
          {sheetMode === 0 ? (
            <div className="flex flex-1 flex-col justify-center overflow-y-auto px-4 py-10">
              <div
                onClick={(e) => e.stopPropagation()}
                className={`mx-auto flex w-full max-w-[380px] flex-col gap-3 ${
                  target.kind === "user-text" ? "items-end" : "items-start"
                }`}
              >
                {/* Floating Emoji Reaction Pill */}
                <motion.div
                  initial={{ opacity: 0, y: 8, scale: 0.94 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.94 }}
                  transition={botSprings.snappy}
                  data-testid="bot-ctx-emoji-pill"
                  className="flex items-center gap-1 rounded-full border border-border/80 bg-card/98 px-2 py-1.5 shadow-[0_12px_34px_rgba(0,0,0,0.16)]"
                >
                  {QUICK_PILL_EMOJIS.map((emo) => {
                    const active = activeReactions.has(emo);
                    return (
                      <motion.button
                        key={emo}
                        type="button"
                        whileTap={{ scale: 1.28 }}
                        data-testid={`bot-ctx-react-${emo}`}
                        onClick={() => {
                          onReact(target.message, emo);
                          onClose();
                        }}
                        className={`flex size-9 items-center justify-center rounded-full text-[22px] leading-none transition-colors ${
                          active
                            ? "bg-primary/18 ring-1 ring-primary/50"
                            : "hover:bg-surface"
                        }`}
                      >
                        {emo}
                      </motion.button>
                    );
                  })}
                  {/* Tap [😊+] on Mode 0 -> DIRECTLY opens Full Searchable Emoji Picker (Screenshot 4!) */}
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.92 }}
                    aria-label="More reactions"
                    data-testid="bot-ctx-more-emojis"
                    onClick={() => setSheetMode(2)}
                    className="flex size-9 items-center justify-center rounded-full bg-surface text-foreground-subtle hover:text-foreground"
                  >
                    <SmilePlus className="size-4.5" />
                  </motion.button>
                </motion.div>

                {/* Spotlighted Preview of Exact Item */}
                <motion.div
                  initial={{ scale: 0.97, opacity: 0.9 }}
                  animate={{ scale: 1, opacity: 1 }}
                  transition={botSprings.snappy}
                  className="max-w-full"
                >
                  {target.kind === "user-text" ? (
                    <div
                      style={{
                        backgroundColor: botAccentColor || "#7C3AED",
                        color: accentLight ? "#141413" : "#FFFFFF",
                      }}
                      className="max-h-[30vh] overflow-y-auto rounded-[20px] px-4 py-2.5 text-[15px] leading-[1.52] shadow-xl whitespace-pre-wrap break-words"
                    >
                      {target.cleanText || target.message.content}
                    </div>
                  ) : target.kind === "assistant-text" ? (
                    <div className="max-h-[32vh] overflow-y-auto rounded-[20px] border border-border/75 bg-card px-4 py-3 text-[14.5px] leading-[1.55] text-foreground shadow-xl whitespace-pre-wrap break-words">
                      {target.cleanText || target.message.content}
                    </div>
                  ) : target.kind === "image" && target.attachment?.dataUrl ? (
                    <div className="overflow-hidden rounded-2xl border border-border/75 bg-card shadow-xl">
                      <img
                        src={target.attachment.dataUrl}
                        alt={target.attachment.name}
                        className="max-h-[34vh] max-w-full object-contain"
                      />
                    </div>
                  ) : target.kind === "file" && target.attachment ? (
                    <div className="shadow-xl rounded-[18px]">
                      <BotAttachmentFileCard
                        attachment={target.attachment}
                        onClick={() => {}}
                      />
                    </div>
                  ) : null}
                </motion.div>

                {/* Grouped Action Menu Card */}
                <motion.div
                  initial={{ opacity: 0, y: -6, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.96 }}
                  transition={botSprings.snappy}
                  data-testid="bot-ctx-actions-card"
                  className="w-[248px] overflow-hidden rounded-[22px] border border-border/80 bg-card/98 shadow-[0_16px_42px_rgba(0,0,0,0.18)]"
                >
                  {buildActionGroups(target).map((group, gIdx) => (
                    <div
                      key={gIdx}
                      className={gIdx > 0 ? "border-t border-border/65" : ""}
                    >
                      {group.map((act) => {
                        const Icon = act.icon;
                        return (
                          <button
                            key={act.id}
                            type="button"
                            data-testid={`bot-ctx-action-${act.id}`}
                            onClick={act.onClick}
                            className="flex w-full items-center gap-3.5 px-4 py-3 text-left text-[15px] font-medium text-foreground transition-colors hover:bg-surface/80 active:bg-surface"
                          >
                            <Icon className="size-[18px] shrink-0 text-foreground/85" />
                            <span>{act.label}</span>
                          </button>
                        );
                      })}
                    </div>
                  ))}
                </motion.div>
              </div>
            </div>
          ) : null}

          {/* MODE 1: Flush Bottom Sheet — 11 Quick Reactions + [😊+] + Grouped Actions (Screenshot 5) */}
          {sheetMode === 1 ? (
            <div className="mt-auto flex max-h-full w-full flex-col justify-end" onClick={(e) => e.stopPropagation()}>
              <motion.div
                initial={{ y: "100%" }}
                animate={{ y: 0 }}
                exit={{ y: "100%" }}
                transition={botSprings.sheet}
                data-testid="bot-ctx-sheet-page1"
                style={{
                  maxHeight:
                    "calc(100dvh - var(--ac-ime-bottom-native, 0px) - var(--ac-safe-top, 24px) - 20px)",
                }}
                className="mx-auto w-full max-w-lg overflow-y-auto rounded-t-[28px] border-t border-border/80 bg-card px-4 pb-[max(var(--ac-safe-bottom,0px),1rem)] pt-3 shadow-2xl space-y-4"
              >
                <div className="mx-auto h-1 w-10 rounded-full bg-foreground/25" />

                <div className="grid grid-cols-6 gap-2.5 pt-1">
                  {[...QUICK_PILL_EMOJIS, ...SHEET_ROW2_EMOJIS].map((emo) => {
                    const active = activeReactions.has(emo);
                    return (
                      <motion.button
                        key={emo}
                        type="button"
                        whileTap={{ scale: 1.2 }}
                        data-testid={`bot-sheet-react-${emo}`}
                        onClick={() => {
                          onReact(target.message, emo);
                          onClose();
                        }}
                        className={`mx-auto flex size-12 items-center justify-center rounded-full text-[24px] leading-none transition-colors ${
                          active
                            ? "bg-primary/18 ring-2 ring-primary/50"
                            : "bg-surface/85 hover:bg-surface"
                        }`}
                      >
                        {emo}
                      </motion.button>
                    );
                  })}
                  <button
                    type="button"
                    aria-label="Open full emoji picker"
                    data-testid="bot-sheet-open-full-emoji-picker"
                    onClick={() => setSheetMode(2)}
                    className="mx-auto flex size-12 items-center justify-center rounded-full bg-surface/85 text-foreground-subtle hover:bg-surface hover:text-foreground"
                  >
                    <SmilePlus className="size-5.5" />
                  </button>
                </div>

                <div className="space-y-2.5">
                  {buildActionGroups(target).map((group, gIdx) => (
                    <div
                      key={gIdx}
                      className="overflow-hidden rounded-[20px] bg-surface/75 divide-y divide-border/50"
                    >
                      {group.map((act) => {
                        const Icon = act.icon;
                        return (
                          <button
                            key={act.id}
                            type="button"
                            onClick={act.onClick}
                            className="flex w-full items-center gap-3.5 px-4 py-3.5 text-left text-[15px] font-medium text-foreground active:bg-surface"
                          >
                            <Icon className="size-[18px] shrink-0 text-foreground/85" />
                            <span>{act.label}</span>
                          </button>
                        );
                      })}
                    </div>
                  ))}
                </div>
              </motion.div>
            </div>
          ) : null}

          {/* MODE 2: Flush Bottom Full Searchable Emoji Picker Sheet (Screenshots 4, 6, 7) */}
          {sheetMode === 2 ? (
            <div className="mt-auto flex max-h-full w-full flex-col justify-end" onClick={(e) => e.stopPropagation()}>
              <motion.div
                initial={{ y: "100%" }}
                animate={{ y: 0 }}
                exit={{ y: "100%" }}
                transition={botSprings.sheet}
                data-testid="bot-emoji-picker-sheet"
                style={{
                  height:
                    "min(56dvh, calc(100dvh - var(--ac-ime-bottom-native, 0px) - var(--ac-safe-top, 24px) - 24px))",
                }}
                className="mx-auto flex w-full max-w-lg flex-col rounded-t-[28px] border-t border-border/80 bg-card px-4 pb-[max(var(--ac-safe-bottom,0px),0.75rem)] pt-3 shadow-2xl"
              >
                <div className="mx-auto mb-3 h-1 w-10 shrink-0 rounded-full bg-foreground/25" />
                <div className="mb-3 flex shrink-0 items-center gap-2">
                  {/* Tap `<` -> returns to Screenshot 5 (11 quick reactions + grouped actions sheet!) */}
                  <button
                    type="button"
                    data-testid="bot-emoji-picker-back-btn"
                    onClick={() => {
                      const ae = document.activeElement;
                      if (ae instanceof HTMLElement && ae.tagName === "INPUT") ae.blur();
                      setEmojiSearch("");
                      setSheetMode(1);
                    }}
                    aria-label="Back to actions"
                    className="flex size-9 shrink-0 items-center justify-center rounded-full text-foreground hover:bg-surface"
                  >
                    <ChevronLeft className="size-5" />
                  </button>
                  <div className="flex h-10 min-w-0 flex-1 items-center gap-2 rounded-full bg-surface/85 px-3.5">
                    <Search className="size-4 shrink-0 text-foreground-subtle" />
                    <input
                      value={emojiSearch}
                      onChange={(e) => setEmojiSearch(e.target.value)}
                      placeholder="Search emojis"
                      data-testid="bot-emoji-search-input"
                      className="min-w-0 flex-1 bg-transparent text-[14.5px] text-foreground outline-none placeholder:text-foreground-subtle/75"
                    />
                    {emojiSearch ? (
                      <button
                        type="button"
                        onClick={() => setEmojiSearch("")}
                        className="text-foreground-subtle"
                      >
                        <X className="size-3.5" />
                      </button>
                    ) : null}
                  </div>
                </div>

                <div className="min-h-0 flex-1 overflow-y-auto space-y-4 pb-2">
                  {filteredCategories.length === 0 ? (
                    <div className="py-10 text-center text-sm text-foreground-subtle">
                      No emojis match "{emojiSearch}"
                    </div>
                  ) : (
                    filteredCategories.map((cat) => (
                      <div key={cat.title} className="space-y-2">
                        <div className="px-1 text-[13px] font-medium text-foreground-subtle">
                          {cat.title}
                        </div>
                        <div className="grid grid-cols-8 gap-1">
                          {cat.items.map((item) => {
                            const active = activeReactions.has(item.emoji);
                            return (
                              <button
                                key={`${cat.title}-${item.emoji}`}
                                type="button"
                                data-testid={`bot-picker-emoji-${item.emoji}`}
                                onClick={() => {
                                  onReact(target.message, item.emoji);
                                  onClose();
                                }}
                                className={`flex aspect-square items-center justify-center rounded-xl text-[24px] leading-none transition-transform active:scale-125 ${
                                  active ? "bg-primary/18 ring-1 ring-primary/50" : "hover:bg-surface"
                                }`}
                              >
                                {item.emoji}
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    ))
                  )}
                </div>
              </motion.div>
            </div>
          ) : null}

          {/* MODE 3: Select Text Modal for Partial Copy on Mobile */}
          {sheetMode === 3 ? (
            <div
              className="m-auto w-full max-w-md px-4"
              onClick={(e) => e.stopPropagation()}
            >
              <motion.div
                initial={{ opacity: 0, scale: 0.95, y: 12 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.95 }}
                transition={botSprings.snappy}
                data-testid="bot-select-text-modal"
                className="flex max-h-[72vh] flex-col overflow-hidden rounded-[26px] border border-border/80 bg-card shadow-2xl"
              >
                <div className="flex shrink-0 items-center justify-between border-b border-border/60 px-4 py-3">
                  <span className="text-[15px] font-semibold text-foreground">Select text</span>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={async () => {
                        await copyTextReliably(target.cleanText || target.message.content);
                        setCopiedInSelect(true);
                        window.setTimeout(() => setCopiedInSelect(false), 1500);
                      }}
                      className="inline-flex items-center gap-1 rounded-full bg-surface px-3 py-1 text-xs font-semibold text-foreground"
                    >
                      {copiedInSelect ? (
                        <>
                          <Check className="size-3.5 text-emerald-500" /> Copied
                        </>
                      ) : (
                        <>
                          <Copy className="size-3.5" /> Copy all
                        </>
                      )}
                    </button>
                    <button
                      type="button"
                      onClick={onClose}
                      className="flex size-8 items-center justify-center rounded-full bg-surface text-foreground-subtle hover:text-foreground"
                    >
                      <X className="size-4" />
                    </button>
                  </div>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3.5">
                  <p className="select-text whitespace-pre-wrap break-words text-[15px] leading-[1.6] text-foreground">
                    {target.cleanText || target.message.content}
                  </p>
                </div>
              </motion.div>
            </div>
          ) : null}
        </motion.div>
      ) : null}
    </AnimatePresence>
  );

  if (typeof document !== "undefined" && document.body) {
    return createPortal(overlayNode, document.body);
  }
  return overlayNode;
}
