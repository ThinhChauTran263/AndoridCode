/**
 * Rich Chat Cards, Upgraded Editable Draft Cards (Image 6), Weather 5-Day Bar Forecast (Image 5),
 * Google Maps Places Cards (Image 9), Product Comparison Carousel (Images 4 & 5),
 * Flight / Hotel / Order / Call Cards & Interactive Voice Memo Player.
 */
import { useEffect, useMemo, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  Check,
  ChevronDown,
  CloudRain,
  CloudSun,
  Copy,
  ExternalLink,
  Hotel,
  Mail,
  MapPin,
  Package,
  Pause,
  Phone,
  Plane,
  Play,
  Send,
  ShoppingBag,
  Star,
  Sun,
  Trash2,
} from "lucide-react";
import {
  botsApi,
  type BotDetailResponse,
  type BotOutboundDraft,
  type SmartEntityItem,
} from "./botsRpc.js";
import {
  BotOutputDestinationPill,
  type ParsedEmailDraftForm,
} from "./BotInteractiveForms.js";
import {
  CarRentalCard,
  CartAndOrderCard,
  InlineChartCard,
  InlineDiagramCard,
  InlineFileAttachmentCard,
  InlineVideoCard,
  RestaurantReservationCard,
  XPostDisplayCard,
} from "./BotExtendedCards.js";
import { botSprings } from "./motionTokens.js";

function openSafeLink(url: string) {
  const win = window as unknown as { AndroidCodeBridge?: { openExternal?: (u: string) => void } };
  if (win.AndroidCodeBridge?.openExternal && (url.startsWith("http://") || url.startsWith("https://"))) {
    win.AndroidCodeBridge.openExternal(url);
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

// ── 1. Upgraded Grok-Style Editable Email / Outbound Draft Card (Image 6!) ───

function EditableDraftCardSurface({
  channel,
  xMode,
  replyTo,
  initialFrom,
  initialTo,
  initialCc,
  initialSubject,
  initialBody,
  initialSignature,
  testId,
  busy,
  onSend,
  onSave,
  onDiscard,
  onDisableDrafts,
}: {
  channel: string;
  xMode?: "post" | "reply" | "dm";
  replyTo?: string;
  initialFrom?: string;
  initialTo: string;
  initialCc?: string;
  initialSubject: string;
  initialBody: string;
  initialSignature?: string;
  testId?: string;
  busy?: boolean;
  onSend: (draft: { to: string; cc: string; subject: string; body: string }) => Promise<void> | void;
  onSave?: (draft: { to: string; cc: string; subject: string; body: string }) => Promise<void> | void;
  onDiscard: () => Promise<void> | void;
  onDisableDrafts?: () => Promise<void> | void;
}) {
  const [to, setTo] = useState(initialTo);
  const [cc, setCc] = useState(initialCc ?? "");
  const [subject, setSubject] = useState(initialSubject);
  const [body, setBody] = useState(initialBody);
  const [showSig, setShowSig] = useState(Boolean(initialSignature));
  const [menuOpen, setMenuOpen] = useState(false);
  const [copied, setCopied] = useState(false);

  const isEmail = channel.toLowerCase() === "email" || channel.toLowerCase() === "gmail";
  const isX = channel.toLowerCase() === "x" || channel.toLowerCase() === "twitter";

  const fullBody = showSig && initialSignature ? `${body}\n\n${initialSignature}` : body;

  return (
    <div
      data-testid={testId}
      className="bot-card-in relative w-full max-w-[96%] rounded-[24px] border border-border/80 bg-card p-4 shadow-[0_4px_18px_-4px_rgba(0,0,0,0.08)] space-y-2.5"
    >
      {/* Header matching Image 6: subtle Mail / X Post / X Reply / X Chat DM badge */}
      <div className="flex items-center justify-between gap-2">
        <span className="flex items-center gap-2 text-[13px] font-medium text-foreground-subtle">
          {isX ? (
            <span className="flex size-4.5 items-center justify-center rounded-full bg-violet-600 text-[10px] font-bold text-white dark:bg-violet-500">
              𝕏
            </span>
          ) : (
            <Mail className="size-4 text-foreground-subtle" />
          )}
          {isEmail
            ? "Mail"
            : isX
              ? xMode === "reply"
                ? `X Reply${replyTo ? ` · @${replyTo.replace(/^@/, "")}` : ""}`
                : xMode === "dm"
                  ? `X Chat${to ? ` · @${to.replace(/^@/, "")}` : ""}`
                  : "X Post Draft"
              : `${channel.toUpperCase()} Draft`}
        </span>
        <div className="flex items-center gap-1.5">
          {isX && xMode !== "dm" ? (
            <span
              className={`rounded-full px-2 py-0.5 font-mono text-[10.5px] font-semibold tabular-nums ${
                body.length > 280
                  ? "bg-red-500/14 text-red-500"
                  : "bg-surface text-foreground-subtle"
              }`}
            >
              {280 - body.length}
            </span>
          ) : null}
          {copied ? (
            <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/14 px-2 py-0.5 text-[11px] font-medium text-emerald-600 dark:text-emerald-400">
              <Check className="size-3" /> Copied
            </span>
          ) : null}
        </div>
      </div>

      {/* Inline Editable Bold Subject */}
      {isEmail ? (
        <input
          type="text"
          value={subject}
          onChange={(e) => setSubject(e.target.value)}
          placeholder="Subject"
          className="w-full bg-transparent text-[15.5px] font-semibold text-foreground placeholder:text-foreground-subtle/60 outline-none"
        />
      ) : null}

      {/* Hairline-separated From / To / Cc rows matching Image 6 */}
      {!isX ? (
        <div className="divide-y divide-border/55 border-y border-border/55 text-[13.5px]">
          {initialFrom ? (
            <div className="flex items-center gap-2.5 py-2">
              <span className="w-10 shrink-0 text-foreground-subtle">From</span>
              <span className="min-w-0 flex-1 truncate text-foreground">{initialFrom}</span>
            </div>
          ) : null}
          <div className="flex items-center gap-2.5 py-2">
            <span className="w-10 shrink-0 text-foreground-subtle">To</span>
            <input
              type="text"
              value={to}
              onChange={(e) => setTo(e.target.value)}
              placeholder="name@example.com"
              className="min-w-0 flex-1 bg-transparent text-foreground placeholder:text-foreground-subtle/50 outline-none"
            />
          </div>
          {isEmail ? (
            <div className="flex items-center gap-2.5 py-2">
              <span className="w-10 shrink-0 text-foreground-subtle">Cc</span>
              <input
                type="text"
                value={cc}
                onChange={(e) => setCc(e.target.value)}
                placeholder="name@example.com"
                className="min-w-0 flex-1 bg-transparent text-foreground placeholder:text-foreground-subtle/45 outline-none"
              />
            </div>
          ) : null}
        </div>
      ) : null}

      {/* Directly Editable Body */}
      <textarea
        rows={Math.max(3, Math.min(8, body.split("\n").length + 1))}
        value={body}
        onChange={(e) => setBody(e.target.value)}
        placeholder="Write your message..."
        className="w-full resize-none bg-transparent text-[14px] leading-relaxed text-foreground outline-none"
      />

      {/* Optional Signature & Toggle matching Image 6 */}
      {initialSignature ? (
        <div className="space-y-1 pt-0.5 text-[13px]">
          {showSig ? (
            <div className="font-semibold text-foreground">{initialSignature}</div>
          ) : null}
          <button
            type="button"
            onClick={() => setShowSig((v) => !v)}
            className="text-[12.5px] text-foreground-subtle underline underline-offset-2 hover:text-foreground"
          >
            {showSig ? "Remove signature" : "Add signature"}
          </button>
        </div>
      ) : null}

      {/* Bottom Right Action Row: Discard + Split Dark `Send ▾` pill (Image 6!) */}
      <div className="relative flex items-center justify-end gap-3 pt-1">
        <button
          type="button"
          disabled={busy}
          onClick={() => void onDiscard()}
          className="px-2 py-1.5 text-[13.5px] font-medium text-foreground-subtle hover:text-red-500 disabled:opacity-45"
        >
          Discard
        </button>

        <div className="inline-flex items-center overflow-hidden rounded-full bg-violet-600 text-white shadow-sm dark:bg-violet-500">
          <button
            type="button"
            disabled={busy}
            onClick={() => void onSend({ to, cc, subject, body: fullBody })}
            className="px-4 py-1.5 text-[13.5px] font-semibold active:opacity-80 disabled:opacity-50"
          >
            {isX ? "Post" : "Send"}
          </button>
          <span className="h-4 w-px bg-background/20" />
          <button
            type="button"
            disabled={busy}
            aria-label="More send options"
            onClick={() => setMenuOpen((v) => !v)}
            className="px-2.5 py-1.5 active:opacity-80"
          >
            <ChevronDown className="size-3.5" />
          </button>
        </div>

        <AnimatePresence>
          {menuOpen ? (
            <motion.div
              initial={{ opacity: 0, y: 6, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 4, scale: 0.96 }}
              transition={botSprings.snappy}
              className="absolute right-0 bottom-11 z-30 w-48 overflow-hidden rounded-2xl border border-border/80 bg-card p-1.5 shadow-xl"
            >
              <button
                type="button"
                onClick={() => {
                  setMenuOpen(false);
                  void navigator.clipboard?.writeText(
                    `${subject ? `Subject: ${subject}\n` : ""}${to ? `To: ${to}\n` : ""}\n${fullBody}`,
                  );
                  setCopied(true);
                  window.setTimeout(() => setCopied(false), 1600);
                }}
                className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-xs font-medium text-foreground hover:bg-surface"
              >
                <Copy className="size-3.5 text-foreground-subtle" /> Copy draft
              </button>
              {onSave ? (
                <button
                  type="button"
                  onClick={() => {
                    setMenuOpen(false);
                    void onSave({ to, cc, subject, body: fullBody });
                  }}
                  className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-xs font-medium text-foreground hover:bg-surface"
                >
                  <Check className="size-3.5 text-foreground-subtle" /> Save changes
                </button>
              ) : null}
              {isEmail && to.trim() ? (
                <button
                  type="button"
                  onClick={() => {
                    setMenuOpen(false);
                    const params = new URLSearchParams();
                    if (subject) params.set("subject", subject);
                    if (cc) params.set("cc", cc);
                    if (fullBody) params.set("body", fullBody);
                    openSafeLink(`mailto:${encodeURIComponent(to.trim())}?${params.toString()}`);
                  }}
                  className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-xs font-medium text-foreground hover:bg-surface"
                >
                  <ExternalLink className="size-3.5 text-foreground-subtle" /> Open in Mail app
                </button>
              ) : null}
              {onDisableDrafts ? (
                <button
                  type="button"
                  onClick={() => {
                    setMenuOpen(false);
                    void onDisableDrafts();
                  }}
                  className="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-xs font-medium text-foreground-subtle hover:bg-surface hover:text-foreground"
                >
                  <Trash2 className="size-3.5" /> Disable drafts for bot
                </button>
              ) : null}
            </motion.div>
          ) : null}
        </AnimatePresence>
      </div>
    </div>
  );
}

export function MarkdownDraftFormCard({
  draft,
  onNotifyBot,
}: {
  draft: ParsedEmailDraftForm;
  onNotifyBot: (msg: string) => void;
}) {
  const [status, setStatus] = useState<"editing" | "sent" | "discarded">("editing");

  if (status === "sent") {
    return (
      <div className="w-full max-w-[96%] rounded-[20px] border border-emerald-500/30 bg-card px-4 py-3 text-xs flex items-center justify-between">
        <span className="font-medium text-foreground">
          {draft.subject || (draft.channel === "x" ? "X Post" : "Email draft")}
        </span>
        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/14 px-2.5 py-0.5 text-[11px] font-semibold text-emerald-600 dark:text-emerald-400">
          <Check className="size-3" /> Sent
        </span>
      </div>
    );
  }
  if (status === "discarded") {
    return (
      <div className="inline-flex items-center rounded-full bg-surface px-3 py-1 text-xs text-foreground-subtle">
        Draft discarded
      </div>
    );
  }

  return (
    <EditableDraftCardSurface
      channel={draft.channel}
      xMode={draft.xMode}
      replyTo={draft.replyTo}
      initialFrom={draft.from}
      initialTo={draft.to ?? ""}
      initialCc={draft.cc ?? ""}
      initialSubject={draft.subject ?? ""}
      initialBody={draft.body}
      initialSignature={draft.signature}
      testId={`bot-md-draft-${draft.id}`}
      onSend={async ({ to, cc, subject, body }) => {
        if (draft.channel === "email" && to.trim()) {
          const params = new URLSearchParams();
          if (subject) params.set("subject", subject);
          if (cc) params.set("cc", cc);
          if (body) params.set("body", body);
          openSafeLink(`mailto:${encodeURIComponent(to.trim())}?${params.toString()}`);
        } else if (draft.channel === "x") {
          if (draft.xMode === "dm") {
            openSafeLink(`https://x.com/messages/compose?text=${encodeURIComponent(body)}`);
          } else {
            openSafeLink(`https://x.com/intent/tweet?text=${encodeURIComponent(body)}`);
          }
        }
        setStatus("sent");
        onNotifyBot(
          draft.channel === "x"
            ? draft.xMode === "dm"
              ? `Confirmed sending X Chat message to ${to || "recipient"}: "${body.slice(0, 90)}"`
              : draft.xMode === "reply"
                ? `Confirmed posting X reply${draft.replyTo ? ` to ${draft.replyTo}` : ""}: "${body.slice(0, 90)}"`
                : `Confirmed and posted X draft: "${body.slice(0, 90)}"`
            : `Confirmed sending email "${subject || "Untitled"}" to ${to || "recipient"}.`,
        );
      }}
      onDiscard={() => setStatus("discarded")}
    />
  );
}

export function OutboundDraftStack({
  botId,
  drafts,
  onDetailChange,
}: {
  botId: string;
  drafts: BotOutboundDraft[];
  onDetailChange: (next: BotDetailResponse) => void;
}) {
  const [busyId, setBusyId] = useState<string | null>(null);
  const activeDrafts = drafts.filter((d) => d.status === "draft");
  if (activeDrafts.length === 0) return null;

  return (
    <div className="space-y-2.5" data-testid="bots-outbound-draft-stack">
      {activeDrafts.length > 1 ? (
        <div className="flex items-center justify-between rounded-2xl border border-blue-500/35 bg-blue-500/10 px-3.5 py-2 text-xs">
          <span className="font-semibold text-blue-500">
            {activeDrafts.length} drafts awaiting review
          </span>
          <button
            type="button"
            disabled={busyId !== null}
            onClick={async () => {
              setBusyId("all");
              try {
                onDetailChange(await botsApi.sendAllOutboundDrafts(botId));
              } finally {
                setBusyId(null);
              }
            }}
            data-testid="bots-draft-send-all"
            className="inline-flex items-center gap-1 rounded-full bg-blue-500 px-3 py-1 text-[11px] font-semibold text-white"
          >
            <Send className="size-3" /> Send all
          </button>
        </div>
      ) : null}

      {activeDrafts.map((d) => (
        <EditableDraftCardSurface
          key={d.id}
          channel={d.channel}
          initialTo={d.recipient}
          initialSubject={d.subject}
          initialBody={d.body}
          testId={`bot-draft-card-${d.id}`}
          busy={busyId !== null}
          onSave={async ({ to, subject, body }) => {
            setBusyId(d.id);
            try {
              onDetailChange(
                await botsApi.updateOutboundDraft({
                  botId,
                  draftId: d.id,
                  recipient: to,
                  subject,
                  body,
                }),
              );
            } finally {
              setBusyId(null);
            }
          }}
          onSend={async ({ to, subject, body }) => {
            setBusyId(d.id);
            try {
              if (to !== d.recipient || subject !== d.subject || body !== d.body) {
                await botsApi.updateOutboundDraft({
                  botId,
                  draftId: d.id,
                  recipient: to,
                  subject,
                  body,
                });
              }
              onDetailChange(await botsApi.sendOutboundDraft(botId, d.id));
            } finally {
              setBusyId(null);
            }
          }}
          onDiscard={async () => {
            setBusyId(d.id);
            try {
              onDetailChange(await botsApi.discardOutboundDraft(botId, d.id));
            } finally {
              setBusyId(null);
            }
          }}
          onDisableDrafts={async () => {
            onDetailChange(
              await botsApi.updateSurpassSettings({
                botId,
                draftsEnabled: false,
              }),
            );
          }}
        />
      ))}
    </div>
  );
}

// ── 2. Smart Entity Action Chips ─────────────────────────────────────────────

export function SmartEntityActionChips({ entities }: { entities?: SmartEntityItem[] }) {
  if (!entities || entities.length === 0) return null;
  return (
    <div className="flex flex-wrap gap-1.5 pt-1">
      {entities.slice(0, 6).map((ent, idx) => {
        const href =
          ent.kind === "phone"
            ? `tel:${ent.value}`
            : ent.kind === "email"
              ? `mailto:${ent.value}`
              : ent.kind === "tracking"
                ? `https://www.google.com/search?q=${encodeURIComponent(ent.value)}`
                : ent.value;
        const Icon =
          ent.kind === "phone"
            ? Phone
            : ent.kind === "email"
              ? Mail
              : ent.kind === "tracking"
                ? Package
                : ExternalLink;
        return (
          <button
            key={`${ent.kind}-${idx}`}
            type="button"
            onClick={() => openSafeLink(href)}
            className="inline-flex items-center gap-1 rounded-full border border-border/75 bg-background/85 px-2.5 py-0.5 text-[11px] font-medium text-foreground hover:border-primary/45"
          >
            <Icon className="size-2.5 text-primary" />
            <span className="max-w-[160px] truncate">{ent.label}</span>
          </button>
        );
      })}
    </div>
  );
}

// ── 3. Inline Karaoke Voice Memo Player (verbatim GrokBot Chat-Hieu-ung `vm`) ──

const MEMO_BAR_HEIGHTS = Array.from(
  { length: 28 },
  (_, i) => 5 + Math.round(Math.abs(Math.sin(i * 1.7)) * 13 + ((i * 7) % 5)),
);

export function InlineVoiceMemoPlayer({
  isPlaying,
  rate,
  text,
  onTogglePlay,
  onCycleRate,
  onJumpToWord,
}: {
  isPlaying: boolean;
  rate: number;
  text?: string;
  onTogglePlay: () => void;
  onCycleRate: () => void;
  onJumpToWord?: (remainingText: string) => void;
}) {
  const words = useMemo(
    () =>
      (text ?? "")
        .replace(/\s+/g, " ")
        .trim()
        .split(" ")
        .filter(Boolean)
        .slice(0, 60),
    [text],
  );
  const totalSecs = Math.max(3, Math.round(words.length * 0.34));
  const [wordIdx, setWordIdx] = useState(0);
  const [transcriptOpen, setTranscriptOpen] = useState(true);

  useEffect(() => {
    if (!isPlaying || words.length === 0) return;
    setTranscriptOpen(true);
    const intervalMs = Math.max(110, Math.round(330 / Math.max(0.5, rate)));
    const id = window.setInterval(() => {
      setWordIdx((k) => (k < words.length ? k + 1 : k));
    }, intervalMs);
    return () => window.clearInterval(id);
  }, [isPlaying, rate, words.length]);

  useEffect(() => {
    setWordIdx(0);
  }, [text]);

  const progress = words.length > 0 ? Math.min(1, wordIdx / words.length) : 0;
  const litBars = Math.round(progress * MEMO_BAR_HEIGHTS.length);
  const remainingSecs = Math.max(0, totalSecs - Math.round(progress * totalSecs));
  const formattedTime = `0:${String(remainingSecs).padStart(2, "0")}`;

  return (
    <div
      data-testid="bot-inline-voice-memo"
      data-open={transcriptOpen && words.length > 0 ? "true" : "false"}
      className="bot-vm-card bot-card-in mt-1.5 flex w-fit max-w-[92%] flex-col rounded-[18px] border border-border/70 bg-surface/90 px-2 py-1.5 shadow-2xs"
    >
      <div className="flex items-center gap-2 pr-1">
        <button
          type="button"
          onClick={() => {
            if (!isPlaying && wordIdx >= words.length) setWordIdx(0);
            onTogglePlay();
          }}
          aria-label={isPlaying ? "Pause voice memo" : "Play voice memo"}
          className="flex size-8 shrink-0 items-center justify-center rounded-full text-foreground transition-colors hover:bg-foreground/12 active:scale-95"
        >
          {isPlaying ? <Pause className="size-3.5 fill-current" /> : <Play className="size-3.5 fill-current ml-0.5" />}
        </button>
        <div
          className="flex h-[22px] items-center gap-[2px] cursor-pointer"
          onClick={() => setTranscriptOpen((v) => !v)}
          title="Toggle karaoke transcript"
        >
          {MEMO_BAR_HEIGHTS.map((h, i) => (
            <span
              key={i}
              style={{ height: `${h}px` }}
              className={`block w-[2.5px] rounded-[2px] transition-colors duration-150 ${
                i < litBars ? "bg-foreground" : "bg-foreground/28"
              }`}
            />
          ))}
        </div>
        <span className="min-w-[32px] text-[12.5px] text-foreground-subtle tabular-nums">
          {formattedTime}
        </span>
        <button
          type="button"
          onClick={onCycleRate}
          className="h-[22px] rounded-[6px] bg-background/80 px-1.5 text-[11.5px] font-semibold text-foreground-subtle tabular-nums hover:text-foreground"
        >
          {rate}x
        </button>
      </div>

      {words.length > 0 ? (
        <div className="bot-vm-tr">
          <div className="min-h-0 overflow-hidden px-1.5 pt-1.5 pb-1 text-[14px] leading-[1.52]">
            {words.map((w, i) => (
              <span key={`${w}-${i}`}>
                <span
                  data-said={i < wordIdx ? "true" : "false"}
                  onClick={() => {
                    setWordIdx(i);
                    onJumpToWord?.(words.slice(i).join(" "));
                  }}
                  className="bot-vm-word"
                >
                  {w}
                </span>
                {i < words.length - 1 ? " " : ""}
              </span>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

// ── 4. Rich Weather / Google Maps Places / Product / Flight / Hotel / Order ──

function WeatherForecastCard({ data }: { data: Record<string, unknown> }) {
  const [expanded, setExpanded] = useState(false);
  const hourly = Array.isArray(data.hourly)
    ? (data.hourly as Array<Record<string, unknown>>)
    : [];
  const daily = Array.isArray(data.daily)
    ? (data.daily as Array<Record<string, unknown>>)
    : [];

  const visibleDays = expanded ? daily : daily.slice(0, 5);
  const minAll = daily.reduce((acc, d) => Math.min(acc, Number(d.low ?? 20)), 99);
  const maxAll = daily.reduce((acc, d) => Math.max(acc, Number(d.high ?? 36)), -99);
  const span = Math.max(1, maxAll - minAll);

  return (
    <div
      data-testid="bot-rich-weather-card"
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.07)] space-y-3"
    >
      {/* Top Current Summary */}
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2.5">
          <span className="flex size-10 items-center justify-center rounded-2xl bg-sky-500/12 text-sky-500">
            <CloudSun className="size-6" />
          </span>
          <div>
            <div className="text-[14.5px] font-semibold text-foreground">
              {String(data.location ?? "Weather")}
            </div>
            <div className="text-[12px] text-foreground-subtle">
              {String(data.condition ?? "Clear")}
              {data.rainChance ? ` · Rain ${String(data.rainChance)}` : ""}
            </div>
          </div>
        </div>
        <div className="text-[24px] font-semibold tracking-tight text-foreground tabular-nums">
          {String(data.temp ?? "")}
        </div>
      </div>

      {/* Scrollable Hourly Strip matching Image 5 */}
      {hourly.length > 0 ? (
        <div className="flex gap-3 overflow-x-auto pb-1 no-scrollbar border-y border-border/50 py-2.5">
          {hourly.map((h, i) => (
            <div key={i} className="flex shrink-0 flex-col items-center gap-1 min-w-[38px]">
              <span className="text-[11px] text-foreground-subtle">{String(h.time ?? "")}</span>
              {String(h.icon ?? "").includes("rain") ? (
                <CloudRain className="size-4 text-sky-500" />
              ) : String(h.icon ?? "").includes("sun") ? (
                <Sun className="size-4 text-amber-500" />
              ) : (
                <CloudSun className="size-4 text-sky-500" />
              )}
              <span className="text-[13px] font-semibold text-foreground tabular-nums">
                {String(h.temp ?? "")}
              </span>
            </div>
          ))}
        </div>
      ) : null}

      {/* Daily Forecast with Warm Temperature Gradient Range Bars (Image 5!) */}
      {visibleDays.length > 0 ? (
        <div className="space-y-1.5">
          <div className="text-[11.5px] font-medium text-foreground-subtle">Daily forecast</div>
          {visibleDays.map((d, i) => {
            const lo = Number(d.low ?? 24);
            const hi = Number(d.high ?? 34);
            const leftPct = Math.max(0, Math.min(82, ((lo - minAll) / span) * 100));
            const widthPct = Math.max(14, Math.min(100 - leftPct, ((hi - lo) / span) * 100));
            return (
              <div
                key={i}
                className={`flex items-center gap-2.5 rounded-xl px-2 py-1.5 text-[13px] ${
                  i === 0 ? "bg-surface/80 font-semibold" : ""
                }`}
              >
                <span className="w-11 shrink-0 text-foreground">{String(d.day ?? "")}</span>
                <CloudSun className="size-4 shrink-0 text-sky-500" />
                <span className="w-7 text-right text-foreground-subtle tabular-nums">{lo}°</span>
                <div className="relative h-1.5 flex-1 overflow-hidden rounded-full bg-surface">
                  <div
                    style={{
                      left: `${leftPct}%`,
                      width: `${widthPct}%`,
                      background: "linear-gradient(90deg, #F59E0B 0%, #F97316 55%, #EF4444 100%)",
                    }}
                    className="absolute top-0 bottom-0 rounded-full"
                  />
                </div>
                <span className="w-7 text-right font-medium text-foreground tabular-nums">
                  {hi}°
                </span>
              </div>
            );
          })}

          {daily.length > 5 ? (
            <button
              type="button"
              onClick={() => setExpanded((v) => !v)}
              className="inline-flex items-center gap-1 pt-0.5 text-[12px] font-medium text-foreground-subtle hover:text-foreground"
            >
              {expanded ? "Show less" : "Show more"}
              <ChevronDown
                className={`size-3.5 transition-transform ${expanded ? "rotate-180" : ""}`}
              />
            </button>
          ) : null}
        </div>
      ) : null}

      {data.source || data.updatedAt ? (
        <div className="flex items-center justify-between border-t border-border/50 pt-2 text-[11px] text-foreground-subtle">
          <span>{String(data.source ?? "Weather")}</span>
          <span>{String(data.updatedAt ?? "")}</span>
        </div>
      ) : null}
    </div>
  );
}

function PlacesListCard({ places }: { places: Array<Record<string, unknown>> }) {
  return (
    <div
      data-testid="bot-rich-places-card"
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.07)] space-y-3"
    >
      <div className="space-y-3">
        {places.map((p, idx) => {
          const name = String(p.name ?? "Place");
          const addr = String(p.address ?? "");
          const rating = p.rating ? String(p.rating) : "";
          const openStatus = String(p.openStatus ?? (p.isOpen === false ? "Closed" : "Open"));
          const hours = String(p.hours ?? p.closesAt ?? "");
          const category = String(p.category ?? "");
          const priceLevel = String(p.priceLevel ?? "");
          const imageUrl = typeof p.imageUrl === "string" ? p.imageUrl : "";
          const phone = String(p.phone ?? "");
          const isClosed = openStatus.toLowerCase().includes("close");

          return (
            <div
              key={idx}
              onClick={() =>
                openSafeLink(
                  `https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(
                    `${name} ${addr}`.trim(),
                  )}`,
                )
              }
              role="button"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  openSafeLink(
                    `https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(
                      `${name} ${addr}`.trim(),
                    )}`,
                  );
                }
              }}
              className="flex items-start gap-3 rounded-2xl p-1 -m-1 transition-colors hover:bg-surface/65 cursor-pointer"
            >
              {/* Rounded Square Thumbnail + Floating Dark ★ Rating Badge (Image 9!) */}
              <div className="relative size-[66px] shrink-0 overflow-hidden rounded-[14px] border border-border/60 bg-gradient-to-br from-emerald-500/20 via-sky-500/15 to-violet-500/20 flex items-center justify-center">
                {imageUrl ? (
                  <img src={imageUrl} alt={name} className="size-full object-cover" />
                ) : (
                  <MapPin className="size-6 text-emerald-600 dark:text-emerald-400" />
                )}
                {rating ? (
                  <span className="absolute right-1.5 bottom-1.5 inline-flex items-center gap-0.5 rounded-full bg-black/72 px-1.5 py-0.5 text-[10.5px] font-semibold text-white backdrop-blur-xs">
                    <Star className="size-2.5 fill-current" /> {rating}
                  </span>
                ) : null}
              </div>

              <div className="min-w-0 flex-1 space-y-0.5">
                <div className="truncate text-[14.5px] font-semibold text-foreground">{name}</div>
                <div className="flex flex-wrap items-center gap-1 text-[12.5px]">
                  <span
                    className={`font-medium ${
                      isClosed
                        ? "text-red-500"
                        : "text-emerald-600 dark:text-emerald-400"
                    }`}
                  >
                    {openStatus}
                  </span>
                  {hours ? <span className="text-foreground-subtle">· {hours}</span> : null}
                  {category ? <span className="text-foreground-subtle">· {category}</span> : null}
                </div>
                <div className="truncate text-[12.5px] text-foreground-subtle">
                  {priceLevel ? `${priceLevel} · ` : ""}
                  {addr}
                </div>
                {phone ? (
                  <div className="pt-1 flex gap-1.5">
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        openSafeLink(`tel:${phone}`);
                      }}
                      className="rounded-full bg-surface px-2.5 py-0.5 text-[11px] font-medium text-foreground"
                    >
                      Call
                    </button>
                  </div>
                ) : null}
              </div>
            </div>
          );
        })}
      </div>

      <div className="flex items-center justify-between border-t border-border/50 pt-2 text-[11.5px] font-medium text-foreground-subtle">
        <span>Google Maps</span>
        <button
          type="button"
          onClick={() => {
            const first = places[0];
            const q = first ? `${String(first.name ?? "")} ${String(first.address ?? "")}` : "";
            openSafeLink(`https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(q)}`);
          }}
          className="inline-flex items-center gap-1 text-foreground hover:underline"
        >
          Open Maps <ExternalLink className="size-3" />
        </button>
      </div>
    </div>
  );
}

function ProductComparisonCarousel({ products }: { products: Array<Record<string, unknown>> }) {
  return (
    <div
      data-testid="bot-rich-products-carousel"
      className="flex gap-2.5 overflow-x-auto pb-1 no-scrollbar"
    >
      {products.map((p, idx) => {
        const title = String(p.title ?? p.name ?? "Product");
        const price = String(p.price ?? "");
        const originalPrice = p.originalPrice ? String(p.originalPrice) : "";
        const badge = p.badge ? String(p.badge) : p.lowestPrice ? "Lowest price" : "";
        const vendor = String(p.vendor ?? p.store ?? "Store");
        const reason = String(p.reason ?? p.note ?? "");
        const url = p.url ? String(p.url) : "";
        const imageUrl = typeof p.imageUrl === "string" ? p.imageUrl : "";

        return (
          <div
            key={idx}
            onClick={() => {
              if (url) openSafeLink(url);
            }}
            role={url ? "button" : undefined}
            tabIndex={url ? 0 : undefined}
            className="bot-card-in flex w-[186px] shrink-0 flex-col justify-between overflow-hidden rounded-[22px] border border-border/80 bg-card p-2.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.07)] cursor-pointer transition-transform active:scale-[0.98]"
          >
            <div>
              {/* Product Image + Floating "Lowest price" Pill (Images 4 & 5!) */}
              <div className="relative mb-2.5 flex h-[112px] w-full items-center justify-center overflow-hidden rounded-[14px] bg-surface/80">
                {imageUrl ? (
                  <img src={imageUrl} alt={title} className="size-full object-contain p-1.5" />
                ) : (
                  <ShoppingBag className="size-8 text-foreground-subtle/60" />
                )}
                {badge ? (
                  <span className="absolute top-2 left-2 rounded-full bg-black/72 px-2 py-0.5 text-[10.5px] font-semibold text-white backdrop-blur-xs">
                    {badge}
                  </span>
                ) : null}
              </div>

              <div className="line-clamp-2 text-[13.5px] font-semibold leading-snug text-foreground">
                {title}
              </div>

              <div className="mt-1 flex flex-wrap items-baseline gap-1.5">
                {price ? (
                  <span className="text-[13.5px] font-semibold text-foreground tabular-nums">
                    {price}
                  </span>
                ) : null}
                {originalPrice ? (
                  <span className="text-[12px] text-foreground-subtle line-through tabular-nums">
                    {originalPrice}
                  </span>
                ) : null}
              </div>

              {reason ? (
                <p className="mt-0.5 line-clamp-2 text-[11.5px] text-foreground-subtle">
                  {reason}
                </p>
              ) : null}
            </div>

            <div className="mt-2.5 flex items-center justify-between gap-1.5 border-t border-border/50 pt-2">
              <span className="truncate text-[11.5px] font-medium text-foreground-subtle">
                {vendor}
              </span>
              {url ? <ExternalLink className="size-3 shrink-0 text-foreground-subtle" /> : null}
            </div>
          </div>
        );
      })}
    </div>
  );
}

export interface DeltaSummaryRow {
  label: string;
  detail?: string;
  delta?: string;
  tone?: "warning" | "positive" | "neutral";
}

/**
 * Dots-Style Minimal Structured Delta Summary Card (e.g., "Fuel price changes",
 * "Late turns at Denver"): crisp 3-column rows (label | range/transition | warm delta)
 * with subtle hairline dividers and a calm summary footer bar.
 */
export function StructuredDeltaSummaryCard({
  title,
  rows,
  footer,
  testId,
}: {
  title: string;
  rows: DeltaSummaryRow[];
  footer?: string;
  testId?: string;
}) {
  return (
    <div
      data-testid={testId ?? "bot-delta-summary-card"}
      className="bot-card-in w-full max-w-[96%] overflow-hidden rounded-[18px] border border-border/75 bg-card shadow-[0_6px_20px_-8px_rgba(0,0,0,0.08)]"
    >
      <div className="border-b border-border/55 px-4 py-2.5 text-[13.5px] font-semibold text-foreground">
        {title}
      </div>
      <div className="divide-y divide-border/50">
        {rows.map((row, rIdx) => {
          const deltaText = row.delta ?? "";
          const inferredTone =
            row.tone ??
            (deltaText.startsWith("-")
              ? "positive"
              : deltaText.startsWith("+")
                ? "warning"
                : "neutral");
          const deltaClass =
            inferredTone === "positive"
              ? "text-emerald-600 dark:text-emerald-400"
              : inferredTone === "warning"
                ? "text-amber-700 dark:text-amber-400"
                : "text-foreground";
          return (
            <div
              key={`${row.label}-${rIdx}`}
              className="flex items-center justify-between gap-2.5 px-3.5 py-2.5 text-[13px]"
            >
              <div className="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
                <span className="font-medium text-foreground">{row.label}</span>
                {row.detail ? (
                  <span className="whitespace-nowrap font-mono text-[11.5px] text-foreground-subtle tabular-nums">
                    {row.detail}
                  </span>
                ) : null}
              </div>
              {deltaText ? (
                <span
                  className={`shrink-0 whitespace-nowrap text-right text-[13px] font-semibold tabular-nums ${deltaClass}`}
                >
                  {deltaText}
                </span>
              ) : null}
            </div>
          );
        })}
      </div>
      {footer ? (
        <div className="border-t border-border/55 bg-surface/45 px-4 py-2 text-[12px] text-foreground-subtle">
          {footer}
        </div>
      ) : null}
    </div>
  );
}

/**
 * Extracts structured rich cards (` ```card:weather `, ` ```card:place(s) `,
 * ` ```card:product(s) `, ` ```card:flight `, ` ```card:hotel `, ` ```card:order `, ` ```card:call `,
 * ` ```card:summary `, ` ```card:delta `, ` ```card:destination `)
 * embedded in Bot replies and renders authentic interactive mobile cards.
 */
export function RichResultCardsFromMarkdown({
  content,
  onNotifyBot,
}: {
  content: string;
  onNotifyBot?: (msg: string) => void;
}) {
  const regex =
    /```card:(weather|place|places|product|products|flight|hotel|car_rental|restaurant|cart|order|call|x_post|chart|diagram|video|file|summary|delta|destination)\s*\n([\s\S]*?)```/gi;
  const cards: Array<{ kind: string; data: Record<string, unknown> }> = [];
  let match: RegExpExecArray | null;
  while ((match = regex.exec(content)) !== null) {
    const kind = (match[1] ?? "").toLowerCase();
    const rawJson = (match[2] ?? "").trim();
    try {
      const parsed = JSON.parse(rawJson) as Record<string, unknown>;
      cards.push({ kind, data: parsed });
    } catch {
      // ignore malformed card block
    }
  }
  if (cards.length === 0) return null;

  return (
    <div className="space-y-2.5 pt-1">
      {cards.map((c, idx) => {
        if (c.kind === "weather") {
          return <WeatherForecastCard key={idx} data={c.data} />;
        }
        if (c.kind === "places" || c.kind === "place") {
          const list = Array.isArray(c.data.places)
            ? (c.data.places as Array<Record<string, unknown>>)
            : Array.isArray(c.data.items)
              ? (c.data.items as Array<Record<string, unknown>>)
              : [c.data];
          return <PlacesListCard key={idx} places={list} />;
        }
        if (c.kind === "products" || c.kind === "product") {
          const list = Array.isArray(c.data.products)
            ? (c.data.products as Array<Record<string, unknown>>)
            : Array.isArray(c.data.items)
              ? (c.data.items as Array<Record<string, unknown>>)
              : [c.data];
          return <ProductComparisonCarousel key={idx} products={list} />;
        }
        if (c.kind === "flight") {
          return (
            <div
              key={idx}
              className="bot-card-in rounded-[20px] border border-border/80 bg-card p-3.5 shadow-xs space-y-2"
            >
              <div className="flex items-center justify-between">
                <span className="flex items-center gap-2 text-[14.5px] font-semibold text-foreground">
                  <Plane className="size-4 text-sky-500" />
                  {String(c.data.route ?? "Flight")}
                </span>
                <span className="text-[13px] font-semibold text-foreground tabular-nums">
                  {String(c.data.price ?? "")}
                </span>
              </div>
              <div className="text-xs text-foreground-subtle">
                {String(c.data.airline ?? "")} {c.data.flightNo ? `· ${String(c.data.flightNo)}` : ""}{" "}
                {c.data.time ? `· ${String(c.data.time)}` : ""}
              </div>
              {c.data.url ? (
                <button
                  type="button"
                  onClick={() => openSafeLink(String(c.data.url))}
                  className="rounded-full bg-violet-600 px-3.5 py-1 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                >
                  Book flight
                </button>
              ) : null}
            </div>
          );
        }
        if (c.kind === "hotel") {
          return (
            <div
              key={idx}
              className="bot-card-in rounded-[20px] border border-border/80 bg-card p-3.5 shadow-xs space-y-2"
            >
              <div className="flex items-center justify-between">
                <span className="flex items-center gap-2 text-[14.5px] font-semibold text-foreground">
                  <Hotel className="size-4 text-violet-500" />
                  {String(c.data.name ?? "Hotel")}
                </span>
                <span className="text-[13px] font-semibold text-foreground tabular-nums">
                  {String(c.data.price ?? "")}
                </span>
              </div>
              <div className="text-xs text-foreground-subtle">
                {c.data.rating ? `★ ${String(c.data.rating)} · ` : ""}
                {String(c.data.dates ?? "")} {c.data.room ? `· ${String(c.data.room)}` : ""}
              </div>
              {c.data.url ? (
                <button
                  type="button"
                  onClick={() => openSafeLink(String(c.data.url))}
                  className="rounded-full bg-violet-600 px-3.5 py-1 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                >
                  Reserve
                </button>
              ) : null}
            </div>
          );
        }
        if (c.kind === "x_post") {
          return <XPostDisplayCard key={idx} data={c.data} />;
        }
        if (c.kind === "car_rental") {
          return <CarRentalCard key={idx} data={c.data} onNotifyBot={onNotifyBot} />;
        }
        if (c.kind === "restaurant") {
          return <RestaurantReservationCard key={idx} data={c.data} onNotifyBot={onNotifyBot} />;
        }
        if (c.kind === "cart" || c.kind === "order") {
          return (
            <CartAndOrderCard
              key={idx}
              kind={c.kind === "cart" ? "cart" : "order"}
              data={c.data}
              onNotifyBot={onNotifyBot}
            />
          );
        }
        if (c.kind === "chart") {
          return <InlineChartCard key={idx} data={c.data} />;
        }
        if (c.kind === "diagram") {
          return <InlineDiagramCard key={idx} data={c.data} />;
        }
        if (c.kind === "video") {
          return <InlineVideoCard key={idx} data={c.data} />;
        }
        if (c.kind === "file") {
          return <InlineFileAttachmentCard key={idx} data={c.data} />;
        }
        if (c.kind === "summary" || c.kind === "delta") {
          const rawRows = Array.isArray(c.data.rows)
            ? (c.data.rows as Array<Record<string, unknown>>)
            : Array.isArray(c.data.items)
              ? (c.data.items as Array<Record<string, unknown>>)
              : [];
          const parsedRows: DeltaSummaryRow[] = rawRows.map((r) => ({
            label: String(r.label ?? r.name ?? r.key ?? ""),
            detail: r.detail
              ? String(r.detail)
              : r.range
                ? String(r.range)
                : r.from && r.to
                  ? `${String(r.from)} → ${String(r.to)}`
                  : undefined,
            delta: r.delta ? String(r.delta) : r.value ? String(r.value) : undefined,
            tone:
              r.tone === "positive" || r.tone === "warning" || r.tone === "neutral"
                ? r.tone
                : undefined,
          }));
          return (
            <StructuredDeltaSummaryCard
              key={idx}
              title={String(c.data.title ?? "Summary")}
              rows={parsedRows}
              footer={c.data.footer ? String(c.data.footer) : undefined}
            />
          );
        }
        if (c.kind === "destination") {
          const label = String(c.data.label ?? c.data.title ?? "Open destination");
          const brand = c.data.brand
            ? String(c.data.brand)
            : c.data.app
              ? String(c.data.app)
              : undefined;
          const url = c.data.url ? String(c.data.url) : undefined;
          return (
            <div key={idx} className="pt-0.5">
              <BotOutputDestinationPill
                brand={brand}
                label={label}
                url={url}
                onClick={url ? () => openSafeLink(url) : undefined}
              />
            </div>
          );
        }
        if (c.kind === "call") {
          const phone = String(c.data.phone ?? "");
          return (
            <div
              key={idx}
              className="bot-card-in rounded-[20px] border border-border/80 bg-card p-3.5 shadow-xs space-y-2"
            >
              <div className="flex items-center gap-2 text-[14.5px] font-semibold text-foreground">
                <Phone className="size-4 text-emerald-500" />
                {String(c.data.title ?? "Phone call")}
              </div>
              {c.data.summary ? (
                <div className="text-xs text-foreground-subtle">{String(c.data.summary)}</div>
              ) : null}
              {phone ? (
                <button
                  type="button"
                  onClick={() => openSafeLink(`tel:${phone}`)}
                  className="rounded-full bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-white"
                >
                  Call {phone}
                </button>
              ) : null}
            </div>
          );
        }
        return null;
      })}
    </div>
  );
}
