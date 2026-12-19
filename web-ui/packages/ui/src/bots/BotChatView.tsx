/**
 * Active Bot Chat View matching Grok Bot mobile screenshots 1 & 2:
 * - Floating glass top bar: `<` back, `[Mini Animated Mascot] [Bot Name]` center pill, `...` overflow
 * - Exact 5-item floating overflow menu:
 *     1. View profile
 *     2. Rename
 *     3. Search in chat
 *     4. Library
 *     5. Share as template...
 * - Centered timestamps when gap >= 5 minutes (KiroCrew 0.16.0)
 * - Scroll-to-bottom circular chevron button
 * - Floating bottom composer: `+` quick menu, `Ask <Bot Name>...`, mic/send button
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type ClipboardEvent,
  type ReactNode,
} from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpRight,
  AudioLines,
  Brain,
  CalendarClock,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronUp,
  ClipboardPaste,
  Copy,
  Download,
  FolderOpen,
  Globe,
  Heart,
  ImagePlus,
  LayoutDashboard,
  Mic,
  MoreHorizontal,
  Newspaper,
  Paperclip,
  Pause,
  Pencil,
  Play,
  Plug2,
  Plus,
  Reply,
  RotateCcw,
  Search,
  Share,
  Share2,
  ShieldAlert,
  ShieldCheck,
  Square,
  SquarePen,
  Terminal,
  ThumbsDown,
  ThumbsUp,
  Trash2,
  UserCircle,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { VoiceWaveActionIcon } from "./BotCustomIcons.js";
import {
  BotPlusActionMenu,
  BotSlashCommandMenu,
  buildBotSlashCommands,
  filterSlashCommands,
  renderTextWithBotMentions,
  type BotSlashCommandItem,
  type MentionableBotInfo,
} from "./BotComposerMenus.js";
import {
  resolveSafeBlueOrBotAccent,
  useBotAppearancePrefs,
} from "./BotSettingsPrimitives.js";
import {
  BotVaultSecureFormInlineCard,
  parseVaultSecureFormFromToolCall,
  type VaultSecureFormResolution,
} from "./BotVaultSecureFormModal.js";
import { playVoiceEndCue, playVoiceStartCue } from "./botSoundEffects.js";
import { emitBotTurnFinishedNotice } from "./BotCompletionBannerHost.js";
import {
  pickBotStatusPhrase,
  setBotEmotion,
  type BotExpressionState,
} from "./botEmotionStore.js";
import {
  BotActivityStatusLine,
  BotApprovalPermissionCard,
  BotBankCardVaultFormCard,
  BotInlineAppPill,
  BotOutputDestinationPill,
  BotQuestionFormCard,
  BotSecretVaultFormCard,
  BotStructuredFieldsFormCard,
  BotToolStepsCard,
  BotTypingDotsBubble,
  extractInteractiveForms,
  stripStructuredCardBlocks,
  type BotStepTraceItem,
} from "./BotInteractiveForms.js";
import {
  openBotLink,
  resolveBotLinkStyle,
  tokenizeTextWithUrls,
  type BotLinkPresentationOptions,
} from "./botLinkUtils.js";
import { BotWorkspacePicker } from "./BotWorkspacePicker.js";
import {
  botsApi,
  formatChatTimestampVi,
  type AvailableModelsCatalogResponse,
  type BotClientAction,
  type BotDetailResponse,
  type BotLiveStatusResponse,
  type BotMessage,
  type BotMessageAttachment,
  type BotSharedTemplate,
  type BotSummary,
  type TemplateExportResponse,
} from "./botsRpc.js";
import { BotComposerModelEffortTrigger } from "./BotModelEffortPicker.js";
import { botSprings } from "./motionTokens.js";
import type { ProfileTab } from "./BotProfileSheet.js";
import { BotImageMarkupModal } from "./BotImageMarkupModal.js";
import {
  executeBotClientActions,
  extractFilesFromClipboardData,
  ingestFilesAsBotAttachments,
  readClipboardAttachmentsOrText,
} from "./botAttachmentUpload.js";
import {
  InlineVoiceMemoPlayer,
  MarkdownDraftFormCard,
  OutboundDraftStack,
  RichResultCardsFromMarkdown,
  SmartEntityActionChips,
} from "./BotRichCards.js";
import {
  clearLiveVoiceTelemetry,
  deriveVoiceCallLabel,
  findVoicePersona,
  formatCallDurationPadded,
  listenForSpeech,
  loadBotVoiceHistory,
  loadBotVoicePrefs,
  publishLiveVoiceTelemetry,
  saveBotVoiceHistory,
  saveBotVoicePrefs,
  speakBotText,
  stopBotListening,
  stopBotSpeech,
  type BotVoicePrefs,
  type VoiceCallRecord,
  type VoiceCallTurn,
} from "./botVoiceEngine.js";
import {
  BotOtherVoiceCallPill,
  BotVoiceFullScreenSheet,
  BotVoiceTopPill,
  VoiceCallRecordSheet,
  type VoiceCallPhase,
} from "./BotVoiceCallOverlay.js";
import {
  BotAttachmentFileCard,
  BotUniversalFileViewerModal,
  type BotViewerFileTarget,
} from "./BotUniversalFileViewerModal.js";
import {
  BotMessageContextMenu,
  copyTextReliably,
  type MessageContextTarget,
} from "./BotMessageContextMenu.js";
import { BotProfileOverviewSheet } from "./BotProfileOverviewSheet.js";
import { BotLibrarySheet } from "./BotLibrarySheet.js";
import {
  BotInlineTemplateCard,
  BotTemplateDetailsSheet,
  CreateShareLinkConfirmModal,
  ShareAsTemplateConfirmModal,
  extractTemplateCardIds,
  stripTemplateCardBlocks,
} from "./BotTemplateShareFlow.js";

function isLightHexColor(hex: string): boolean {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return false;
  const r = Number.parseInt(clean.slice(0, 2), 16);
  const g = Number.parseInt(clean.slice(2, 4), 16);
  const b = Number.parseInt(clean.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return false;
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.68;
}

const FIVE_MIN_MS = 5 * 60 * 1000;

function stripAllInteractiveBlocks(raw: string): string {
  return stripTemplateCardBlocks(
    stripStructuredCardBlocks(
      raw.replace(/<decision(?:\s+question="[^"]*")?\s*>[\s\S]*?<\/decision>/gi, ""),
    ),
  );
}

interface QueuedBotTask {
  id: string;
  text: string;
  attachments: BotMessageAttachment[];
  replyTo: { id: string; snippet: string } | null;
  createdAtMs: number;
}

function isExplicitStopAndSwitchCommand(raw: string): boolean {
  const s = raw.trim().toLowerCase();
  if (!s) return false;
  if (
    /^(?:dừng|dung|hủy|huy|ngừng|ngung|bỏ qua|bo qua|thôi|thoi|stop|cancel|abort|nevermind|never mind|forget that)\b/i.test(
      s,
    )
  ) {
    return true;
  }
  return /(?:dừng|dung|hủy|huy|ngừng|bỏ)\s+(?:việc\s+)?(?:a|trước|truoc|cũ|cu|hiện tại|hien tai|này|nay|đang làm|dang lam)|(?:stop|cancel|abort)\s+(?:current|that|previous|task\s*a|what you(?:'re| are) doing)/i.test(
    s,
  );
}

function normalizeReactionEmoji(emoji: string): string {
  return emoji.trim().replace(/\uFE0F/g, "");
}

function mapEmojiToBotEmotion(emoji: string): BotExpressionState {
  const e = normalizeReactionEmoji(emoji);
  if (["😡", "😤", "🤬", "😠"].includes(e)) return "angry";
  if (["❓", "❔", "⁉", "?", "🤔", "😕", "😵", "😵‍💫"].includes(e)) return "confused";
  if (["🤨", "🧐"].includes(e)) return "curious";
  if (["🎉", "🎊", "🥳"].includes(e)) return "celebrate";
  if (["🔥", "🚀", "⚡", "🤩", "✨"].includes(e)) return "excited";
  if (["👍", "💯", "✅", "👏", "👌"].includes(e)) return "approving";
  if (["❤", "🥰", "😍", "💕", "💖", "💗", "🧡", "💛", "💚", "💙", "💜"].includes(e)) return "happy";
  if (["😂", "🤣", "😆", "😹"].includes(e)) return "laughing";
  if (["😮", "🤯", "😱", "😲", "😳"].includes(e)) return "surprised";
  if (["😢", "😭", "😔", "😞", "👎", "💔", "😟"].includes(e)) return "sad";
  if (["😴", "🥱", "😪"].includes(e)) return "drowsy";
  if (["👀", "🕵", "🫣"].includes(e)) return "suspicious";
  if (["🙏", "🏆", "💪", "🫡"].includes(e)) return "proud";
  if (["😎", "😜", "😏", "🤪", "🥳"].includes(e)) return "playful";
  return "happy";
}

function renderClickableLink(
  key: string | number,
  href: string,
  label: string,
  linkOptions?: BotLinkPresentationOptions,
): ReactNode {
  const { className, style } = resolveBotLinkStyle(linkOptions, true);
  return (
    <a
      key={key}
      href={href}
      rel="noopener noreferrer"
      data-testid="bots-chat-inline-link"
      style={style}
      className={`cursor-pointer break-all ${className}`}
      onPointerDown={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onClick={(e) => {
        e.preventDefault();
        e.stopPropagation();
        if (linkOptions?.onBeforeOpen && !linkOptions.onBeforeOpen()) return;
        openBotLink(href);
      }}
    >
      {label}
    </a>
  );
}

function renderInlineSpans(
  text: string,
  highlight?: string,
  streamReveal = false,
  wordOffset = { current: 0 },
  mentionMembers?: MentionableBotInfo[],
  linkOptions?: BotLinkPresentationOptions,
): ReactNode {
  const parts = text.split(
    /(\[\[app:[^|\]]+\|[^\]]+\]\]|\[[^\]\n]+\]\(https?:\/\/[^\s)]+\)|\*\*[^*]+\*\*|\*[^*\n]+\*|`[^`]+`)/g,
  );
  const renderPlainSegment = (segment: string, keyPrefix: string | number): ReactNode => {
    if (!segment) return null;
    if (highlight && highlight.trim()) {
      const q = highlight.trim();
      const lower = segment.toLowerCase();
      const qLower = q.toLowerCase();
      const at = lower.indexOf(qLower);
      if (at !== -1) {
        return (
          <span key={keyPrefix}>
            {segment.slice(0, at)}
            <mark className="rounded bg-amber-400/40 px-0.5 text-foreground">
              {segment.slice(at, at + q.length)}
            </mark>
            {segment.slice(at + q.length)}
          </span>
        );
      }
    }
    if (mentionMembers && mentionMembers.length > 0 && segment.includes("@")) {
      return (
        <span key={keyPrefix}>
          {renderTextWithBotMentions(
            segment,
            mentionMembers,
            linkOptions?.surface === "on-bubble-dark" || linkOptions?.surface === "on-bubble-light",
          )}
        </span>
      );
    }
    if (streamReveal && segment.trim()) {
      return <StreamingWordReveal key={keyPrefix} text={segment} wordOffset={wordOffset} />;
    }
    return <span key={keyPrefix}>{segment}</span>;
  };

  return parts.map((part, idx) => {
    if (part.startsWith("[[app:") && part.endsWith("]]")) {
      const inner = part.slice(6, -2);
      const sep = inner.indexOf("|");
      if (sep > 0) {
        const brand = inner.slice(0, sep).trim();
        const label = inner.slice(sep + 1).trim();
        if (label) {
          return (
            <BotInlineAppPill
              key={idx}
              brand={brand}
              label={label}
              className="mx-0.5 align-middle"
            />
          );
        }
      }
    }
    if (part.startsWith("[") && part.includes("](") && part.endsWith(")")) {
      const mdMatch = /^\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)$/.exec(part);
      if (mdMatch && mdMatch[1] && mdMatch[2]) {
        if (streamReveal) wordOffset.current += 1;
        return renderClickableLink(idx, mdMatch[2], mdMatch[1], linkOptions);
      }
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return (
        <strong
          key={idx}
          className={
            linkOptions?.surface === "on-bubble-dark" || linkOptions?.surface === "on-bubble-light"
              ? "font-semibold"
              : "font-semibold text-foreground"
          }
        >
          {renderInlineSpans(
            part.slice(2, -2),
            highlight,
            streamReveal,
            wordOffset,
            mentionMembers,
            linkOptions,
          )}
        </strong>
      );
    }
    if (part.startsWith("*") && part.endsWith("*") && part.length > 2) {
      return (
        <em
          key={idx}
          className={
            linkOptions?.surface === "on-bubble-dark" || linkOptions?.surface === "on-bubble-light"
              ? "italic"
              : "italic text-foreground/95"
          }
        >
          {renderInlineSpans(
            part.slice(1, -1),
            highlight,
            streamReveal,
            wordOffset,
            mentionMembers,
            linkOptions,
          )}
        </em>
      );
    }
    if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
      const codeDelay = streamReveal ? Math.min(wordOffset.current * 24, 1200) : 0;
      if (streamReveal) wordOffset.current += 1;
      return (
        <code
          key={idx}
          className={`rounded bg-background/80 px-1.5 py-0.5 font-mono text-[12px] text-foreground ${
            streamReveal ? "bot-word-rv" : ""
          }`}
          style={streamReveal ? { animationDelay: `${codeDelay}ms` } : undefined}
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    const urlTokens = tokenizeTextWithUrls(part);
    if (urlTokens.some((t) => t.kind === "url")) {
      return (
        <span key={idx}>
          {urlTokens.map((tok, tIdx) => {
            if (tok.kind === "url") {
              if (streamReveal) wordOffset.current += 1;
              return renderClickableLink(`${idx}-u-${tIdx}`, tok.text, tok.text, linkOptions);
            }
            return renderPlainSegment(tok.text, `${idx}-t-${tIdx}`);
          })}
        </span>
      );
    }
    return renderPlainSegment(part, idx);
  });
}

function StreamingWordReveal({
  text,
  wordOffset,
}: {
  text: string;
  wordOffset?: { current: number };
}) {
  const tokens = useMemo(() => {
    const Seg = (Intl as unknown as {
      Segmenter?: new (
        loc?: string,
        opts?: { granularity: "word" },
      ) => { segment(s: string): Iterable<{ segment: string }> };
    }).Segmenter;
    if (typeof Seg === "function") {
      try {
        return Array.from(new Seg(undefined, { granularity: "word" }).segment(text)).map(
          (s) => s.segment,
        );
      } catch {
        // fallback below
      }
    }
    return text.split(/(\s+)/);
  }, [text]);

  const wordCount = tokens.filter((t) => t.trim().length > 0).length;
  // Cap total reveal duration smoothly around ~1.35s for long messages while keeping 36ms per word on short replies
  const stepMs = wordCount > 32 ? Math.max(12, Math.round(1350 / wordCount)) : 36;
  let localIdx = 0;

  return (
    <>
      {tokens.map((tok, idx) => {
        if (!tok.trim()) {
          return <span key={idx}>{tok}</span>;
        }
        const globalWord = wordOffset ? wordOffset.current++ : localIdx++;
        const delayMs = Math.min(globalWord * stepMs, 1350);
        return (
          <span
            key={idx}
            className="bot-word-rv"
            style={{ animationDelay: `${delayMs}ms` }}
          >
            {tok}
          </span>
        );
      })}
    </>
  );
}

/**
 * Incremental realtime word-blur reveal for live streaming partial replies:
 * remembers how many tokens were already rendered so ONLY newly arrived chunks
 * play the `bot-word-rv` (`blur(4px) -> 0`, 200ms) transition without re-flashing earlier words.
 */
function LiveStreamingPartialReply({ text }: { text: string }) {
  const seenCountRef = useRef(0);
  const tokens = useMemo(() => {
    const clean = stripAllInteractiveBlocks(text);
    return clean.split(/(\s+)/);
  }, [text]);
  const prevSeen = seenCountRef.current;

  useEffect(() => {
    seenCountRef.current = tokens.length;
  }, [tokens.length]);

  return (
    <div className="whitespace-pre-wrap break-words">
      {tokens.map((tok, idx) => {
        if (!tok) return null;
        if (!tok.trim() || idx < prevSeen) {
          return <span key={idx}>{tok}</span>;
        }
        const batchPos = Math.max(0, idx - prevSeen);
        return (
          <span
            key={idx}
            className="bot-word-rv"
            style={{ animationDelay: `${Math.min(batchPos * 18, 220)}ms` }}
          >
            {tok}
          </span>
        );
      })}
    </div>
  );
}

export function renderBotInlineText(
  text: string,
  highlight?: string,
  streamReveal = false,
  mentionMembers?: MentionableBotInfo[],
  linkOptions?: BotLinkPresentationOptions,
) {
  return renderInlineSpans(text, highlight, streamReveal, { current: 0 }, mentionMembers, linkOptions);
}

export function renderBotFormattedText(
  text: string,
  highlight?: string,
  streamReveal = false,
  mentionMembers?: MentionableBotInfo[],
  linkOptions?: BotLinkPresentationOptions,
) {
  return renderFormattedText(text, highlight, streamReveal, mentionMembers, linkOptions);
}

function renderFormattedText(
  text: string,
  highlight?: string,
  streamReveal = false,
  mentionMembers?: MentionableBotInfo[],
  linkOptions?: BotLinkPresentationOptions,
) {
  const body = stripAllInteractiveBlocks(text);
  if (!body) return [];
  const wordOffset = { current: 0 };
  const useWordReveal = Boolean(streamReveal && !highlight);
  const lines = body.split("\n");
  const blocks: ReactNode[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i] ?? "";
    // Fenced code blocks (```lang ... ```)
    if (line.trimStart().startsWith("```")) {
      const lang = line.trimStart().slice(3).trim();
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !(lines[i] ?? "").trimStart().startsWith("```")) {
        codeLines.push(lines[i] ?? "");
        i += 1;
      }
      if (i < lines.length) i += 1; // consume closing ```
      blocks.push(
        <div
          key={`code-${i}`}
          className="my-1.5 max-w-full overflow-hidden rounded-xl border border-border/70 bg-background/85"
        >
          {lang && lang !== "text" ? (
            <div className="border-b border-border/50 bg-surface/60 px-3 py-1 font-mono text-[10.5px] font-medium text-foreground-subtle">
              {lang}
            </div>
          ) : null}
          <pre className="max-w-full overflow-x-auto px-3 py-2.5 font-mono text-[12px] leading-relaxed text-foreground whitespace-pre-wrap break-all">
            {codeLines.join("\n")}
          </pre>
        </div>,
      );
      continue;
    }
    // Compact Markdown table support
    if (line.trim().startsWith("|") && line.trim().endsWith("|")) {
      const tableLines: string[] = [];
      while (
        i < lines.length &&
        (lines[i] ?? "").trim().startsWith("|") &&
        (lines[i] ?? "").trim().endsWith("|")
      ) {
        tableLines.push((lines[i] ?? "").trim());
        i += 1;
      }
      const rows = tableLines
        .filter((r) => !/^\|[\s:|-]+\|$/.test(r))
        .map((r) =>
          r
            .slice(1, -1)
            .split("|")
            .map((cell) => cell.trim()),
        );
      if (rows.length > 0) {
        blocks.push(
          <div key={`tbl-${i}`} className="my-1.5 overflow-x-auto rounded-xl border border-border/70 bg-background/60">
            <table className="w-full border-collapse text-left text-xs">
              <thead>
                <tr className="border-b border-border/70 bg-surface/70">
                  {(rows[0] ?? []).map((h, hi) => (
                    <th key={hi} className="px-2.5 py-1.5 font-semibold text-foreground">
                      {renderInlineSpans(h, highlight, false, wordOffset, mentionMembers, linkOptions)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.slice(1).map((r, ri) => (
                  <tr key={ri} className="border-b border-border/40 last:border-b-0">
                    {r.map((cell, ci) => (
                      <td key={ci} className="px-2.5 py-1.5 text-foreground-subtle">
                        {renderInlineSpans(cell, highlight, false, wordOffset, mentionMembers, linkOptions)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>,
        );
      }
      continue;
    }

    const isBullet = line.trimStart().startsWith("- ") || line.trimStart().startsWith("• ");
    const cleanLine = isBullet ? line.trimStart().slice(2) : line;
    if (isBullet) {
      blocks.push(
        <div key={`li-${i}`} className="flex items-start gap-2 pl-1">
          <span className="mt-2 size-1.5 shrink-0 rounded-full bg-foreground-subtle" />
          <div className="min-w-0 flex-1 break-words">
            {renderInlineSpans(cleanLine, highlight, useWordReveal, wordOffset, mentionMembers, linkOptions)}
          </div>
        </div>,
      );
    } else if (!line.trim()) {
      blocks.push(<div key={`sp-${i}`} className="h-1.5" />);
    } else if (line.trim().startsWith("### ")) {
      blocks.push(
        <div key={`h3-${i}`} className="pt-1 text-sm font-semibold text-foreground break-words">
          {renderInlineSpans(line.trim().slice(4), highlight, useWordReveal, wordOffset, mentionMembers, linkOptions)}
        </div>,
      );
    } else if (line.trimStart().startsWith("> ")) {
      blocks.push(
        <div
          key={`bq-${i}`}
          className="border-l-2 border-border pl-2.5 text-[13px] text-foreground-subtle break-words"
        >
          {renderInlineSpans(line.trimStart().slice(2), highlight, useWordReveal, wordOffset, mentionMembers, linkOptions)}
        </div>,
      );
    } else {
      blocks.push(
        <p key={`p-${i}`} className="break-words">
          {renderInlineSpans(line, highlight, useWordReveal, wordOffset, mentionMembers, linkOptions)}
        </p>,
      );
    }
    i += 1;
  }

  return blocks;
}

export function BotChatView({
  detail,
  onBack,
  onDetailChange,
  onOpenProfile,
  onOpenConnectors,
  onDeleted,
  initialDraft,
  onInitialDraftConsumed,
  activeVoiceCallStartedAt,
  otherActiveVoiceCall,
  isBackgroundVoiceHost = false,
  onReturnToVoiceCall,
  onVoiceCallStateChange,
  onSendStarted,
}: {
  detail: BotDetailResponse;
  onBack: () => void;
  onDetailChange: (next: BotDetailResponse) => void;
  onOpenProfile: (tab: ProfileTab) => void;
  onOpenConnectors?: () => void;
  onDeleted?: () => void;
  initialDraft?: string | null;
  onInitialDraftConsumed?: () => void;
  activeVoiceCallStartedAt?: number | null;
  otherActiveVoiceCall?: {
    bot: BotSummary;
    startedAtMs: number;
    elapsedSecs: number;
  } | null;
  isBackgroundVoiceHost?: boolean;
  onReturnToVoiceCall?: () => void;
  onVoiceCallStateChange?: (botId: string, startedAtMs: number | null) => void;
  onSendStarted?: (botId: string) => void;
}) {
  const { bot, messages } = detail;
  const [input, setInput] = useState("");
  const [sending, setSending] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [quickOpen, setQuickOpen] = useState(false);
  const [showScrollBottom, setShowScrollBottom] = useState(false);
  const [unreadBelowCount, setUnreadBelowCount] = useState(0);
  const [firstUnreadMsgId, setFirstUnreadMsgId] = useState<string | null>(null);
  const [sendPressed, setSendPressed] = useState(false);
  const [pendingUserMsg, setPendingUserMsg] = useState<BotMessage | null>(null);
  const [queuedTasks, setQueuedTasks] = useState<QueuedBotTask[]>([]);
  const queuedTasksRef = useRef<QueuedBotTask[]>([]);
  const sendingRef = useRef(false);
  const [liveStatus, setLiveStatus] = useState<BotLiveStatusResponse | null>(null);
  const [contextMenuTarget, setContextMenuTarget] = useState<MessageContextTarget | null>(null);
  const [copiedMsgId, setCopiedMsgId] = useState<string | null>(null);
  const [toastMsg, setToastMsg] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const composerInputRef = useRef<HTMLInputElement>(null);
  const composerMirrorInnerRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    const target = composerInputRef.current;
    const mirror = composerMirrorInnerRef.current;
    if (target && mirror) {
      mirror.style.transform = `translateX(${-target.scrollLeft}px)`;
    }
  }, [input]);
  const longPressTimerRef = useRef<number | null>(null);
  const longPressOriginRef = useRef<{ x: number; y: number } | null>(null);
  const longPressFiredRef = useRef(false);
  const [freshRevealMsgId, setFreshRevealMsgId] = useState<string | null>(null);
  const [activeThreadMsgId, setActiveThreadMsgId] = useState<string | null>(null);
  const [threadClosing, setThreadClosing] = useState(false);
  const [threadDraft, setThreadDraft] = useState("");
  const [threadSending, setThreadSending] = useState(false);
  const [bumpingRxKey, setBumpingRxKey] = useState<string | null>(null);
  const [optimisticReactions, setOptimisticReactions] = useState<Record<string, string[]>>({});
  const [exitingReactions, setExitingReactions] = useState<Record<string, string[]>>({});
  const [awaitingReactionCheckin, setAwaitingReactionCheckin] = useState(false);
  const [activityExiting, setActivityExiting] = useState(false);
  const prevSendingRef = useRef(false);
  const prevMsgCountRef = useRef(messages.length);

  // Wave C-3 Chat richness: Reply-to, Attachments + Image Markup, Feedback, Voice STT/TTS, @mentions
  const [replyTo, setReplyTo] = useState<{ id: string; snippet: string } | null>(null);
  const [attachments, setAttachments] = useState<BotMessageAttachment[]>([]);
  const [markupDraft, setMarkupDraft] = useState<{
    dataUrl: string;
    fileName: string;
    replaceIndex?: number;
  } | null>(null);
  const [viewerFile, setViewerFile] = useState<BotViewerFileTarget | null>(null);
  const [feedbackEditingId, setFeedbackEditingId] = useState<string | null>(null);
  const [feedbackNote, setFeedbackNote] = useState("");
  const [speakingMsgId, setSpeakingMsgId] = useState<string | null>(null);
  const [memoRate, setMemoRate] = useState<number>(1);
  const [mdApprovalStates, setMdApprovalStates] = useState<
    Record<string, "approved" | "always_allowed" | "denied">
  >({});
  const [listeningVoice, setListeningVoice] = useState(false);
  const listeningVoiceRef = useRef(false);
  listeningVoiceRef.current = listeningVoice;
  const [showMentions, setShowMentions] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const imageInputRef = useRef<HTMLInputElement>(null);

  // Per-Bot Live Model & Dynamic Effort Selector (real system models only)
  const [modelsCatalog, setModelsCatalog] = useState<AvailableModelsCatalogResponse | null>(null);
  const [composerModelOverride, setComposerModelOverride] = useState(bot.modelOverride || "");
  const [composerEffortLevel, setComposerEffortLevel] = useState(bot.effortLevel || "");

  const refreshModelsCatalog = useCallback(() => {
    void botsApi
      .listAvailableModels()
      .then((res) => setModelsCatalog(res))
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshModelsCatalog();
  }, [refreshModelsCatalog]);

  useEffect(() => {
    setComposerModelOverride(bot.modelOverride || "");
    setComposerEffortLevel(bot.effortLevel || "");
  }, [bot.id, bot.modelOverride, bot.effortLevel]);

  const handleComposerModelChange = async (nextModel: string, nextEffort: string) => {
    setComposerModelOverride(nextModel);
    setComposerEffortLevel(nextEffort);
    try {
      const next = await botsApi.update({
        botId: bot.id,
        modelOverride: nextModel,
        effortLevel: nextEffort,
      });
      onDetailChange(next);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : "Failed to switch model");
    }
  };

  const handleComposerEffortChange = async (nextEffort: string) => {
    setComposerEffortLevel(nextEffort);
    try {
      const next = await botsApi.update({
        botId: bot.id,
        effortLevel: nextEffort,
      });
      onDetailChange(next);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : "Failed to update effort");
    }
  };

  const handleWorkspaceChange = async (nextPath: string, nextName: string) => {
    const next = await botsApi.update({
      botId: bot.id,
      workspacePath: nextPath,
      workspaceName: nextName,
    });
    onDetailChange(next);
    showToast(nextPath ? `Workspace: ${nextName}` : "Working outside a project");
  };

  // KiroCrew + Grok-style Live Voice Chat state
  const [voicePrefs, setVoicePrefs] = useState<BotVoicePrefs>(() =>
    loadBotVoicePrefs(bot.id, { voiceLocale: bot.voiceLocale, voiceRate: bot.voiceRate }),
  );
  const [voiceCallActive, setVoiceCallActive] = useState<boolean>(
    Boolean(activeVoiceCallStartedAt),
  );
  const [voiceCallStartedAt, setVoiceCallStartedAt] = useState<number | null>(
    activeVoiceCallStartedAt ?? null,
  );
  const [voiceCallElapsedSecs, setVoiceCallElapsedSecs] = useState<number>(() =>
    activeVoiceCallStartedAt ? Math.max(0, Math.floor((Date.now() - activeVoiceCallStartedAt) / 1000)) : 0,
  );
  const [voiceFullScreenMode, setVoiceFullScreenMode] = useState<
    null | "conversation" | "settings"
  >(null);
  const [voicePhase, setVoicePhase] = useState<VoiceCallPhase>("idle");
  const [voiceMuted, setVoiceMuted] = useState(false);
  const [micLevel, setMicLevel] = useState(0);
  const [partialTranscript, setPartialTranscript] = useState("");
  const [voiceStatusHint, setVoiceStatusHint] = useState<string | null>(null);
  const [liveVoiceTurns, setLiveVoiceTurns] = useState<VoiceCallTurn[]>([]);
  const [voiceHistory, setVoiceHistory] = useState<VoiceCallRecord[]>(() =>
    loadBotVoiceHistory(bot.id),
  );
  const [inspectCallRecord, setInspectCallRecord] = useState<VoiceCallRecord | null>(null);

  const voiceCallActiveRef = useRef(voiceCallActive);
  const voiceMutedRef = useRef(voiceMuted);
  const voicePrefsRef = useRef(voicePrefs);
  const liveVoiceTurnsRef = useRef<VoiceCallTurn[]>(liveVoiceTurns);
  const voiceLoopIdRef = useRef(0);
  const voiceEndingRef = useRef(false);
  const voiceTransitionTimerRef = useRef<number | null>(null);
  voiceCallActiveRef.current = voiceCallActive;
  voiceMutedRef.current = voiceMuted;
  voicePrefsRef.current = voicePrefs;
  liveVoiceTurnsRef.current = liveVoiceTurns;

  useEffect(() => {
    setVoicePrefs(
      loadBotVoicePrefs(bot.id, { voiceLocale: bot.voiceLocale, voiceRate: bot.voiceRate }),
    );
    setVoiceHistory(loadBotVoiceHistory(bot.id));
    setLiveVoiceTurns([]);
    setInspectCallRecord(null);
  }, [bot.id, bot.voiceLocale, bot.voiceRate]);

  useEffect(() => {
    if (!voiceCallActive || !voiceCallStartedAt) {
      setVoiceCallElapsedSecs(0);
      return;
    }
    const update = () => {
      setVoiceCallElapsedSecs(Math.max(0, Math.floor((Date.now() - voiceCallStartedAt) / 1000)));
    };
    update();
    const id = window.setInterval(update, 1000);
    return () => window.clearInterval(id);
  }, [voiceCallActive, voiceCallStartedAt]);

  // Publish live voice amplitude/phase so Bots Home green badges animate in real time
  // without re-rendering unrelated rows.
  useEffect(() => {
    if (voiceCallActive) {
      publishLiveVoiceTelemetry({
        botId: bot.id,
        phase: voicePhase,
        micLevel,
        muted: voiceMuted,
      });
    } else {
      clearLiveVoiceTelemetry(bot.id);
    }
  }, [bot.id, voiceCallActive, voicePhase, micLevel, voiceMuted]);

  // If the user starts a voice call on another Bot (so parent clears our `activeVoiceCallStartedAt`),
  // close this Bot's local call state and save its history WITHOUT stopping the new Bot's mic/TTS.
  useEffect(() => {
    if (
      activeVoiceCallStartedAt === null &&
      voiceCallActiveRef.current &&
      !voiceEndingRef.current
    ) {
      voiceLoopIdRef.current += 1;
      if (voiceTransitionTimerRef.current !== null) {
        window.clearTimeout(voiceTransitionTimerRef.current);
        voiceTransitionTimerRef.current = null;
      }
      const endedAt = Date.now();
      const startedAt = voiceCallStartedAt ?? endedAt;
      const durationSecs = Math.max(1, Math.floor((endedAt - startedAt) / 1000));
      const turnsSnapshot = [...liveVoiceTurnsRef.current];
      const record: VoiceCallRecord = {
        id: `call_${endedAt}_${Math.random().toString(36).slice(2, 6)}`,
        botId: bot.id,
        label: deriveVoiceCallLabel(turnsSnapshot),
        durationSecs,
        startedAtMs: startedAt,
        endedAtMs: endedAt,
        turns: turnsSnapshot,
        rating: null,
      };
      setVoiceHistory((prev) => {
        const next = [...prev, record];
        saveBotVoiceHistory(bot.id, next);
        return next;
      });
      voiceCallActiveRef.current = false;
      setVoiceCallActive(false);
      setVoiceCallStartedAt(null);
      setVoiceFullScreenMode(null);
      setVoicePhase("idle");
      setMicLevel(0);
      setPartialTranscript("");
      clearLiveVoiceTelemetry(bot.id);
      setBotEmotion(bot.id, "idle", { activeVoice: false });
    }
  }, [activeVoiceCallStartedAt, bot.id, voiceCallStartedAt]);

  useEffect(() => {
    return () => {
      // Only stop the shared STT listener if THIS mounted chat actually owns it (so backing out
      // of Bot B never kills Bot A's live background voice call).
      voiceLoopIdRef.current += 1;
      if (voiceTransitionTimerRef.current !== null) {
        window.clearTimeout(voiceTransitionTimerRef.current);
        voiceTransitionTimerRef.current = null;
      }
      if (voiceCallActiveRef.current || listeningVoiceRef.current) {
        stopBotListening();
      }
      if (voiceCallActiveRef.current) {
        clearLiveVoiceTelemetry(bot.id);
      }
    };
  }, [bot.id]);

  // In-chat Bottom Search ("Search in chat" — Image 4)
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [searchMatchCursor, setSearchMatchCursor] = useState(-1);

  // Clean Profile Overview (Image 2), Dedicated Library (Image 5), Delete Confirm
  const [profileOverviewOpen, setProfileOverviewOpen] = useState(false);
  const [libraryOpen, setLibraryOpen] = useState(false);
  const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
  const [deletingBot, setDeletingBot] = useState(false);

  // Rename Modal ("Rename")
  const [renameOpen, setRenameOpen] = useState(false);
  const [renameDraft, setRenameDraft] = useState(bot.name);

  // Interactive Share-as-Template Workflow (Images 6–13)
  const [shareConfirmOpen, setShareConfirmOpen] = useState(false);
  const [creatingTemplateDraft, setCreatingTemplateDraft] = useState(false);
  const [publishConfirmTplId, setPublishConfirmTplId] = useState<string | null>(null);
  const [publishingTemplate, setPublishingTemplate] = useState(false);
  const [inspectTemplateId, setInspectTemplateId] = useState<string | null>(null);
  const [shareData, setShareData] = useState<TemplateExportResponse | null>(null);
  const [copiedShare, setCopiedShare] = useState(false);

  const sharedTemplatesById = useMemo(() => {
    const map = new Map<string, BotSharedTemplate>();
    for (const tpl of detail.sharedTemplates ?? []) {
      map.set(tpl.id, tpl);
    }
    return map;
  }, [detail.sharedTemplates]);

  const inspectTemplate = inspectTemplateId
    ? sharedTemplatesById.get(inspectTemplateId) ?? null
    : null;
  const publishConfirmTemplate = publishConfirmTplId
    ? sharedTemplatesById.get(publishConfirmTplId) ?? null
    : null;

  const searchMatchedMsgIds = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!searchOpen || !q) return [] as string[];
    return messages
      .filter((m) => stripAllInteractiveBlocks(m.content).toLowerCase().includes(q))
      .map((m) => m.id);
  }, [messages, searchOpen, searchQuery]);

  const activeSearchMatchMsgId =
    searchMatchCursor >= 0 && searchMatchCursor < searchMatchedMsgIds.length
      ? searchMatchedMsgIds[searchMatchCursor] ?? null
      : null;

  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [historyCursor, setHistoryCursor] = useState<number>(-1);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (initialDraft && initialDraft.trim()) {
      setInput(initialDraft);
      onInitialDraftConsumed?.();
    }
  }, [initialDraft, onInitialDraftConsumed]);

  const appearance = useBotAppearancePrefs();
  const [slashActiveIdx, setSlashActiveIdx] = useState(0);
  const [localHelpBanner, setLocalHelpBanner] = useState<string | null>(null);

  const allSlashCommands = useMemo(
    () => buildBotSlashCommands(detail.skills ?? []),
    [detail.skills],
  );

  const activeSlashQuery = useMemo(() => {
    const trimmed = input.trimStart();
    if (!trimmed.startsWith("/")) return null;
    if (/\s/.test(trimmed)) return null;
    return trimmed.slice(1);
  }, [input]);

  const filteredSlashCommands = useMemo(() => {
    if (activeSlashQuery === null) return [];
    return filterSlashCommands(allSlashCommands, activeSlashQuery);
  }, [allSlashCommands, activeSlashQuery]);

  const showSlashMenu = activeSlashQuery !== null && filteredSlashCommands.length > 0;

  const activeAtQuery = useMemo(() => {
    const lastTok = input.split(/\s+/).pop() ?? "";
    if (!lastTok.startsWith("@")) return null;
    return lastTok.slice(1).toLowerCase();
  }, [input]);

  const mentionSuggestions = useMemo(() => {
    if (activeAtQuery === null) return [];
    const items: Array<{ handle: string; label: string }> = [];
    for (const sk of detail.skills ?? []) {
      items.push({ handle: `@${sk.slug}`, label: `Skill · ${sk.name}` });
    }
    for (const cid of bot.connectorIds.slice(0, 8)) {
      const short = cid.split(".").pop() ?? cid;
      items.push({ handle: `@${short}`, label: `Connector · ${cid}` });
    }
    if (!activeAtQuery) return items;
    return items.filter(
      (it) =>
        it.handle.toLowerCase().includes(activeAtQuery) ||
        it.label.toLowerCase().includes(activeAtQuery),
    );
  }, [bot.connectorIds, detail.skills, activeAtQuery]);

  const resolvedVoiceAccent = useMemo(
    () => resolveSafeBlueOrBotAccent(appearance.accentMode, bot.avatarColor),
    [appearance.accentMode, bot.avatarColor],
  );

  const showToast = useCallback(
    (msg: string) => {
      if (isBackgroundVoiceHost) return;
      setToastMsg(msg);
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
      toastTimerRef.current = window.setTimeout(() => {
        setToastMsg(null);
        toastTimerRef.current = null;
      }, 2000);
    },
    [isBackgroundVoiceHost],
  );

  const clearLongPress = useCallback(() => {
    if (longPressTimerRef.current !== null) {
      window.clearTimeout(longPressTimerRef.current);
      longPressTimerRef.current = null;
    }
    longPressOriginRef.current = null;
  }, []);

  const makeLongPressProps = useCallback(
    (target: MessageContextTarget) => ({
      onPointerDown: (e: React.PointerEvent) => {
        if (e.button !== 0 && e.pointerType === "mouse") return;
        e.stopPropagation();
        clearLongPress();
        longPressFiredRef.current = false;
        longPressOriginRef.current = { x: e.clientX, y: e.clientY };
        longPressTimerRef.current = window.setTimeout(() => {
          longPressFiredRef.current = true;
          try {
            navigator.vibrate?.(12);
          } catch {
            // ignore unsupported haptics
          }
          setContextMenuTarget(target);
        }, 420);
      },
      onPointerMove: (e: React.PointerEvent) => {
        const orig = longPressOriginRef.current;
        if (!orig) return;
        if (Math.hypot(e.clientX - orig.x, e.clientY - orig.y) > 10) {
          clearLongPress();
        }
      },
      onPointerUp: () => clearLongPress(),
      onPointerCancel: () => clearLongPress(),
      onContextMenu: (e: React.MouseEvent) => {
        e.preventDefault();
        e.stopPropagation();
        clearLongPress();
        setContextMenuTarget(target);
      },
    }),
    [clearLongPress],
  );

  // Bidirectional emotion-aware single-emoji replacement handler:
  // - Each message holds at most 1 active user reaction.
  // - Replacing 👍 with 🎉 briefly displays BOTH pills (~220ms) while 👍 collapses via `.bot-rx-exit`
  //   and 🎉 pops in via `.bot-rx-pop`, leaving ONLY 🎉!
  // - Re-tapping the same emoji collapses it out via `.bot-rx-exit` (200ms).
  // - Maps every emoji to an authentic Bot-Bieu-cam expression and triggers proactive check-in on ❓/🤔/👎.
  const handleReactToMessage = useCallback(
    async (msg: BotMessage, emoji: string, triggerBotFollowup = true) => {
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

      if (!alreadyHas) {
        setBotEmotion(bot.id, mapEmojiToBotEmotion(cleanEmoji), { activeVoice: false });
      }

      const isInquisitive = ["❓", "❔", "⁉", "?", "🤔", "🤨", "😕", "😵", "😵‍💫", "👎", "😡", "😤", "😢", "😟"].includes(
        normalizeReactionEmoji(cleanEmoji),
      );
      const willTriggerFollowup =
        triggerBotFollowup &&
        !alreadyHas &&
        isInquisitive &&
        (msg.role === "assistant" || msg.role === "schedule") &&
        !bot.paused &&
        !sendingRef.current;

      if (willTriggerFollowup) {
        setAwaitingReactionCheckin(true);
        setSending(true);
        sendingRef.current = true;
        setBotEmotion(bot.id, mapEmojiToBotEmotion(cleanEmoji), { statusLabel: "Checking in" });
      }
      try {
        const res = await botsApi.reactToMessage({
          botId: bot.id,
          messageId: msg.id,
          emoji: cleanEmoji,
          triggerBotFollowup: willTriggerFollowup,
        });
        setOptimisticReactions((prev) => {
          if (!(msg.id in prev)) return prev;
          const copy = { ...prev };
          delete copy[msg.id];
          return copy;
        });
        onDetailChange(res);
        if (!alreadyHas) {
          const mapped = mapEmojiToBotEmotion(cleanEmoji);
          const hint = res.reactionResult?.emotionHint as BotExpressionState | undefined;
          setBotEmotion(bot.id, mapped || hint || "happy", { activeVoice: false });
        }
        if (res.reactionResult?.triggeredFollowup) {
          requestAnimationFrame(() => scrollToBottom(true));
        }
      } catch (err) {
        setOptimisticReactions((prev) => {
          const copy = { ...prev };
          delete copy[msg.id];
          return copy;
        });
        setErrorBanner(err instanceof Error ? err.message : String(err));
      } finally {
        if (willTriggerFollowup) {
          setAwaitingReactionCheckin(false);
          setSending(false);
          sendingRef.current = false;
        }
      }
    },
    [bot.id, bot.paused, onDetailChange, optimisticReactions],
  );

  const handleCopyMessageText = useCallback(
    async (text: string, msgId?: string) => {
      const ok = await copyTextReliably(text);
      if (msgId) {
        setCopiedMsgId(msgId);
        window.setTimeout(() => setCopiedMsgId((cur) => (cur === msgId ? null : cur)), 1500);
      }
      showToast(ok ? "Copied to clipboard" : "Unable to copy");
    },
    [showToast],
  );

  const handleReplyToTarget = useCallback((target: MessageContextTarget) => {
    let snippet = target.cleanText || target.message.content;
    if (target.kind === "image" && target.attachment) {
      snippet = `[Image: ${target.attachment.name}]`;
    } else if (target.kind === "file" && target.attachment) {
      snippet = `[File: ${target.attachment.name}]`;
    }
    setReplyTo({
      id: target.message.id,
      snippet: snippet.replace(/\s+/g, " ").trim().slice(0, 120),
    });
    window.setTimeout(() => composerInputRef.current?.focus(), 60);
  }, []);

  const handleCopyOrSaveImage = useCallback(
    async (att: BotMessageAttachment, mode: "copy" | "save") => {
      if (!att.dataUrl) {
        showToast("Image data unavailable");
        return;
      }
      if (mode === "save") {
        const a = document.createElement("a");
        a.href = att.dataUrl;
        a.download = att.name || "image.png";
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
        showToast("Saved image");
        return;
      }
      try {
        if (navigator.clipboard && "write" in navigator.clipboard && typeof ClipboardItem !== "undefined") {
          const resp = await fetch(att.dataUrl);
          const blob = await resp.blob();
          await navigator.clipboard.write([new ClipboardItem({ [blob.type || "image/png"]: blob })]);
          showToast("Image copied");
          return;
        }
      } catch {
        // fallback below
      }
      await copyTextReliably(att.dataUrl);
      showToast("Image link copied");
    },
    [showToast],
  );

  const handleShareAttachment = useCallback(
    async (att: BotMessageAttachment) => {
      try {
        let blob: Blob | null = null;
        if (att.workspacePath) {
          const res = await botsApi.readWorkspaceFile(bot.id, att.workspacePath);
          if (res.textContent !== null && res.textContent !== undefined) {
            blob = new Blob([res.textContent], { type: res.mimeType || "text/plain" });
          } else if (res.dataBase64) {
            const bin = atob(res.dataBase64);
            const arr = new Uint8Array(bin.length);
            for (let i = 0; i < bin.length; i += 1) arr[i] = bin.charCodeAt(i);
            blob = new Blob([arr], { type: res.mimeType || "application/octet-stream" });
          }
        } else if (att.textPreview) {
          blob = new Blob([att.textPreview], { type: att.mimeType || "text/plain" });
        }
        if (blob) {
          const shareFile = new File([blob], att.name, { type: blob.type });
          if (navigator.share && navigator.canShare?.({ files: [shareFile] })) {
            await navigator.share({ files: [shareFile], title: att.name });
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
        // ignore user-cancelled share
      }
      showToast("Unable to share file");
    },
    [bot.id, showToast],
  );

  const displayMessages = useMemo(
    () => (pendingUserMsg ? [...messages, pendingUserMsg] : messages),
    [messages, pendingUserMsg],
  );

  // Clear optimistic user bubble & queue when switching to another Bot
  useEffect(() => {
    setPendingUserMsg(null);
    setLiveStatus(null);
    setQueuedTasks([]);
    queuedTasksRef.current = [];
    setOptimisticReactions({});
    setExitingReactions({});
    setActivityExiting(false);
  }, [bot.id]);

  // Smooth 140ms `.bot-activity-exiting` collapse when sending finishes (GrokBot Chat Effect #5)
  useEffect(() => {
    if (prevSendingRef.current && !sending) {
      setActivityExiting(true);
      const t = window.setTimeout(() => setActivityExiting(false), 155);
      prevSendingRef.current = false;
      return () => window.clearTimeout(t);
    }
    prevSendingRef.current = sending;
    return undefined;
  }, [sending]);

  // Poll real Rust model/tool telemetry while Bot is actively replying (zero fake timers!)
  useEffect(() => {
    if (!sending) {
      setLiveStatus(null);
      return;
    }
    let cancelled = false;
    const poll = async () => {
      try {
        const st = await botsApi.getLiveStatus(bot.id);
        if (!cancelled) {
          setLiveStatus(st);
        }
      } catch {
        // ignore transient poll errors
      }
    };
    void poll();
    const id = window.setInterval(() => {
      void poll();
    }, 360);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [sending, bot.id]);

  const openAttachmentInViewer = useCallback((att: BotMessageAttachment) => {
    setViewerFile({
      name: att.name,
      mimeType: att.mimeType,
      sizeBytes: att.sizeBytes,
      workspacePath: att.workspacePath,
      storageBotId: att.storageBotId,
      absolutePath: att.absolutePath,
      dataUrl: att.dataUrl,
      textContent: att.textPreview,
    });
  }, []);

  const userPrompts = displayMessages
    .filter((m) => m.role === "user")
    .map((m) => m.content)
    .slice(-20);
  const pendingOrRecentCards = (detail.changeCards ?? []).filter(
    (c) => c.status === "pending" || c.status === "approved",
  );
  const pendingOffers = (detail.heldOffers ?? []).filter((o) => o.status === "pending");
  const pendingCardsCount = pendingOrRecentCards.filter((c) => c.status === "pending").length;
  const openPageCommentsCount = (detail.pageComments ?? []).filter(
    (c) => c.status === "open",
  ).length;
  const useThemedBubble = bot.bubbleThemeColor !== false && Boolean(bot.avatarColor);
  const themedBubbleLight = useThemedBubble ? isLightHexColor(bot.avatarColor) : false;

  // Synchronize Bot expressions & animations identically across Sidebar, Chat Header,
  // Voice Call Pill, Full-Screen Voice, Lightbox Dock & Activity Line!
  useEffect(() => {
    if (voiceCallActive) {
      if (voicePhase === "connecting") {
        setBotEmotion(bot.id, "connecting", { activeVoice: true, statusLabel: "Connecting voice" });
      } else if (voicePhase === "ending") {
        setBotEmotion(bot.id, "ending", { activeVoice: true, statusLabel: "Ending call" });
      } else if (voicePhase === "speaking") {
        setBotEmotion(bot.id, "speaking", { activeVoice: true, statusLabel: "Speaking" });
      } else if (voicePhase === "thinking") {
        setBotEmotion(bot.id, "thinking", {
          activeVoice: true,
          statusLabel: pickBotStatusPhrase("thinking"),
        });
      } else if (voicePhase === "listening") {
        setBotEmotion(bot.id, "listening", { activeVoice: true, statusLabel: "Listening" });
      } else {
        setBotEmotion(bot.id, "idle", { activeVoice: true });
      }
      return;
    }

    if (sending) {
      // BotActivityStatusLine syncs the exact real live model/tool phase from Rust telemetry.
      return;
    }
    if (pendingOffers.length > 0 || pendingCardsCount > 0) {
      setBotEmotion(bot.id, "waiting", {
        activeVoice: false,
        statusLabel: "Needs your input",
      });
      return;
    }
    if (bot.paused) {
      setBotEmotion(bot.id, "paused", { activeVoice: false });
      return;
    }
    if (errorBanner) {
      setBotEmotion(bot.id, "alerting", { activeVoice: false });
    }
  }, [
    bot.id,
    bot.paused,
    voiceCallActive,
    voicePhase,
    sending,
    pendingOffers.length,
    pendingCardsCount,
    errorBanner,
  ]);

  const scrollToBottom = (smooth = true) => {
    const el = listRef.current;
    if (!el) return;
    el.scrollTo({
      top: el.scrollHeight,
      behavior: smooth ? "smooth" : "auto",
    });
  };

  const threadRepliesByParent = useMemo(() => {
    const map = new Map<string, typeof messages>();
    for (const msg of messages) {
      if (msg.parentMsgId) {
        const list = map.get(msg.parentMsgId) ?? [];
        list.push(msg);
        map.set(msg.parentMsgId, list);
      }
    }
    return map;
  }, [messages]);

  const activeThreadParent = useMemo(
    () => (activeThreadMsgId ? messages.find((m) => m.id === activeThreadMsgId) ?? null : null),
    [activeThreadMsgId, messages],
  );
  const activeThreadReplies = activeThreadMsgId
    ? threadRepliesByParent.get(activeThreadMsgId) ?? []
    : [];

  const handleCloseThread = () => {
    setThreadClosing(true);
    window.setTimeout(() => {
      setActiveThreadMsgId(null);
      setThreadClosing(false);
      setThreadDraft("");
    }, 200);
  };

  const handleSendThreadReply = async () => {
    if (!activeThreadParent || !threadDraft.trim() || threadSending) return;
    const replyText = threadDraft.trim();
    setThreadSending(true);
    setThreadDraft("");
    try {
      const next = await botsApi.sendMessageRich({
        botId: bot.id,
        text: replyText,
        parentMsgId: activeThreadParent.id,
        quoteText: stripAllInteractiveBlocks(activeThreadParent.content).slice(0, 80),
      });
      onDetailChange(next);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setThreadSending(false);
    }
  };

  useEffect(() => {
    scrollToBottom(false);
    setUnreadBelowCount(0);
    setFirstUnreadMsgId(null);
    setFreshRevealMsgId(null);
    setActiveThreadMsgId(null);
    prevMsgCountRef.current = messages.length;
  }, [bot.id]);

  useEffect(() => {
    const el = listRef.current;
    const isScrolledUp = el ? el.scrollHeight - el.scrollTop - el.clientHeight > 120 : false;
    if (messages.length > prevMsgCountRef.current) {
      const added = messages.slice(prevMsgCountRef.current);
      const addedIncoming = added.filter((m) => m.role !== "user");
      if (isScrolledUp && addedIncoming.length > 0) {
        setUnreadBelowCount((c) => c + addedIncoming.length);
        setFirstUnreadMsgId((cur) => cur ?? addedIncoming[0]?.id ?? null);
      } else if (!isScrolledUp || added.some((m) => m.role === "user")) {
        scrollToBottom(true);
      }
    } else if (sending && !isScrolledUp) {
      scrollToBottom(true);
    }
    prevMsgCountRef.current = messages.length;
  }, [messages, sending]);

  useEffect(() => {
    if (pendingUserMsg) {
      requestAnimationFrame(() => scrollToBottom(true));
    }
  }, [pendingUserMsg]);

  useEffect(() => {
    if (!searchOpen || searchMatchedMsgIds.length === 0) {
      setSearchMatchCursor(-1);
      return;
    }
    setSearchMatchCursor(searchMatchedMsgIds.length - 1);
  }, [searchOpen, searchQuery, searchMatchedMsgIds.length]);

  useEffect(() => {
    if (!activeSearchMatchMsgId || !listRef.current) return;
    const node = listRef.current.querySelector<HTMLElement>(
      `[data-bot-msg-id="${activeSearchMatchMsgId}"]`,
    );
    node?.scrollIntoView({ behavior: "smooth", block: "center" });
  }, [activeSearchMatchMsgId]);

  const handleStepSearchMatch = (delta: -1 | 1) => {
    if (searchMatchedMsgIds.length === 0) return;
    setSearchMatchCursor((cur) => {
      const len = searchMatchedMsgIds.length;
      const base = cur < 0 ? len - 1 : cur;
      return (base + delta + len) % len;
    });
  };

  const handleScroll = () => {
    const el = listRef.current;
    if (!el) return;
    const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    const away = distFromBottom > 120;
    setShowScrollBottom(away);
    if (!away && unreadBelowCount > 0) {
      setUnreadBelowCount(0);
      setFirstUnreadMsgId(null);
      void botsApi.markRead(bot.id).catch(() => {});
    }
  };

  const handleJumpToUnread = () => {
    const targetId = firstUnreadMsgId;
    setUnreadBelowCount(0);
    setFirstUnreadMsgId(null);
    void botsApi.markRead(bot.id).catch(() => {});
    if (targetId && listRef.current) {
      const node = listRef.current.querySelector<HTMLElement>(`[data-bot-msg-id="${targetId}"]`);
      if (node) {
        node.scrollIntoView({ behavior: "smooth", block: "center" });
        return;
      }
    }
    scrollToBottom(true);
  };

  const handleUpdateVoicePrefs = (next: BotVoicePrefs) => {
    setVoicePrefs(next);
    voicePrefsRef.current = next;
    saveBotVoicePrefs(bot.id, next);
    void botsApi
      .updateSurpassSettings({
        botId: bot.id,
        voiceLocale: next.language,
        voiceRate: next.speed,
      })
      .then((updated) => onDetailChange(updated))
      .catch(() => {});
  };

  const handlePreviewVoice = (next: BotVoicePrefs) => {
    const persona = findVoicePersona(next.voiceId);
    void speakBotText(persona.sampleLine, next, {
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

  const appendVoiceTurn = (role: "user" | "assistant", text: string) => {
    const clean = text.trim();
    if (!clean) return;
    const entry: VoiceCallTurn = {
      id: `vt_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      role,
      text: clean,
      timestampMs: Date.now(),
    };
    setLiveVoiceTurns((prev) => {
      const next = [...prev, entry];
      liveVoiceTurnsRef.current = next;
      return next;
    });
  };

  const speakLatestAssistantReply = async (nextDetail: BotDetailResponse) => {
    const latestAssistant = [...nextDetail.messages]
      .reverse()
      .find((m) => m.role === "assistant" && m.content.trim().length > 0);
    if (!latestAssistant) return;
    appendVoiceTurn("assistant", latestAssistant.content);
    setVoicePhase("speaking");
    setVoiceStatusHint(null);
    await speakBotText(latestAssistant.content, voicePrefsRef.current, {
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

      if (!voiceCallActiveRef.current || voiceLoopIdRef.current !== loopId) {
        return;
      }

      setMicLevel(0);
      setPartialTranscript("");

      if (res.transcript) {
        consecutiveSilent = 0;
        const spoken = res.transcript.trim();
        appendVoiceTurn("user", spoken);

        if (sendingRef.current) {
          // Bot is already executing a task: speak live progress if asked, otherwise queue spoken command!
          const askingProgress =
            /(tiến độ|tới đâu|đến đâu|xong chưa|đang làm gì|status|progress|how.*going|are you done|update me)/i.test(
              spoken,
            ) && spoken.length <= 120;
          if (askingProgress) {
            const qCount = queuedTasksRef.current.length;
            const stepLabel = liveStatus?.label || "working on your current task";
            const progressReply =
              qCount > 0
                ? `I'm currently ${stepLabel.toLowerCase()}, with ${qCount} follow-up ${qCount === 1 ? "task" : "tasks"} queued right behind it.`
                : `I'm currently ${stepLabel.toLowerCase()}. I'll share the result as soon as it wraps up.`;
            appendVoiceTurn("assistant", progressReply);
            setVoicePhase("speaking");
            await speakBotText(progressReply, voicePrefsRef.current);
            continue;
          }
          void handleSend(spoken);
          const ack = "Got it — queued right after the current task.";
          appendVoiceTurn("assistant", ack);
          setVoicePhase("speaking");
          await speakBotText(ack, voicePrefsRef.current);
          continue;
        }

        setVoicePhase("thinking");
        setVoiceStatusHint(null);
        // Route through handleSend so optimistic bubble, live polling, clientActions,
        // TTS speaking, and FIFO queue draining stay 100% unified!
        await handleSend(spoken);
        return;
      }

      // Graceful pause if device lacks speech recognizer or user stayed silent
      if (res.error === "stt_unavailable" || res.error === "permission_denied") {
        setVoicePhase("idle");
        setVoiceStatusHint(
          res.error === "permission_denied"
            ? "Microphone permission denied — type below and Bot will speak back"
            : "Tap Mic to retry or type below — Bot speaks replies aloud",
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
    if (bot.paused) return;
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
    const now = voiceCallStartedAt ?? Date.now();
    setVoiceCallActive(true);
    setVoiceCallStartedAt(now);
    setVoiceMuted(false);
    setVoicePhase("connecting");
    setLiveVoiceTurns([]);
    liveVoiceTurnsRef.current = [];
    voiceCallActiveRef.current = true;
    voiceMutedRef.current = false;
    setVoiceStatusHint(null);
    setBotEmotion(bot.id, "connecting", { activeVoice: true, statusLabel: "Connecting voice" });
    onVoiceCallStateChange?.(bot.id, now);
    playVoiceStartCue();
    const loopId = voiceLoopIdRef.current + 1;
    voiceLoopIdRef.current = loopId;
    // Play the smooth bot-colored loading sweep bar + native harmonic start chime (~520ms) before opening STT listener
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
    const endedAt = Date.now();
    const startedAt = voiceCallStartedAt ?? endedAt;
    const durationSecs = Math.max(1, Math.floor((endedAt - startedAt) / 1000));
    const turnsSnapshot = [...liveVoiceTurnsRef.current];
    stopBotListening();
    stopBotSpeech();
    setMicLevel(0);
    setPartialTranscript("");
    setVoiceStatusHint(null);
    // Show the smooth bot-colored end-call sweep bar + native end chime after mic-stop mute window (450ms) clears!
    setVoicePhase("ending");
    setBotEmotion(bot.id, "ending", { activeVoice: true, statusLabel: "Ending call" });
    window.setTimeout(() => {
      playVoiceEndCue();
    }, 480);

    const record: VoiceCallRecord = {
      id: `call_${endedAt}_${Math.random().toString(36).slice(2, 6)}`,
      botId: bot.id,
      label: deriveVoiceCallLabel(turnsSnapshot),
      durationSecs,
      startedAtMs: startedAt,
      endedAtMs: endedAt,
      turns: turnsSnapshot,
      rating: null,
    };
    setVoiceHistory((prev) => {
      const next = [...prev, record];
      saveBotVoiceHistory(bot.id, next);
      return next;
    });

    voiceTransitionTimerRef.current = window.setTimeout(() => {
      voiceTransitionTimerRef.current = null;
      voiceEndingRef.current = false;
      setVoiceCallActive(false);
      setVoiceCallStartedAt(null);
      setVoiceFullScreenMode(null);
      setVoicePhase("idle");
      voiceCallActiveRef.current = false;
      onVoiceCallStateChange?.(bot.id, null);
      // Celebrate call completion with synced happy ^^ eyes across Header Pill & Sidebar!
      setBotEmotion(bot.id, "finished", { activeVoice: false, statusLabel: "Call finished" });
    }, 1060);
  };

  const handleRateVoiceRecord = (recordId: string, rating: "up" | "down") => {
    let nextRating: "up" | "down" | null = rating;
    let ratedDurSecs = 0;
    setVoiceHistory((prev) => {
      const next = prev.map((r) => {
        if (r.id !== recordId) return r;
        nextRating = r.rating === rating ? null : rating;
        ratedDurSecs = r.durationSecs;
        return { ...r, rating: nextRating };
      });
      saveBotVoiceHistory(bot.id, next);
      return next;
    });
    setInspectCallRecord((cur) =>
      cur && cur.id === recordId
        ? { ...cur, rating: cur.rating === rating ? null : rating }
        : cur,
    );
    try {
      navigator.vibrate?.(10);
    } catch {
      // ignore unsupported haptics
    }
    const dur = ratedDurSecs > 0 ? formatCallDurationPadded(ratedDurSecs) : "";
    if (nextRating === "up") {
      setBotEmotion(bot.id, "happy", { activeVoice: false });
      showToast("Voice chat feedback sent to Bot");
      // Persist real preference to Bot's Rust memory so future turns know what worked well
      void botsApi
        .saveMemory({
          botId: bot.id,
          topic: "Voice Feedback",
          content: `Owner liked the ${dur || "recent"} voice chat (👍) — keep this conversational style and pacing.`,
          pinned: false,
        })
        .catch(() => {});
    } else if (nextRating === "down") {
      setBotEmotion(bot.id, "sad", { activeVoice: false });
      showToast("Dislike saved — Bot will adjust voice replies");
      void botsApi
        .saveMemory({
          botId: bot.id,
          topic: "Voice Feedback",
          content: `Owner disliked the ${dur || "recent"} voice chat (👎) — be more concise, clearer, and double-check answers in future voice replies.`,
          pinned: false,
        })
        .catch(() => {});
    } else {
      showToast("Rating cleared");
    }
  };

  const handleToggleVoiceMute = () => {
    if (!voiceCallActive) return;
    if (voiceMuted) {
      setVoiceMuted(false);
      voiceMutedRef.current = false;
      const loopId = voiceLoopIdRef.current + 1;
      voiceLoopIdRef.current = loopId;
      void runVoiceListenLoop(loopId);
    } else if (voicePhase === "idle") {
      // Unmuted but paused after silence: tapping Mic immediately resumes listening!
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

  const executeTurn = async (task: QueuedBotTask) => {
    const { text, attachments: pendingAtts, replyTo: pendingReply } = task;
    setErrorBanner(null);
    setSendPressed(true);
    window.setTimeout(() => setSendPressed(false), 360);
    setSending(true);
    sendingRef.current = true;
    setBotEmotion(bot.id, "sending", {
      activeVoice: voiceCallActiveRef.current,
      statusLabel: "Sending",
    });
    window.setTimeout(() => {
      if (sendingRef.current) {
        setBotEmotion(bot.id, "thinking", {
          activeVoice: voiceCallActiveRef.current,
          statusLabel: "Thinking",
        });
      }
    }, 280);
    onSendStarted?.(bot.id);
    if (voiceCallActiveRef.current) {
      if (text) appendVoiceTurn("user", text);
      voiceLoopIdRef.current += 1;
      stopBotListening();
      stopBotSpeech();
      setVoicePhase("thinking");
    }

    // Render the user's own message bubble IMMEDIATELY upon execution!
    const optimisticContent =
      text ||
      (pendingAtts.length > 0
        ? `Attached: ${pendingAtts.map((a) => a.name).join(", ")}`
        : "");
    setPendingUserMsg({
      id: `optimistic_${Date.now()}`,
      botId: bot.id,
      role: "user",
      content: optimisticContent,
      modelUsed: "",
      toolChips: [],
      createdAtMs: task.createdAtMs,
      parentMsgId: pendingReply?.id ?? null,
      quoteText: pendingReply?.snippet,
      attachments: pendingAtts.length > 0 ? pendingAtts : undefined,
    });
    requestAnimationFrame(() => scrollToBottom(true));

    try {
      const next =
        pendingReply || pendingAtts.length > 0
          ? await botsApi.sendMessageRich({
              botId: bot.id,
              text: text || "Analyze the attached files/images for me.",
              parentMsgId: pendingReply?.id,
              quoteText: pendingReply?.snippet,
              attachments: pendingAtts,
            })
          : await botsApi.sendMessage(bot.id, text);
      if ((next as unknown as { interceptedOtpHandoff?: boolean })?.interceptedOtpHandoff) {
        setPendingUserMsg(null);
        showToast("Code intercepted locally — never sent to chat or AI");
        return;
      }
      const isReactionOnly = Boolean(next.reactionOnly && next.reactedEmoji);
      const latestAssistant = isReactionOnly
        ? undefined
        : [...(next.messages ?? [])].reverse().find((msg) => msg.role === "assistant");
      if (latestAssistant) {
        setFreshRevealMsgId(latestAssistant.id);
      }
      setPendingUserMsg(null);
      onDetailChange(next);
      // Dispatch any native super-automation client actions returned by the Bot turn
      // (e.g. open AndroidCode's built-in In-App Browser or Native Terminal!)
      if (Array.isArray(next.clientActions) && next.clientActions.length > 0) {
        executeBotClientActions(next.clientActions, (target) => setViewerFile(target));
      }
      if (voiceCallActiveRef.current) {
        if (!isReactionOnly) {
          await speakLatestAssistantReply(next);
        }
        if (voiceCallActiveRef.current && !voiceMutedRef.current) {
          const loopId = voiceLoopIdRef.current + 1;
          voiceLoopIdRef.current = loopId;
          void runVoiceListenLoop(loopId);
        }
      } else if (isReactionOnly && next.reactedEmoji) {
        setBotEmotion(bot.id, mapEmojiToBotEmotion(next.reactedEmoji), {
          activeVoice: false,
          statusLabel: `Reacted ${next.reactedEmoji}`,
        });
        emitBotTurnFinishedNotice({
          id: bot.id,
          botKey: bot.botKey,
          name: bot.name,
          avatarShape: bot.avatarShape,
          avatarColor: bot.avatarColor,
          avatarImageUrl: bot.avatarImageUrl,
          preview: `Reacted ${next.reactedEmoji}`,
          status: "finished",
        });
      } else {
        setBotEmotion(bot.id, "finished", { activeVoice: false, statusLabel: "Done" });
        emitBotTurnFinishedNotice({
          id: bot.id,
          botKey: bot.botKey,
          name: bot.name,
          avatarShape: bot.avatarShape,
          avatarColor: bot.avatarColor,
          avatarImageUrl: bot.avatarImageUrl,
          preview: latestAssistant?.content || "Finished running.",
          status:
            (next.heldOffers ?? []).some((o) => o.status === "pending")
              ? "needs_input"
              : "finished",
        });
      }
    } catch (e) {
      setPendingUserMsg(null);
      setErrorBanner(e instanceof Error ? e.message : String(e));
      setBotEmotion(bot.id, "failed", { activeVoice: false });
      if (voiceCallActiveRef.current) setVoicePhase("idle");
    } finally {
      setPendingUserMsg(null);
      setLiveStatus(null);
      // TRUE SEQUENTIAL FIFO QUEUE: automatically drain Task B after Task A finishes!
      const nextQueued = queuedTasksRef.current[0];
      if (nextQueued) {
        const remaining = queuedTasksRef.current.slice(1);
        queuedTasksRef.current = remaining;
        setQueuedTasks(remaining);
        void executeTurn(nextQueued);
      } else {
        sendingRef.current = false;
        setSending(false);
      }
    }
  };

  const tryHandleSlashCommand = async (rawText: string): Promise<string | null> => {
    const trimmed = rawText.trim();
    if (!trimmed.startsWith("/")) return rawText;
    const spaceIdx = trimmed.indexOf(" ");
    const cmdName = (spaceIdx === -1 ? trimmed.slice(1) : trimmed.slice(1, spaceIdx)).toLowerCase();
    const arg = spaceIdx === -1 ? "" : trimmed.slice(spaceIdx + 1).trim();

    if (cmdName === "help") {
      setLocalHelpBanner(
        allSlashCommands
          .slice(0, 15)
          .map((c) => `/${c.name} — ${c.description}`)
          .join("\n"),
      );
      showToast("Showing available slash commands");
      return null;
    }
    if (cmdName === "skills") {
      onOpenProfile("skills");
      return null;
    }
    if (cmdName === "connectors") {
      if (onOpenConnectors) {
        onOpenConnectors();
      } else {
        onOpenProfile("apps");
      }
      return null;
    }
    if (cmdName === "vault") {
      window.dispatchEvent(new Event("androidcode:open-vault"));
      return null;
    }
    if (cmdName === "schedule") {
      onOpenProfile("schedules");
      return null;
    }
    if (cmdName === "safety") {
      onOpenProfile("safety");
      return null;
    }
    if (cmdName === "model") {
      const trigger = document.querySelector<HTMLButtonElement>(
        '[data-testid="bots-composer-model-trigger"]',
      );
      if (trigger) {
        trigger.click();
      } else {
        onOpenProfile("soul");
      }
      return null;
    }
    if (cmdName === "clear" || cmdName === "new") {
      try {
        const next = await botsApi.freshStart(bot.id);
        onDetailChange(next);
        showToast("Started a fresh thread (memories preserved)");
      } catch (e) {
        setErrorBanner(e instanceof Error ? e.message : "Unable to start fresh thread");
      }
      return null;
    }
    if (cmdName === "export") {
      const md = [
        `# ${bot.name} — Conversation Export`,
        "",
        ...messages.map(
          (m) =>
            `### ${m.role === "user" ? "You" : bot.name} (${formatChatTimestampVi(m.createdAtMs)})\n\n${stripAllInteractiveBlocks(m.content)}\n`,
        ),
      ].join("\n");
      const ok = await copyTextReliably(md);
      try {
        const blob = new Blob([md], { type: "text/markdown;charset=utf-8" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = `${bot.botKey || "bot"}-transcript.md`;
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
        window.setTimeout(() => URL.revokeObjectURL(url), 1200);
      } catch {
        // clipboard copy already succeeded
      }
      showToast(ok ? "Exported & copied Markdown transcript" : "Exported Markdown transcript");
      return null;
    }
    if (cmdName === "goal") {
      if (!arg) {
        setInput("/goal ");
        composerInputRef.current?.focus();
        showToast("Type your goal after /goal");
        return null;
      }
      try {
        const next = await botsApi.upsertGoal({
          botId: bot.id,
          title: arg,
          metricLabel: "Progress",
          currentValue: "0",
          targetValue: "Done",
        });
        onDetailChange(next);
        showToast(`Goal pinned: ${arg.slice(0, 42)}`);
      } catch {
        // fall through to execute as a goal instruction
      }
      return `Work on this goal step by step until complete: ${arg}`;
    }
    if (cmdName === "compact") {
      return "Summarize our conversation so far into a concise structured brief (Decisions, Completed, Open Items) so we keep context compact.";
    }
    if (cmdName === "plan") {
      return arg
        ? `Plan carefully step-by-step before taking action: ${arg}`
        : "Create a clear step-by-step plan for our current work before executing.";
    }
    if (cmdName === "review") {
      return arg
        ? `Review and audit carefully for bugs, edge cases, and regressions: ${arg}`
        : "Review the latest workspace changes or output for bugs, security risks, and edge cases.";
    }
    if (cmdName === "browser") {
      return arg
        ? `Use AndroidCode built-in Browser to open and inspect: ${arg}`
        : "Open AndroidCode built-in Browser and report what is currently loaded.";
    }
    if (cmdName === "remember") {
      if (!arg) {
        setInput("/remember ");
        composerInputRef.current?.focus();
        showToast("Type a fact after /remember");
        return null;
      }
      return trimmed; // Handled natively by Rust `/remember Topic: Fact`
    }
    if (cmdName === "whatsnew") {
      return "/whatsnew"; // Handled natively by Rust
    }
    if (cmdName.startsWith("skill:")) {
      const slug = cmdName.slice(6);
      const matched = (detail.skills ?? []).find((s) => s.slug.toLowerCase() === slug);
      if (matched) {
        return arg
          ? `Apply skill "${matched.name}" (@${matched.slug}) to: ${arg}`
          : `Apply skill "${matched.name}" (@${matched.slug}) now.`;
      }
    }
    return rawText;
  };

  const handleSelectSlashCommand = (cmd: BotSlashCommandItem) => {
    setSlashActiveIdx(0);
    setShowMentions(false);
    setQuickOpen(false);
    if (cmd.takesArgs) {
      setInput(cmd.insertTemplate ?? `/${cmd.name} `);
      composerInputRef.current?.focus();
      return;
    }
    setInput("");
    void handleSend(`/${cmd.name}`);
  };

  const handleSend = async (customText?: string, extraAttachments?: BotMessageAttachment[]) => {
    const rawText = (customText ?? input).trim();
    const effectiveAtts = extraAttachments ?? attachments;
    if (!rawText && effectiveAtts.length === 0) return;

    // V21.3 H2 (RT-31b): Intercept a standalone 4–8 digit OTP typed into the chat box while
    // an OTP handoff is pending — BEFORE creating any optimistic bubble or sending to daemon/LLM!
    if (
      !customText &&
      effectiveAtts.length === 0 &&
      /^[\d\s-]+$/.test(rawText) &&
      /^\d{4,8}$/.test(rawText.replace(/[\s-]/g, ""))
    ) {
      try {
        const resp = await botsApi.getPendingOtpHandoff(bot.id);
        const pendingOtpHandoff = resp?.pending ?? null;
        if (pendingOtpHandoff) {
          const digits = rawText.replace(/[\s-]/g, "");
          setInput("");
          const win = window as unknown as {
            AndroidCodeBridge?: {
              getCurrentPreviewDocument?: () => string;
              submitOtpHandoff?: (o: string, d: string, l: string, c: string) => string;
            };
          };
          let curOrigin = pendingOtpHandoff.targetOrigin;
          let curDocId = pendingOtpHandoff.documentId;
          const docRaw = win.AndroidCodeBridge?.getCurrentPreviewDocument?.();
          if (docRaw) {
            try {
              const parsedDoc = JSON.parse(docRaw) as { origin?: string; documentId?: string };
              if (parsedDoc.origin) curOrigin = parsedDoc.origin;
              if (parsedDoc.documentId) curDocId = parsedDoc.documentId;
            } catch {
              // keep expected fallback when preview not yet open
            }
          }
          if (
            curOrigin.toLowerCase() !== pendingOtpHandoff.targetOrigin.toLowerCase() ||
            (pendingOtpHandoff.documentId && curDocId && curDocId !== pendingOtpHandoff.documentId)
          ) {
            void botsApi.cancelOtpHandoff(bot.id, pendingOtpHandoff.requestId);
            showToast("Page origin changed — verification code discarded");
            return;
          }
          win.AndroidCodeBridge?.submitOtpHandoff?.(
            pendingOtpHandoff.targetOrigin,
            pendingOtpHandoff.documentId,
            pendingOtpHandoff.fieldLocator,
            digits,
          );
          await botsApi.submitOtpHandoff({
            botId: bot.id,
            requestId: pendingOtpHandoff.requestId,
            currentOrigin: curOrigin,
            currentDocumentId: curDocId,
            filled: true,
          });
          showToast("Verification code filled directly (never sent to chat or AI)");
          return;
        }
      } catch {
        // Fall through to Rust defense-in-depth interception if RPC fails
      }
    }

    const pendingReply = replyTo;
    const pendingAtts = effectiveAtts;
    if (!customText) setInput("");
    setHistoryCursor(-1);
    setQuickOpen(false);
    setShowMentions(false);
    setLocalHelpBanner(null);
    setReplyTo(null);
    if (!extraAttachments) setAttachments([]);

    let text = rawText;
    if (rawText.startsWith("/")) {
      const resolved = await tryHandleSlashCommand(rawText);
      if (resolved === null) return;
      text = resolved;
    }

    const task: QueuedBotTask = {
      id: `qtask_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      text,
      attachments: pendingAtts,
      replyTo: pendingReply,
      createdAtMs: Date.now(),
    };

    // Sequential A -> B queue by default! Only stop Task A when user explicitly says stop/cancel A!
    if (sendingRef.current) {
      if (isExplicitStopAndSwitchCommand(text)) {
        queuedTasksRef.current = [task, ...queuedTasksRef.current];
        setQueuedTasks([...queuedTasksRef.current]);
        showToast("Stopping current task and switching…");
        try {
          await botsApi.cancelActiveRun(bot.id);
        } catch {
          // executeTurn finally block will immediately start `task`
        }
        return;
      }
      const nextQueue = [...queuedTasksRef.current, task];
      queuedTasksRef.current = nextQueue;
      setQueuedTasks(nextQueue);
      showToast("Queued — runs right after current task");
      requestAnimationFrame(() => scrollToBottom(true));
      return;
    }

    await executeTurn(task);
  };

  const handleSendRef = useRef(handleSend);
  handleSendRef.current = handleSend;

  useEffect(() => {
    const onVaultFormResolved = (ev: Event) => {
      const detail = (ev as CustomEvent<VaultSecureFormResolution>).detail;
      if (!detail || detail.groupId) return;
      if (detail.botId && detail.botId !== bot.id) return;
      if (!detail.botNotificationText) return;
      void handleSendRef.current(detail.botNotificationText);
    };
    window.addEventListener("androidcode:vault-secure-form-resolved", onVaultFormResolved);
    return () =>
      window.removeEventListener("androidcode:vault-secure-form-resolved", onVaultFormResolved);
  }, [bot.id]);

  const handleRunQueuedNow = async (taskId: string) => {
    const idx = queuedTasksRef.current.findIndex((t) => t.id === taskId);
    if (idx < 0) return;
    const [picked] = queuedTasksRef.current.splice(idx, 1);
    if (!picked) return;
    queuedTasksRef.current = [picked, ...queuedTasksRef.current];
    setQueuedTasks([...queuedTasksRef.current]);
    showToast("Stopping current task — running selected task next");
    try {
      await botsApi.cancelActiveRun(bot.id);
    } catch {
      // ignore
    }
  };

  const handleRemoveQueuedTask = (taskId: string) => {
    const remaining = queuedTasksRef.current.filter((t) => t.id !== taskId);
    queuedTasksRef.current = remaining;
    setQueuedTasks(remaining);
  };

  const handleStopRun = async () => {
    // User explicitly hit Stop: clear pending queue too? Keep queued items so user can decide, or stop current run cleanly.
    try {
      await botsApi.cancelActiveRun(bot.id);
      if (queuedTasksRef.current.length === 0) {
        sendingRef.current = false;
        setSending(false);
      }
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : "Unable to stop active run");
    }
  };

  const handleVoiceDictation = async () => {
    if (bot.paused) return;
    if (otherActiveVoiceCall && !listeningVoice) {
      showToast(`Voice chat is active with ${otherActiveVoiceCall.bot.name}`);
      return;
    }
    if (listeningVoice) {
      stopBotListening();
      setListeningVoice(false);
      setBotEmotion(bot.id, sendingRef.current ? "working" : "idle", { activeVoice: false });
      return;
    }
    setListeningVoice(true);
    setBotEmotion(bot.id, "dictating", { activeVoice: false, statusLabel: "Dictating" });
    try {
      const res = await listenForSpeech(voicePrefs.language);
      if (res.transcript && res.transcript.trim()) {
        setInput((prev) =>
          prev.trim() ? `${prev.trim()} ${res.transcript!.trim()}` : res.transcript!.trim(),
        );
      }
    } finally {
      setListeningVoice(false);
      setBotEmotion(bot.id, sendingRef.current ? "working" : "idle", { activeVoice: false });
    }
  };

  const handleToggleSpeak = (msgId: string, content: string, overrideRate?: number) => {
    const cleanSpeakable = stripAllInteractiveBlocks(content) || content;
    if (speakingMsgId === msgId && overrideRate === undefined) {
      stopBotSpeech();
      setSpeakingMsgId(null);
      setBotEmotion(bot.id, "idle", { activeVoice: false });
      return;
    }
    const targetRate = overrideRate ?? memoRate;
    setSpeakingMsgId(msgId);
    setBotEmotion(bot.id, "speaking", { activeVoice: false, statusLabel: "Reading aloud" });
    void speakBotText(cleanSpeakable, { ...voicePrefs, speed: targetRate }, {
      onEnd: () => {
        setSpeakingMsgId((cur) => (cur === msgId ? null : cur));
        setBotEmotion(bot.id, "finished", { activeVoice: false });
      },
    });
  };

  const ingestSelectedFiles = useCallback(
    async (files: FileList | File[]) => {
      if (!files || files.length === 0) return;
      setBotEmotion(bot.id, "uploading", { activeVoice: false, statusLabel: "Attaching files" });
      try {
        const { attachments: added, skippedReasons } = await ingestFilesAsBotAttachments(
          bot.id,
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
      } finally {
        if (!sendingRef.current) {
          setBotEmotion(bot.id, "idle", { activeVoice: false });
        }
      }
    },
    [bot.id, showToast],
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
    setQuickOpen(false);
    const { files, text } = await readClipboardAttachmentsOrText();
    if (files.length > 0) {
      await ingestSelectedFiles(files);
      return;
    }
    if (text) {
      setInput((prev) => (prev ? `${prev} ${text}` : text));
      composerInputRef.current?.focus();
      showToast("Pasted text from clipboard");
      return;
    }
    showToast("Clipboard is empty — paste directly into the box");
  };

  const handleRenameSubmit = async () => {
    const trimmed = renameDraft.trim();
    if (!trimmed) return;
    try {
      const next = await botsApi.rename(bot.id, trimmed);
      onDetailChange(next);
      setRenameOpen(false);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  };

  const handleConfirmCreateTemplateDraft = async () => {
    setCreatingTemplateDraft(true);
    try {
      const res = await botsApi.createTemplateDraft(bot.id);
      onDetailChange(res.detail);
      setShareConfirmOpen(false);
      window.setTimeout(() => scrollToBottom(true), 80);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setCreatingTemplateDraft(false);
    }
  };

  const handleConfirmPublishTemplate = async () => {
    if (!publishConfirmTemplate) return;
    setPublishingTemplate(true);
    try {
      const res = await botsApi.publishTemplate(publishConfirmTemplate.id, true);
      if (res.detail) {
        onDetailChange(res.detail);
      } else {
        onDetailChange(await botsApi.get(bot.id));
      }
      if (res.template.shareLink) {
        void navigator.clipboard?.writeText(res.template.shareLink);
      }
      setPublishConfirmTplId(null);
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setPublishingTemplate(false);
    }
  };

  const handleUnpublishTemplate = async (tpl: BotSharedTemplate) => {
    try {
      const res = await botsApi.publishTemplate(tpl.id, false);
      if (res.detail) {
        onDetailChange(res.detail);
      } else {
        onDetailChange(await botsApi.get(bot.id));
      }
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  };

  const handleDeleteTemplate = async (tpl: BotSharedTemplate) => {
    try {
      const res = await botsApi.deleteSharedTemplate(tpl.id);
      if (res.detail) {
        onDetailChange(res.detail);
      } else {
        onDetailChange(await botsApi.get(bot.id));
      }
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    }
  };

  const handleCopyTemplateLink = (tpl: BotSharedTemplate) => {
    const link = tpl.shareLink || `androidcode://bot-template/${tpl.id}`;
    void navigator.clipboard?.writeText(link);
  };

  const handleConfirmDeleteBot = async () => {
    setDeletingBot(true);
    try {
      await botsApi.delete(bot.id);
      setDeleteConfirmOpen(false);
      if (onDeleted) {
        onDeleted();
      } else {
        onBack();
      }
    } catch (e) {
      setErrorBanner(e instanceof Error ? e.message : String(e));
    } finally {
      setDeletingBot(false);
    }
  };

  return (
    <div
      className="relative flex h-full w-full flex-col bg-background"
      data-testid="bots-chat-view"
      data-android-ime-stage="true"
    >
      {/* Floating Glass Top Bar (Grok Bot Mobile layout) */}
      <div className="pointer-events-none absolute inset-x-0 top-0 z-20 flex items-center justify-between gap-2 px-3.5 pt-3 pb-2">
        <motion.button
          type="button"
          whileTap={{ scale: 0.9 }}
          onClick={onBack}
          aria-label="Back to Bots"
          data-testid="bots-chat-back"
          className="pointer-events-auto flex size-10 shrink-0 items-center justify-center rounded-full border border-border/70 bg-card/90 text-foreground shadow-sm backdrop-blur-md"
        >
          <ChevronLeft className="size-5" />
        </motion.button>

        {/* Center Floating Pill: [Mini Animated Mascot] [Bot Name] */}
        <motion.button
          type="button"
          whileTap={{ scale: 0.96 }}
          onClick={() => setProfileOverviewOpen(true)}
          data-testid="bots-chat-header-pill"
          className={`pointer-events-auto flex min-w-0 items-center gap-2 rounded-full border border-border/70 bg-card/92 py-1.5 pr-3.5 pl-2 shadow-sm backdrop-blur-md ${
            otherActiveVoiceCall && !voiceCallActive ? "max-w-[46%] sm:max-w-[58%]" : "max-w-[64%]"
          }`}
        >
          <BotMascotAvatar
            botId={bot.id}
            shape={bot.avatarShape}
            color={bot.avatarColor}
            imageUrl={bot.avatarImageUrl}
            size={26}
            mood={
              sending
                ? "working"
                : errorBanner
                  ? "error"
                  : bot.paused
                    ? "paused"
                    : "idle"
            }
            seed={bot.botKey}
          />
          <span className="truncate text-[15px] font-semibold text-foreground">
            {bot.name}
          </span>
          {bot.paused ? (
            <span className="rounded-full bg-amber-500/18 px-1.5 py-0.5 text-[10px] font-semibold text-amber-500">
              Paused
            </span>
          ) : null}
        </motion.button>

        {/* Right Other-Bot Voice Call Pill + Overflow `...` Button */}
        <div className="flex shrink-0 items-center gap-1.5">
          {otherActiveVoiceCall && !voiceCallActive && onReturnToVoiceCall ? (
            <BotOtherVoiceCallPill
              bot={otherActiveVoiceCall.bot}
              elapsedSecs={otherActiveVoiceCall.elapsedSecs}
              onClick={onReturnToVoiceCall}
            />
          ) : null}
          <motion.button
            type="button"
            whileTap={{ scale: 0.9 }}
            onClick={() => setMenuOpen((v) => !v)}
            aria-label="Bot options"
            data-testid="bots-chat-overflow-btn"
            className="pointer-events-auto relative flex size-10 shrink-0 items-center justify-center rounded-full border border-border/70 bg-card/90 text-foreground shadow-sm backdrop-blur-md"
          >
            <MoreHorizontal className="size-5" />
            {sending || pendingOffers.length > 0 ? (
              <span
                data-testid="bots-chat-header-live-dot"
                aria-label="Agent active"
                className="bot-header-live-dot absolute top-1.5 right-1.5 size-2 rounded-full bg-foreground ring-2 ring-card"
              />
            ) : null}
          </motion.button>
        </div>
      </div>

      {/* Exact 6-Item Floating Overflow Popover Menu (Image 1) */}
      <AnimatePresence>
        {menuOpen ? (
          <>
            <div
              className="fixed inset-0 z-30"
              onClick={() => setMenuOpen(false)}
            />
            <motion.div
              initial={{ opacity: 0, scale: 0.92, y: -8 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94, y: -6 }}
              transition={botSprings.snappy}
              style={{ transformOrigin: "top right" }}
              data-testid="bots-chat-overflow-menu"
              className="absolute top-15 right-3.5 z-40 w-64 overflow-hidden rounded-[26px] border border-border/80 bg-card/98 p-1.5 shadow-2xl backdrop-blur-xl"
            >
              {[
                {
                  id: "profile",
                  icon: UserCircle,
                  label: "View profile",
                  danger: false,
                  onClick: () => {
                    setMenuOpen(false);
                    setProfileOverviewOpen(true);
                  },
                },
                {
                  id: "rename",
                  icon: SquarePen,
                  label: "Rename",
                  danger: false,
                  onClick: () => {
                    setMenuOpen(false);
                    setRenameDraft(bot.name);
                    setRenameOpen(true);
                  },
                },
                {
                  id: "search",
                  icon: Search,
                  label: "Search in chat",
                  danger: false,
                  onClick: () => {
                    setMenuOpen(false);
                    setSearchOpen(true);
                  },
                },
                {
                  id: "library",
                  icon: FolderOpen,
                  label: "Library",
                  danger: false,
                  onClick: () => {
                    setMenuOpen(false);
                    setLibraryOpen(true);
                  },
                },
                {
                  id: "share",
                  icon: Share,
                  label: "Share as template...",
                  danger: false,
                  onClick: () => {
                    setMenuOpen(false);
                    setShareConfirmOpen(true);
                  },
                },
                {
                  id: "delete",
                  icon: Trash2,
                  label: "Delete",
                  danger: true,
                  onClick: () => {
                    setMenuOpen(false);
                    setDeleteConfirmOpen(true);
                  },
                },
              ].map((item) => {
                const Icon = item.icon;
                return (
                  <button
                    key={item.id}
                    type="button"
                    data-testid={`bots-menu-${item.id}`}
                    onClick={item.onClick}
                    className={`flex w-full items-center gap-3.5 rounded-2xl px-4 py-3 text-left text-[15.5px] font-medium transition-colors ${
                      item.danger
                        ? "text-red-500 active:bg-red-500/10 hover:bg-red-500/8"
                        : "text-foreground active:bg-surface hover:bg-surface/80"
                    }`}
                  >
                    <Icon
                      className={`size-[19px] shrink-0 ${
                        item.danger ? "text-red-500" : "text-foreground-subtle"
                      }`}
                    />
                    <span>{item.label}</span>
                  </button>
                );
              })}
            </motion.div>
          </>
        ) : null}
      </AnimatePresence>

      {/* Paused Banner */}
      {bot.paused ? (
        <div className="z-10 mx-4 mt-16 flex items-center justify-between rounded-2xl border border-amber-500/40 bg-amber-500/12 px-3.5 py-2.5 text-xs">
          <span className="flex items-center gap-2 font-medium text-amber-500">
            <Pause className="size-3.5" />
            This bot is paused (schedules & heartbeat are skipped).
          </span>
          <button
            type="button"
            onClick={async () => {
              setBotEmotion(bot.id, "waking", { statusLabel: "Waking up" });
              onDetailChange(await botsApi.setPaused(bot.id, false));
            }}
            className="flex items-center gap-1 rounded-full bg-amber-500 px-3 py-1 text-[11px] font-semibold text-white"
          >
            <Play className="size-3" /> Resume
          </button>
        </div>
      ) : null}

      {/* Floating Voice Chat Pill right under Header when call is active & image viewer is closed (Images 3, 4, 5, 6, 7, 14, 15) */}
      <div className="pointer-events-none absolute inset-x-0 top-[58px] z-20">
        <AnimatePresence>
          {voiceCallActive && !viewerFile && !voiceFullScreenMode ? (
            <BotVoiceTopPill
              bot={bot}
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

      {/* Chat Messages Timeline (65-72ch comfortable reading column on wide viewports) */}
      <div
        ref={listRef}
        onScroll={handleScroll}
        data-v4-timeline-scroll="true"
        data-ac-ime-glide="true"
        className={`flex-1 overflow-y-auto px-4 pb-48 ${
          bot.paused
            ? "pt-3"
            : voiceCallActive && !viewerFile
              ? "pt-[134px]"
              : "pt-16"
        }`}
      >
        <div className="mx-auto w-full max-w-[720px] space-y-3">
        {/* #6 Since You Left Catch-Up Banner (with subagent task 2.5s flash highlight) */}
        {detail.sinceYouLeft && detail.sinceYouLeft.length > 0 ? (
          <div
            className="bot-task-flash rounded-2xl border border-primary/30 bg-primary/8 p-3 text-xs space-y-1.5"
            data-testid="bots-since-you-left"
          >
            <div className="flex items-center justify-between">
              <span className="font-semibold text-foreground">
                While you were away ({detail.sinceYouLeft.length} background{" "}
                {detail.sinceYouLeft.length === 1 ? "update" : "updates"})
              </span>
              <button
                type="button"
                onClick={async () => {
                  await botsApi.markRead(bot.id);
                  const next = await botsApi.get(bot.id);
                  onDetailChange(next);
                }}
                className="rounded-full bg-primary/15 px-2.5 py-0.5 text-[10.5px] font-semibold text-primary"
              >
                Mark read
              </button>
            </div>
            {detail.sinceYouLeft.slice(0, 3).map((ev) => (
              <div key={ev.id} className="truncate text-foreground-subtle">
                • <span className="font-medium text-foreground">{ev.title}</span>: {ev.summary}
              </div>
            ))}
          </div>
        ) : null}

        {/* #3 Empty Chat Greeting + 4 Clickable Conversation Starters + Auto-Suggested Goals */}
        {messages.length === 0 ? (
          <div
            className="mx-auto mt-6 flex max-w-sm flex-col items-center space-y-4 text-center"
            data-testid="bots-empty-starters"
          >
            <BotMascotAvatar
              botId={bot.id}
              shape={bot.avatarShape}
              color={bot.avatarColor}
              imageUrl={bot.avatarImageUrl}
              size={72}
              mood="idle"
              reactionTick={1}
              seed={bot.botKey}
              interactive
            />
            <div>
              <h3 className="text-base font-bold text-foreground">{bot.name}</h3>
              <p className="mt-1 text-xs leading-relaxed text-foreground-subtle">
                {bot.description || "Ready to help with long-term memory and 82 App Connectors."}
              </p>
            </div>
            {(bot.starters ?? []).length > 0 ? (
              <div className="w-full space-y-2">
                {(bot.starters ?? []).slice(0, 4).map((st, sIdx) => (
                  <motion.button
                    key={sIdx}
                    type="button"
                    whileTap={{ scale: 0.98 }}
                    onClick={() => void handleSend(st)}
                    data-testid={`bot-starter-btn-${sIdx}`}
                    className="flex w-full items-center justify-between gap-2 rounded-2xl border border-border/75 bg-card/90 px-4 py-3 text-left text-xs font-medium text-foreground shadow-xs hover:border-primary/40"
                  >
                    <span className="leading-snug">{st}</span>
                    <ArrowUpRight className="size-3.5 shrink-0 text-foreground-subtle" />
                  </motion.button>
                ))}
              </div>
            ) : null}
            {(detail.suggestedGoals ?? []).length > 0 && detail.goals.length === 0 ? (
              <div className="w-full rounded-2xl border border-dashed border-border/80 bg-card/60 p-3 text-left space-y-2">
                <div className="text-[11px] font-semibold text-foreground-subtle">
                  Suggested first goals
                </div>
                {(detail.suggestedGoals ?? []).slice(0, 2).map((sg, idx) => (
                  <div key={idx} className="flex items-center justify-between gap-2 text-xs">
                    <span className="min-w-0 flex-1 truncate text-foreground">{sg.title}</span>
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
                      }}
                      className="shrink-0 rounded-full bg-primary/15 px-2.5 py-0.5 text-[10.5px] font-semibold text-primary"
                    >
                      + Add Goal
                    </button>
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        ) : null}

        {/* Inline Interactive Page Preview Pill when Dashboard exists */}
        {detail.dashboard?.htmlContent ? (
          <button
            type="button"
            onClick={() => onOpenProfile("dashboard")}
            data-testid="bots-inline-page-card"
            className="flex w-full items-center justify-between gap-2 rounded-2xl border border-primary/30 bg-card/90 px-3.5 py-2.5 text-left shadow-xs hover:border-primary/60"
          >
            <div className="flex min-w-0 items-center gap-2">
              <LayoutDashboard className="size-4 shrink-0 text-primary" />
              <div className="min-w-0">
                <div className="truncate text-xs font-semibold text-foreground">
                  {detail.dashboard.title || `${bot.name} · Interactive Page`}
                </div>
                <div className="text-[10.5px] text-foreground-subtle">
                  Tap to open Live Page · Comment-to-Edit · Export PDF
                </div>
              </div>
            </div>
            {openPageCommentsCount > 0 ? (
              <span className="shrink-0 rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold text-amber-500">
                {openPageCommentsCount} {openPageCommentsCount === 1 ? "comment" : "comments"}
              </span>
            ) : (
              <span className="shrink-0 rounded-full bg-primary/12 px-2 py-0.5 text-[10px] font-semibold text-primary">
                Open Page
              </span>
            )}
          </button>
        ) : null}

        {displayMessages.map((m, idx) => {
          const prev = idx > 0 ? displayMessages[idx - 1] : null;
          const nextMsg = idx + 1 < displayMessages.length ? displayMessages[idx + 1] : null;
          const showCenteredTs =
            idx === 0 || (prev && m.createdAtMs - prev.createdAtMs >= FIVE_MIN_MS);
          const isContinuedFromPrev =
            Boolean(prev) &&
            prev?.role === m.role &&
            !showCenteredTs;
          const isFollowedBySame =
            Boolean(nextMsg) &&
            nextMsg?.role === m.role &&
            (nextMsg?.createdAtMs ?? 0) - m.createdAtMs < FIVE_MIN_MS;
          const isUser = m.role === "user";
          const isSystem = m.role === "system";

          if (isSystem) {
            return (
              <div key={m.id} className="space-y-2">
                {showCenteredTs ? (
                  <div className="py-1.5 text-center text-[11px] font-medium text-foreground-subtle/75">
                    {formatChatTimestampVi(m.createdAtMs)}
                  </div>
                ) : null}
                <div className="bot-msg-rise mx-auto max-w-[85%] rounded-2xl border border-border/60 bg-surface/65 px-3.5 py-2 text-center text-xs text-foreground-subtle">
                  {renderFormattedText(m.content, searchOpen ? searchQuery : undefined, false, undefined, {
                    surface: "inline",
                    accentMode: appearance.accentMode,
                    botColor: bot.avatarColor,
                    onBeforeOpen: () => !longPressFiredRef.current,
                  })}
                </div>
              </div>
            );
          }

          if (isUser) {
            const isActiveSearchMatch = activeSearchMatchMsgId === m.id;
            const activeUserRx = optimisticReactions[m.id] ?? m.reactions ?? [];
            const exitingUserRx = (exitingReactions[m.id] ?? []).filter(
              (emo) => !activeUserRx.includes(emo),
            );
            const hasAnyUserRx = activeUserRx.length > 0 || exitingUserRx.length > 0;
            return (
              <div
                key={m.id}
                data-bot-msg-id={m.id}
                className={isContinuedFromPrev ? "space-y-1 -mt-1.5" : "space-y-2"}
              >
                {showCenteredTs ? (
                  <div className="py-1.5 text-center text-[11px] font-medium text-foreground-subtle/75">
                    {formatChatTimestampVi(m.createdAtMs)}
                  </div>
                ) : null}
                <div className={`bot-msg-rise group flex flex-col items-end gap-1 ${hasAnyUserRx ? "mb-4" : ""}`}>
                  <div className="flex max-w-[92%] items-center justify-end gap-1.5">
                    {/* Quick hover/tap Reply & Menu buttons (Screenshots 3 & 4) */}
                    <div className="flex shrink-0 items-center gap-0.5 opacity-60 transition-opacity group-hover:opacity-100">
                      <button
                        type="button"
                        aria-label="Message actions"
                        data-testid={`bot-user-msg-more-${m.id}`}
                        onClick={() =>
                          setContextMenuTarget({
                            kind: "user-text",
                            message: m,
                            cleanText: m.content,
                          })
                        }
                        className="flex size-7 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                      >
                        <MoreHorizontal className="size-3.5" />
                      </button>
                      <button
                        type="button"
                        aria-label="Reply to message"
                        data-testid={`bot-user-msg-reply-${m.id}`}
                        onClick={() =>
                          handleReplyToTarget({
                            kind: "user-text",
                            message: m,
                            cleanText: m.content,
                          })
                        }
                        className="flex size-7 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                      >
                        <Reply className="size-3.5" />
                      </button>
                    </div>
                  <div className={`relative max-w-[84%] rounded-[20px] ${isActiveSearchMatch ? "ring-2 ring-amber-400/80 ring-offset-2 ring-offset-background" : ""}`}>
                    {hasAnyUserRx ? (
                      <div
                        data-testid={`bot-msg-reactions-${m.id}`}
                        className="absolute -bottom-3.5 right-1.5 z-10 flex items-center gap-1"
                      >
                        {exitingUserRx.map((emo) => (
                          <span
                            key={`exit-${emo}`}
                            className="bot-rx-pill bot-rx-exit pointer-events-none"
                          >
                            <span className="text-[15px] leading-none">{emo}</span>
                          </span>
                        ))}
                        {activeUserRx.map((emo) => {
                          const rxKey = `${m.id}:${emo}`;
                          return (
                            <button
                              key={emo}
                              type="button"
                              onClick={() => void handleReactToMessage(m, emo, false)}
                              className={`bot-rx-pill bot-rx-pop ${bumpingRxKey === rxKey ? "bot-rx-bump" : ""}`}
                            >
                              <span className="text-[15px] leading-none">{emo}</span>
                            </button>
                          );
                        })}
                      </div>
                    ) : null}
                    <div
                      {...makeLongPressProps({
                        kind: "user-text",
                        message: m,
                        cleanText: m.content,
                      })}
                      onDoubleClick={() => void handleReactToMessage(m, "👍", false)}
                      style={
                        useThemedBubble
                          ? {
                              backgroundColor: bot.avatarColor,
                              color: themedBubbleLight ? "#141413" : "#FFFFFF",
                            }
                          : undefined
                      }
                      className={`select-none px-3.5 py-2 text-[15px] leading-[1.54] shadow-2xs space-y-1.5 ${
                        isFollowedBySame && isContinuedFromPrev
                          ? "rounded-[18px] rounded-tr-[6px] rounded-br-[6px]"
                          : isFollowedBySame
                            ? "rounded-[18px] rounded-br-[6px]"
                            : isContinuedFromPrev
                              ? "rounded-[18px] rounded-tr-[6px]"
                              : "rounded-[18px]"
                      } ${useThemedBubble ? "" : "bg-[#2563EB] text-white"}`}
                    >
                      {m.quoteText ? (
                        <div className="rounded-xl bg-black/15 px-2.5 py-1 text-[11px] opacity-85">
                          ↳ {m.quoteText}
                        </div>
                      ) : null}
                      {m.attachments && m.attachments.length > 0 ? (
                        <div className="flex flex-wrap gap-1.5">
                          {m.attachments.map((att, aIdx) =>
                            att.dataUrl &&
                            (att.mimeType?.startsWith("image/") ||
                              att.dataUrl.startsWith("data:image/")) ? (
                              <button
                                key={aIdx}
                                type="button"
                                {...makeLongPressProps({
                                  kind: "image",
                                  message: m,
                                  cleanText: m.content,
                                  attachment: att,
                                })}
                                onClick={() => {
                                  if (longPressFiredRef.current) return;
                                  openAttachmentInViewer(att);
                                }}
                                className="block overflow-hidden rounded-xl border border-white/20"
                                aria-label={`Open ${att.name}`}
                              >
                                <img
                                  src={att.dataUrl}
                                  alt={att.name}
                                  className="max-h-40 rounded-xl object-cover"
                                />
                              </button>
                            ) : (
                              <div
                                key={aIdx}
                                {...makeLongPressProps({
                                  kind: "file",
                                  message: m,
                                  cleanText: m.content,
                                  attachment: att,
                                })}
                              >
                                <BotAttachmentFileCard
                                  attachment={att}
                                  compact
                                  inverted
                                  onClick={() => {
                                    if (longPressFiredRef.current) return;
                                    openAttachmentInViewer(att);
                                  }}
                                />
                              </div>
                            ),
                          )}
                        </div>
                      ) : null}
                      <div>
                        {renderInlineSpans(
                          m.content,
                          searchOpen ? searchQuery : undefined,
                          false,
                          { current: 0 },
                          undefined,
                          {
                            surface:
                              useThemedBubble && themedBubbleLight
                                ? "on-bubble-light"
                                : "on-bubble-dark",
                            accentMode: appearance.accentMode,
                            botColor: bot.avatarColor,
                            onBeforeOpen: () => !longPressFiredRef.current,
                          },
                        )}
                      </div>
                    </div>
                  </div>
                  </div>
                </div>
              </div>
            );
          }

          // Assistant / Schedule message with Interactive Forms, Inline Template Cards,
          // "Did N steps" Accordion, Rich Result Cards, Editable Drafts & Inline Voice Memo Player
          const forms = extractInteractiveForms(m.id, m.content);
          const inlineTemplateCards = extractTemplateCardIds(m.content)
            .map((tid) => sharedTemplatesById.get(tid))
            .filter((t): t is BotSharedTemplate => Boolean(t));
          const cleanProse = stripAllInteractiveBlocks(m.content);
          const stepItems: BotStepTraceItem[] = [
            ...(m.toolCalls ?? []).map((tc) => ({
              id: tc.id,
              label: tc.toolName.replace(/^[a-z0-9_]+\./i, "").replace(/_/g, " "),
              detail: tc.outputPreview || undefined,
              connectorId: tc.connectorId,
              toolName: tc.toolName,
              status:
                tc.status === "held"
                  ? ("held" as const)
                  : tc.status === "error"
                    ? ("error" as const)
                    : ("done" as const),
            })),
            ...(m.toolCalls && m.toolCalls.length > 0
              ? []
              : (m.toolChips ?? []).map((chip, cIdx) => ({
                  id: chip.id ?? `${m.id}-chip-${cIdx}`,
                  label: chip.label,
                  connectorId: chip.id,
                  status: "done" as const,
                }))),
          ];
          const outputDestinationPills = (m.toolCalls ?? [])
            .filter(
              (tc) =>
                tc.status !== "error" &&
                tc.status !== "held" &&
                /post|send|create|file|publish|update|append|write_page|email/i.test(tc.toolName),
            )
            .slice(0, 2)
            .map((tc) => {
              const cid = (tc.connectorId || "").toLowerCase();
              const prettyApp = cid.includes("slack")
                ? "Posted to Slack"
                : cid.includes("notion")
                  ? "Filed in Notion"
                  : cid.includes("gmail") || cid.includes("mail")
                    ? "Sent via Gmail"
                    : cid.includes("linear")
                      ? "Filed in Linear"
                      : cid.includes("gdrive") || cid.includes("drive")
                        ? "Saved to Drive"
                        : `Completed in ${tc.connectorId || tc.toolName.replace(/_/g, " ")}`;
              return {
                id: `dest-${tc.id}`,
                brand: tc.connectorId || tc.toolName,
                label: prettyApp,
              };
            });
          const imageAttachments = (m.attachments ?? []).filter(
            (a) =>
              Boolean(a.dataUrl) &&
              (a.mimeType?.startsWith("image/") || a.dataUrl!.startsWith("data:image/")),
          );
          const fileAttachments = (m.attachments ?? []).filter(
            (a) =>
              !(
                Boolean(a.dataUrl) &&
                (a.mimeType?.startsWith("image/") || a.dataUrl!.startsWith("data:image/"))
              ),
          );
          const hasProseBubble =
            Boolean(cleanProse) ||
            m.role === "schedule" ||
            m.trusted === false ||
            imageAttachments.length > 0 ||
            (m.smartEntities && m.smartEntities.length > 0);

          const isFreshReveal = freshRevealMsgId === m.id;
          const repliesForMsg = threadRepliesByParent.get(m.id) ?? [];
          const isActiveSearchMatch = activeSearchMatchMsgId === m.id;
          const activeAssistantRx = optimisticReactions[m.id] ?? m.reactions ?? [];
          const exitingAssistantRx = (exitingReactions[m.id] ?? []).filter(
            (emo) => !activeAssistantRx.includes(emo),
          );
          const hasAnyAssistantRx = activeAssistantRx.length > 0 || exitingAssistantRx.length > 0;

          return (
            <div
              key={m.id}
              data-bot-msg-id={m.id}
              className={`${isContinuedFromPrev ? "space-y-1.5 -mt-1.5" : "space-y-2"} ${
                isActiveSearchMatch
                  ? "rounded-3xl ring-2 ring-amber-400/75 ring-offset-2 ring-offset-background"
                  : ""
              }`}
            >
              {showCenteredTs ? (
                <div className="py-1.5 text-center text-[11px] font-medium text-foreground-subtle/75 tabular-nums">
                  {formatChatTimestampVi(m.createdAtMs)}
                </div>
              ) : null}

              <div
                className={`${
                  isFreshReveal ? "bot-msg-after-collapse" : "bot-msg-rise"
                } flex flex-col items-start gap-2`}
              >
                {/* Inline Shareable Bot Template Card (Image 9!) */}
                {inlineTemplateCards.map((tpl) => (
                  <BotInlineTemplateCard
                    key={tpl.id}
                    template={tpl}
                    onViewDetails={(t) => setInspectTemplateId(t.id)}
                    onRequestPublish={(t) => setPublishConfirmTplId(t.id)}
                    onCopyLink={handleCopyTemplateLink}
                  />
                ))}
                {/* Collapsible "Did N steps" Tool Trace & Reasoning Accordion (Image 10!) */}
                {stepItems.length > 0 || m.reasoningText ? (
                  <div className="w-full max-w-[96%]">
                    <BotToolStepsCard steps={stepItems} reasoningText={m.reasoningText} />
                  </div>
                ) : null}

                {/* Main Assistant Bubble (18px radius + 6px continued corners + bottom-left single-emoji replacement pill) */}
                {hasProseBubble ? (
                  <div className={`relative max-w-[92%] ${hasAnyAssistantRx ? "mb-3.5" : ""}`}>
                    {hasAnyAssistantRx ? (
                      <div
                        data-testid={`bot-msg-reactions-${m.id}`}
                        className="absolute -bottom-3.5 left-1.5 z-10 flex items-center gap-1"
                      >
                        {exitingAssistantRx.map((emo) => (
                          <span
                            key={`exit-${emo}`}
                            className="bot-rx-pill bot-rx-exit pointer-events-none"
                          >
                            <span className="text-[15px] leading-none">{emo}</span>
                          </span>
                        ))}
                        {activeAssistantRx.map((emo) => {
                          const rxKey = `${m.id}:${emo}`;
                          return (
                            <button
                              key={emo}
                              type="button"
                              onClick={() => void handleReactToMessage(m, emo, false)}
                              className={`bot-rx-pill bot-rx-pop ${bumpingRxKey === rxKey ? "bot-rx-bump" : ""}`}
                            >
                              <span className="text-[15px] leading-none">{emo}</span>
                            </button>
                          );
                        })}
                      </div>
                    ) : null}
                    <div
                      {...makeLongPressProps({
                        kind: "assistant-text",
                        message: m,
                        cleanText: cleanProse || m.content,
                      })}
                      onDoubleClick={() => void handleReactToMessage(m, "❤️", false)}
                      className={`bot-bubble-specular select-none max-w-full overflow-hidden break-words space-y-2 bg-card/95 px-3.5 py-2.5 text-[15px] leading-[1.56] text-foreground ${
                        isFollowedBySame && isContinuedFromPrev
                          ? "rounded-[18px] rounded-tl-[6px] rounded-bl-[6px]"
                          : isFollowedBySame
                            ? "rounded-[18px] rounded-bl-[6px]"
                            : isContinuedFromPrev
                              ? "rounded-[18px] rounded-tl-[6px]"
                              : "rounded-[18px]"
                      }`}
                    >
                      {m.quoteText ? (
                        <div className="rounded-xl bg-surface/85 px-2.5 py-1 text-[11.5px] text-foreground-subtle">
                          ↳ {m.quoteText}
                        </div>
                      ) : null}
                      {m.role === "schedule" ? (
                        <div className="text-[11px] font-medium text-blue-500">
                          Scheduled run
                        </div>
                      ) : null}
                      {m.trusted === false ? (
                        <div className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-medium text-amber-500">
                          <ShieldAlert className="size-3" /> External source (Untrusted boundary)
                        </div>
                      ) : null}
                      {cleanProse ? (
                        <div className={`space-y-2 ${isFreshReveal ? "bot-prose-soft-reveal" : ""}`}>
                          {renderFormattedText(
                            cleanProse,
                            searchOpen ? searchQuery : undefined,
                            isFreshReveal,
                            undefined,
                            {
                              surface: "inline",
                              accentMode: appearance.accentMode,
                              botColor: bot.avatarColor,
                              onBeforeOpen: () => !longPressFiredRef.current,
                            },
                          )}
                        </div>
                      ) : null}
                      {imageAttachments.length > 0 ? (
                        <div className="flex flex-wrap gap-2 pt-1">
                          {imageAttachments.map((att, aIdx) => (
                            <button
                              key={aIdx}
                              type="button"
                              {...makeLongPressProps({
                                kind: "image",
                                message: m,
                                cleanText: cleanProse || m.content,
                                attachment: att,
                              })}
                              onClick={() => {
                                if (longPressFiredRef.current) return;
                                openAttachmentInViewer(att);
                              }}
                              aria-label={`Open ${att.name}`}
                              className="block overflow-hidden rounded-xl border border-border/70 shadow-2xs"
                            >
                              <img
                                src={att.dataUrl}
                                alt={att.name}
                                className="max-h-44 rounded-xl object-cover"
                              />
                            </button>
                          ))}
                        </div>
                      ) : null}
                      <SmartEntityActionChips entities={m.smartEntities} />
                      {/* Quick native action buttons when Bot executed Browser or Terminal tools */}
                      {(() => {
                        const actions: BotClientAction[] = [];
                        for (const tc of m.toolCalls ?? []) {
                          try {
                            const parsed = JSON.parse(tc.outputPreview || "{}");
                            const ca = parsed?.clientAction;
                            if (ca && typeof ca.type === "string") {
                              actions.push(ca as BotClientAction);
                            }
                          } catch {
                            // outputPreview might be truncated JSON; fall back to regex URL extract for browser tool
                            if (tc.toolName === "bot_open_in_app_browser") {
                              const match = (tc.outputPreview || "").match(/https?:\/\/[^"'\s}]+/);
                              if (match) {
                                actions.push({ type: "open_in_app_browser", url: match[0] });
                              }
                            }
                          }
                        }
                        if (actions.length === 0) return null;
                        const win = window as unknown as {
                          AndroidCodeBridge?: {
                            openNativePreview?: (url?: string) => void;
                            openNativeTerminal?: (workspacePath?: string, initialCommand?: string) => void;
                          };
                        };
                        return (
                          <div className="flex flex-wrap gap-2 pt-1.5">
                            {actions.map((act, aIdx) =>
                              act.type === "open_in_app_browser" && act.url ? (
                                <button
                                  key={`ca-browser-${aIdx}`}
                                  type="button"
                                  data-testid="bot-msg-open-inapp-browser"
                                  onClick={() => {
                                    if (win.AndroidCodeBridge?.openNativePreview) {
                                      win.AndroidCodeBridge.openNativePreview(act.url);
                                    } else {
                                      window.open(act.url, "_blank", "noopener,noreferrer");
                                    }
                                  }}
                                  className="inline-flex items-center gap-1.5 rounded-full border border-border/80 bg-surface px-3 py-1.5 text-[12.5px] font-semibold text-foreground hover:bg-surface/80"
                                >
                                  <Globe className="size-3.5 text-blue-500" />
                                  Open in Browser
                                </button>
                              ) : act.type === "open_native_terminal" ? (
                                <button
                                  key={`ca-term-${aIdx}`}
                                  type="button"
                                  data-testid="bot-msg-open-native-terminal"
                                  onClick={() =>
                                    win.AndroidCodeBridge?.openNativeTerminal?.(
                                      act.workspacePath ?? "",
                                      act.command ?? "",
                                    )
                                  }
                                  className="inline-flex items-center gap-1.5 rounded-full border border-border/80 bg-surface px-3 py-1.5 text-[12.5px] font-semibold text-foreground hover:bg-surface/80"
                                >
                                  <Terminal className="size-3.5 text-violet-500" />
                                  Open Terminal
                                </button>
                              ) : null,
                            )}
                          </div>
                        );
                      })()}
                    </div>
                  </div>
                ) : null}

                {/* GrokBot-style Clickable File Cards (Screenshot 9 & Long-Press Screenshot 10!) */}
                {fileAttachments.length > 0 ? (
                  <div className="flex max-w-[92%] flex-wrap gap-2">
                    {fileAttachments.map((att, aIdx) => (
                      <div
                        key={`${m.id}-file-${aIdx}`}
                        {...makeLongPressProps({
                          kind: "file",
                          message: m,
                          cleanText: cleanProse || m.content,
                          attachment: att,
                        })}
                      >
                        <BotAttachmentFileCard
                          attachment={att}
                          onClick={() => {
                            if (longPressFiredRef.current) return;
                            openAttachmentInViewer(att);
                          }}
                        />
                      </div>
                    ))}
                  </div>
                ) : null}

                {/* Rich Result Cards (Weather, Places, Products, X Post, Car Rental, Restaurant, Cart/Order, Chart/Diagram, Video, File) */}
                <div className="w-full max-w-[96%]">
                  <RichResultCardsFromMarkdown
                    content={m.content}
                    onNotifyBot={(msg) => void handleSend(msg)}
                  />
                </div>

                {/* Interactive Question Cards (Single / Multi-select / Multi-step A/B/C/D + Custom, Image 8!) */}
                {forms.questions.map((qf) => (
                  <BotQuestionFormCard
                    key={qf.id}
                    form={qf}
                    accentColor={bot.avatarColor || "#1A73E8"}
                    onSubmitAnswer={(formatted) => void handleSend(formatted)}
                  />
                ))}

                {/* Interactive Permission / Approval Forms from Markdown (Image 10!) */}
                {forms.approvals.map((af) => (
                  <BotApprovalPermissionCard
                    key={af.id}
                    testId={`bot-md-approval-${af.id}`}
                    title={af.title}
                    description={af.description}
                    icon={af.icon ?? "tool"}
                    detailsPayload={af.details}
                    status={mdApprovalStates[af.id] ?? "pending"}
                    onAllow={() => {
                      setMdApprovalStates((prev) => ({ ...prev, [af.id]: "approved" }));
                      void handleSend(`Approved: ${af.title}`);
                    }}
                    onAlwaysAllow={async () => {
                      setMdApprovalStates((prev) => ({ ...prev, [af.id]: "always_allowed" }));
                      try {
                        await botsApi.upsertCustomRule({
                          botId: bot.id,
                          effect: "allow_auto",
                          naturalRule: `Always allow ${af.toolName || af.title}`,
                          toolPattern: af.toolName || "",
                          domainPattern: af.connectorId || "",
                        });
                        onDetailChange(await botsApi.get(bot.id));
                      } catch {
                        // continue notifying bot
                      }
                      void handleSend(`Always allowed: ${af.title}`);
                    }}
                    onDeny={() => {
                      setMdApprovalStates((prev) => ({ ...prev, [af.id]: "denied" }));
                      void handleSend(`Declined: ${af.title}`);
                    }}
                  />
                ))}

                {/* Inline Encrypted Vault Secure Form Cards (triggered by bot_vault_request_secure_form) */}
                {(m.toolCalls ?? [])
                  .map((tc) => parseVaultSecureFormFromToolCall(tc, bot.id))
                  .filter((req): req is NonNullable<typeof req> => req !== null)
                  .map((req) => (
                    <BotVaultSecureFormInlineCard
                      key={req.requestId || `${m.id}_${req.formKind}`}
                      request={req}
                    />
                  ))}

                {/* Mediated Secret Vault Forms (Writes directly to Android Keystore Vault!) */}
                {forms.secrets.map((sf) => (
                  <BotSecretVaultFormCard
                    key={sf.id}
                    botId={bot.id}
                    form={sf}
                    onDetailChange={onDetailChange}
                    onNotifyBot={(msg) => void handleSend(msg)}
                  />
                ))}

                {/* Write-Only Bank Card Vault Forms (Biometric Android Keystore!) */}
                {forms.bankCards.map((bc) => (
                  <BotBankCardVaultFormCard
                    key={bc.id}
                    botId={bot.id}
                    form={bc}
                    onDetailChange={onDetailChange}
                    onNotifyBot={(msg) => void handleSend(msg)}
                  />
                ))}

                {/* Structured Input Forms (Login / OTP / Address / Card / Custom Fields, Image 3!) */}
                {forms.fieldForms.map((ff) => (
                  <BotStructuredFieldsFormCard
                    key={ff.id}
                    form={ff}
                    onSubmitFields={(formatted) => void handleSend(formatted)}
                  />
                ))}

                {/* Editable Email & X Draft Cards from Markdown (Image 6!) */}
                {forms.draftForms.map((df) => (
                  <MarkdownDraftFormCard
                    key={df.id}
                    draft={df}
                    onNotifyBot={(msg) => void handleSend(msg)}
                  />
                ))}

                {/* Auto-derived Output Destination Pills (`[Notion Filed in ...]`, `[Slack Posted to ...]`) */}
                {outputDestinationPills.length > 0 ? (
                  <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                    {outputDestinationPills.map((dp) => (
                      <BotOutputDestinationPill key={dp.id} brand={dp.brand} label={dp.label} />
                    ))}
                  </div>
                ) : null}

                {/* Inline Karaoke Voice Memo Playback Bar while TTS is reading this message */}
                {speakingMsgId === m.id ? (
                  <InlineVoiceMemoPlayer
                    isPlaying
                    rate={memoRate}
                    text={cleanProse || m.content}
                    onTogglePlay={() => handleToggleSpeak(m.id, m.content)}
                    onCycleRate={() => {
                      const nextRate = memoRate === 1 ? 1.5 : memoRate === 1.5 ? 2 : 1;
                      setMemoRate(nextRate);
                      handleToggleSpeak(m.id, m.content, nextRate);
                    }}
                    onJumpToWord={(remaining) => {
                      stopBotSpeech();
                      void speakBotText(remaining, { ...voicePrefs, speed: memoRate }, {
                        onEnd: () => {
                          setSpeakingMsgId((cur) => (cur === m.id ? null : cur));
                          setBotEmotion(bot.id, "finished", { activeVoice: false });
                        },
                      });
                    }}
                  />
                ) : null}

                {/* Thread Replies Indicator Pill ("N replies" -> opens slide-in Thread Pane) */}
                {repliesForMsg.length > 0 ? (
                  <button
                    type="button"
                    data-testid={`bot-thread-btn-${m.id}`}
                    onClick={() => setActiveThreadMsgId(m.id)}
                    className="ml-2 inline-flex h-7 items-center gap-2 rounded-full pr-2 text-[13px] font-medium text-foreground-subtle transition-colors duration-150 hover:text-foreground"
                  >
                    <BotMascotAvatar
                      botId={bot.id}
                      shape={bot.avatarShape}
                      color={bot.avatarColor}
                      size={18}
                      mood="idle"
                      seed={bot.botKey}
                    />
                    <span>
                      {repliesForMsg.length} {repliesForMsg.length === 1 ? "reply" : "replies"}
                    </span>
                  </button>
                ) : null}

                {/* Working Message Action Row: Heart (active fill), Quoted Reply, 👍/👎 Emotion-Aware Reactions, Copy, TTS, More Menu */}
                {(() => {
                  const hasHeart = activeAssistantRx.includes("❤️");
                  const hasThumbUp = activeAssistantRx.includes("👍");
                  const hasThumbDown = activeAssistantRx.includes("👎");
                  return (
                    <div className="flex flex-wrap items-center gap-1 pl-2">
                      <button
                        type="button"
                        title="Love (or double-tap)"
                        data-testid={`bot-msg-heart-${m.id}`}
                        onClick={() => void handleReactToMessage(m, "❤️", false)}
                        className={`rounded-full p-1 transition-transform active:scale-125 ${
                          hasHeart
                            ? "text-rose-500"
                            : "text-foreground-subtle/70 hover:text-rose-500"
                        }`}
                      >
                        <Heart className={`size-3.5 ${hasHeart ? "fill-rose-500" : ""}`} />
                      </button>
                      <button
                        type="button"
                        title="Reply"
                        data-testid={`bot-msg-reply-${m.id}`}
                        onClick={() =>
                          handleReplyToTarget({
                            kind: "assistant-text",
                            message: m,
                            cleanText: cleanProse || m.content,
                          })
                        }
                        className="rounded-full p-1 text-foreground-subtle/70 hover:text-foreground"
                      >
                        <Reply className="size-3.5" />
                      </button>
                      <button
                        type="button"
                        title="Helpful (Bot remembers this)"
                        data-testid={`bot-msg-up-${m.id}`}
                        onClick={() => void handleReactToMessage(m, "👍", false)}
                        className={`rounded-full p-1 transition-transform active:scale-125 ${
                          hasThumbUp
                            ? "text-emerald-500"
                            : "text-foreground-subtle/70 hover:text-emerald-500"
                        }`}
                      >
                        <ThumbsUp className={`size-3.5 ${hasThumbUp ? "fill-emerald-500/25" : ""}`} />
                      </button>
                      <button
                        type="button"
                        title="Not helpful (Bot checks in & learns)"
                        data-testid={`bot-msg-down-${m.id}`}
                        onClick={() => {
                          void handleReactToMessage(m, "👎", true);
                          setFeedbackEditingId((cur) => (cur === m.id ? null : m.id));
                          setFeedbackNote(m.feedback?.correctionNote ?? "");
                        }}
                        className={`rounded-full p-1 transition-transform active:scale-125 ${
                          hasThumbDown
                            ? "text-rose-500"
                            : "text-foreground-subtle/70 hover:text-rose-500"
                        }`}
                      >
                        <ThumbsDown className={`size-3.5 ${hasThumbDown ? "fill-rose-500/25" : ""}`} />
                      </button>
                      <button
                        type="button"
                        title="Copy message"
                        data-testid={`bot-msg-copy-${m.id}`}
                        onClick={() => void handleCopyMessageText(cleanProse || m.content, m.id)}
                        className={`rounded-full p-1 transition-colors ${
                          copiedMsgId === m.id
                            ? "text-emerald-500"
                            : "text-foreground-subtle/70 hover:text-foreground"
                        }`}
                      >
                        {copiedMsgId === m.id ? (
                          <Check className="size-3.5" />
                        ) : (
                          <Copy className="size-3.5" />
                        )}
                      </button>
                      <button
                        type="button"
                        title={speakingMsgId === m.id ? "Stop speaking" : "Read aloud (TTS)"}
                        onClick={() => handleToggleSpeak(m.id, m.content)}
                        className={`rounded-full p-1 ${
                          speakingMsgId === m.id
                            ? "text-primary"
                            : "text-foreground-subtle/70 hover:text-primary"
                        }`}
                      >
                        {speakingMsgId === m.id ? (
                          <VolumeX className="size-3.5" />
                        ) : (
                          <Volume2 className="size-3.5" />
                        )}
                      </button>
                      <button
                        type="button"
                        title="More reactions & actions"
                        data-testid={`bot-msg-more-${m.id}`}
                        onClick={() =>
                          setContextMenuTarget({
                            kind: "assistant-text",
                            message: m,
                            cleanText: cleanProse || m.content,
                          })
                        }
                        className="rounded-full p-1 text-foreground-subtle/70 hover:text-foreground"
                      >
                        <MoreHorizontal className="size-3.5" />
                      </button>
                    </div>
                  );
                })()}

                {/* Inline Correction Input for 👎 Feedback-to-Memory */}
                {feedbackEditingId === m.id ? (
                  <div className="ml-2 flex w-[88%] max-w-sm items-center gap-1.5 rounded-xl border border-amber-500/40 bg-card p-1.5">
                    <input
                      type="text"
                      value={feedbackNote}
                      onChange={(e) => setFeedbackNote(e.target.value)}
                      placeholder="What should the Bot fix next time? (saved to memory)"
                      className="min-w-0 flex-1 bg-transparent px-2 text-xs text-foreground outline-none"
                    />
                    <button
                      type="button"
                      onClick={async () => {
                        onDetailChange(
                          await botsApi.submitMessageFeedback({
                            botId: bot.id,
                            messageId: m.id,
                            rating: "down",
                            correctionNote: feedbackNote.trim(),
                          }),
                        );
                        setFeedbackEditingId(null);
                        setFeedbackNote("");
                      }}
                      className="rounded-lg bg-amber-500 px-2.5 py-1 text-[11px] font-semibold text-white"
                    >
                      Teach Bot
                    </button>
                  </div>
                ) : null}
              </div>
            </div>
          );
        })}

        {/* Wave C-3: Outbound Draft Stack (Editable Grok Image-6 Style Card + Send All) */}
        <OutboundDraftStack
          botId={bot.id}
          drafts={detail.outboundDrafts ?? []}
          onDetailChange={onDetailChange}
        />

        {/* #2 Inline Interactive Change Cards (Upgraded to Grok Image-10 Permission Surface) */}
        {pendingOrRecentCards.slice(0, 4).map((card) => (
          <BotApprovalPermissionCard
            key={card.id}
            testId={`bot-change-card-${card.id}`}
            title={card.title}
            description={card.summary || `${card.kind} change request`}
            icon="sparkle"
            detailsPayload={{ id: card.id, kind: card.kind, status: card.status, summary: card.summary }}
            status={card.status === "approved" ? "approved" : "pending"}
            allowAlways={false}
            onAllow={async () =>
              onDetailChange(await botsApi.applyChangeCard(bot.id, card.id))
            }
            onDeny={async () =>
              onDetailChange(await botsApi.dismissChangeCard(bot.id, card.id))
            }
            onUndo={async () =>
              onDetailChange(await botsApi.undoChangeCard(bot.id, card.id))
            }
          />
        ))}

        {/* #11 Inline Held Offer Approval Cards (Dots Ask-first -> 1-line Receipt Morph) */}
        {pendingOffers.map((offer) => (
          <BotApprovalPermissionCard
            key={offer.id}
            testId={`bot-held-offer-${offer.id}`}
            title={`Run ${offer.toolName.replace(/_/g, " ")} through`}
            toolScope={offer.connectorId.split(".").pop() || offer.connectorId}
            policyBadge="Ask first"
            description={offer.reason}
            icon={
              offer.connectorId.includes("calendar")
                ? "calendar"
                : offer.connectorId.includes("mail") || offer.connectorId.includes("gmail")
                  ? "mail"
                  : "shield"
            }
            detailsPayload={{
              toolName: offer.toolName,
              connectorId: offer.connectorId,
              risk: offer.risk,
              reason: offer.reason,
              args: offer.args,
            }}
            status="pending"
            onAllow={async () =>
              onDetailChange(await botsApi.resolveHeldOffer(bot.id, offer.id, true))
            }
            onAlwaysAllow={async () => {
              await botsApi.upsertCustomRule({
                botId: bot.id,
                effect: "allow_auto",
                naturalRule: `Always allow ${offer.toolName} on ${offer.connectorId}`,
                toolPattern: offer.toolName,
                domainPattern: offer.connectorId,
              });
              onDetailChange(await botsApi.resolveHeldOffer(bot.id, offer.id, true));
            }}
            onDeny={async () =>
              onDetailChange(await botsApi.resolveHeldOffer(bot.id, offer.id, false))
            }
          />
        ))}

        {/* Live Active Tool Step Stream (App brand logo + shimmer on present-continuous text) */}
        {sending && liveStatus?.activeTool ? (
          <div className="w-full max-w-[96%]" data-testid="bot-live-tool-step">
            <BotToolStepsCard
              steps={[
                {
                  id: `live-tool-${liveStatus.activeTool}`,
                  label: liveStatus.label || liveStatus.activeTool.replace(/_/g, " "),
                  runningLabel: liveStatus.detail
                    ? `${liveStatus.label || liveStatus.activeTool.replace(/_/g, " ")} · ${liveStatus.detail}`
                    : liveStatus.label || liveStatus.activeTool.replace(/_/g, " "),
                  connectorId: liveStatus.activeTool,
                  toolName: liveStatus.activeTool,
                  status: "running",
                },
              ]}
            />
          </div>
        ) : null}

        {/* Real Streaming Partial Reply (with realtime word-blur reveal!) + Typing Dots + Synchronized Activity Line */}
        {sending && liveStatus?.partialReply?.trim() ? (
          <div className="bot-msg-rise flex flex-col items-start" data-testid="bot-live-streaming-bubble">
            <div className="bot-bubble-specular max-w-[92%] overflow-hidden break-words rounded-[18px] bg-card/95 px-3.5 py-2.5 text-[15px] leading-[1.56] text-foreground space-y-2">
              <LiveStreamingPartialReply text={liveStatus.partialReply} />
            </div>
          </div>
        ) : null}

        {awaitingReactionCheckin ? (
          <BotTypingDotsBubble noEnterAnim />
        ) : sending && !liveStatus?.partialReply?.trim() && liveStatus?.phase === "waiting" ? (
          <BotTypingDotsBubble calm noEnterAnim />
        ) : null}

        {sending || activityExiting ? (
          <BotActivityStatusLine
            bot={bot}
            mode="thinking"
            liveStatus={liveStatus}
            exiting={!sending && activityExiting}
          />
        ) : pendingOffers.length > 0 || pendingCardsCount > 0 ? (
          <BotActivityStatusLine bot={bot} mode="blocked" customLabel="Needs your input" />
        ) : null}

        {/* Sequential FIFO Queued Follow-Up Tasks (Task B runs cleanly AFTER Task A finishes!) */}
        {queuedTasks.map((qt, qIdx) => (
          <div
            key={qt.id}
            data-testid={`bot-queued-task-${qIdx}`}
            className="bot-msg-rise flex flex-col items-end gap-1 pt-3"
          >
            <div className="relative max-w-[84%]">
              <span
                title="Bot saw your queued task"
                className="bot-rx-pill bot-rx-pop absolute -top-4 right-3 z-10 text-[13px] leading-none"
              >
                👀
              </span>
              <div
                style={
                  useThemedBubble
                    ? {
                        backgroundColor: bot.avatarColor,
                        color: themedBubbleLight ? "#141413" : "#FFFFFF",
                      }
                    : undefined
                }
                className={`rounded-[18px] px-3.5 py-2 text-[15px] leading-[1.52] opacity-90 shadow-2xs ${
                  useThemedBubble ? "" : "bg-violet-600 text-white"
                }`}
              >
                {qt.text || `Attached ${qt.attachments.length} file(s)`}
              </div>
            </div>
            <div className="flex items-center gap-2 pr-1 text-[11px] font-medium text-foreground-subtle">
              <span>Queued #{qIdx + 1} · Runs after current</span>
              <button
                type="button"
                data-testid={`bot-queued-run-now-${qIdx}`}
                onClick={() => void handleRunQueuedNow(qt.id)}
                className="rounded-full bg-surface px-2 py-0.5 text-[10.5px] font-semibold text-foreground hover:bg-surface/80"
              >
                Run now
              </button>
              <button
                type="button"
                onClick={() => handleRemoveQueuedTask(qt.id)}
                className="text-foreground-subtle hover:text-rose-500"
                aria-label="Remove queued task"
              >
                <X className="size-3" />
              </button>
            </div>
          </div>
        ))}

        {/* Persisted Voice Call Session History Markers inside Chat Timeline (Images 1, 6, 7, 10, 11) */}
        {voiceHistory.map((rec, vIdx) => {
          const prevRec = vIdx > 0 ? voiceHistory[vIdx - 1] : null;
          const showTs =
            vIdx === 0 || (prevRec && rec.startedAtMs - prevRec.startedAtMs >= FIVE_MIN_MS);
          return (
            <div key={rec.id} className="space-y-1 py-1.5" data-testid={`bot-voice-history-${rec.id}`}>
              {showTs ? (
                <div className="text-center text-[11px] font-medium text-foreground-subtle/75">
                  {formatChatTimestampVi(rec.startedAtMs)}
                </div>
              ) : null}
              <div className="flex items-center justify-center gap-1.5 text-[12.5px] text-foreground-subtle/85">
                <button
                  type="button"
                  onClick={() => setInspectCallRecord(rec)}
                  className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 transition-colors hover:bg-surface hover:text-foreground active:scale-95"
                >
                  <AudioLines className="size-3.5" />
                  <span>
                    {rec.label} · {formatCallDurationPadded(rec.durationSecs)}
                  </span>
                </button>
                <button
                  type="button"
                  aria-label="Thumbs up voice call"
                  aria-pressed={rec.rating === "up"}
                  data-testid={`bot-voice-rate-up-${rec.id}`}
                  data-rated={rec.rating ?? "none"}
                  onClick={(e) => {
                    e.stopPropagation();
                    handleRateVoiceRecord(rec.id, "up");
                  }}
                  className={`flex size-8 items-center justify-center rounded-full transition-all active:scale-110 ${
                    rec.rating === "up"
                      ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
                      : "text-foreground-subtle/70 hover:bg-surface hover:text-foreground"
                  }`}
                >
                  <ThumbsUp
                    className={`size-3.5 ${rec.rating === "up" ? "fill-current" : ""}`}
                  />
                </button>
                <button
                  type="button"
                  aria-label="Thumbs down voice call"
                  aria-pressed={rec.rating === "down"}
                  data-testid={`bot-voice-rate-down-${rec.id}`}
                  data-rated={rec.rating ?? "none"}
                  onClick={(e) => {
                    e.stopPropagation();
                    handleRateVoiceRecord(rec.id, "down");
                  }}
                  className={`flex size-8 items-center justify-center rounded-full transition-all active:scale-110 ${
                    rec.rating === "down"
                      ? "bg-rose-500/15 text-rose-500"
                      : "text-foreground-subtle/70 hover:bg-surface hover:text-foreground"
                  }`}
                >
                  <ThumbsDown
                    className={`size-3.5 ${rec.rating === "down" ? "fill-current" : ""}`}
                  />
                </button>
              </div>
            </div>
          );
        })}

        {errorBanner ? (
          <div className="rounded-2xl border border-red-500/35 bg-red-500/10 px-3.5 py-2 text-xs text-red-500">
            {errorBanner}
          </div>
        ) : null}
        </div>
      </div>

      {/* Slide-In Thread Replies Drawer (200ms push / pop from GrokBot gallery `thread`) */}
      {activeThreadParent ? (
        <div
          data-testid="bots-thread-drawer"
          className={`absolute inset-y-0 right-0 z-40 flex w-[min(380px,92%)] flex-col border-l border-border/75 bg-background shadow-2xl ${
            threadClosing ? "bot-thread-out" : "bot-thread-in"
          }`}
        >
          <div className="flex h-13 shrink-0 items-center justify-between border-b border-border/65 px-4">
            <div className="min-w-0">
              <div className="text-[14.5px] font-medium text-foreground">Thread</div>
              <div className="truncate text-[12px] text-foreground-subtle">In “{bot.name}”</div>
            </div>
            <button
              type="button"
              onClick={handleCloseThread}
              aria-label="Close thread"
              className="flex size-8 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
            >
              <X className="size-4" />
            </button>
          </div>
          <div className="flex-1 overflow-y-auto p-4 space-y-3">
            <div className="rounded-[18px] border border-border/70 bg-card px-3.5 py-2.5 text-[14.5px] leading-[1.54] text-foreground">
              {renderFormattedText(activeThreadParent.content, undefined, false, undefined, {
                surface: "inline",
                accentMode: appearance.accentMode,
                botColor: bot.avatarColor,
              })}
            </div>
            {activeThreadReplies.length > 0 ? (
              <div className="space-y-2 border-t border-border/55 pt-3">
                {activeThreadReplies.map((rm) => (
                  <div
                    key={rm.id}
                    className={`bot-msg-rise flex flex-col ${rm.role === "user" ? "items-end" : "items-start"}`}
                  >
                    <div
                      className={`max-w-[88%] rounded-[18px] px-3.5 py-2 text-[14.5px] leading-[1.52] ${
                        rm.role === "user"
                          ? "bg-violet-600 text-white"
                          : "border border-border/65 bg-card text-foreground"
                      }`}
                    >
                      {renderFormattedText(rm.content, undefined, false, undefined, {
                        surface: rm.role === "user" ? "on-bubble-dark" : "inline",
                        accentMode: appearance.accentMode,
                        botColor: bot.avatarColor,
                      })}
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <p className="text-center text-xs text-foreground-subtle pt-2">
                No replies in this thread yet. Reply below to stay focused on this message.
              </p>
            )}
          </div>
          <div className="shrink-0 border-t border-border/65 p-3">
            <div className="flex items-center gap-2 rounded-full border border-border/80 bg-card p-1.5 pl-3.5 shadow-xs">
              <input
                type="text"
                value={threadDraft}
                onChange={(e) => setThreadDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    void handleSendThreadReply();
                  }
                }}
                placeholder="Reply in thread..."
                className="min-w-0 flex-1 bg-transparent text-[14px] text-foreground placeholder:text-foreground-subtle/75 outline-none"
              />
              <button
                type="button"
                disabled={!threadDraft.trim() || threadSending}
                onClick={() => void handleSendThreadReply()}
                className="flex size-8 shrink-0 items-center justify-center rounded-full bg-violet-600 text-white hover:bg-violet-700 disabled:opacity-40 dark:bg-violet-500"
              >
                <ArrowUp className="size-4" />
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {/* Bottom Floating Unread Messages Pill (GrokBot Images 1 & 2) OR Scroll-to-Bottom Chevron */}
      <AnimatePresence>
        {unreadBelowCount > 0 ? (
          <motion.div
            key="bots-unread-pill"
            initial={{ opacity: 0, y: 10, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.94 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            data-testid="bots-new-messages-pill"
            data-ac-ime-glide="true"
            style={{
              backgroundColor: bot.avatarColor || "#7C3AED",
              color: isLightHexColor(bot.avatarColor || "#7C3AED") ? "#141413" : "#FFFFFF",
            }}
            className="absolute bottom-[118px] left-1/2 z-20 inline-flex -translate-x-1/2 items-center overflow-hidden rounded-full shadow-[0_6px_20px_rgba(0,0,0,0.22)] ring-1 ring-black/10"
          >
            <button
              type="button"
              onClick={handleJumpToUnread}
              data-testid="bots-new-messages-jump"
              className="inline-flex items-center gap-1.5 py-2 pr-2 pl-3.5 text-[13px] font-semibold tracking-[-0.01em] whitespace-nowrap active:opacity-85"
            >
              <ArrowDown className="size-3.5 shrink-0" strokeWidth={2.3} />
              <span className="tabular-nums">
                {unreadBelowCount} {unreadBelowCount === 1 ? "new message" : "new messages"}
              </span>
            </button>
            <button
              type="button"
              aria-label="Dismiss new messages indicator"
              data-testid="bots-new-messages-dismiss"
              onClick={() => {
                setUnreadBelowCount(0);
                setFirstUnreadMsgId(null);
              }}
              className="mr-1.5 flex size-7 items-center justify-center rounded-full opacity-80 transition-opacity hover:opacity-100 active:scale-90"
            >
              <X className="size-3.5" strokeWidth={2.3} />
            </button>
          </motion.div>
        ) : showScrollBottom ? (
          <motion.button
            key="bots-scroll-bottom-btn"
            type="button"
            initial={{ opacity: 0, y: 8, scale: 0.9 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, scale: 0.9 }}
            transition={{ duration: 0.15 }}
            onClick={() => scrollToBottom(true)}
            aria-label="Scroll to bottom"
            data-testid="bots-scroll-to-bottom"
            data-ac-ime-glide="true"
            className="absolute bottom-[118px] left-1/2 z-20 flex size-9 -translate-x-1/2 items-center justify-center rounded-full border border-border/80 bg-card/95 text-foreground shadow-md backdrop-blur-md hover:bg-surface"
          >
            <ChevronDown className="size-4.5" />
          </motion.button>
        ) : null}
      </AnimatePresence>

      {/* Quick `+` Menu now rendered cleanly inside Bottom Dock (`BotPlusActionMenu`) so it stays keyboard-safe */}

      {/* Hidden Universal Multi-File & Photo Pickers (ALL formats: Images, PDF, Excel, Word, PowerPoint, HTML, Code, Audio, Video, Archives…) */}
      <input
        ref={fileInputRef}
        type="file"
        accept="*/*"
        multiple
        data-testid="bots-chat-file-input"
        onChange={handleFileAttach}
        className="hidden"
      />
      <input
        ref={imageInputRef}
        type="file"
        accept="image/*"
        multiple
        data-testid="bots-chat-image-input"
        onChange={handleFileAttach}
        className="hidden"
      />

      {/* Bottom Floating Dock: switches cleanly between Bottom Chat Search Bar (Image 4) and Composer Pill */}
      <div
        data-v4-composer-dock="true"
        data-ac-ime-glide="true"
        className="pointer-events-none absolute inset-x-0 bottom-0 z-20 bg-gradient-to-t from-background via-background/95 to-transparent px-3.5 pt-4 pb-3.5"
      >
        {searchOpen ? (
          <div
            data-testid="bots-chat-search-bar"
            className="pointer-events-auto flex items-center gap-2"
          >
            <div className="flex h-12 min-w-0 flex-1 items-center gap-1.5 rounded-full border border-border/80 bg-card/96 pr-2 pl-3.5 shadow-lg backdrop-blur-md">
              <Search className="size-4 shrink-0 text-foreground-subtle" />
              <input
                type="text"
                autoFocus
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    handleStepSearchMatch(e.shiftKey ? -1 : 1);
                  } else if (e.key === "Escape") {
                    setSearchOpen(false);
                    setSearchQuery("");
                  }
                }}
                placeholder="Search in chat"
                data-testid="bots-chat-search-input"
                className="min-w-0 flex-1 bg-transparent text-[15px] text-foreground placeholder:text-foreground-subtle/75 outline-none"
              />
              {searchQuery.trim() ? (
                <span
                  data-testid="bots-chat-search-count"
                  className="shrink-0 px-1 text-[11.5px] font-medium text-foreground-subtle tabular-nums"
                >
                  {searchMatchedMsgIds.length === 0
                    ? "0/0"
                    : `${searchMatchCursor + 1}/${searchMatchedMsgIds.length}`}
                </span>
              ) : null}
              <button
                type="button"
                disabled={searchMatchedMsgIds.length === 0}
                onClick={() => handleStepSearchMatch(-1)}
                aria-label="Previous match"
                data-testid="bots-chat-search-prev"
                className="flex size-8 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground disabled:opacity-35"
              >
                <ChevronUp className="size-4.5" />
              </button>
              <button
                type="button"
                disabled={searchMatchedMsgIds.length === 0}
                onClick={() => handleStepSearchMatch(1)}
                aria-label="Next match"
                data-testid="bots-chat-search-next"
                className="flex size-8 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground disabled:opacity-35"
              >
                <ChevronDown className="size-4.5" />
              </button>
            </div>
            <button
              type="button"
              onClick={() => {
                setSearchOpen(false);
                setSearchQuery("");
              }}
              data-testid="bots-chat-search-done"
              className="flex h-12 shrink-0 items-center justify-center rounded-full border border-border/80 bg-card/96 px-4 text-[15px] font-semibold text-foreground shadow-lg backdrop-blur-md active:bg-surface"
            >
              Done
            </button>
          </div>
        ) : (
        <>
        {/* Inline /help Quick Reference Card */}
        <AnimatePresence>
          {localHelpBanner ? (
            <motion.div
              key="bots-slash-help-card"
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 6 }}
              data-testid="bots-slash-help-card"
              className="pointer-events-auto mb-1.5 max-h-[34vh] overflow-y-auto rounded-[18px] border border-border/80 bg-card/98 p-3 text-[12px] leading-relaxed text-foreground shadow-lg backdrop-blur-xl"
            >
              <div className="mb-1.5 flex items-center justify-between">
                <span className="text-[12.5px] font-semibold text-foreground">
                  Slash commands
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

        {/* Minimalist Vertical `/` Slash Command Menu (NO header, NO footer — pure compact rows) */}
        <BotSlashCommandMenu
          open={showSlashMenu}
          commands={filteredSlashCommands}
          activeIndex={slashActiveIdx}
          onSelect={handleSelectSlashCommand}
          testId="bots-chat-slash-menu"
        />

        {/* `@` Skill / Connector Autocomplete Popover */}
        {!showSlashMenu && showMentions && mentionSuggestions.length > 0 ? (
          <div
            data-testid="bots-chat-mention-menu"
            className="pointer-events-auto mb-1.5 max-h-[min(32vh,200px)] overflow-y-auto rounded-[18px] border border-border/80 bg-card/98 p-1 shadow-[0_14px_34px_-8px_rgba(0,0,0,0.18)] backdrop-blur-xl space-y-0.5"
          >
            {mentionSuggestions.map((s) => (
              <button
                key={s.handle}
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  const tokens = input.split(/\s+/);
                  if (tokens.length > 0) {
                    tokens[tokens.length - 1] = s.handle;
                    setInput(`${tokens.join(" ")} `);
                  } else {
                    setInput(`${s.handle} `);
                  }
                  setShowMentions(false);
                }}
                className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-surface active:bg-surface"
              >
                <span className="shrink-0 text-[13.5px] font-semibold text-[#2563EB] dark:text-[#60A5FA]">
                  {s.handle}
                </span>
                <span className="min-w-0 flex-1 truncate text-[12.5px] text-foreground-subtle">
                  {s.label}
                </span>
              </button>
            ))}
          </div>
        ) : null}

        {/* Quoted Reply Bar integrated cleanly above Composer (Screenshot 3!) */}
        {replyTo ? (
          <div
            data-testid="bots-reply-quote-bar"
            className="pointer-events-auto mb-1.5 flex items-center justify-between gap-2 rounded-2xl border border-border/80 bg-card/98 px-3.5 py-2 text-[13px] shadow-xs"
          >
            <div className="flex min-w-0 items-center gap-2">
              <Reply className="size-3.5 shrink-0 text-foreground-subtle" />
              <span className="truncate text-foreground-subtle">
                “{replyTo.snippet}”
              </span>
            </div>
            <button
              type="button"
              onClick={() => setReplyTo(null)}
              aria-label="Cancel reply"
              className="flex size-6 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
            >
              <X className="size-3.5" />
            </button>
          </div>
        ) : null}

        {attachments.length > 0 ? (
          <div className="pointer-events-auto mb-1.5 flex gap-2 overflow-x-auto pb-1 no-scrollbar">
            {attachments.map((att, aIdx) => (
              <div
                key={aIdx}
                className="relative flex shrink-0 items-center gap-1.5 rounded-xl border border-border/80 bg-card px-2 py-1 text-[11px]"
              >
                {att.dataUrl &&
                (att.mimeType?.startsWith("image/") ||
                  att.dataUrl.startsWith("data:image/")) ? (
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
                    className="flex items-center text-primary"
                  >
                    <Paperclip className="size-3.5" />
                  </button>
                )}
                <span className="max-w-[100px] truncate text-foreground">{att.name}</span>
                {att.dataUrl &&
                (att.mimeType?.startsWith("image/") ||
                  att.dataUrl.startsWith("data:image/")) ? (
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
                {att.markupNotes && att.markupNotes.length > 0 ? (
                  <span className="rounded-full bg-orange-500/20 px-1.5 text-[10px] font-bold text-orange-500">
                    {att.markupNotes.length} pin
                  </span>
                ) : null}
                <button
                  type="button"
                  onClick={() =>
                    setAttachments((prev) => prev.filter((_, idx) => idx !== aIdx))
                  }
                  className="text-foreground-subtle hover:text-red-500"
                >
                  <X className="size-3" />
                </button>
              </div>
            ))}
          </div>
        ) : null}

        {/* Per-Bot Workspace / Project Picker Strip right above Composer (Screenshots 10–11) */}
        <div className="pointer-events-auto mb-1.5 flex items-center justify-between gap-2 px-1">
          <BotWorkspacePicker
            workspacePath={bot.workspacePath}
            workspaceName={bot.workspaceName}
            disabled={bot.paused}
            onSelectWorkspace={handleWorkspaceChange}
          />
        </div>

        <div className="pointer-events-auto relative rounded-[24px] border border-border/80 bg-card/96 px-3 pt-2.5 pb-2 shadow-[0_6px_24px_-6px_rgba(0,0,0,0.12)] backdrop-blur-md">
          {/* Synchronized Compact Keyboard-Safe `+` Popover */}
          <BotPlusActionMenu
            open={quickOpen}
            onClose={() => setQuickOpen(false)}
            onAttachFiles={() => fileInputRef.current?.click()}
            onAttachImages={() => imageInputRef.current?.click()}
            onPasteClipboard={() => void handlePasteFromClipboardMenu()}
            onOpenSkills={() => onOpenProfile("skills")}
            onOpenConnectors={() =>
              onOpenConnectors ? onOpenConnectors() : onOpenProfile("apps")
            }
            testId="bots-quick-actions-popover"
            itemPrefix="bots-quick"
          />

          {(() => {
            const hasUrlInInput = /https?:\/\//i.test(input);
            const composerUrlStyle = resolveBotLinkStyle(
              {
                surface: "inline",
                accentMode: appearance.accentMode,
                botColor: bot.avatarColor,
              },
              false,
            );
            const syncMirrorScroll = (el?: HTMLInputElement | null) => {
              const target = el ?? composerInputRef.current;
              const mirror = composerMirrorInnerRef.current;
              if (target && mirror) {
                mirror.style.transform = `translateX(${-target.scrollLeft}px)`;
              }
            };
            return (
              <div className="relative w-full">
                {hasUrlInInput ? (
                  <div
                    aria-hidden="true"
                    data-testid="bots-chat-input-url-mirror"
                    className="pointer-events-none select-none absolute inset-0 overflow-hidden whitespace-pre px-1 pb-1.5 text-[15px] leading-normal"
                  >
                    <span
                      ref={composerMirrorInnerRef}
                      className="inline-block"
                      style={{
                        transform: `translateX(${-(composerInputRef.current?.scrollLeft ?? 0)}px)`,
                      }}
                    >
                      {tokenizeTextWithUrls(input).map((tok, idx) =>
                        tok.kind === "url" ? (
                          <span
                            key={idx}
                            data-testid="bots-chat-input-url-token"
                            className={composerUrlStyle.className}
                            style={composerUrlStyle.style}
                          >
                            {tok.text}
                          </span>
                        ) : (
                          <span key={idx} className="text-foreground">
                            {tok.text}
                          </span>
                        ),
                      )}
                    </span>
                  </div>
                ) : null}
                <input
                  ref={composerInputRef}
                  type="text"
                  spellCheck={appearance.spellCheck}
                  value={input}
                  disabled={bot.paused}
                  onPaste={handleComposerPaste}
                  onScroll={(e) => syncMirrorScroll(e.currentTarget)}
                  onKeyUp={(e) => syncMirrorScroll(e.currentTarget)}
                  onSelect={(e) => syncMirrorScroll(e.currentTarget)}
                  onClick={(e) => syncMirrorScroll(e.currentTarget)}
                  onChange={(e) => {
                    const val = e.target.value;
                    setInput(val);
                    setSlashActiveIdx(0);
                    const lastTok = val.split(/\s+/).pop() ?? "";
                    setShowMentions(lastTok.startsWith("@"));
                    if (val.trimStart().startsWith("/")) setQuickOpen(false);
                    requestAnimationFrame(() => syncMirrorScroll());
                  }}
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
                          handleSelectSlashCommand(picked);
                          return;
                        }
                      }
                      if (e.key === "Escape") {
                        e.preventDefault();
                        setInput("");
                        return;
                      }
                    }
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      void handleSend();
                    } else if (e.key === "ArrowUp" && userPrompts.length > 0 && !input.includes("\n")) {
                      const nextIdx =
                        historyCursor < 0 ? userPrompts.length - 1 : Math.max(0, historyCursor - 1);
                      const recalled = userPrompts[nextIdx];
                      if (recalled !== undefined) {
                        e.preventDefault();
                        setHistoryCursor(nextIdx);
                        setInput(recalled);
                      }
                    } else if (e.key === "ArrowDown" && historyCursor >= 0) {
                      e.preventDefault();
                      if (historyCursor >= userPrompts.length - 1) {
                        setHistoryCursor(-1);
                        setInput("");
                      } else {
                        const nextIdx = historyCursor + 1;
                        setHistoryCursor(nextIdx);
                        setInput(userPrompts[nextIdx] ?? "");
                      }
                    }
                  }}
                  placeholder={
                    bot.paused
                      ? "Bot is paused..."
                      : replyTo
                        ? "Reply..."
                        : sending
                          ? "Queue next task (runs after current)..."
                          : `Ask ${bot.name}...`
                  }
                  data-testid="bots-chat-input"
                  style={{
                    caretColor:
                      appearance.accentMode === "bot_color"
                        ? resolvedVoiceAccent
                        : "#2563EB",
                  }}
                  className={`relative z-10 w-full bg-transparent px-1 pb-1.5 text-[15px] leading-normal placeholder:text-foreground-subtle/75 outline-none disabled:opacity-50 ${
                    hasUrlInInput
                      ? "text-transparent selection:bg-[#2563EB]/25 selection:text-transparent"
                      : "text-foreground"
                  }`}
                />
              </div>
            );
          })()}

          <div className="flex items-center justify-between gap-2 pt-0.5">
            <div className="flex min-w-0 items-center gap-1.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.9 }}
                onClick={() => setQuickOpen((v) => !v)}
                aria-label="Quick actions"
                className="flex size-8 shrink-0 items-center justify-center rounded-full bg-surface text-foreground"
              >
                <Plus className={`size-4 transition-transform duration-150 ${quickOpen ? "rotate-45" : ""}`} />
              </motion.button>

              <BotComposerModelEffortTrigger
                catalog={modelsCatalog}
                modelOverride={composerModelOverride}
                effortLevel={composerEffortLevel}
                disabled={bot.paused}
                onSelectModel={(nextM, nextE) => void handleComposerModelChange(nextM, nextE)}
                onSelectEffort={(nextE) => void handleComposerEffortChange(nextE)}
                onRefreshCatalog={refreshModelsCatalog}
              />
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              {!voiceCallActive ? (
                <button
                  type="button"
                  disabled={bot.paused}
                  onClick={() => void handleVoiceDictation()}
                  aria-label="Voice input (STT)"
                  data-testid="bots-chat-voice-btn"
                  className={`flex size-8.5 shrink-0 items-center justify-center rounded-full transition-colors disabled:opacity-40 ${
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
                  disabled={bot.paused}
                  onClick={handleStartVoiceCall}
                  aria-label="Start voice chat"
                  data-testid="bots-chat-call-btn"
                  style={
                    !input.trim() && attachments.length === 0 && !sending
                      ? {
                          backgroundColor: resolvedVoiceAccent,
                          color:
                            appearance.accentMode === "bot_color" && themedBubbleLight
                              ? "#111114"
                              : "#FFFFFF",
                        }
                      : undefined
                  }
                  className={`flex size-8.5 shrink-0 items-center justify-center rounded-full transition-colors disabled:opacity-40 ${
                    !input.trim() && attachments.length === 0 && !sending
                      ? "shadow-[0_3px_12px_-2px_rgba(37,99,235,0.45)]"
                      : "border border-border/80 bg-surface text-foreground shadow-2xs hover:bg-surface/80 dark:bg-white/12"
                  }`}
                >
                  <VoiceWaveActionIcon className="size-[17px]" />
                </motion.button>
              ) : null}

              {input.trim() || attachments.length > 0 ? (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.9 }}
                  disabled={bot.paused}
                  onClick={() => void handleSend()}
                  aria-label={sending ? "Queue next task" : "Send message"}
                  data-testid="bots-chat-send"
                  style={{
                    backgroundColor: resolvedVoiceAccent,
                    color:
                      appearance.accentMode === "bot_color" && themedBubbleLight
                        ? "#111114"
                        : "#FFFFFF",
                  }}
                  className={`flex size-8.5 shrink-0 items-center justify-center rounded-full shadow-[0_3px_12px_-2px_rgba(37,99,235,0.35)] transition-[opacity,transform] hover:opacity-92 disabled:opacity-40 ${
                    sendPressed ? "bot-send-press" : ""
                  }`}
                >
                  <ArrowUp className="size-4.5 stroke-[2.25]" />
                </motion.button>
              ) : sending ? (
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.9 }}
                  onClick={() => void handleStopRun()}
                  aria-label="Stop running Bot"
                  data-testid="bots-chat-stop"
                  className="flex size-8.5 shrink-0 items-center justify-center rounded-full border border-border/80 bg-surface shadow-2xs transition-colors hover:bg-rose-500/12 dark:bg-white/12"
                >
                  <Square className="size-3 rounded-[2px] fill-rose-500 text-rose-500" />
                </motion.button>
              ) : null}
            </div>
          </div>
        </div>
        </>
        )}
      </div>

      {/* Full-Screen Live Voice Conversation & Settings View (Images 9, 13 + drag handle expand) */}
      <BotVoiceFullScreenSheet
        open={voiceFullScreenMode !== null}
        initialMode={voiceFullScreenMode ?? "conversation"}
        bot={bot}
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

      {/* Universal Rich File & Image Viewer with Preview/Source/Info Toggle + Expandable ^/v Live Session Chat Drawer */}
      <BotUniversalFileViewerModal
        file={viewerFile}
        galleryImages={displayMessages.flatMap((m) =>
          (m.attachments ?? [])
            .filter(
              (a) =>
                Boolean(a.dataUrl) &&
                (a.mimeType?.startsWith("image/") || a.dataUrl!.startsWith("data:image/")),
            )
            .map((a) => ({ dataUrl: a.dataUrl!, name: a.name })),
        )}
        bot={bot}
        messages={displayMessages}
        sending={sending}
        liveStatus={liveStatus}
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
          await handleSend(text, extraAtts);
        }}
        onStopRun={() => void handleStopRun()}
        onStartVoiceCall={handleStartVoiceCall}
        onExpandVoiceFullScreen={() => {
          setViewerFile(null);
          setVoiceFullScreenMode("conversation");
        }}
        onToggleVoiceMute={handleToggleVoiceMute}
        onEndVoiceCall={handleEndVoiceCall}
        onAttachFile={() => fileInputRef.current?.click()}
      />

      {/* Past Voice Call Transcript Inspector Sheet */}
      <VoiceCallRecordSheet
        record={inspectCallRecord}
        bot={bot}
        onClose={() => setInspectCallRecord(null)}
        onRate={handleRateVoiceRecord}
      />

      {/* Grok-grade Image Markup & Numbered Pin Annotator Modal */}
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

      {/* Rename Modal ("Rename" — preserves stable bot_key) */}
      <AnimatePresence>
        {renameOpen ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-5 backdrop-blur-xs"
            onClick={() => setRenameOpen(false)}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94, y: 12 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94 }}
              transition={botSprings.snappy}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-rename-modal"
              className="w-full max-w-sm rounded-3xl border border-border bg-card p-5 shadow-2xl space-y-4"
            >
              <div>
                <h3 className="text-base font-semibold text-foreground">Rename Bot</h3>
                <p className="mt-1 text-xs text-foreground-subtle">
                  Stable key (<code className="font-mono">{bot.botKey}</code>), memories, schedules, and chat history are preserved.
                </p>
              </div>
              <input
                type="text"
                autoFocus
                value={renameDraft}
                onChange={(e) => setRenameDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleRenameSubmit();
                }}
                data-testid="bots-rename-input"
                className="w-full rounded-2xl border border-border bg-background px-3.5 py-2.5 text-sm text-foreground outline-none focus:border-foreground/50"
              />
              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setRenameOpen(false)}
                  className="rounded-full px-4 py-2 text-xs font-medium text-foreground-subtle"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={() => void handleRenameSubmit()}
                  data-testid="bots-rename-confirm"
                  className="rounded-full bg-violet-600 px-4 py-2 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                >
                  Save name
                </button>
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Share as Template Modal ("Share as template...") */}
      <AnimatePresence>
        {shareData ? (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-50 flex items-end sm:items-center justify-center bg-black/55 p-4 backdrop-blur-xs"
            onClick={() => setShareData(null)}
          >
            <motion.div
              initial={{ opacity: 0, y: 24, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 16 }}
              transition={botSprings.sheet}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-share-template-modal"
              className="w-full max-w-md rounded-3xl border border-border bg-card p-5 shadow-2xl space-y-3.5"
            >
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <ShieldCheck className="size-5 text-emerald-500" />
                  <h3 className="text-base font-semibold text-foreground">
                    Share as template
                  </h3>
                </div>
                <button
                  type="button"
                  onClick={() => setShareData(null)}
                  className="rounded-full p-1 text-foreground-subtle"
                >
                  <X className="size-4" />
                </button>
              </div>
              <p className="text-xs text-foreground-subtle leading-relaxed">
                Exports only the Bot blueprint (Soul, Rules, suggested Apps/Plugins, and sample schedules). All chat history, personal memories, and OAuth tokens are automatically stripped.
              </p>
              <div className="flex flex-wrap gap-1.5">
                {shareData.leftOut.map((item, idx) => (
                  <span
                    key={idx}
                    className="rounded-full bg-emerald-500/12 px-2.5 py-0.5 text-[10px] font-medium text-emerald-500"
                  >
                    Stripped: {item.field} ({item.reason})
                  </span>
                ))}
              </div>
              <pre className="max-h-48 overflow-auto rounded-2xl border border-border/70 bg-background p-3 font-mono text-[11px] text-foreground-subtle">
                {shareData.shareJson}
              </pre>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(shareData.shareJson);
                    setCopiedShare(true);
                  }}
                  data-testid="bots-share-copy-btn"
                  className="flex w-full items-center justify-center gap-2 rounded-full bg-violet-600 py-2.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                >
                  <Copy className="size-3.5" />
                  {copiedShare ? "Copied JSON!" : "Copy JSON"}
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const res = await botsApi.exportCrewmateZip(bot.id);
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
                    } catch (err) {
                      setErrorBanner(err instanceof Error ? err.message : String(err));
                    }
                  }}
                  data-testid="bots-share-zip-btn"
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
      {/* Clean Bot Profile Overview & Edit Bot Sheet (Images 2 & 3) */}
      <BotProfileOverviewSheet
        open={profileOverviewOpen}
        detail={detail}
        onClose={() => setProfileOverviewOpen(false)}
        onDetailChange={onDetailChange}
        onOpenLibrary={() => {
          setProfileOverviewOpen(false);
          setLibraryOpen(true);
        }}
        onOpenConnectors={onOpenConnectors}
        onOpenAdvancedTab={(tab) => {
          setProfileOverviewOpen(false);
          onOpenProfile(tab);
        }}
        onRequestShareTemplate={() => setShareConfirmOpen(true)}
        onRequestDelete={() => {
          setProfileOverviewOpen(false);
          setDeleteConfirmOpen(true);
        }}
      />

      {/* Dedicated Full-Screen Library View (Image 5) */}
      <BotLibrarySheet
        open={libraryOpen}
        detail={detail}
        onClose={() => setLibraryOpen(false)}
        onDetailChange={onDetailChange}
        onOpenImage={(img) => {
          setLibraryOpen(false);
          setViewerFile({ name: img.name, mimeType: "image/png", dataUrl: img.dataUrl });
        }}
        onOpenFile={(nextFile) => {
          setLibraryOpen(false);
          setViewerFile(nextFile);
        }}
      />

      {/* Share as Template Confirmation (Image 6) */}
      <ShareAsTemplateConfirmModal
        open={shareConfirmOpen}
        busy={creatingTemplateDraft}
        onCancel={() => setShareConfirmOpen(false)}
        onContinue={() => void handleConfirmCreateTemplateDraft()}
      />

      {/* Create Share Link Confirmation (Image 7) */}
      <CreateShareLinkConfirmModal
        open={Boolean(publishConfirmTemplate)}
        busy={publishingTemplate}
        onCancel={() => setPublishConfirmTplId(null)}
        onConfirmShare={() => void handleConfirmPublishTemplate()}
      />

      {/* Template Details Sheet with Instructions / Memories / Skills Drill-Down (Images 10–13) */}
      <BotTemplateDetailsSheet
        template={inspectTemplate}
        onClose={() => setInspectTemplateId(null)}
        onRequestPublish={(tpl) => setPublishConfirmTplId(tpl.id)}
        onUnpublish={handleUnpublishTemplate}
        onDelete={handleDeleteTemplate}
        onCopyLink={handleCopyTemplateLink}
      />

      {/* Long-Press Spotlight Context Menu + Emoji Reaction Pill + 2-Page Emoji Picker (Screenshots 5-10) */}
      <BotMessageContextMenu
        target={contextMenuTarget}
        botAccentColor={bot.avatarColor || "#7C3AED"}
        onClose={() => setContextMenuTarget(null)}
        onReact={(msg, emo) => void handleReactToMessage(msg, emo, true)}
        onReply={handleReplyToTarget}
        onMarkUnread={async () => {
          try {
            await botsApi.markUnread(bot.id);
            showToast("Marked as unread");
          } catch {
            showToast("Unable to mark unread");
          }
        }}
        onCopyText={(txt) => void handleCopyMessageText(txt)}
        onCopyImage={(att) => void handleCopyOrSaveImage(att, "copy")}
        onSaveImage={(att) => void handleCopyOrSaveImage(att, "save")}
        onShareFile={(att) => void handleShareAttachment(att)}
        onCopyRequestId={(reqId) => {
          void copyTextReliably(reqId);
          showToast("Copied request ID");
        }}
        onReport={(msg) => {
          setFeedbackEditingId(msg.id);
          setFeedbackNote(msg.feedback?.correctionNote ?? "");
          showToast("Add a note below to improve this Bot");
        }}
      />

      {/* Crisp Action Toast Feedback Pill */}
      <AnimatePresence>
        {toastMsg ? (
          <motion.div
            key="bot-chat-toast"
            initial={{ opacity: 0, y: 12, scale: 0.95 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.95 }}
            data-testid="bots-chat-toast"
            className="pointer-events-none fixed bottom-36 left-1/2 z-[195] -translate-x-1/2 rounded-full border border-border/80 bg-card/96 px-4 py-2 text-[13px] font-medium text-foreground shadow-[0_12px_30px_-8px_rgba(0,0,0,0.18)] backdrop-blur-xl"
          >
            {toastMsg}
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Delete Bot Confirmation Modal (Image 1 -> Delete) */}
      <AnimatePresence>
        {deleteConfirmOpen ? (
          <motion.div
            key="delete-bot-confirm-backdrop"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[150] flex items-center justify-center bg-black/45 px-6 backdrop-blur-[2px]"
            onClick={() => {
              if (!deletingBot) setDeleteConfirmOpen(false);
            }}
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.94, y: 10 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94, y: 8 }}
              transition={botSprings.snappy}
              onClick={(e) => e.stopPropagation()}
              data-testid="bots-delete-confirm-modal"
              className="w-full max-w-[330px] rounded-[28px] border border-border/75 bg-card p-6 shadow-2xl"
            >
              <h3 className="text-[19px] font-semibold tracking-tight text-foreground">
                Delete {bot.name}?
              </h3>
              <p className="mt-2.5 text-[14.5px] leading-[1.52] text-foreground-subtle">
                This permanently deletes this Bot along with its conversation history, memories,
                and routines.
              </p>
              <div className="mt-6 flex items-center justify-end gap-5">
                <button
                  type="button"
                  disabled={deletingBot}
                  onClick={() => setDeleteConfirmOpen(false)}
                  data-testid="bots-delete-cancel"
                  className="text-[15px] font-medium text-foreground-subtle hover:text-foreground"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={deletingBot}
                  onClick={() => void handleConfirmDeleteBot()}
                  data-testid="bots-delete-confirm"
                  className="text-[15px] font-semibold text-red-500 hover:opacity-80 disabled:opacity-40"
                >
                  {deletingBot ? "Deleting..." : "Delete"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}
