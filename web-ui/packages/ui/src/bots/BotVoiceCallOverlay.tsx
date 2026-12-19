/**
 * Grok-grade Hybrid Voice Chat UI & Interactive Region-Boxing Image Viewer:
 *
 * 1. `BotVoiceTopPill`:
 *    - Floating pill under Bot Chat header with:
 *      [Mascot] · [Animated Waveform / Dotted Strip / Sliding Bar] · [Settings Gear] · [Live Transcript Bubble] · [Mic] · [Red Hangup]
 *    - Tapping Settings Gear toggles the attached 2-column Voice Persona Card + discrete Speed Slider + Language picker popover (Image 5)
 *    - Tapping Message Bubble toggles the attached Realtime Voice Transcript Popover showing live User + Bot bubbles (Images 6 & 7)
 *    - Dragging down (or tapping) the short horizontal grab handle underneath expands into the Full-Screen Live Conversation View (Images 9, 13, 14, 15)
 *
 * 2. `BotVoiceFullScreenSheet`:
 *    - Full-screen Live Conversation View (Images 9 & 13): centered Bot Mascot + Name + live timer + full-screen editorial live transcript
 *    - Tapping bottom Settings Gear toggles smoothly into the grouped Voice / Speed / Language dropdown panel (previous Images 13–15)
 *    - Swipe up or tap top-left `^` to collapse cleanly back to the floating top pill
 *
 * 3. `BotImageLightboxModal` (Images 1, 2, 12):
 *    - Top bar: centered title pill + top-right Pencil (Region Box mode), Download, Close `X`
 *    - Pencil mode: drag directly on the image to draw blue numbered region rectangles (`#1`, `#2`...) with inline `"Describe the change"` comment popover (Image 12)
 *    - Bottom Unified Bordered Frame:
 *      - When Voice Call IS active (Image 2): double-nested rounded frame with horizontal Voice Bar (including Message Bubble live transcript drawer!) on top + `"Message about ..."` composer on bottom
 *      - When Voice Call is NOT active (Images 1 & 12): collapsible inline chat peek drawer (`[Mascot] <latest preview> ^`) + `"Describe edits"` / `"Message about ..."` composer + AudioLines Voice Call button
 */
import {
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  ArrowUp,
  AudioLines,
  Check,
  ChevronDown,
  ChevronUp,
  ChevronsUpDown,
  Download,
  Mic,
  MicOff,
  Pencil,
  Play,
  Plus,
  Settings,
  ThumbsDown,
  ThumbsUp,
  Trash2,
  X,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { BotCustomSelect } from "./BotCustomSelect.js";
import {
  PhoneHangupIcon,
  VoiceMessageBubbleIcon,
  VoiceWaveActionIcon,
} from "./BotCustomIcons.js";
import type { BotSummary } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";
import {
  BOT_VOICE_LANGUAGES,
  BOT_VOICE_PERSONAS,
  BOT_VOICE_SPEED_OPTIONS,
  formatCallDuration,
  formatCallDurationPadded,
  formatVoiceLanguageLabel,
  formatVoiceSpeedLabel,
  useLiveVoiceTelemetry,
  type BotVoicePrefs,
  type VoiceCallRecord,
  type VoiceCallTurn,
} from "./botVoiceEngine.js";

export type VoiceCallPhase =
  | "idle"
  | "connecting"
  | "listening"
  | "thinking"
  | "speaking"
  | "ending";

export interface BotLightboxImage {
  dataUrl: string;
  name: string;
}

interface ImageRegionBox {
  id: number;
  x: number; // 0..1 normalized
  y: number; // 0..1 normalized
  w: number; // 0..1 normalized
  h: number; // 0..1 normalized
  note: string;
}

/**
 * True Dynamic Rolling Audio-Amplitude Waveform + Green Connecting/Ending Sweep Bar
 * - `connecting` / `ending`: sleek emerald green (`#10C961`) horizontal sliding sweep bar
 * - `thinking`: Bot-accented horizontal sliding bar (matches user Image 15)
 * - `listening` / `speaking` / `idle`: 16-slot rolling time-series amplitude buffer
 *   shifted left-to-right every 58ms so real voice loudness bursts visibly rise on the right
 *   and trail cleanly into quiet dots on the left (`····||||||`), matching Images 1, 2, 13, 14!
 */
function VoiceWaveformStrip({
  phase,
  accentColor,
  micLevel,
  muted,
  compact = false,
}: {
  phase: VoiceCallPhase;
  accentColor: string;
  micLevel: number;
  muted: boolean;
  compact?: boolean;
}) {
  const barCount = compact ? 15 : 18;
  const micRef = useRef(micLevel);
  micRef.current = micLevel;
  const phaseRef = useRef(phase);
  phaseRef.current = phase;
  const mutedRef = useRef(muted);
  mutedRef.current = muted;
  const speakStepRef = useRef(0);
  const [samples, setSamples] = useState<number[]>(() => Array(barCount).fill(0));

  useEffect(() => {
    setSamples((prev) =>
      prev.length === barCount
        ? prev
        : Array.from({ length: barCount }, (_, i) => prev[i] ?? 0),
    );
  }, [barCount]);

  useEffect(() => {
    if (phase === "thinking" || phase === "connecting" || phase === "ending") return;

    const id = window.setInterval(() => {
      const curPhase = phaseRef.current;
      const isMuted = mutedRef.current;
      let nextVal = 0;

      if (curPhase === "speaking") {
        speakStepRef.current += 1;
        const t = speakStepRef.current;
        // Realistic speech cadence: syllable bursts + brief micro-pauses between words
        const phraseGate = (t % 17) > 14 ? 0.08 : 1;
        const syllable =
          0.36 +
          0.34 * Math.abs(Math.sin(t * 0.58)) +
          0.26 * Math.abs(Math.sin(t * 1.37 + 0.9)) +
          0.14 * Math.cos(t * 2.15);
        nextVal = Math.min(1, Math.max(0.06, syllable * phraseGate));
      } else if (curPhase === "listening" && !isMuted) {
        const raw = micRef.current;
        // React dynamically to real mic loudness (quiet stays tiny dot, loud shoots full height)
        if (raw > 0.04) {
          const jitter = (Math.random() - 0.5) * 0.14 * raw;
          nextVal = Math.min(1, Math.max(0.08, raw * 1.18 + jitter));
        } else {
          // Very subtle ambient floor dot when silent
          nextVal = 0;
        }
      } else {
        nextVal = 0;
      }

      setSamples((prev) => {
        const next = prev.slice(1);
        next.push(nextVal);
        return next;
      });
    }, 58);

    return () => window.clearInterval(id);
  }, [phase, barCount]);

  // Bot-colored smooth slow horizontal loading bar when starting (`connecting`) or ending (`ending`)
  // or thinking (`thinking`) — matches user reference Image 9 with soft neutral track & graceful glide!
  if (phase === "connecting" || phase === "ending" || phase === "thinking") {
    const isEnding = phase === "ending";
    const isConnecting = phase === "connecting";
    return (
      <div
        className="relative flex flex-1 items-center px-2"
        aria-label={
          isConnecting ? "Connecting voice" : isEnding ? "Ending voice" : "Thinking"
        }
        data-testid={`bot-voice-accent-bar-${phase}`}
      >
        <div className="relative h-[4px] w-full overflow-hidden rounded-full bg-foreground/10">
          <motion.div
            key={phase}
            className="absolute top-0 bottom-0 w-[34%] rounded-full"
            style={{ backgroundColor: accentColor }}
            initial={{ x: isEnding ? "15%" : "-28%" }}
            animate={
              isEnding
                ? { x: ["15%", "225%"], opacity: [1, 0.35] }
                : { x: ["-28%", "215%"] }
            }
            transition={{
              duration: isConnecting ? 1.75 : isEnding ? 0.92 : 1.55,
              repeat: isEnding ? 0 : Infinity,
              repeatType: isEnding ? undefined : "mirror",
              ease: [0.42, 0.0, 0.2, 1.0],
            }}
          />
        </div>
      </div>
    );
  }

  const maxH = compact ? 22 : 26;
  const hasAnySignal = samples.some((v) => v > 0.06);

  return (
    <div
      className="flex flex-1 items-center justify-center gap-[3.5px] px-1"
      aria-label={muted ? "Muted" : phase === "speaking" ? "Speaking" : "Listening"}
      data-testid="bot-voice-rolling-waveform"
    >
      {samples.map((amp, i) => {
        const progress = barCount > 1 ? i / (barCount - 1) : 1;
        // Trailing left dots fade gently like Grok Bot Images 1, 2, 13, 14
        const isActiveBar = amp > 0.06;
        const heightPx = isActiveBar ? Math.max(4, Math.round(3.5 + amp * (maxH - 3.5))) : 3;
        const opacity = isActiveBar
          ? 0.45 + 0.55 * progress
          : hasAnySignal
            ? 0.28 + 0.42 * progress
            : muted
              ? 0.24
              : 0.26;

        return (
          <span
            key={i}
            style={{
              height: `${heightPx}px`,
              backgroundColor: muted ? undefined : accentColor,
              opacity,
            }}
            className={`w-[3px] shrink-0 rounded-full transition-[height,opacity] duration-75 ease-out ${
              muted ? "bg-foreground-subtle/60" : ""
            }`}
          />
        );
      })}
    </div>
  );
}

/**
 * Compact emerald voice-call pill shown under pinned Bots or inline on unpinned Bot rows.
 * Renders 5 white rolling waveform bars (quiet dots `·····` when silent, live vertical bars
 * reacting to real `micLevel` / bot `speaking` cadence) + `M:SS` elapsed duration.
 */
export function BotVoiceActiveBadge({
  botId,
  elapsedSecs,
  variant = "pinned",
  testId,
}: {
  botId: string;
  elapsedSecs: number;
  variant?: "pinned" | "row";
  testId?: string;
}) {
  const barCount = 5;
  const telemetry = useLiveVoiceTelemetry(botId);
  const telemetryRef = useRef(telemetry);
  telemetryRef.current = telemetry;
  const stepRef = useRef(0);
  const [bars, setBars] = useState<number[]>(() => Array(barCount).fill(0));

  useEffect(() => {
    const id = window.setInterval(() => {
      const cur = telemetryRef.current;
      stepRef.current += 1;
      const t = stepRef.current;
      let nextVal = 0;
      if (cur.phase === "speaking") {
        const gate = t % 15 > 12 ? 0.1 : 1;
        const wave =
          0.38 +
          0.34 * Math.abs(Math.sin(t * 0.62)) +
          0.26 * Math.abs(Math.sin(t * 1.41 + 0.7));
        nextVal = Math.min(1, Math.max(0.08, wave * gate));
      } else if (cur.phase === "listening" && !cur.muted) {
        if (cur.micLevel > 0.04) {
          const jitter = (Math.random() - 0.5) * 0.16 * cur.micLevel;
          nextVal = Math.min(1, Math.max(0.12, cur.micLevel * 1.25 + jitter));
        }
      } else if (cur.phase === "connecting" || cur.phase === "thinking") {
        nextVal = t % 6 === 0 ? 0.24 : 0;
      }
      setBars((prev) => {
        const next = prev.slice(1);
        next.push(nextVal);
        return next;
      });
    }, 78);
    return () => window.clearInterval(id);
  }, []);

  const maxH = variant === "pinned" ? 13 : 11;
  const isPinned = variant === "pinned";

  return (
    <span
      data-testid={testId ?? `bots-voice-active-badge-${botId}`}
      aria-label={`Active voice chat ${formatCallDuration(elapsedSecs)}`}
      className={`inline-flex shrink-0 items-center gap-1.5 rounded-full bg-[#00A859] font-semibold leading-none text-white tabular-nums ${
        isPinned ? "h-[24px] px-2.5 text-[12px]" : "h-[22px] px-2 text-[11.5px]"
      }`}
    >
      <span className="flex h-[13px] items-center gap-[2px]" aria-hidden="true">
        {bars.map((amp, i) => {
          const active = amp > 0.06;
          const heightPx = active ? Math.max(4, Math.round(3 + amp * (maxH - 3))) : 2.5;
          return (
            <span
              key={i}
              style={{ height: `${heightPx}px`, opacity: active ? 0.98 : 0.72 }}
              className="w-[2.5px] shrink-0 rounded-full bg-white transition-[height,opacity] duration-75 ease-out"
            />
          );
        })}
      </span>
      <span>{formatCallDuration(elapsedSecs)}</span>
    </span>
  );
}

/**
 * Compact tinted top-right header pill shown in Bot B's (or a Group's) chat header
 * while Bot A has an active background voice call. Tapping returns straight to Bot A.
 */
export function BotOtherVoiceCallPill({
  bot,
  elapsedSecs,
  onClick,
}: {
  bot: BotSummary;
  elapsedSecs: number;
  onClick: () => void;
}) {
  const cleanHex = (bot.avatarColor || "#2563EB").trim().replace("#", "");
  const hasHex = /^[0-9a-fA-F]{6}$/.test(cleanHex);
  const tintHex = hasHex ? `#${cleanHex}` : "#2563EB";
  return (
    <motion.button
      type="button"
      whileTap={{ scale: 0.94 }}
      onClick={onClick}
      aria-label={`Return to voice chat with ${bot.name} (${formatCallDuration(elapsedSecs)})`}
      data-testid="bots-chat-other-voice-pill"
      style={{
        backgroundColor: `${tintHex}24`,
        borderColor: `${tintHex}42`,
      }}
      className="pointer-events-auto flex h-10 shrink-0 items-center gap-1.5 rounded-full border py-1 pr-3 pl-2 text-foreground shadow-sm backdrop-blur-md transition-[opacity,transform]"
    >
      <BotMascotAvatar
        botId={bot.id}
        shape={bot.avatarShape}
        color={bot.avatarColor}
        imageUrl={bot.avatarImageUrl}
        size={22}
        mood="listening"
        seed={bot.botKey}
      />
      <span className="text-[13px] font-semibold leading-none tabular-nums">
        {formatCallDuration(elapsedSecs)}
      </span>
    </motion.button>
  );
}

/**
 * Attached 2-column Voice Settings Popover matching Image 5:
 * Discrete Speed slider + 2-col Voice Persona cards with play preview + Language picker.
 */
function InlineVoiceSettingsPopover({
  bot,
  prefs,
  onUpdatePrefs,
  onPreviewVoice,
}: {
  bot: BotSummary;
  prefs: BotVoicePrefs;
  onUpdatePrefs: (next: BotVoicePrefs) => void;
  onPreviewVoice: (prefs: BotVoicePrefs) => void;
}) {
  const speedIdx = Math.max(
    0,
    BOT_VOICE_SPEED_OPTIONS.findIndex((o) => Math.abs(o.value - prefs.speed) < 0.06),
  );

  return (
    <motion.div
      initial={{ opacity: 0, y: -6, scale: 0.98 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: -6, scale: 0.98 }}
      transition={botSprings.snappy}
      data-testid="bot-voice-inline-settings"
      className="mt-2 w-full overflow-hidden rounded-[24px] border border-border/80 bg-card/98 p-3.5 shadow-2xl backdrop-blur-xl space-y-3"
    >
      {/* Discrete Speed Slider Row (matches Image 5) */}
      <div className="flex items-center gap-3">
        <span className="text-[13px] font-medium text-foreground-subtle">Speed</span>
        <div className="relative flex flex-1 items-center justify-between px-1">
          <div className="absolute inset-x-1 h-1.5 rounded-full bg-surface" />
          <div
            className="absolute left-1 h-1.5 rounded-full transition-all"
            style={{
              width: `${(speedIdx / Math.max(1, BOT_VOICE_SPEED_OPTIONS.length - 1)) * 100}%`,
              backgroundColor: bot.avatarColor,
            }}
          />
          {BOT_VOICE_SPEED_OPTIONS.map((opt, idx) => {
            const active = idx === speedIdx;
            return (
              <button
                key={opt.label}
                type="button"
                aria-label={`Speed ${opt.label}`}
                onClick={() => onUpdatePrefs({ ...prefs, speed: opt.value })}
                className="relative z-10 flex size-6 items-center justify-center"
              >
                <span
                  style={
                    active
                      ? { borderColor: bot.avatarColor }
                      : undefined
                  }
                  className={
                    active
                      ? "size-4 rounded-full border-2 bg-card shadow-xs"
                      : "size-1.5 rounded-full bg-foreground-subtle/40"
                  }
                />
              </button>
            );
          })}
        </div>
        <span className="w-9 text-right text-[12.5px] font-semibold text-foreground tabular-nums">
          {formatVoiceSpeedLabel(prefs.speed)}
        </span>
      </div>

      {/* 2-Column Voice Persona Cards with Play Sample (matches Image 5) */}
      <div className="grid max-h-[228px] grid-cols-2 gap-2 overflow-y-auto pr-0.5">
        {BOT_VOICE_PERSONAS.map((persona) => {
          const selected = persona.id.toLowerCase() === prefs.voiceId.toLowerCase();
          return (
            <div
              key={persona.id}
              onClick={() => {
                const next = { ...prefs, voiceId: persona.id };
                onUpdatePrefs(next);
                onPreviewVoice(next);
              }}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  const next = { ...prefs, voiceId: persona.id };
                  onUpdatePrefs(next);
                  onPreviewVoice(next);
                }
              }}
              data-testid={`bot-voice-card-${persona.id.toLowerCase()}`}
              className={`relative flex flex-col justify-between rounded-2xl border p-2.5 text-left transition-colors cursor-pointer ${
                selected
                  ? "border-foreground/35 bg-surface/90 shadow-2xs"
                  : "border-border/65 bg-background/60 hover:bg-surface/60"
              }`}
            >
              <div className="flex items-start justify-between gap-1">
                <div className="flex items-center gap-1.5 min-w-0">
                  {selected ? (
                    <BotMascotAvatar
                      shape={bot.avatarShape}
                      color={bot.avatarColor}
                      size={16}
                      mood="still"
                      seed={`${bot.botKey}-sel-${persona.id}`}
                    />
                  ) : null}
                  <span className="truncate text-[13.5px] font-semibold text-foreground">
                    {persona.label}
                  </span>
                </div>
                <button
                  type="button"
                  aria-label={`Preview ${persona.label}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onPreviewVoice({ ...prefs, voiceId: persona.id });
                  }}
                  className="flex size-6 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                >
                  <Play className="size-3" />
                </button>
              </div>
              <span className="mt-1 truncate text-[11px] text-foreground-subtle">
                {persona.tagline}
              </span>
            </div>
          );
        })}
      </div>

      {/* Bottom Language Row — Custom Animated Sheet Picker (NO ugly native Android dialog!) */}
      <div className="flex items-center justify-between border-t border-border/55 pt-2.5">
        <span className="text-[13px] font-medium text-foreground-subtle">Language</span>
        <BotCustomSelect
          ariaLabel="Voice language"
          title="Voice language"
          testId="bot-voice-inline-lang-select"
          variant="compact"
          value={prefs.language}
          onChange={(code) => onUpdatePrefs({ ...prefs, language: code })}
          options={BOT_VOICE_LANGUAGES.map((l) => ({ value: l.code, label: l.label }))}
          searchable
        />
      </div>
    </motion.div>
  );
}

/**
 * Clean Inline Voice Transcript Area matching user Image 14:
 * - Zero redundant "Realtime transcript | Full screen" footer!
 * - Renders cleanly attached inside the unified Voice Pill container or Lightbox dock.
 */
function RealtimeVoiceTranscriptBody({
  bot,
  turns,
  partialTranscript,
  phase,
}: {
  bot: BotSummary;
  turns: VoiceCallTurn[];
  partialTranscript: string;
  phase: VoiceCallPhase;
}) {
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = scrollRef.current;
    if (el) {
      el.scrollTop = el.scrollHeight;
    }
  }, [turns.length, partialTranscript, phase]);

  return (
    <div
      ref={scrollRef}
      data-testid="bot-voice-transcript-popover"
      className="max-h-[248px] overflow-y-auto px-3.5 pt-2.5 pb-3.5 space-y-2.5"
    >
      {turns.length === 0 && !partialTranscript ? (
        <p className="py-5 text-center text-[13px] text-foreground-subtle">
          {phase === "connecting"
            ? `Connecting to ${bot.name}...`
            : phase === "listening"
              ? `Listening... speak to ${bot.name}`
              : `Say something to ${bot.name}`}
        </p>
      ) : (
        turns.map((turn) => (
          <motion.div
            key={turn.id}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className={`flex ${turn.role === "user" ? "justify-end" : "justify-start"}`}
          >
            <div
              className={`max-w-[85%] rounded-[18px] px-3.5 py-2 text-[14px] leading-snug ${
                turn.role === "user"
                  ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                  : "bg-surface text-foreground"
              }`}
            >
              {turn.text}
            </div>
          </motion.div>
        ))
      )}

      {partialTranscript ? (
        <div className="flex justify-end">
          <div className="max-w-[85%] rounded-[18px] bg-violet-600/85 px-3.5 py-2 text-[14px] leading-snug text-white italic dark:bg-violet-500/85">
            {partialTranscript}…
          </div>
        </div>
      ) : null}

      {phase === "thinking" ? (
        <div className="flex justify-start">
          <div className="inline-flex items-center gap-1.5 rounded-[18px] bg-surface px-3.5 py-2.5">
            <span className="size-1.5 rounded-full bg-foreground-subtle/60 animate-bounce [animation-delay:-0.25s]" />
            <span className="size-1.5 rounded-full bg-foreground-subtle/60 animate-bounce [animation-delay:-0.12s]" />
            <span className="size-1.5 rounded-full bg-foreground-subtle/60 animate-bounce" />
          </div>
        </div>
      ) : null}
    </div>
  );
}

/**
 * Hybrid Top Floating Voice Pill matching Images 3, 4, 5, 6, 7, 14, 15:
 * - Has BOTH the Message Bubble button (live transcript popover) AND the swipe-down handle (full-screen conversation)!
 */
export function BotVoiceTopPill({
  bot,
  phase,
  muted,
  micLevel,
  partialTranscript,
  statusHint,
  turns,
  prefs,
  onUpdatePrefs,
  onPreviewVoice,
  onExpandFullScreen,
  onToggleMute,
  onEndCall,
}: {
  bot: BotSummary;
  phase: VoiceCallPhase;
  muted: boolean;
  micLevel: number;
  partialTranscript: string;
  statusHint: string | null;
  turns: VoiceCallTurn[];
  prefs: BotVoicePrefs;
  onUpdatePrefs: (next: BotVoicePrefs) => void;
  onPreviewVoice: (prefs: BotVoicePrefs) => void;
  onExpandFullScreen: () => void;
  onToggleMute: () => void;
  onEndCall: () => void;
}) {
  const [drawer, setDrawer] = useState<"none" | "settings" | "transcript">("none");
  const dragStartYRef = useRef<number | null>(null);
  const [dragOffsetY, setDragOffsetY] = useState(0);

  const handleDragStart = (e: ReactPointerEvent<HTMLDivElement>) => {
    dragStartYRef.current = e.clientY;
    setDragOffsetY(0);
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };

  const handleDragMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (dragStartYRef.current === null) return;
    const dy = Math.max(0, Math.min(72, e.clientY - dragStartYRef.current));
    setDragOffsetY(dy);
  };

  const handleDragEnd = () => {
    if (dragStartYRef.current === null) return;
    const dy = dragOffsetY;
    dragStartYRef.current = null;
    setDragOffsetY(0);
    if (dy >= 32) {
      setDrawer("none");
      onExpandFullScreen();
    }
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: -14, scale: 0.96 }}
      animate={{ opacity: 1, y: dragOffsetY * 0.45, scale: 1 }}
      exit={{ opacity: 0, y: -12, scale: 0.96 }}
      transition={botSprings.snappy}
      data-testid="bot-voice-top-pill"
      className="pointer-events-auto mx-3 mt-1 flex flex-col items-center"
    >
      <div className="relative w-full overflow-hidden rounded-[28px] border border-border/75 bg-card/98 shadow-xl backdrop-blur-xl">
        {/* Top Controls Row — perfectly symmetric vertical padding so Bot mascot & controls sit dead-center */}
        <div className="relative flex min-h-[60px] items-center gap-1.5 px-3 py-2.5">
          {/* Synchronized Bot Mascot (exact live face synced with Sidebar & Header!) */}
          <button
            type="button"
            onClick={onExpandFullScreen}
            aria-label="Expand full voice conversation"
            className="flex size-10 shrink-0 items-center justify-center"
          >
            <BotMascotAvatar
              botId={bot.id}
              shape={bot.avatarShape}
              color={bot.avatarColor}
              imageUrl={bot.avatarImageUrl}
              size={36}
              mood={
                phase === "connecting"
                  ? "connecting"
                  : phase === "ending"
                    ? "ending"
                    : phase === "thinking"
                      ? "thinking"
                      : phase === "speaking"
                        ? "speaking"
                        : phase === "listening" && !muted
                          ? "listening"
                          : "idle"
              }
              seed={bot.botKey}
            />
          </button>

          {/* Rolling Live Audio-Amplitude Waveform / Bot-Colored Smooth Loading Bar */}
          <button
            type="button"
            onClick={onExpandFullScreen}
            className="flex min-w-0 flex-1 items-center h-9"
            aria-label="Open full voice view"
          >
            <VoiceWaveformStrip
              phase={phase}
              accentColor={bot.avatarColor}
              micLevel={micLevel}
              muted={muted}
              compact
            />
          </button>

          {/* 1. Settings Gear */}
          <motion.button
            type="button"
            whileTap={{ scale: 0.9 }}
            onClick={() => setDrawer((d) => (d === "settings" ? "none" : "settings"))}
            aria-label="Voice settings"
            data-testid="bot-voice-settings-btn"
            className={`flex size-9 shrink-0 items-center justify-center rounded-full border transition-colors ${
              drawer === "settings"
                ? "border-violet-500/40 bg-violet-600/14 text-violet-700 dark:border-violet-400/40 dark:bg-violet-500/20 dark:text-violet-200"
                : "border-border/65 bg-surface/85 text-foreground"
            }`}
          >
            <Settings className="size-[17px] stroke-[1.85]" />
          </motion.button>

          {/* 2. Voice Transcript Message Bubble (matches Images 1, 2, 13, 14, 15!) */}
          <motion.button
            type="button"
            whileTap={{ scale: 0.9 }}
            onClick={() => setDrawer((d) => (d === "transcript" ? "none" : "transcript"))}
            aria-label="Toggle live voice transcript"
            data-testid="bot-voice-transcript-btn"
            className={`relative flex size-9 shrink-0 items-center justify-center rounded-full border transition-colors ${
              drawer === "transcript"
                ? "border-foreground/25 bg-surface text-foreground shadow-inner"
                : "border-border/65 bg-surface/85 text-foreground"
            }`}
          >
            <VoiceMessageBubbleIcon className="size-[18px]" />
            {turns.length > 0 && drawer !== "transcript" ? (
              <span
                style={{ backgroundColor: bot.avatarColor }}
                className="absolute -top-0.5 -right-0.5 size-2 rounded-full ring-2 ring-card"
              />
            ) : null}
          </motion.button>

          {/* 3. Mic Mute / Listen */}
          <motion.button
            type="button"
            whileTap={{ scale: 0.9 }}
            onClick={onToggleMute}
            aria-label={muted ? "Unmute microphone" : "Mute microphone"}
            data-testid="bot-voice-mute-btn"
            className={`flex size-9 shrink-0 items-center justify-center rounded-full border transition-colors ${
              muted
                ? "border-red-500/35 bg-red-500/12 text-red-500"
                : "border-border/65 bg-surface/85 text-foreground"
            }`}
          >
            {muted ? (
              <MicOff className="size-[17px] stroke-[1.85]" />
            ) : (
              <Mic className="size-[17px] stroke-[1.85]" />
            )}
          </motion.button>

          {/* 4. Red Hangup (exact clean horizontal handset WITHOUT slash — Images 1, 2, 13, 14, 15!) */}
          <motion.button
            type="button"
            whileTap={{ scale: 0.9 }}
            onClick={onEndCall}
            aria-label="End voice chat"
            data-testid="bot-voice-hangup-btn"
            className="flex size-9 shrink-0 items-center justify-center rounded-full bg-[#E5393F] text-white shadow-sm"
          >
            <PhoneHangupIcon className="size-[18px]" />
          </motion.button>

          {/* Overlaid subtle bottom pull-down indicator when collapsed so it NEVER shifts the Bot icon upward! */}
          {drawer !== "transcript" ? (
            <div
              onPointerDown={handleDragStart}
              onPointerMove={handleDragMove}
              onPointerUp={handleDragEnd}
              onPointerCancel={handleDragEnd}
              onClick={() => {
                setDrawer("none");
                onExpandFullScreen();
              }}
              role="button"
              tabIndex={0}
              aria-label="Pull down for full-screen voice conversation"
              data-testid="bot-voice-pull-handle"
              className="absolute bottom-0 left-1/2 flex h-3.5 w-20 -translate-x-1/2 touch-none cursor-grab items-end justify-center pb-[3px] active:cursor-grabbing"
            >
              <span className="h-[3px] w-8 rounded-full bg-foreground-subtle/28" />
            </div>
          ) : null}
        </div>

        {/* Short horizontal pull-down handle right beneath top bar -> reveals clean transcript or drags to Full Screen (Image 14!) */}
        {drawer === "transcript" ? (
          <AnimatePresence initial={false}>
            <motion.div
              key="unified-transcript-body"
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: "auto", opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              transition={botSprings.snappy}
              className="overflow-hidden border-t border-border/50"
            >
              {/* Short top drag bar right above the live transcript to drag smoothly into Full Screen */}
              <div
                onPointerDown={handleDragStart}
                onPointerMove={handleDragMove}
                onPointerUp={handleDragEnd}
                onPointerCancel={handleDragEnd}
                onClick={() => {
                  setDrawer("none");
                  onExpandFullScreen();
                }}
                role="button"
                tabIndex={0}
                aria-label="Pull down for full-screen voice conversation"
                data-testid="bot-voice-pull-handle"
                className="flex h-5 w-full touch-none cursor-grab items-center justify-center active:cursor-grabbing"
              >
                <span className="h-[3.5px] w-10 rounded-full bg-foreground-subtle/30" />
              </div>

              <RealtimeVoiceTranscriptBody
                bot={bot}
                turns={turns}
                partialTranscript={partialTranscript}
                phase={phase}
              />
            </motion.div>
          </AnimatePresence>
        ) : null}
      </div>

      {/* Attached Popover: Inline Voice Settings (2-column Persona Cards + Speed Slider + Custom Language Picker) */}
      <AnimatePresence>
        {drawer === "settings" ? (
          <InlineVoiceSettingsPopover
            key="inline-settings"
            bot={bot}
            prefs={prefs}
            onUpdatePrefs={onUpdatePrefs}
            onPreviewVoice={onPreviewVoice}
          />
        ) : null}
      </AnimatePresence>

      {/* Only show live interim spoken caption when speaking & transcript drawer is closed (no noisy static hint pill!) */}
      {drawer === "none" && partialTranscript ? (
        <motion.div
          initial={{ opacity: 0, y: -4 }}
          animate={{ opacity: 1, y: 0 }}
          className="mt-1.5 max-w-[88%] truncate rounded-full border border-border/65 bg-card/95 px-3 py-1 text-[12px] font-medium text-foreground shadow-xs backdrop-blur-md"
        >
          “{partialTranscript}”
        </motion.div>
      ) : drawer === "none" && statusHint && statusHint.toLowerCase().includes("denied") ? (
        <div className="mt-1.5 max-w-[88%] truncate rounded-full border border-amber-500/35 bg-card/95 px-3 py-1 text-[11.5px] font-medium text-amber-600 dark:text-amber-400 shadow-xs">
          {statusHint}
        </div>
      ) : null}
    </motion.div>
  );
}

/**
 * Full-Screen Live Voice Conversation & Settings View (Images 9 & 13 + previous 13–15):
 * - Default mode: Live editorial conversation transcript (Bot left foreground, User right muted)
 * - Gear mode: Grouped Voice / Speed / Language dropdown panel with sample playback
 * - Supports swipe-up or `^` button to collapse smoothly back to floating top pill!
 */
export function BotVoiceFullScreenSheet({
  open,
  initialMode = "conversation",
  bot,
  phase,
  elapsedSecs,
  muted,
  turns,
  partialTranscript,
  prefs,
  onUpdatePrefs,
  onPreviewVoice,
  onCollapse,
  onToggleMute,
  onEndCall,
}: {
  open: boolean;
  initialMode?: "conversation" | "settings";
  bot: BotSummary;
  phase: VoiceCallPhase;
  elapsedSecs: number;
  muted: boolean;
  turns: VoiceCallTurn[];
  partialTranscript: string;
  prefs: BotVoicePrefs;
  onUpdatePrefs: (next: BotVoicePrefs) => void;
  onPreviewVoice: (prefs: BotVoicePrefs) => void;
  onCollapse: () => void;
  onToggleMute: () => void;
  onEndCall: () => void;
}) {
  const [mode, setMode] = useState<"conversation" | "settings">(initialMode);
  const [openMenu, setOpenMenu] = useState<"voice" | "speed" | "language" | null>(null);
  const transcriptEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) {
      setMode(initialMode);
      setOpenMenu(null);
    }
  }, [open, initialMode]);

  useEffect(() => {
    transcriptEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [turns.length, partialTranscript, mode]);

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="bot-voice-fullscreen-sheet"
          initial={{ opacity: 0, y: -28 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -28 }}
          transition={botSprings.sheet}
          data-testid="bot-voice-fullscreen-sheet"
          className="fixed inset-0 z-[145] flex flex-col bg-background text-foreground"
        >
          {/* Top-left collapse chevron (matches Images 9 & 13) */}
          <div className="flex items-center justify-between px-4 pt-4 pb-1">
            <motion.button
              type="button"
              whileTap={{ scale: 0.92 }}
              onClick={onCollapse}
              aria-label="Collapse voice conversation"
              data-testid="bot-voice-fullscreen-collapse"
              className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
            >
              <ChevronUp className="size-5" />
            </motion.button>
            <div className="w-10" />
          </div>

          {/* Header: Mascot (in Conversation mode, Images 9 & 13) OR 3-dot pulse (in Settings mode) + Bot Name + Timer */}
          <div className="flex flex-col items-center pt-1 pb-5">
            {mode === "conversation" ? (
              <BotMascotAvatar
                botId={bot.id}
                shape={bot.avatarShape}
                color={bot.avatarColor}
                imageUrl={bot.avatarImageUrl}
                size={56}
                mood={
                  phase === "connecting"
                    ? "connecting"
                    : phase === "ending"
                      ? "ending"
                      : phase === "thinking"
                        ? "thinking"
                        : phase === "speaking"
                          ? "speaking"
                          : phase === "listening" && !muted
                            ? "listening"
                            : "idle"
                }
                seed={bot.botKey}
                interactive
              />
            ) : (
              <div className="flex items-center gap-2 h-10" aria-hidden="true">
                {[0, 1, 2].map((idx) => (
                  <motion.span
                    key={idx}
                    style={{ backgroundColor: bot.avatarColor }}
                    animate={
                      phase === "speaking" || phase === "thinking"
                        ? { scale: [0.85, 1.28, 0.85], opacity: [0.45, 1, 0.45] }
                        : { scale: [0.95, 1.08, 0.95], opacity: [0.55, 0.9, 0.55] }
                    }
                    transition={{
                      duration: phase === "speaking" ? 0.8 : 1.4,
                      repeat: Infinity,
                      delay: idx * 0.18,
                      ease: "easeInOut",
                    }}
                    className="size-3 rounded-full"
                  />
                ))}
              </div>
            )}

            <h2 className="mt-3 max-w-[82%] truncate text-[23px] font-semibold tracking-tight text-foreground">
              {bot.name}
            </h2>
            <p
              className="mt-0.5 text-[15px] font-medium text-foreground-subtle tabular-nums"
              data-testid="bot-voice-call-timer"
            >
              {formatCallDuration(elapsedSecs)}
            </p>
          </div>

          {/* Center Body: Live Full-Screen Editorial Transcript OR Grouped Voice Settings */}
          {mode === "conversation" ? (
            <div
              className="flex-1 overflow-y-auto px-6 pb-6 flex flex-col justify-end"
              data-testid="bot-voice-fullscreen-transcript"
            >
              <div className="space-y-5 pt-4">
                {turns.length === 0 && !partialTranscript ? (
                  <p className="text-center text-[15px] text-foreground-subtle/80">
                    {muted
                      ? "Microphone muted. Tap Mic below to speak."
                      : phase === "thinking"
                        ? `${bot.name} is thinking...`
                        : `Speak to ${bot.name} — live replies will stream here.`}
                  </p>
                ) : (
                  turns.map((turn) => (
                    <div
                      key={turn.id}
                      className={
                        turn.role === "user"
                          ? "pl-10 text-right text-[17px] leading-relaxed text-foreground-subtle"
                          : "pr-6 text-left text-[18px] leading-relaxed font-normal text-foreground"
                      }
                    >
                      {turn.text}
                    </div>
                  ))
                )}

                {partialTranscript ? (
                  <div className="pl-10 text-right text-[17px] leading-relaxed text-foreground-subtle/80 italic">
                    {partialTranscript}...
                  </div>
                ) : null}

                {phase === "thinking" ? (
                  <div className="pr-6 text-left text-[16px] text-foreground-subtle">
                    {bot.name} is replying...
                  </div>
                ) : null}

                <div ref={transcriptEndRef} />
              </div>
            </div>
          ) : (
            <div className="relative flex-1 px-5">
              {openMenu ? (
                <div
                  className="fixed inset-0 z-10"
                  onClick={() => setOpenMenu(null)}
                  aria-hidden="true"
                />
              ) : null}

              <div className="overflow-hidden rounded-[22px] border border-border/65 bg-surface/75 divide-y divide-border/55">
                <button
                  type="button"
                  onClick={() => setOpenMenu((m) => (m === "voice" ? null : "voice"))}
                  data-testid="bot-voice-row-voice"
                  className="flex w-full items-center justify-between px-4 py-4 text-left active:bg-surface"
                >
                  <span className="text-[16px] font-medium text-foreground">Voice</span>
                  <span className="flex items-center gap-1.5 text-[15px] text-foreground-subtle">
                    {prefs.voiceId}
                    <ChevronsUpDown className="size-4 opacity-70" />
                  </span>
                </button>

                <button
                  type="button"
                  onClick={() => setOpenMenu((m) => (m === "speed" ? null : "speed"))}
                  data-testid="bot-voice-row-speed"
                  className="flex w-full items-center justify-between px-4 py-4 text-left active:bg-surface"
                >
                  <span className="text-[16px] font-medium text-foreground">Speed</span>
                  <span className="flex items-center gap-1.5 text-[15px] text-foreground-subtle tabular-nums">
                    {formatVoiceSpeedLabel(prefs.speed)}
                    <ChevronsUpDown className="size-4 opacity-70" />
                  </span>
                </button>

                <button
                  type="button"
                  onClick={() => setOpenMenu((m) => (m === "language" ? null : "language"))}
                  data-testid="bot-voice-row-language"
                  className="flex w-full items-center justify-between px-4 py-4 text-left active:bg-surface"
                >
                  <span className="text-[16px] font-medium text-foreground">Language</span>
                  <span className="flex items-center gap-1.5 text-[15px] text-foreground-subtle">
                    {formatVoiceLanguageLabel(prefs.language)}
                    <ChevronsUpDown className="size-4 opacity-70" />
                  </span>
                </button>
              </div>

              <AnimatePresence>
                {openMenu === "voice" ? (
                  <motion.div
                    key="fs-menu-voice"
                    initial={{ opacity: 0, y: -8, scale: 0.96 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: -6, scale: 0.96 }}
                    transition={botSprings.snappy}
                    data-testid="bot-voice-dropdown-voice"
                    className="absolute top-[60px] left-5 z-20 max-h-[54vh] w-[72%] max-w-[270px] overflow-y-auto rounded-[24px] border border-border/80 bg-card p-2 shadow-2xl"
                  >
                    {BOT_VOICE_PERSONAS.map((persona) => {
                      const selected = persona.id.toLowerCase() === prefs.voiceId.toLowerCase();
                      return (
                        <button
                          key={persona.id}
                          type="button"
                          onClick={() => {
                            const next = { ...prefs, voiceId: persona.id };
                            onUpdatePrefs(next);
                            setOpenMenu(null);
                            onPreviewVoice(next);
                          }}
                          className="flex w-full items-center justify-between gap-2 rounded-2xl px-3 py-3 text-left text-[15px] font-medium text-foreground hover:bg-surface active:bg-surface"
                        >
                          <div className="flex items-center gap-3 min-w-0">
                            <span className="flex size-5 shrink-0 items-center justify-center">
                              {selected ? <Check className="size-4 text-foreground" /> : null}
                            </span>
                            <div className="min-w-0">
                              <div className="truncate">{persona.label}</div>
                              <div className="truncate text-[11px] font-normal text-foreground-subtle">
                                {persona.tagline}
                              </div>
                            </div>
                          </div>
                        </button>
                      );
                    })}
                  </motion.div>
                ) : null}

                {openMenu === "speed" ? (
                  <motion.div
                    key="fs-menu-speed"
                    initial={{ opacity: 0, y: -8, scale: 0.96 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: -6, scale: 0.96 }}
                    transition={botSprings.snappy}
                    className="absolute top-[118px] left-5 z-20 w-[62%] max-w-[230px] overflow-hidden rounded-[24px] border border-border/80 bg-card p-2 shadow-2xl"
                  >
                    {BOT_VOICE_SPEED_OPTIONS.map((opt) => {
                      const selected = Math.abs(prefs.speed - opt.value) < 0.04;
                      return (
                        <button
                          key={opt.label}
                          type="button"
                          onClick={() => {
                            onUpdatePrefs({ ...prefs, speed: opt.value });
                            setOpenMenu(null);
                          }}
                          className="flex w-full items-center gap-3 rounded-2xl px-3 py-3 text-left text-[15px] font-medium text-foreground tabular-nums hover:bg-surface"
                        >
                          <span className="flex size-5 shrink-0 items-center justify-center">
                            {selected ? <Check className="size-4 text-foreground" /> : null}
                          </span>
                          <span>{opt.label}</span>
                        </button>
                      );
                    })}
                  </motion.div>
                ) : null}

                {openMenu === "language" ? (
                  <motion.div
                    key="fs-menu-language"
                    initial={{ opacity: 0, y: -8, scale: 0.96 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: -6, scale: 0.96 }}
                    transition={botSprings.snappy}
                    className="absolute top-[176px] right-5 left-5 z-20 max-h-[52vh] overflow-y-auto rounded-[24px] border border-border/80 bg-card p-2 shadow-2xl"
                  >
                    {BOT_VOICE_LANGUAGES.map((lang) => {
                      const selected = prefs.language.toLowerCase() === lang.code.toLowerCase();
                      return (
                        <button
                          key={lang.code}
                          type="button"
                          onClick={() => {
                            onUpdatePrefs({ ...prefs, language: lang.code });
                            setOpenMenu(null);
                          }}
                          className="flex w-full items-center gap-3 rounded-2xl px-3 py-3 text-left text-[15px] font-medium text-foreground hover:bg-surface"
                        >
                          <span className="flex size-5 shrink-0 items-center justify-center">
                            {selected ? <Check className="size-4 text-foreground" /> : null}
                          </span>
                          <span className="truncate">{lang.label}</span>
                        </button>
                      );
                    })}
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </div>
          )}

          {/* Bottom Controls: Mic + Settings Toggle (left) | Red Hangup (right) */}
          <div className="flex items-center justify-between px-5 pt-3 pb-7">
            <div className="flex items-center gap-3">
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={onToggleMute}
                aria-label={muted ? "Unmute microphone" : "Mute microphone"}
                className={`flex size-12 items-center justify-center rounded-full border shadow-sm transition-colors ${
                  muted
                    ? "border-red-500/40 bg-red-500/12 text-red-500"
                    : "border-border/75 bg-card text-foreground"
                }`}
              >
                {muted ? <MicOff className="size-5" /> : <Mic className="size-5" />}
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={() => setMode((m) => (m === "settings" ? "conversation" : "settings"))}
                aria-label="Toggle voice settings"
                data-testid="bot-voice-fullscreen-settings-toggle"
                className={`flex size-12 items-center justify-center rounded-full border shadow-sm transition-colors ${
                  mode === "settings"
                    ? "border-violet-500/40 bg-violet-600/14 text-violet-700 dark:border-violet-400/40 dark:bg-violet-500/20 dark:text-violet-200"
                    : "border-border/75 bg-card text-foreground"
                }`}
              >
                <Settings className="size-5" />
              </motion.button>
            </div>

            <motion.button
              type="button"
              whileTap={{ scale: 0.92 }}
              onClick={onEndCall}
              aria-label="End voice chat"
              className="flex size-12 items-center justify-center rounded-full bg-[#E5393F] text-white shadow-md"
            >
              <PhoneHangupIcon className="size-5" />
            </motion.button>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}

/**
 * Flatten blue numbered region selection boxes directly onto the PNG image
 * so the Agent/Bot sees the exact annotated regions `#1`, `#2`, ...
 */
async function flattenRegionBoxesOntoImage(
  imageDataUrl: string,
  boxes: ImageRegionBox[],
): Promise<string> {
  if (boxes.length === 0) return imageDataUrl;
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      try {
        const maxW = 1080;
        const scale = Math.min(1, maxW / Math.max(1, img.naturalWidth));
        const canvas = document.createElement("canvas");
        canvas.width = Math.round(img.naturalWidth * scale);
        canvas.height = Math.round(img.naturalHeight * scale);
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          resolve(imageDataUrl);
          return;
        }
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);

        const lw = Math.max(2.5, Math.round(canvas.width / 260));
        const badgeR = Math.max(13, Math.round(canvas.width / 44));
        for (const box of boxes) {
          const bx = box.x * canvas.width;
          const by = box.y * canvas.height;
          const bw = box.w * canvas.width;
          const bh = box.h * canvas.height;

          ctx.fillStyle = "rgba(59, 130, 246, 0.14)";
          ctx.fillRect(bx, by, bw, bh);
          ctx.strokeStyle = "#3B82F6";
          ctx.lineWidth = lw;
          ctx.strokeRect(bx, by, bw, bh);

          // Top-right blue numbered circle badge (matches Image 12)
          const cx = bx + bw;
          const cy = by;
          ctx.beginPath();
          ctx.arc(cx, cy, badgeR, 0, Math.PI * 2);
          ctx.fillStyle = "#3B82F6";
          ctx.fill();
          ctx.lineWidth = 2;
          ctx.strokeStyle = "#FFFFFF";
          ctx.stroke();

          ctx.fillStyle = "#FFFFFF";
          ctx.font = `bold ${Math.round(badgeR * 1.1)}px sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(String(box.id), cx, cy + 0.5);
        }
        resolve(canvas.toDataURL("image/png"));
      } catch {
        resolve(imageDataUrl);
      }
    };
    img.onerror = () => resolve(imageDataUrl);
    img.src = imageDataUrl;
  });
}

/**
 * Full-Screen Image Viewer matching Images 1, 2, 12:
 * - Top-right: Pencil (direct drag-to-box region annotation `#1` + "Describe the change"), Download, Close `X`
 * - Bottom Unified Bordered Frame:
 *   - Active Voice Call (Image 2): Double-nested rounded frame with Voice Bar + Message Bubble live transcript on top & image chat composer below
 *   - Idle (Images 1 & 12): Collapsible inline chat peek drawer + `"Describe edits"` / `"Message about ..."` composer + AudioLines Voice button
 */
export function BotImageLightboxModal({
  image,
  galleryImages = [],
  bot,
  latestPreview,
  recentMessages = [],
  voiceHistory = [],
  voiceCallActive,
  voicePhase,
  voiceMuted,
  micLevel,
  voiceTurns,
  partialTranscript,
  voicePrefs,
  onSelectImage,
  onClose,
  onSendMessageAboutImage,
  onStartVoiceCall,
  onUpdateVoicePrefs,
  onPreviewVoice,
  onExpandVoiceFullScreen,
  onToggleVoiceMute,
  onEndVoiceCall,
}: {
  image: BotLightboxImage | null;
  galleryImages?: BotLightboxImage[];
  bot: BotSummary;
  latestPreview?: string;
  recentMessages?: Array<{ id: string; role: string; content: string }>;
  voiceHistory?: VoiceCallRecord[];
  voiceCallActive: boolean;
  voicePhase: VoiceCallPhase;
  voiceMuted: boolean;
  micLevel: number;
  voiceTurns: VoiceCallTurn[];
  partialTranscript: string;
  voicePrefs: BotVoicePrefs;
  onSelectImage?: (img: BotLightboxImage) => void;
  onClose: () => void;
  onSendMessageAboutImage: (
    text: string,
    annotatedDataUrl: string,
    imageName: string,
    regionNotes: string[],
  ) => Promise<void> | void;
  onStartVoiceCall: () => void;
  onUpdateVoicePrefs: (next: BotVoicePrefs) => void;
  onPreviewVoice: (prefs: BotVoicePrefs) => void;
  onExpandVoiceFullScreen: () => void;
  onToggleVoiceMute: () => void;
  onEndVoiceCall: () => void;
}) {
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const [boxMode, setBoxMode] = useState(false);
  const [boxes, setBoxes] = useState<ImageRegionBox[]>([]);
  const [activeBoxId, setActiveBoxId] = useState<number | null>(null);
  const [drawingRect, setDrawingRect] = useState<{
    startX: number;
    startY: number;
    curX: number;
    curY: number;
  } | null>(null);
  const [dockPopover, setDockPopover] = useState<"none" | "chat" | "voice_transcript" | "voice_settings">("none");
  const imgContainerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setDraft("");
    setBoxMode(false);
    setBoxes([]);
    setActiveBoxId(null);
    setDrawingRect(null);
    setDockPopover("none");
  }, [image?.dataUrl]);

  const getNormalizedPoint = (e: ReactPointerEvent<HTMLDivElement>) => {
    const rect = imgContainerRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return { x: 0, y: 0 };
    return {
      x: Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width)),
      y: Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height)),
    };
  };

  const handleBoxPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!boxMode) return;
    if ((e.target as HTMLElement).closest("[data-box-control='true']")) return;
    const pt = getNormalizedPoint(e);
    setDrawingRect({ startX: pt.x, startY: pt.y, curX: pt.x, curY: pt.y });
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };

  const handleBoxPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!drawingRect) return;
    const pt = getNormalizedPoint(e);
    setDrawingRect((prev) => (prev ? { ...prev, curX: pt.x, curY: pt.y } : null));
  };

  const handleBoxPointerUp = () => {
    if (!drawingRect) return;
    const x = Math.min(drawingRect.startX, drawingRect.curX);
    const y = Math.min(drawingRect.startY, drawingRect.curY);
    const w = Math.abs(drawingRect.curX - drawingRect.startX);
    const h = Math.abs(drawingRect.curY - drawingRect.startY);
    setDrawingRect(null);
    if (w < 0.03 && h < 0.03) return;
    const nextId = boxes.length + 1;
    const clampedW = Math.max(0.06, w);
    const clampedH = Math.max(0.06, h);
    setBoxes((prev) => [
      ...prev,
      {
        id: nextId,
        x: Math.min(x, 1 - clampedW),
        y: Math.min(y, 1 - clampedH),
        w: clampedW,
        h: clampedH,
        note: "",
      },
    ]);
    setActiveBoxId(nextId);
  };

  const handleSend = async () => {
    if (!image || sending) return;
    const regionNotes = boxes.map(
      (b) =>
        `Region #${b.id} (${Math.round(b.x * 100)}%,${Math.round(b.y * 100)}% ${Math.round(b.w * 100)}x${Math.round(b.h * 100)}%): ${
          b.note.trim() || "Inspect and update this highlighted area"
        }`,
    );
    const trimmed = draft.trim();
    if (!trimmed && regionNotes.length === 0) return;

    setSending(true);
    try {
      const annotatedUrl = await flattenRegionBoxesOntoImage(image.dataUrl, boxes);
      const composedPrompt =
        regionNotes.length > 0
          ? `${trimmed ? `${trimmed}\n\n` : ""}Annotated regions on "${image.name}":\n${regionNotes.join("\n")}`
          : `Regarding "${image.name}": ${trimmed}`;
      setDraft("");
      setBoxes([]);
      setActiveBoxId(null);
      setBoxMode(false);
      await onSendMessageAboutImage(composedPrompt, annotatedUrl, image.name, regionNotes);
    } finally {
      setSending(false);
    }
  };

  const handleDownload = async () => {
    if (!image) return;
    const outUrl =
      boxes.length > 0 ? await flattenRegionBoxesOntoImage(image.dataUrl, boxes) : image.dataUrl;
    const a = document.createElement("a");
    a.href = outUrl;
    a.download = image.name || "image.png";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
  };

  const currentIdx = image
    ? galleryImages.findIndex((g) => g.dataUrl === image.dataUrl)
    : -1;
  const activeBox = boxes.find((b) => b.id === activeBoxId) ?? null;

  return (
    <AnimatePresence>
      {image ? (
        <motion.div
          key="bot-image-lightbox"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.18 }}
          data-testid="bot-image-lightbox"
          className="fixed inset-0 z-[140] flex flex-col bg-background text-foreground"
        >
          {/* Top Bar: Centered title pill + Pencil (Region Box) / Download / Close X (Images 1 & 12) */}
          <div className="flex items-center justify-between gap-2 px-4 pt-3.5 pb-2">
            <div className="w-[104px] shrink-0" />
            <div className="max-w-[52%] truncate rounded-full border border-border/70 bg-card/90 px-4 py-1.5 text-[13px] font-medium text-foreground shadow-2xs">
              {image.name}
            </div>
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => setBoxMode((v) => !v)}
                aria-label="Highlight region for agent"
                data-testid="bot-image-lightbox-pencil"
                className={`flex size-9 items-center justify-center rounded-full border transition-colors ${
                  boxMode
                    ? "border-violet-500/45 bg-violet-500/15 text-violet-500"
                    : "border-border/70 bg-card text-foreground"
                }`}
              >
                <Pencil className="size-4" />
              </button>
              <button
                type="button"
                onClick={() => void handleDownload()}
                aria-label="Download image"
                data-testid="bot-image-lightbox-download"
                className="flex size-9 items-center justify-center rounded-full border border-border/70 bg-card text-foreground"
              >
                <Download className="size-4" />
              </button>
              <button
                type="button"
                onClick={onClose}
                aria-label="Close image viewer"
                data-testid="bot-image-lightbox-close"
                className="flex size-9 items-center justify-center rounded-full border border-border/70 bg-card text-foreground"
              >
                <X className="size-4" />
              </button>
            </div>
          </div>

          {/* Subtle Mode Hint when Pencil Region Box mode is active */}
          {boxMode ? (
            <div className="px-4 pb-1 text-center text-[11.5px] font-medium text-violet-500">
              Drag on the image to draw a box around what you want {bot.name} to change
            </div>
          ) : null}

          {/* Center Image Canvas + Direct Interactive Blue Region Boxes (Image 12) */}
          <div className="flex flex-1 flex-col items-center justify-center overflow-hidden px-4 py-2">
            <div
              ref={imgContainerRef}
              onPointerDown={handleBoxPointerDown}
              onPointerMove={handleBoxPointerMove}
              onPointerUp={handleBoxPointerUp}
              onPointerCancel={handleBoxPointerUp}
              className={`relative inline-flex max-h-full max-w-full items-center justify-center ${
                boxMode ? "touch-none cursor-crosshair select-none" : ""
              }`}
            >
              <img
                src={image.dataUrl}
                alt={image.name}
                draggable={false}
                className="max-h-[56vh] max-w-full rounded-2xl border border-border/55 object-contain shadow-sm"
              />

              {/* Existing Blue Numbered Region Boxes */}
              {boxes.map((box) => {
                const isSelected = box.id === activeBoxId;
                return (
                  <div
                    key={box.id}
                    data-box-control="true"
                    onClick={(e) => {
                      e.stopPropagation();
                      setActiveBoxId(box.id);
                    }}
                    style={{
                      left: `${box.x * 100}%`,
                      top: `${box.y * 100}%`,
                      width: `${box.w * 100}%`,
                      height: `${box.h * 100}%`,
                    }}
                    className={`absolute border-2 transition-colors ${
                      isSelected
                        ? "border-blue-500 bg-blue-500/12"
                        : "border-blue-500/80 bg-blue-500/6"
                    }`}
                  >
                    {/* Top-right blue circular numbered badge (Image 12) */}
                    <span className="absolute -top-3 -right-3 flex size-6 items-center justify-center rounded-full bg-blue-500 text-[11px] font-bold text-white ring-2 ring-background shadow-sm">
                      {box.id}
                    </span>
                  </div>
                );
              })}

              {/* In-progress Drag Selection Box */}
              {drawingRect ? (
                <div
                  style={{
                    left: `${Math.min(drawingRect.startX, drawingRect.curX) * 100}%`,
                    top: `${Math.min(drawingRect.startY, drawingRect.curY) * 100}%`,
                    width: `${Math.abs(drawingRect.curX - drawingRect.startX) * 100}%`,
                    height: `${Math.abs(drawingRect.curY - drawingRect.startY) * 100}%`,
                  }}
                  className="pointer-events-none absolute border-2 border-dashed border-blue-500 bg-blue-500/15"
                />
              ) : null}
            </div>

            {/* Floating "Describe the change" Input Card for Selected Region Box (Image 12!) */}
            {activeBox ? (
              <div
                data-testid="bot-image-region-note-card"
                className="mt-2.5 flex w-full max-w-md items-center gap-2 rounded-2xl border border-border/80 bg-card px-3 py-2 shadow-xl"
              >
                <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-blue-500 text-[11px] font-bold text-white">
                  {activeBox.id}
                </span>
                <input
                  type="text"
                  autoFocus
                  value={activeBox.note}
                  onChange={(e) =>
                    setBoxes((prev) =>
                      prev.map((b) =>
                        b.id === activeBox.id ? { ...b, note: e.target.value } : b,
                      ),
                    )
                  }
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      setActiveBoxId(null);
                    }
                  }}
                  placeholder="Describe the change"
                  className="min-w-0 flex-1 bg-transparent text-[13.5px] text-foreground placeholder:text-foreground-subtle/75 outline-none"
                />
                <button
                  type="button"
                  onClick={() => {
                    setBoxes((prev) =>
                      prev
                        .filter((b) => b.id !== activeBox.id)
                        .map((b, i) => ({ ...b, id: i + 1 })),
                    );
                    setActiveBoxId(null);
                  }}
                  aria-label="Remove highlight box"
                  className="rounded-full p-1 text-foreground-subtle hover:text-red-500"
                >
                  <Trash2 className="size-3.5" />
                </button>
              </div>
            ) : null}

            {/* Caption + Gallery Thumbnail Strip when multiple images exist (Image 12) */}
            <p className="mt-2 max-w-[85%] truncate text-[12px] text-foreground-subtle">
              {image.name}
              {galleryImages.length > 1 && currentIdx >= 0
                ? ` · ${currentIdx + 1} / ${galleryImages.length}`
                : ""}
            </p>
            {galleryImages.length > 1 && onSelectImage ? (
              <div className="mt-2 flex items-center gap-2 overflow-x-auto pb-0.5 no-scrollbar">
                {galleryImages.map((g, idx) => {
                  const active = g.dataUrl === image.dataUrl;
                  return (
                    <button
                      key={idx}
                      type="button"
                      onClick={() => onSelectImage(g)}
                      className={`size-11 shrink-0 overflow-hidden rounded-xl border-2 transition-all ${
                        active ? "border-foreground shadow-xs" : "border-border/60 opacity-65"
                      }`}
                    >
                      <img src={g.dataUrl} alt={g.name} className="size-full object-cover" />
                    </button>
                  );
                })}
              </div>
            ) : null}
          </div>

          {/* Bottom Unified Bordered Frame (Images 1, 2, 12!) */}
          <div className="px-3.5 pt-1 pb-4">
            <div className="mx-auto w-full max-w-xl">
              {/* Popover drawers above the unified dock (Realtime Voice Transcript / Settings / Inline Chat Drawer) */}
              <AnimatePresence>
                {dockPopover === "voice_transcript" && voiceCallActive ? (
                  <motion.div
                    initial={{ opacity: 0, y: 10 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0, y: 10 }}
                    transition={botSprings.snappy}
                    className="mb-2 overflow-hidden rounded-[24px] border border-border/80 bg-card/98 shadow-2xl backdrop-blur-xl"
                  >
                    <RealtimeVoiceTranscriptBody
                      bot={bot}
                      turns={voiceTurns}
                      partialTranscript={partialTranscript}
                      phase={voicePhase}
                    />
                  </motion.div>
                ) : dockPopover === "voice_settings" && voiceCallActive ? (
                  <div className="mb-2">
                    <InlineVoiceSettingsPopover
                      bot={bot}
                      prefs={voicePrefs}
                      onUpdatePrefs={onUpdateVoicePrefs}
                      onPreviewVoice={onPreviewVoice}
                    />
                  </div>
                ) : dockPopover === "chat" && !voiceCallActive ? (
                  <motion.div
                    initial={{ opacity: 0, y: 10 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0, y: 10 }}
                    transition={botSprings.snappy}
                    data-testid="bot-image-lightbox-chat-drawer"
                    className="mb-2 overflow-hidden rounded-[24px] border border-border/80 bg-card/98 shadow-2xl"
                  >
                    <div className="flex items-center justify-between border-b border-border/55 px-3.5 py-2.5">
                      <div className="flex items-center gap-2 min-w-0">
                        <BotMascotAvatar
                          shape={bot.avatarShape}
                          color={bot.avatarColor}
                          size={22}
                          mood="still"
                          seed={`${bot.botKey}-peek`}
                        />
                        <span className="truncate text-[13.5px] font-semibold text-foreground">
                          {bot.name}
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={() => setDockPopover("none")}
                        aria-label="Collapse chat preview"
                        className="rounded-full p-1 text-foreground-subtle"
                      >
                        <ChevronDown className="size-4" />
                      </button>
                    </div>
                    <div className="max-h-[210px] overflow-y-auto px-3.5 py-2.5 space-y-2.5">
                      {recentMessages.slice(-4).map((rm) => (
                        <div
                          key={rm.id}
                          className={`flex ${rm.role === "user" ? "justify-end" : "justify-start"}`}
                        >
                          <div
                            className={`max-w-[86%] rounded-2xl px-3 py-2 text-[12.5px] leading-relaxed ${
                              rm.role === "user"
                                ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                                : "bg-surface text-foreground"
                            }`}
                          >
                            {rm.content.slice(0, 260)}
                            {rm.content.length > 260 ? "..." : ""}
                          </div>
                        </div>
                      ))}
                      {voiceHistory.slice(-2).map((vh) => (
                        <div
                          key={vh.id}
                          className="flex items-center justify-center gap-1.5 py-1 text-[11px] text-foreground-subtle"
                        >
                          <AudioLines className="size-3" />
                          <span>
                            {vh.label} · {formatCallDurationPadded(vh.durationSecs)}
                          </span>
                        </div>
                      ))}
                    </div>
                  </motion.div>
                ) : null}
              </AnimatePresence>

              {/* Unified Single Bordered Outer Container wrapping BOTH Voice Bar/Peek AND Composer (Image 2 & Image 12!) */}
              <div
                data-testid="bot-image-lightbox-dock"
                className="overflow-hidden rounded-[28px] border border-border/80 bg-card/98 p-1.5 shadow-lg space-y-1.5"
              >
                {voiceCallActive ? (
                  /* Nested Pill 1 (Image 2!): Horizontal Voice Bar inside the shared bordered frame */
                  <div
                    data-testid="bot-image-lightbox-voice-bar"
                    className="flex items-center gap-1.5 rounded-full border border-border/70 bg-background/70 px-2 py-1.5"
                  >
                    <button
                      type="button"
                      onClick={onExpandVoiceFullScreen}
                      aria-label="Open full-screen voice conversation"
                      className="shrink-0"
                    >
                      <BotMascotAvatar
                        botId={bot.id}
                        shape={bot.avatarShape}
                        color={bot.avatarColor}
                        imageUrl={bot.avatarImageUrl}
                        size={28}
                        mood={
                          voicePhase === "connecting"
                            ? "connecting"
                            : voicePhase === "ending"
                              ? "ending"
                              : voicePhase === "thinking"
                                ? "thinking"
                                : voicePhase === "speaking"
                                  ? "speaking"
                                  : voicePhase === "listening" && !voiceMuted
                                    ? "listening"
                                    : "idle"
                        }
                        seed={bot.botKey}
                      />
                    </button>

                    <div className="flex min-w-0 flex-1 items-center h-7">
                      <VoiceWaveformStrip
                        phase={voicePhase}
                        accentColor={bot.avatarColor}
                        micLevel={micLevel}
                        muted={voiceMuted}
                        compact
                      />
                    </div>

                    <button
                      type="button"
                      onClick={() =>
                        setDockPopover((d) =>
                          d === "voice_settings" ? "none" : "voice_settings",
                        )
                      }
                      aria-label="Voice settings"
                      className={`flex size-8 shrink-0 items-center justify-center rounded-full border ${
                        dockPopover === "voice_settings"
                          ? "border-violet-500/40 bg-violet-600/14 text-violet-700 dark:border-violet-400/40 dark:bg-violet-500/20 dark:text-violet-200"
                          : "border-border/70 bg-card text-foreground"
                      }`}
                    >
                      <Settings className="size-3.5" />
                    </button>

                    <button
                      type="button"
                      onClick={() =>
                        setDockPopover((d) =>
                          d === "voice_transcript" ? "none" : "voice_transcript",
                        )
                      }
                      aria-label="Live voice transcript"
                      data-testid="bot-image-lightbox-transcript-btn"
                      className={`flex size-8 shrink-0 items-center justify-center rounded-full border ${
                        dockPopover === "voice_transcript"
                          ? "border-violet-500/40 bg-violet-600/14 text-violet-700 dark:border-violet-400/40 dark:bg-violet-500/20 dark:text-violet-200"
                          : "border-border/70 bg-card text-foreground"
                      }`}
                    >
                      <VoiceMessageBubbleIcon className="size-3.5" />
                    </button>

                    <button
                      type="button"
                      onClick={onToggleVoiceMute}
                      aria-label={voiceMuted ? "Unmute" : "Mute"}
                      className={`flex size-8 shrink-0 items-center justify-center rounded-full border ${
                        voiceMuted
                          ? "border-red-500/40 bg-red-500/12 text-red-500"
                          : "border-border/70 bg-card text-foreground"
                      }`}
                    >
                      {voiceMuted ? <MicOff className="size-3.5" /> : <Mic className="size-3.5" />}
                    </button>

                    <button
                      type="button"
                      onClick={onEndVoiceCall}
                      aria-label="End voice chat"
                      className="flex size-8 shrink-0 items-center justify-center rounded-full bg-[#E5393F] text-white"
                    >
                      <PhoneHangupIcon className="size-3.5" />
                    </button>
                  </div>
                ) : latestPreview ? (
                  /* Collapsible Inline Chat Preview Strip when Voice Call is off (Image 12) */
                  <button
                    type="button"
                    onClick={() => setDockPopover((d) => (d === "chat" ? "none" : "chat"))}
                    className="flex w-full items-center gap-2 rounded-full px-2.5 py-1.5 text-left hover:bg-surface/60"
                  >
                    <BotMascotAvatar
                      shape={bot.avatarShape}
                      color={bot.avatarColor}
                      size={20}
                      mood="still"
                      seed={`${bot.botKey}-strip`}
                    />
                    <span className="min-w-0 flex-1 truncate text-[12.5px] text-foreground-subtle">
                      {latestPreview}
                    </span>
                    <ChevronUp
                      className={`size-3.5 shrink-0 text-foreground-subtle transition-transform ${
                        dockPopover === "chat" ? "rotate-180" : ""
                      }`}
                    />
                  </button>
                ) : null}

                {/* Nested Pill 2 (Image 2 & Image 12): Image Chat Composer inside the exact same outer border */}
                <div className="flex items-center gap-2 rounded-full border border-border/70 bg-background/70 px-2 py-1.5">
                  <button
                    type="button"
                    onClick={() => setBoxMode((v) => !v)}
                    aria-label="Add highlight region"
                    className={`flex size-8 shrink-0 items-center justify-center rounded-full transition-colors ${
                      boxMode ? "bg-blue-500 text-white" : "bg-surface text-foreground"
                    }`}
                  >
                    <Plus className="size-4" />
                  </button>

                  <input
                    type="text"
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        void handleSend();
                      }
                    }}
                    placeholder={
                      boxes.length > 0
                        ? `Describe edits (${boxes.length} ${boxes.length === 1 ? "region" : "regions"})`
                        : `Message about "${image.name}"`
                    }
                    data-testid="bot-image-lightbox-input"
                    className="min-w-0 flex-1 bg-transparent px-1 text-[14px] text-foreground placeholder:text-foreground-subtle/75 outline-none"
                  />

                  {!voiceCallActive && !draft.trim() && boxes.length === 0 ? (
                    <button
                      type="button"
                      onClick={onStartVoiceCall}
                      aria-label="Start voice chat"
                      style={{ backgroundColor: bot.avatarColor }}
                      className="flex size-8 shrink-0 items-center justify-center rounded-full text-white shadow-xs"
                    >
                      <VoiceWaveActionIcon className="size-4" />
                    </button>
                  ) : (
                    <button
                      type="button"
                      disabled={(!draft.trim() && boxes.length === 0) || sending}
                      onClick={() => void handleSend()}
                      aria-label="Send message about image"
                      style={
                        (draft.trim() || boxes.length > 0) && !sending
                          ? { backgroundColor: bot.avatarColor }
                          : undefined
                      }
                      className={`flex size-8 shrink-0 items-center justify-center rounded-full transition-colors ${
                        (draft.trim() || boxes.length > 0) && !sending
                          ? "text-white shadow-xs"
                          : "bg-foreground/15 text-foreground-subtle"
                      }`}
                    >
                      <ArrowUp className="size-4" />
                    </button>
                  )}
                </div>
              </div>
            </div>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}

/**
 * Past Voice Call Transcript Inspector Sheet when user taps a recorded Voice Call marker
 * in the Bot Chat timeline (`Voice chat · 01:37`).
 */
export function VoiceCallRecordSheet({
  record,
  bot,
  onClose,
  onRate,
}: {
  record: VoiceCallRecord | null;
  bot: BotSummary;
  onClose: () => void;
  onRate: (recordId: string, rating: "up" | "down") => void;
}) {
  return (
    <AnimatePresence>
      {record ? (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[150] flex items-end justify-center bg-black/45 p-3 backdrop-blur-xs"
          onClick={onClose}
        >
          <motion.div
            initial={{ opacity: 0, y: 24, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 20 }}
            transition={botSprings.sheet}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-md overflow-hidden rounded-[28px] border border-border/80 bg-card p-4 shadow-2xl space-y-3"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2 min-w-0">
                <AudioLines className="size-4 shrink-0 text-foreground-subtle" />
                <div className="min-w-0">
                  <div className="truncate text-sm font-semibold text-foreground">
                    {record.label}
                  </div>
                  <div className="text-[11px] text-foreground-subtle tabular-nums">
                    {bot.name} · {formatCallDurationPadded(record.durationSecs)}
                  </div>
                </div>
              </div>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => onRate(record.id, "up")}
                  className={`rounded-full p-1.5 ${
                    record.rating === "up" ? "text-emerald-500" : "text-foreground-subtle"
                  }`}
                >
                  <ThumbsUp className="size-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => onRate(record.id, "down")}
                  className={`rounded-full p-1.5 ${
                    record.rating === "down" ? "text-amber-500" : "text-foreground-subtle"
                  }`}
                >
                  <ThumbsDown className="size-3.5" />
                </button>
                <button
                  type="button"
                  onClick={onClose}
                  className="rounded-full p-1.5 text-foreground-subtle"
                >
                  <X className="size-4" />
                </button>
              </div>
            </div>

            <div className="max-h-[48vh] overflow-y-auto space-y-2.5 pr-1">
              {record.turns.length === 0 ? (
                <p className="py-4 text-center text-xs text-foreground-subtle">
                  No spoken transcript recorded during this call.
                </p>
              ) : (
                record.turns.map((t) => (
                  <div
                    key={t.id}
                    className={`flex ${t.role === "user" ? "justify-end" : "justify-start"}`}
                  >
                    <div
                      className={`max-w-[85%] rounded-2xl px-3.5 py-2 text-xs leading-relaxed ${
                        t.role === "user"
                          ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                          : "bg-surface text-foreground"
                      }`}
                    >
                      {t.text}
                    </div>
                  </div>
                ))
              )}
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
