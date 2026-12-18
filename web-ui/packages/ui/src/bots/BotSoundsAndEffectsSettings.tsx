/**
 * Sounds & Notifications Settings (Native PCM presets + Voice Chat Open/Close cues)
 * and Interactive Effects Gallery (all 14 Chat Effects + all 53 Bot states & 27 shapes).
 */
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import {
  ArrowDown,
  Bell,
  ChevronRight,
  Play,
  Volume2,
  X,
} from "lucide-react";
import { Card, CardContent } from "@/components/ui/card.js";
import { BotBlueSwitch, BotInlineDropdown } from "./BotSettingsPrimitives.js";
import { BotMotionStudioIcon } from "./BotCustomIcons.js";
import { BotMascotAvatar, type MascotMood } from "./BotMascotAvatar.js";
import { GB } from "./botBieuCamCore.js";
import { pokeBotEngine } from "./botBieuCamRenderer.js";
import {
  NOTIFICATION_SOUND_OPTIONS,
  VOICE_END_SOUND_OPTIONS,
  VOICE_START_SOUND_OPTIONS,
  previewBotSoundCue,
  saveBotSoundPrefs,
  useBotSoundPrefs,
  type BotSoundChoice,
} from "./botSoundEffects.js";
import { triggerBotCompletionPopupPreview } from "./BotCompletionBannerHost.js";
import {
  BotActivityStatusLine,
  BotApprovalPermissionCard,
  BotInlineAppPill,
  BotOutputDestinationPill,
  BotQuestionFormCard,
  BotToolStepsCard,
  BotTypingDotsBubble,
} from "./BotInteractiveForms.js";
import { InlineVoiceMemoPlayer, StructuredDeltaSummaryCard } from "./BotRichCards.js";
import {
  MASCOT_SHAPES,
  MASCOT_SHAPE_LABELS,
  type MascotShape,
  type BotSummary,
} from "./botsRpc.js";

const GALLERY_COLORS = [
  "#7C3AED",
  "#2563EB",
  "#0EA5E9",
  "#10B981",
  "#F59E0B",
  "#EC4899",
  "#F97316",
  "#EF4444",
  "#14B8A6",
  "#8B5A2B",
  "#71717A",
  "#141413",
] as const;

const ALL_BIEUCAM_STATES: string[] = Object.keys(GB.hB);

const DEMO_BOT: BotSummary = {
  id: "gallery-demo-bot",
  botKey: "gallery-demo-bot",
  name: "AndroidCode",
  description: "Effects Gallery Demo Bot",
  avatarShape: "circle",
  avatarColor: "#7C3AED",
  isPrimary: true,
  isStarred: false,
  paused: false,
  modelOverride: "",
  effortLevel: "",
  connectorIds: [],
  pluginIds: [],
  createdAtMs: 0,
  updatedAtMs: 0,
  lastMessageAtMs: 0,
  lastMessagePreview: "",
  scheduleCount: 0,
  memoryCount: 0,
  skillCount: 0,
  pendingApprovalsCount: 0,
  pendingDraftsCount: 0,
  isUnread: false,
};

function GalleryCard({
  index,
  title,
  subtitle,
  onPlay,
  children,
}: {
  index: number;
  title: string;
  subtitle: string;
  onPlay?: () => void;
  children: React.ReactNode;
}) {
  return (
    <div className="rounded-2xl border border-border/80 bg-card p-3.5 space-y-2.5">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="text-[13.5px] font-semibold text-foreground">
            {index}. {title}
          </div>
          <div className="text-[11.5px] text-foreground-subtle">{subtitle}</div>
        </div>
        {onPlay ? (
          <button
            type="button"
            onClick={onPlay}
            data-testid={`gallery-play-${index}`}
            className="inline-flex shrink-0 items-center gap-1 rounded-full border border-border/80 bg-surface px-2.5 py-1 text-[11.5px] font-semibold text-foreground active:scale-95"
          >
            <Play className="size-3 fill-current" />
            Play
          </button>
        ) : null}
      </div>
      <div className="rounded-xl border border-border/60 bg-background/80 p-3">{children}</div>
    </div>
  );
}

export function EffectsGalleryModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [tab, setTab] = useState<"chat" | "bot">("chat");

  // Individual replay ticks for all 14 Chat Effects
  const [enterTick, setEnterTick] = useState(0);
  const [streamTick, setStreamTick] = useState(0);
  const [calmDots, setCalmDots] = useState(false);
  const [activityStepIdx, setActivityStepIdx] = useState(0);
  const [activityExiting, setActivityExiting] = useState(false);
  const [stepsDone, setStepsDone] = useState(false);
  const [flashTick, setFlashTick] = useState(0);
  const [avatarCycleIdx, setAvatarCycleIdx] = useState(0);
  const [rxEmoji, setRxEmoji] = useState<string>("👍");
  const [rxExiting, setRxExiting] = useState<string | null>(null);
  const [rxBump, setRxBump] = useState(false);
  const [threadDemoOpen, setThreadDemoOpen] = useState(false);
  const [questionTick, setQuestionTick] = useState(0);
  const [approvalStatus, setApprovalStatus] = useState<
    "pending" | "approved" | "always_allowed" | "denied"
  >("pending");
  const [memoPlaying, setMemoPlaying] = useState(false);
  const [memoRate, setMemoRate] = useState(1);
  const [unreadCount, setUnreadCount] = useState(2);

  // Dots-Style New Effects Gallery states (#15–#19)
  const [dotsStreamRunning, setDotsStreamRunning] = useState(true);
  const [dotsReceiptStatus, setDotsReceiptStatus] = useState<"pending" | "approved" | "denied">(
    "pending",
  );
  const [proseRevealTick, setProseRevealTick] = useState(0);
  const [deltaCardTick, setDeltaCardTick] = useState(0);
  const [headerWorkingDemo, setHeaderWorkingDemo] = useState(true);

  // Bot Expressions stage state
  const [selectedState, setSelectedState] = useState<string>("idle");
  const [selectedShape, setSelectedShape] = useState<MascotShape>("circle");
  const [selectedColor, setSelectedColor] = useState<string>("#7C3AED");

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open || typeof document === "undefined") return null;

  const activityPhases: Array<{
    phase: string;
    label: string;
  }> = [
    { phase: "thinking", label: "Thinking" },
    { phase: "searching", label: "Searching workspace" },
    { phase: "coding", label: "Editing files" },
  ];
  const curActivity = activityPhases[activityStepIdx % activityPhases.length]!;
  const avatarDemoMoods: MascotMood[] = ["idle", "thinking", "working", "celebrate", "surprised"];
  const curAvatarMood = avatarDemoMoods[avatarCycleIdx % avatarDemoMoods.length]!;

  const playActivityDemo = () => {
    setActivityExiting(false);
    setActivityStepIdx((i) => i + 1);
    window.setTimeout(() => {
      setActivityExiting(true);
      window.setTimeout(() => setActivityExiting(false), 320);
    }, 1350);
  };

  const playReactionSwap = () => {
    const order = ["👍", "🎉", "❤️", "🔥", "😂"];
    const next = order[(order.indexOf(rxEmoji) + 1) % order.length] ?? "🎉";
    const prev = rxEmoji;
    setRxExiting(prev);
    setRxEmoji(next);
    setRxBump(true);
    window.setTimeout(() => setRxBump(false), 260);
    window.setTimeout(() => setRxExiting(null), 230);
  };

  const streamWords =
    "Smooth per-word blur reveal works across live streams and formatted markdown replies.".split(
      /(\s+)/,
    );

  return createPortal(
    <div
      data-testid="bot-effects-gallery-modal"
      className="fixed inset-0 z-[250] flex flex-col bg-background text-foreground"
    >
      {/* Top Bar */}
      <div className="flex shrink-0 items-center justify-between border-b border-border/70 bg-card/95 px-4 py-3 backdrop-blur-md">
        <div className="flex items-center gap-2.5">
          <span className="flex size-8 items-center justify-center rounded-xl bg-foreground/6 text-foreground">
            <BotMotionStudioIcon className="size-[18px]" />
          </span>
          <h2 className="text-[16px] font-semibold">Effects Gallery</h2>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label="Close Effects Gallery"
          data-testid="effects-gallery-close"
          className="flex size-9 items-center justify-center rounded-full bg-surface text-foreground-subtle hover:text-foreground"
        >
          <X className="size-4.5" />
        </button>
      </div>

      {/* Segmented Tabs */}
      <div className="shrink-0 border-b border-border/60 bg-background px-4 py-2.5">
        <div className="grid grid-cols-2 gap-1.5 rounded-2xl bg-surface p-1">
          <button
            type="button"
            onClick={() => setTab("chat")}
            data-testid="effects-gallery-tab-chat"
            className={`rounded-xl py-2 text-[13px] font-semibold transition-colors ${
              tab === "chat"
                ? "bg-card text-foreground shadow-2xs"
                : "text-foreground-subtle hover:text-foreground"
            }`}
          >
            Chat Effects (19)
          </button>
          <button
            type="button"
            onClick={() => setTab("bot")}
            data-testid="effects-gallery-tab-bot"
            className={`rounded-xl py-2 text-[13px] font-semibold transition-colors ${
              tab === "bot"
                ? "bg-card text-foreground shadow-2xs"
                : "text-foreground-subtle hover:text-foreground"
            }`}
          >
            Bot States ({ALL_BIEUCAM_STATES.length} · {MASCOT_SHAPES.length})
          </button>
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto px-4 py-4 pb-10">
        {tab === "chat" ? (
          <div className="mx-auto max-w-xl space-y-3" data-testid="effects-gallery-chat-list">
            <GalleryCard
              index={1}
              title="Message Entrance"
              subtitle="240ms quart rise + after-collapse settle"
              onPlay={() => setEnterTick((t) => t + 1)}
            >
              <div key={enterTick} className="space-y-2">
                <div className="bot-msg-rise ml-auto w-fit rounded-[18px] bg-violet-600 px-3.5 py-2 text-[13.5px] text-white">
                  Build the unified animation suite
                </div>
                <div className="bot-msg-after-collapse bot-bubble-specular w-fit rounded-[18px] bg-card px-3.5 py-2 text-[13.5px] text-foreground">
                  Done — running smoothly at 60fps.
                </div>
              </div>
            </GalleryCard>

            <GalleryCard
              index={2}
              title="Streaming Word Blur Reveal"
              subtitle="200ms blur(4px) -> sharp token-by-token reveal"
              onPlay={() => setStreamTick((t) => t + 1)}
            >
              <p key={streamTick} className="text-[13.5px] leading-relaxed text-foreground">
                {streamWords.map((tok, i) =>
                  tok.trim() ? (
                    <span
                      key={i}
                      className="bot-word-rv"
                      style={{ animationDelay: `${i * 22}ms` }}
                    >
                      {tok}
                    </span>
                  ) : (
                    <span key={i}>{tok}</span>
                  ),
                )}
              </p>
            </GalleryCard>

            <GalleryCard
              index={3}
              title="Typing Dots (Standard & Calm)"
              subtitle="1.4s bouncing dots / 2.4s calm breathing"
              onPlay={() => setCalmDots((c) => !c)}
            >
              <div className="flex items-center gap-3">
                <BotTypingDotsBubble calm={calmDots} />
                <span className="text-xs text-foreground-subtle">
                  Mode: <strong className="text-foreground">{calmDots ? "Calm (2.4s)" : "Standard (1.4s)"}</strong>
                </span>
              </div>
            </GalleryCard>

            <GalleryCard
              index={4}
              title="Silk Shimmer Status Text"
              subtitle="2.2s steps(60) luminance sweep used in both Code & Bots"
            >
              <div className="bot-shimmer-subtle text-[14px] font-medium">
                Analyzing architecture and running live checks...
              </div>
            </GalleryCard>

            <GalleryCard
              index={5}
              title="Activity Line + Roll + 140ms Exit"
              subtitle="1.2s min hold, stacked vertical roll & collapse exit"
              onPlay={playActivityDemo}
            >
              <BotActivityStatusLine
                bot={DEMO_BOT}
                mode="thinking"
                exiting={activityExiting}
                liveStatus={{
                  active: true,
                  phase: curActivity.phase,
                  label: curActivity.label,
                  elapsedMs: 1400,
                }}
              />
            </GalleryCard>

            <GalleryCard
              index={6}
              title="Tool Steps Glyph Morph & Accordion"
              subtitle="200ms spinner -> check swap + spring expand"
              onPlay={() => setStepsDone((d) => !d)}
            >
              <BotToolStepsCard
                steps={[
                  { id: "s1", label: "Read project files", status: "done" },
                  {
                    id: "s2",
                    label: "Run verification suite",
                    status: stepsDone ? "done" : "running",
                  },
                ]}
              />
            </GalleryCard>

            <GalleryCard
              index={7}
              title="Subagent 2.5s Task Flash"
              subtitle="Soft highlight pulse when background updates arrive"
              onPlay={() => setFlashTick((t) => t + 1)}
            >
              <div
                key={flashTick}
                className="bot-task-flash rounded-xl border border-primary/30 bg-primary/8 px-3 py-2 text-xs text-foreground"
              >
                Background subagent finished indexing 42 files.
              </div>
            </GalleryCard>

            <GalleryCard
              index={8}
              title="Avatar Live State Changes"
              subtitle="Synchronized canvas mascot state morphs"
              onPlay={() => setAvatarCycleIdx((i) => i + 1)}
            >
              <div className="flex items-center gap-3">
                <BotMascotAvatar
                  shape="circle"
                  color="#7C3AED"
                  size={44}
                  mood={curAvatarMood}
                  seed="gallery-state-avatar"
                />
                <span className="text-xs text-foreground-subtle">
                  Active mood: <strong className="text-foreground">{curAvatarMood}</strong>
                </span>
              </div>
            </GalleryCard>

            <GalleryCard
              index={9}
              title="Single-Emoji Reaction Swap (Pop + Exit)"
              subtitle="Old emoji shrinks out (200ms) while new emoji springs in"
              onPlay={playReactionSwap}
            >
              <div className="relative inline-block pb-4">
                <div className="rounded-[18px] bg-violet-600 px-3.5 py-2 text-[13.5px] text-white">
                  Tap Play to swap reaction smoothly
                </div>
                <div className="absolute -bottom-0.5 right-1.5 flex items-center gap-1">
                  {rxExiting ? (
                    <span key={`ex-${rxExiting}`} className="bot-rx-pill bot-rx-exit">
                      <span className="text-[15px] leading-none">{rxExiting}</span>
                    </span>
                  ) : null}
                  <span
                    key={`ac-${rxEmoji}`}
                    className={`bot-rx-pill bot-rx-pop ${rxBump ? "bot-rx-bump" : ""}`}
                  >
                    <span className="text-[15px] leading-none">{rxEmoji}</span>
                  </span>
                </div>
              </div>
            </GalleryCard>

            <GalleryCard
              index={10}
              title="Thread Slide-In Pane"
              subtitle="200ms push / pop thread drawer transition"
              onPlay={() => setThreadDemoOpen((o) => !o)}
            >
              <div className="relative h-20 overflow-hidden rounded-xl border border-border/60 bg-surface/60 p-2.5 text-xs text-foreground-subtle">
                Main timeline stays steady
                {threadDemoOpen ? (
                  <div className="bot-thread-in absolute inset-y-0 right-0 flex w-2/3 items-center justify-between border-l border-border bg-card px-3 text-foreground shadow-md">
                    <span className="font-medium">Thread drawer active</span>
                    <button
                      type="button"
                      onClick={() => setThreadDemoOpen(false)}
                      className="text-foreground-subtle"
                    >
                      <X className="size-3.5" />
                    </button>
                  </div>
                ) : null}
              </div>
            </GalleryCard>

            <GalleryCard
              index={11}
              title="Interactive Question Card"
              subtitle="Single/multi-select choice widget with press spring"
              onPlay={() => setQuestionTick((t) => t + 1)}
            >
              <BotQuestionFormCard
                key={questionTick}
                accentColor="#7C3AED"
                form={{
                  id: `gallery-q-${questionTick}`,
                  steps: [
                    {
                      question: "Which target should we build first?",
                      options: [
                        { label: "Sideload APK", description: "Direct device install" },
                        { label: "Play Release", description: "Store-ready build" },
                      ],
                    },
                  ],
                }}
                onSubmitAnswer={() => {}}
              />
            </GalleryCard>

            <GalleryCard
              index={12}
              title="Approval / Permission Card"
              subtitle="Ask first badge, Your turn pulse, progress bar -> 1-line receipt"
              onPlay={() => setApprovalStatus("pending")}
            >
              <BotApprovalPermissionCard
                title="Submit claim EXP-2291 through"
                toolScope="finance-ops"
                policyBadge="Ask first"
                actorName="You"
                icon="shield"
                status={approvalStatus}
                allowAlways={false}
                onAllow={() => setApprovalStatus("approved")}
                onAlwaysAllow={() => setApprovalStatus("always_allowed")}
                onDeny={() => setApprovalStatus("denied")}
              />
            </GalleryCard>

            <GalleryCard
              index={13}
              title="Karaoke Voice Memo Player"
              subtitle="Live word highlighting with 1x / 1.5x / 2x speed"
              onPlay={() => setMemoPlaying((p) => !p)}
            >
              <InlineVoiceMemoPlayer
                isPlaying={memoPlaying}
                rate={memoRate}
                text="Voice playback highlights each spoken word cleanly as your Bot speaks aloud."
                onTogglePlay={() => setMemoPlaying((p) => !p)}
                onCycleRate={() => setMemoRate((r) => (r === 1 ? 1.5 : r === 1.5 ? 2 : 1))}
              />
            </GalleryCard>

            <GalleryCard
              index={14}
              title="Scroll-to-Bottom & New Messages Pill"
              subtitle="Floating pill for unread background messages"
              onPlay={() => setUnreadCount((c) => (c >= 5 ? 1 : c + 1))}
            >
              <div className="flex items-center justify-center py-1">
                <span className="inline-flex items-center gap-1.5 rounded-full bg-violet-600 px-3.5 py-1.5 text-[12.5px] font-semibold text-white shadow-md">
                  <ArrowDown className="size-3.5" />
                  <span>
                    {unreadCount} {unreadCount === 1 ? "new message" : "new messages"}
                  </span>
                </span>
              </div>
            </GalleryCard>

            {/* ── Dots-Style Agentic Effects (#15–#19) ─────────────────────── */}
            <GalleryCard
              index={15}
              title="Inline App-Branded Tool Stream"
              subtitle="Frameless live steps with real app logos & running text shimmer"
              onPlay={() => setDotsStreamRunning((r) => !r)}
            >
              <BotToolStepsCard
                steps={[
                  {
                    id: "dots-s1",
                    connectorId: "notion",
                    label: "Read the misconnect playbook",
                    status: "done",
                  },
                  {
                    id: "dots-s2",
                    connectorId: "slack",
                    label: "Read 12 messages in #ops-daily",
                    status: "done",
                  },
                  {
                    id: "dots-s3",
                    connectorId: "gdrive",
                    label: "Matched 286 fuel invoices",
                    status: "done",
                  },
                  {
                    id: "dots-s4",
                    connectorId: "browser",
                    toolName: "open_browser_portal",
                    label: "Signed in to Northgate's portal",
                    runningLabel: "Signing in to Northgate's portal…",
                    status: dotsStreamRunning ? "running" : "done",
                  },
                ]}
              />
            </GalleryCard>

            <GalleryCard
              index={16}
              title="Approval Card -> 1-Line Receipt Morph"
              subtitle="Tap Allow or Play to morph pending card into ✓ Allowed receipt"
              onPlay={() =>
                setDotsReceiptStatus((s) => (s === "pending" ? "approved" : "pending"))
              }
            >
              <BotApprovalPermissionCard
                testId="gallery-dots-approval-morph"
                title="Submit claim EXP-2291 through"
                toolScope="finance-ops"
                policyBadge="Ask first"
                actorName="Dana Ruiz"
                resolvedAtLabel="10:42"
                icon="shield"
                status={dotsReceiptStatus}
                allowAlways={false}
                onAllow={() => setDotsReceiptStatus("approved")}
                onDeny={() => setDotsReceiptStatus("denied")}
              />
            </GalleryCard>

            <GalleryCard
              index={17}
              title="Soft Luminous Prose Fade-In"
              subtitle="Muted gray -> crisp ink paragraph entrance (620ms quint ease)"
              onPlay={() => setProseRevealTick((t) => t + 1)}
            >
              <p
                key={proseRevealTick}
                className="bot-prose-soft-reveal text-[13.5px] leading-[1.58] text-foreground"
              >
                The hotel is <strong>$598</strong> for two nights, $49 a night over the $250 cap.
                Conference rate is allowed with a note, so I&apos;ll attach the receipt and submit.
              </p>
            </GalleryCard>

            <GalleryCard
              index={18}
              title="Inline App Reference & Destination Pills"
              subtitle="Real app logos embedded inside prompts and post-action chips"
              onPlay={() => setHeaderWorkingDemo((v) => !v)}
            >
              <div className="space-y-3">
                <div className="rounded-2xl bg-surface/80 px-3.5 py-2.5 text-[13.5px] leading-relaxed text-foreground">
                  Check Marcus&apos;s Chicago claim against the{" "}
                  <BotInlineAppPill brand="gdrive" label="Travel policy" className="mx-0.5" />{" "}
                  before I submit it.
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <BotOutputDestinationPill brand="notion" label="Filed in Fuel costs" />
                    <BotOutputDestinationPill brand="slack" label="Posted to #ops-daily" />
                  </div>
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-border/75 bg-card px-2.5 py-1 text-[11px] font-medium text-foreground-subtle">
                    <span
                      className={`size-2 rounded-full ${
                        headerWorkingDemo
                          ? "bot-header-live-dot bg-foreground"
                          : "bg-emerald-500"
                      }`}
                    />
                    {headerWorkingDemo ? "Header dot: Running" : "Header dot: Idle"}
                  </span>
                </div>
              </div>
            </GalleryCard>

            <GalleryCard
              index={19}
              title="Structured Delta Summary Card"
              subtitle="Minimal 3-column table with warm delta highlights & total footer"
              onPlay={() => setDeltaCardTick((t) => t + 1)}
            >
              <div key={deltaCardTick}>
                <StructuredDeltaSummaryCard
                  testId="gallery-dots-delta-card"
                  title="Fuel price changes"
                  rows={[
                    {
                      label: "Denver (DEN)",
                      detail: "$2.61 → $2.79/gal",
                      delta: "+$36,900/mo",
                      tone: "warning",
                    },
                    {
                      label: "Boise (BOI)",
                      detail: "$2.74 → $2.86/gal",
                      delta: "+$11,300/mo",
                      tone: "warning",
                    },
                  ]}
                  footer="Total: +$48,200 a month · $7,600 over the Boise cap"
                />
              </div>
            </GalleryCard>
          </div>
        ) : (
          <div className="mx-auto max-w-xl space-y-4" data-testid="effects-gallery-bot-stage">
            {/* Live Interactive Stage */}
            <div className="flex flex-col items-center rounded-3xl border border-border/80 bg-card p-5 space-y-3.5">
              <BotMascotAvatar
                botId="effects-gallery-stage-bot"
                shape={selectedShape}
                color={selectedColor}
                size={108}
                mood={selectedState as MascotMood}
                seed="effects-gallery-stage-bot"
                interactive
              />
              <div className="text-center">
                <div className="text-sm font-semibold text-foreground">{selectedState}</div>
                <div className="text-xs text-foreground-subtle">
                  Shape: {selectedShape} · Tap mascot to poke
                </div>
              </div>
              <div className="flex flex-wrap justify-center gap-2">
                {(["spin", "bounce", "nod"] as const).map((kind) => (
                  <button
                    key={kind}
                    type="button"
                    onClick={() => pokeBotEngine("effects-gallery-stage-bot", kind, 1)}
                    className="rounded-full border border-border/80 bg-surface px-3 py-1 text-xs font-semibold capitalize text-foreground active:scale-95"
                  >
                    {kind}
                  </button>
                ))}
              </div>
              <div className="flex flex-wrap justify-center gap-1.5 pt-1">
                {GALLERY_COLORS.map((hex) => (
                  <button
                    key={hex}
                    type="button"
                    aria-label={`Color ${hex}`}
                    onClick={() => setSelectedColor(hex)}
                    className={`size-6 rounded-full transition-transform ${
                      selectedColor === hex
                        ? "scale-110 ring-2 ring-foreground ring-offset-2 ring-offset-card"
                        : ""
                    }`}
                    style={{ backgroundColor: hex }}
                  />
                ))}
              </div>
            </div>

            {/* All 53 States */}
            <div className="space-y-2">
              <div className="text-xs font-semibold uppercase tracking-wider text-foreground-subtle">
                All {ALL_BIEUCAM_STATES.length} Bot States
              </div>
              <div className="flex flex-wrap gap-1.5">
                {ALL_BIEUCAM_STATES.map((st) => (
                  <button
                    key={st}
                    type="button"
                    data-testid={`gallery-state-${st}`}
                    onClick={() => setSelectedState(st)}
                    className={`rounded-full px-2.5 py-1 text-[12px] font-semibold transition-colors ${
                      selectedState === st
                        ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/40 dark:bg-violet-500/22 dark:text-violet-200"
                        : "border border-border/75 bg-card text-foreground-subtle hover:text-foreground"
                    }`}
                  >
                    {st}
                  </button>
                ))}
              </div>
            </div>

            {/* All 27 Shapes */}
            <div className="space-y-2">
              <div className="text-xs font-semibold uppercase tracking-wider text-foreground-subtle">
                All {MASCOT_SHAPES.length} Body Shapes
              </div>
              <div className="flex flex-wrap gap-1.5">
                {MASCOT_SHAPES.map((sh) => (
                  <button
                    key={sh}
                    type="button"
                    data-testid={`gallery-shape-${sh}`}
                    onClick={() => setSelectedShape(sh)}
                    className={`rounded-full px-2.5 py-1 text-[12px] font-semibold transition-colors ${
                      selectedShape === sh
                        ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/40 dark:bg-violet-500/22 dark:text-violet-200"
                        : "border border-border/75 bg-card text-foreground-subtle hover:text-foreground"
                    }`}
                  >
                    {MASCOT_SHAPE_LABELS[sh] || sh}
                  </button>
                ))}
              </div>
            </div>
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}

export function BotSoundsAndEffectsSettings() {
  const prefs = useBotSoundPrefs();
  const [galleryOpen, setGalleryOpen] = useState(false);

  const updateChoice = (
    key: "voiceStartCue" | "voiceEndCue" | "notificationCue",
    value: string,
  ) => {
    const choice = value as BotSoundChoice;
    saveBotSoundPrefs({ [key]: choice });
    if (choice !== "none") {
      previewBotSoundCue(choice);
    }
  };

  return (
    <div className="min-w-0 space-y-6">
      {/* Sounds & Notifications (Voice Chat + App Notification Cues) */}
      <div className="min-w-0 space-y-3" data-testid="settings-sounds-section">
        <div>
          <h3 className="text-balance text-ui-lg font-semibold text-foreground">
            Sounds & Notifications
          </h3>
          <p className="mt-1 text-pretty text-ui-base leading-6 text-foreground-subtle">
            Configure notification chimes, Voice Chat start/end sounds, and background Bot alerts.
            Android&apos;s default mic beep is automatically silenced.
          </p>
        </div>

        <Card className="overflow-hidden rounded-2xl border border-border/80 bg-card py-0 shadow-none">
          <CardContent className="divide-y divide-border/70 px-0">
            {/* Master Sound Switch */}
            <div className="flex items-center justify-between gap-3 px-4 py-3.5">
              <div className="min-w-0">
                <div className="text-ui-base font-medium text-foreground">Sound effects</div>
                <p className="mt-0.5 text-ui-sm text-foreground-subtle">
                  Play native audio cues for Voice Chat and completed background Bots
                </p>
              </div>
              <BotBlueSwitch
                ariaLabel="Sound effects"
                testId="settings-sound-enabled-switch"
                checked={prefs.enabled}
                onCheckedChange={(checked) => saveBotSoundPrefs({ enabled: checked })}
              />
            </div>

            {/* Volume Slider */}
            <div className="px-4 py-3.5 space-y-2">
              <div className="flex items-center justify-between text-ui-base">
                <span className="flex items-center gap-1.5 font-medium text-foreground">
                  <Volume2 className="size-4 text-foreground-subtle" />
                  Sound volume
                </span>
                <span className="font-mono text-xs tabular-nums text-foreground-subtle">
                  {Math.round(prefs.volume * 100)}%
                </span>
              </div>
              <input
                type="range"
                min={0}
                max={100}
                step={5}
                value={Math.round(prefs.volume * 100)}
                disabled={!prefs.enabled}
                data-testid="settings-sound-volume-slider"
                onChange={(e) => saveBotSoundPrefs({ volume: Number(e.target.value) / 100 })}
                className="w-full accent-[#2563EB] disabled:opacity-45"
              />
            </div>

            {/* Voice Chat Open Sound */}
            <div className="flex items-center justify-between gap-3 px-4 py-3.5">
              <div className="text-ui-base font-medium text-foreground">Voice Chat open sound</div>
              <div className="flex shrink-0 items-center gap-2">
                <BotInlineDropdown
                  ariaLabel="Voice Chat open sound"
                  value={prefs.voiceStartCue}
                  disabled={!prefs.enabled}
                  onChange={(v) => updateChoice("voiceStartCue", v)}
                  options={VOICE_START_SOUND_OPTIONS.map((o) => ({
                    value: o.id,
                    label: o.label,
                    description: o.description,
                  }))}
                />
                <button
                  type="button"
                  disabled={!prefs.enabled || prefs.voiceStartCue === "none"}
                  data-testid="settings-test-voice-start-sound"
                  onClick={() => previewBotSoundCue(prefs.voiceStartCue)}
                  className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-xl border border-border/80 bg-card px-3 text-xs font-medium text-foreground hover:bg-surface active:scale-95 disabled:opacity-40"
                >
                  <Play className="size-3.5 fill-current" />
                  Test
                </button>
              </div>
            </div>

            {/* Voice Chat Close Sound */}
            <div className="flex items-center justify-between gap-3 px-4 py-3.5">
              <div className="text-ui-base font-medium text-foreground">Voice Chat close sound</div>
              <div className="flex shrink-0 items-center gap-2">
                <BotInlineDropdown
                  ariaLabel="Voice Chat close sound"
                  value={prefs.voiceEndCue}
                  disabled={!prefs.enabled}
                  onChange={(v) => updateChoice("voiceEndCue", v)}
                  options={VOICE_END_SOUND_OPTIONS.map((o) => ({
                    value: o.id,
                    label: o.label,
                    description: o.description,
                  }))}
                />
                <button
                  type="button"
                  disabled={!prefs.enabled || prefs.voiceEndCue === "none"}
                  data-testid="settings-test-voice-end-sound"
                  onClick={() => previewBotSoundCue(prefs.voiceEndCue)}
                  className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-xl border border-border/80 bg-card px-3 text-xs font-medium text-foreground hover:bg-surface active:scale-95 disabled:opacity-40"
                >
                  <Play className="size-3.5 fill-current" />
                  Test
                </button>
              </div>
            </div>

            {/* App & Bot Notification Sound */}
            <div className="flex items-center justify-between gap-3 px-4 py-3.5">
              <div className="text-ui-base font-medium text-foreground">Notification sound</div>
              <div className="flex shrink-0 items-center gap-2">
                <BotInlineDropdown
                  ariaLabel="Notification sound"
                  value={prefs.notificationCue}
                  disabled={!prefs.enabled}
                  onChange={(v) => updateChoice("notificationCue", v)}
                  options={NOTIFICATION_SOUND_OPTIONS.map((o) => ({
                    value: o.id,
                    label: o.label,
                    description: o.description,
                  }))}
                />
                <button
                  type="button"
                  disabled={!prefs.enabled || prefs.notificationCue === "none"}
                  data-testid="settings-test-notification-sound"
                  onClick={() => previewBotSoundCue(prefs.notificationCue)}
                  className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-xl border border-border/80 bg-card px-3 text-xs font-medium text-foreground hover:bg-surface active:scale-95 disabled:opacity-40"
                >
                  <Play className="size-3.5 fill-current" />
                  Test
                </button>
              </div>
            </div>

            {/* Background Bot Completion Popup Toggle + Preview */}
            <div className="flex items-center justify-between gap-3 px-4 py-3.5">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5 text-ui-base font-medium text-foreground">
                  <Bell className="size-4 text-foreground-subtle" />
                  In-app Bot completion popup
                </div>
                <p className="mt-0.5 text-ui-sm text-foreground-subtle">
                  Show a floating alert when a background Bot finishes while you are elsewhere
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-2">
                <button
                  type="button"
                  data-testid="settings-preview-completion-popup"
                  onClick={() => triggerBotCompletionPopupPreview()}
                  className="rounded-full border border-border/80 bg-card px-2.5 py-1 text-xs font-medium text-foreground hover:bg-surface active:scale-95"
                >
                  Preview
                </button>
                <BotBlueSwitch
                  ariaLabel="In-app Bot completion popup"
                  testId="settings-popup-enabled-switch"
                  checked={prefs.backgroundPopupEnabled}
                  onCheckedChange={(checked) =>
                    saveBotSoundPrefs({ backgroundPopupEnabled: checked })
                  }
                />
              </div>
            </div>
          </CardContent>
        </Card>
      </div>

      {/* Interactive Effects Gallery Launcher Card */}
      <div className="min-w-0 space-y-3" data-testid="settings-effects-gallery-section">
        <div>
          <h3 className="text-balance text-ui-lg font-semibold text-foreground">
            Effects Gallery & Bot Expressions
          </h3>
          <p className="mt-1 text-pretty text-ui-base leading-6 text-foreground-subtle">
            Play every chat transition individually and test all {ALL_BIEUCAM_STATES.length} Bot
            states and {MASCOT_SHAPES.length} mascot shapes live.
          </p>
        </div>

        <Card className="overflow-hidden rounded-2xl border border-border/80 bg-card py-0 shadow-none">
          <CardContent className="p-0">
            <button
              type="button"
              data-testid="settings-open-effects-gallery"
              onClick={() => setGalleryOpen(true)}
              className="flex w-full items-center justify-between gap-3 px-4 py-3.5 text-left transition-colors hover:bg-surface/60 active:bg-surface"
            >
              <div className="flex min-w-0 items-center gap-3">
                <BotMascotAvatar
                  shape="circle"
                  color="#7C3AED"
                  size={36}
                  mood="happy"
                  seed="settings-gallery-preview"
                />
                <div className="min-w-0">
                  <div className="text-ui-base font-semibold text-foreground">
                    Open Effects Gallery
                  </div>
                  <div className="text-ui-sm text-foreground-subtle">
                    19 Chat Effects · {ALL_BIEUCAM_STATES.length} Bot States ·{" "}
                    {MASCOT_SHAPES.length} Shapes
                  </div>
                </div>
              </div>
              <ChevronRight className="size-4.5 shrink-0 text-foreground-subtle" />
            </button>
          </CardContent>
        </Card>
      </div>

      <EffectsGalleryModal open={galleryOpen} onClose={() => setGalleryOpen(false)} />
    </div>
  );
}
