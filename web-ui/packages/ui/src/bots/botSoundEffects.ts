/**
 * Authentic KiroCrew 0.16.0 Notification & Voice Call Audio Cue Synthesizer + Preferences.
 *
 * Directly ported from `RepoPhanTich/KiroCrew/website/src/hooks/useNotificationSound.ts`:
 * - Uses KiroCrew's exact built-in presets (`chime`, `ding`, `blip`, `pop`, `pulse`) plus
 *   dedicated voice cues (`voice_start`, `voice_end`, `soft_rise`, `soft_drop`).
 * - On Android, routes synthesis to native Kotlin `NativeToneSynthesizer` (`AudioTrack`
 *   44.1kHz PCM16 with identical 32-point smoothstep anti-click envelope and `volume^1.5`
 *   perceptual curve) so cues play reliably with clear loudness even when a background Bot
 *   completes without a recent WebView user gesture.
 * - Falls back seamlessly to Web Audio API `AudioContext` on desktop/browser preview.
 */
import { useSyncExternalStore } from "react";

export interface ToneStep {
  freq: number;
  start: number;
  dur: number;
  gain: number;
}

export type BotSoundCue =
  | "chime"
  | "ding"
  | "blip"
  | "pop"
  | "pulse"
  | "voice_start"
  | "voice_end"
  | "soft_rise"
  | "soft_drop";

export type BotSoundChoice = BotSoundCue | "none";

export interface BotSoundOption {
  id: BotSoundChoice;
  label: string;
  origin: "Notification" | "Voice" | "Silent";
  description: string;
}

export const BOT_SOUND_OPTIONS: readonly BotSoundOption[] = [
  { id: "voice_start", label: "Voice Chime", origin: "Voice", description: "Ascending harmonic C5 -> E5 -> G5" },
  { id: "voice_end", label: "Voice Resolve", origin: "Voice", description: "Soft descending G5 -> E5 -> C5" },
  { id: "chime", label: "Chime", origin: "Notification", description: "Warm 3-note arpeggio (C6 -> E6 -> G6)" },
  { id: "ding", label: "Crystal Ding", origin: "Notification", description: "Crisp crystal bell (1760 Hz)" },
  { id: "blip", label: "Minimal Blip", origin: "Notification", description: "Fast minimal blip (880 Hz)" },
  { id: "pop", label: "Soft Pop", origin: "Notification", description: "Soft low bubble pop (220 Hz)" },
  { id: "pulse", label: "Double Pulse", origin: "Notification", description: "Alternating dual pulse (660/880 Hz)" },
  { id: "soft_rise", label: "Soft Rise", origin: "Voice", description: "Gentle 2-tone upward lift" },
  { id: "soft_drop", label: "Soft Drop", origin: "Voice", description: "Gentle 2-tone downward settle" },
  { id: "none", label: "Silent", origin: "Silent", description: "Mute this event" },
] as const;

export const NOTIFICATION_SOUND_OPTIONS: readonly BotSoundOption[] = BOT_SOUND_OPTIONS.filter(
  (o) => o.origin === "Notification" || o.id === "none",
);

export const VOICE_START_SOUND_OPTIONS: readonly BotSoundOption[] = BOT_SOUND_OPTIONS.filter(
  (o) =>
    o.id === "voice_start" ||
    o.id === "soft_rise" ||
    o.origin === "Notification" ||
    o.id === "none",
);

export const VOICE_END_SOUND_OPTIONS: readonly BotSoundOption[] = BOT_SOUND_OPTIONS.filter(
  (o) =>
    o.id === "voice_end" ||
    o.id === "soft_drop" ||
    o.origin === "Notification" ||
    o.id === "none",
);

export interface BotSoundPrefs {
  enabled: boolean;
  volume: number;
  voiceStartCue: BotSoundChoice;
  voiceEndCue: BotSoundChoice;
  notificationCue: BotSoundChoice;
  backgroundPopupEnabled: boolean;
  mutedBotIds: string[];
}

const SOUND_PREFS_STORAGE_KEY = "androidcode_sound_prefs_v1";

const DEFAULT_SOUND_PREFS: BotSoundPrefs = {
  enabled: true,
  volume: 0.78,
  voiceStartCue: "voice_start",
  voiceEndCue: "voice_end",
  notificationCue: "chime",
  backgroundPopupEnabled: true,
  mutedBotIds: [],
};

const VALID_CHOICES = new Set<string>(BOT_SOUND_OPTIONS.map((o) => o.id));

let cachedPrefs: BotSoundPrefs | null = null;
const prefsListeners = new Set<() => void>();

function normalizeChoice(raw: unknown, fallback: BotSoundChoice): BotSoundChoice {
  return typeof raw === "string" && VALID_CHOICES.has(raw) ? (raw as BotSoundChoice) : fallback;
}

function normalizeMutedIds(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  return Array.from(new Set(raw.filter((v): v is string => typeof v === "string" && v.trim().length > 0)));
}

export function loadBotSoundPrefs(): BotSoundPrefs {
  if (cachedPrefs) return cachedPrefs;
  if (typeof window === "undefined") {
    cachedPrefs = { ...DEFAULT_SOUND_PREFS };
    return cachedPrefs;
  }
  try {
    const raw = window.localStorage.getItem(SOUND_PREFS_STORAGE_KEY);
    if (!raw) {
      cachedPrefs = { ...DEFAULT_SOUND_PREFS };
      return cachedPrefs;
    }
    const parsed = JSON.parse(raw) as Partial<BotSoundPrefs>;
    cachedPrefs = {
      enabled: typeof parsed.enabled === "boolean" ? parsed.enabled : DEFAULT_SOUND_PREFS.enabled,
      volume:
        typeof parsed.volume === "number" && Number.isFinite(parsed.volume)
          ? Math.max(0, Math.min(1, parsed.volume))
          : DEFAULT_SOUND_PREFS.volume,
      voiceStartCue: normalizeChoice(parsed.voiceStartCue, DEFAULT_SOUND_PREFS.voiceStartCue),
      voiceEndCue: normalizeChoice(parsed.voiceEndCue, DEFAULT_SOUND_PREFS.voiceEndCue),
      notificationCue: normalizeChoice(parsed.notificationCue, DEFAULT_SOUND_PREFS.notificationCue),
      backgroundPopupEnabled:
        typeof parsed.backgroundPopupEnabled === "boolean"
          ? parsed.backgroundPopupEnabled
          : DEFAULT_SOUND_PREFS.backgroundPopupEnabled,
      mutedBotIds: normalizeMutedIds(parsed.mutedBotIds),
    };
    return cachedPrefs;
  } catch {
    cachedPrefs = { ...DEFAULT_SOUND_PREFS };
    return cachedPrefs;
  }
}

export function saveBotSoundPrefs(patch: Partial<BotSoundPrefs>): BotSoundPrefs {
  const cur = loadBotSoundPrefs();
  const next: BotSoundPrefs = {
    enabled: typeof patch.enabled === "boolean" ? patch.enabled : cur.enabled,
    volume:
      typeof patch.volume === "number" && Number.isFinite(patch.volume)
        ? Math.max(0, Math.min(1, patch.volume))
        : cur.volume,
    voiceStartCue: normalizeChoice(patch.voiceStartCue, cur.voiceStartCue),
    voiceEndCue: normalizeChoice(patch.voiceEndCue, cur.voiceEndCue),
    notificationCue: normalizeChoice(patch.notificationCue, cur.notificationCue),
    backgroundPopupEnabled:
      typeof patch.backgroundPopupEnabled === "boolean"
        ? patch.backgroundPopupEnabled
        : cur.backgroundPopupEnabled,
    mutedBotIds:
      patch.mutedBotIds !== undefined ? normalizeMutedIds(patch.mutedBotIds) : cur.mutedBotIds,
  };
  cachedPrefs = next;
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(SOUND_PREFS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore storage quota errors
    }
  }
  for (const fn of prefsListeners) fn();
  return next;
}

export function isBotNotificationsMuted(botId: string): boolean {
  if (!botId) return false;
  return loadBotSoundPrefs().mutedBotIds.includes(botId);
}

export function muteBotNotifications(botId: string): BotSoundPrefs {
  const cur = loadBotSoundPrefs();
  if (!botId || cur.mutedBotIds.includes(botId)) return cur;
  return saveBotSoundPrefs({ mutedBotIds: [...cur.mutedBotIds, botId] });
}

export function unmuteBotNotifications(botId: string): BotSoundPrefs {
  const cur = loadBotSoundPrefs();
  if (!botId || !cur.mutedBotIds.includes(botId)) return cur;
  return saveBotSoundPrefs({ mutedBotIds: cur.mutedBotIds.filter((id) => id !== botId) });
}

export function toggleBotNotificationsMuted(botId: string): boolean {
  if (isBotNotificationsMuted(botId)) {
    unmuteBotNotifications(botId);
    return false;
  }
  muteBotNotifications(botId);
  return true;
}

export function useBotSoundPrefs(): BotSoundPrefs {
  return useSyncExternalStore(
    (cb) => {
      prefsListeners.add(cb);
      return () => prefsListeners.delete(cb);
    },
    loadBotSoundPrefs,
    () => DEFAULT_SOUND_PREFS,
  );
}

const PRESETS: Record<BotSoundCue, { steps: ToneStep[]; outputGain: number }> = {
  // Exact KiroCrew 0.16.0 presets (`useNotificationSound.ts:321-353`)
  chime: {
    steps: [
      { freq: 1047, start: 0, dur: 0.3, gain: 1.0 },
      { freq: 1319, start: 0.15, dur: 0.35, gain: 1.0 },
      { freq: 1568, start: 0.3, dur: 0.4, gain: 0.85 },
    ],
    outputGain: 0.89,
  },
  ding: {
    steps: [{ freq: 1760, start: 0, dur: 0.45, gain: 1.0 }],
    outputGain: 0.98,
  },
  blip: {
    steps: [{ freq: 880, start: 0, dur: 0.08, gain: 1.0 }],
    outputGain: 0.98,
  },
  pop: {
    steps: [{ freq: 220, start: 0, dur: 0.12, gain: 0.9 }],
    outputGain: 0.98,
  },
  pulse: {
    steps: [
      { freq: 660, start: 0, dur: 0.12, gain: 1.0 },
      { freq: 880, start: 0.15, dur: 0.12, gain: 1.0 },
      { freq: 660, start: 0.3, dur: 0.12, gain: 0.9 },
      { freq: 880, start: 0.45, dur: 0.12, gain: 0.9 },
    ],
    outputGain: 0.98,
  },
  // Warm ascending harmonic chime for Voice Chat Open (C5 -> E5 -> G5)
  voice_start: {
    steps: [
      { freq: 523.25, start: 0, dur: 0.16, gain: 0.85 },
      { freq: 659.25, start: 0.075, dur: 0.18, gain: 0.92 },
      { freq: 783.99, start: 0.15, dur: 0.24, gain: 1.0 },
    ],
    outputGain: 0.9,
  },
  // Clean descending resolve for Voice Chat Close (G5 -> E5 -> C5)
  voice_end: {
    steps: [
      { freq: 783.99, start: 0, dur: 0.13, gain: 0.82 },
      { freq: 659.25, start: 0.08, dur: 0.15, gain: 0.86 },
      { freq: 523.25, start: 0.16, dur: 0.24, gain: 0.9 },
    ],
    outputGain: 0.9,
  },
  soft_rise: {
    steps: [
      { freq: 587.33, start: 0, dur: 0.16, gain: 0.85 },
      { freq: 880, start: 0.09, dur: 0.24, gain: 0.95 },
    ],
    outputGain: 0.92,
  },
  soft_drop: {
    steps: [
      { freq: 783.99, start: 0, dur: 0.16, gain: 0.85 },
      { freq: 440, start: 0.09, dur: 0.24, gain: 0.9 },
    ],
    outputGain: 0.92,
  },
};

const ATTACK_DURATION = 0.005;
const RELEASE_DURATION = 0.005;
const ENVELOPE_FLOOR_RATIO = 0.01;
const VOLUME_EXPONENT = 1.5;
const CURVE_POINTS = 32;

let ctxSingleton: AudioContext | null = null;
let closedRecoveryCount = 0;
const MAX_CLOSED_RECOVERIES = 3;

function getAudioCtx(): AudioContext | null {
  if (typeof window === "undefined") return null;
  if (ctxSingleton && ctxSingleton.state !== "closed") return ctxSingleton;
  if (ctxSingleton?.state === "closed") {
    ctxSingleton = null;
    closedRecoveryCount += 1;
    if (closedRecoveryCount >= MAX_CLOSED_RECOVERIES) return null;
  }
  const AC =
    window.AudioContext ||
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AC) return null;
  try {
    ctxSingleton = new AC();
  } catch {
    return null;
  }
  return ctxSingleton;
}

function smoothstepCurve(from: number, to: number): Float32Array<ArrayBuffer> {
  const buf = new ArrayBuffer(CURVE_POINTS * 4);
  const arr = new Float32Array(buf);
  for (let i = 0; i < CURVE_POINTS; i += 1) {
    const x = i / (CURVE_POINTS - 1);
    const smooth = x * x * (3 - 2 * x);
    arr[i] = from + (to - from) * smooth;
  }
  return arr;
}

function scheduleEnvelope(
  gainParam: AudioParam,
  start: number,
  duration: number,
  peak: number,
): void {
  const safeDur = Math.max(ATTACK_DURATION + RELEASE_DURATION + 0.01, duration);
  const floor = Math.max(0.0001, peak * ENVELOPE_FLOOR_RATIO);
  const releaseStart = start + safeDur - RELEASE_DURATION;
  try {
    gainParam.setValueCurveAtTime(smoothstepCurve(0, peak), start, ATTACK_DURATION);
    gainParam.exponentialRampToValueAtTime(floor, releaseStart);
    gainParam.setValueCurveAtTime(smoothstepCurve(floor, 0), releaseStart, RELEASE_DURATION);
  } catch {
    gainParam.setValueAtTime(0.0001, start);
    gainParam.linearRampToValueAtTime(peak, start + ATTACK_DURATION);
    gainParam.exponentialRampToValueAtTime(floor, releaseStart);
    gainParam.linearRampToValueAtTime(0.0001, start + safeDur);
  }
}

function scheduleSteps(
  ctx: AudioContext,
  preset: { steps: ToneStep[]; outputGain: number },
  volume: number,
): void {
  closedRecoveryCount = 0;
  const now = ctx.currentTime + 0.005;
  const perceptualVolume = Math.min(1, Math.max(0, volume)) ** VOLUME_EXPONENT;
  for (const step of preset.steps) {
    const osc = ctx.createOscillator();
    const g = ctx.createGain();
    osc.type = "sine";
    osc.frequency.value = step.freq;
    const peak = Math.max(0.001, perceptualVolume * step.gain * preset.outputGain);
    scheduleEnvelope(g.gain, now + step.start, step.dur, peak);
    osc.connect(g);
    g.connect(ctx.destination);
    osc.onended = () => {
      try {
        osc.disconnect();
        g.disconnect();
      } catch {
        // ignore
      }
    };
    osc.start(now + step.start);
    osc.stop(now + step.start + step.dur + 0.01);
  }
}

function tryPlayNativeAndroid(
  preset: { steps: ToneStep[]; outputGain: number },
  volume: number,
): boolean {
  if (typeof window === "undefined") return false;
  const bridge = (
    window as unknown as {
      AndroidCodeBridge?: {
        playToneSteps?: (stepsJson: string, outputGain: number, volume: number) => boolean;
      };
    }
  ).AndroidCodeBridge;
  if (!bridge?.playToneSteps) return false;
  try {
    return Boolean(bridge.playToneSteps(JSON.stringify(preset.steps), preset.outputGain, volume));
  } catch {
    return false;
  }
}

/**
 * Play a KiroCrew synthesized audio cue (routes to native Android PCM AudioTrack first,
 * falling back to Web Audio API in desktop browsers).
 */
export function playBotSoundCue(cue: BotSoundChoice, volumeOverride?: number): void {
  if (cue === "none") return;
  const prefs = loadBotSoundPrefs();
  const volume = typeof volumeOverride === "number" ? volumeOverride : prefs.volume;
  if (volume <= 0) return;
  const preset = PRESETS[cue];
  if (!preset) return;

  if (tryPlayNativeAndroid(preset, volume)) return;

  const ctx = getAudioCtx();
  if (!ctx) return;

  if (ctx.state === "suspended") {
    ctx
      .resume()
      .then(() => {
        if (ctx.state === "running") scheduleSteps(ctx, preset, volume);
      })
      .catch(() => {});
    return;
  }
  if (ctx.state === "running") {
    scheduleSteps(ctx, preset, volume);
  }
}

/** Play user's configured Voice Chat Open sound (respects master sound toggle). */
export function playVoiceStartCue(): void {
  const prefs = loadBotSoundPrefs();
  if (!prefs.enabled || prefs.voiceStartCue === "none") return;
  playBotSoundCue(prefs.voiceStartCue, prefs.volume);
}

/** Play user's configured Voice Chat Close sound (respects master sound toggle). */
export function playVoiceEndCue(): void {
  const prefs = loadBotSoundPrefs();
  if (!prefs.enabled || prefs.voiceEndCue === "none") return;
  playBotSoundCue(prefs.voiceEndCue, prefs.volume);
}

/** Play user's configured KiroCrew App / Bot Completion Notification sound. */
export function playAppNotificationCue(): void {
  const prefs = loadBotSoundPrefs();
  if (!prefs.enabled || prefs.notificationCue === "none") return;
  playBotSoundCue(prefs.notificationCue, prefs.volume);
}

/** Preview a sound choice directly from Settings even if master toggle is currently off. */
export function previewBotSoundCue(cue: BotSoundChoice, volumeOverride?: number): void {
  if (cue === "none") return;
  const prefs = loadBotSoundPrefs();
  playBotSoundCue(cue, typeof volumeOverride === "number" ? volumeOverride : Math.max(0.5, prefs.volume));
}
