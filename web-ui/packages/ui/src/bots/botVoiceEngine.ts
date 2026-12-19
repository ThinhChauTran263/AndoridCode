/**
 * AndroidCode Bot Voice Engine — ported from KiroCrew (`voice_reply.py`, `speech_languages.py`,
 * `voiceSpeed.ts`, `clientSpeech.ts`) and adapted to Android native `TextToSpeech` + `SpeechRecognizer`
 * via `window.AndroidCodeBridge` with full Web Speech API fallback.
 *
 * Powers:
 * - Real-time voice conversation (listen -> partial captions + live mic RMS -> send to Bot -> speak reply sentence-by-sentence -> auto-listen loop)
 * - Voice personas with taglines & live preview playback (Altair, Ara, Atlas, Aurora, Carina, Castor, Celeste, Claudia, Cosmo, Helios, ...)
 * - Speed presets (0.75x, 1x, 1.25x, 1.5x, 2x)
 * - Multi-language support with smart Auto detection
 * - Persisted per-Bot Voice Call history records inside the chat timeline
 */

import { useSyncExternalStore } from "react";

export interface BotVoicePersona {
  id: string;
  label: string;
  tagline: string;
  genderHint: "female" | "male" | "neutral";
  pitch: number;
  voiceHint: string;
  sampleLine: string;
}

export const BOT_VOICE_PERSONAS: BotVoicePersona[] = [
  { id: "Altair", label: "Altair", tagline: "Elegant & refined", genderHint: "male", pitch: 0.96, voiceHint: "male-altair", sampleLine: "Hi, I'm Altair, ready to help." },
  { id: "Ara", label: "Ara", tagline: "Warm & friendly", genderHint: "female", pitch: 1.02, voiceHint: "female-ara", sampleLine: "Hi, I'm Ara. What are we working on?" },
  { id: "Atlas", label: "Atlas", tagline: "Firm & reassuring", genderHint: "male", pitch: 0.93, voiceHint: "male-atlas", sampleLine: "Atlas here. Let's get started." },
  { id: "Aurora", label: "Aurora", tagline: "Serene & steady", genderHint: "female", pitch: 1.04, voiceHint: "female-aurora", sampleLine: "Hello, I'm Aurora." },
  { id: "Carina", label: "Carina", tagline: "Soft & empathetic", genderHint: "female", pitch: 1.0, voiceHint: "female-carina", sampleLine: "Hi, I'm Carina, listening whenever you're ready." },
  { id: "Castor", label: "Castor", tagline: "Easygoing & real", genderHint: "male", pitch: 0.98, voiceHint: "male-castor", sampleLine: "Castor online. Tell me what you need." },
  { id: "Celeste", label: "Celeste", tagline: "Clear & luminous", genderHint: "female", pitch: 1.05, voiceHint: "female-celeste", sampleLine: "Hi, I'm Celeste." },
  { id: "Claudia", label: "Claudia", tagline: "Crisp & poised", genderHint: "female", pitch: 0.99, voiceHint: "female-claudia", sampleLine: "Claudia here. How can I assist?" },
  { id: "Cosmo", label: "Cosmo", tagline: "Playful & bright", genderHint: "neutral", pitch: 1.02, voiceHint: "cosmo", sampleLine: "Hey, I'm Cosmo." },
  { id: "Helios", label: "Helios", tagline: "Calm & resonant", genderHint: "male", pitch: 0.95, voiceHint: "male-helios", sampleLine: "Helios ready. Go ahead." },
  { id: "Luna", label: "Luna", tagline: "Gentle & melodic", genderHint: "female", pitch: 1.03, voiceHint: "female-luna", sampleLine: "Hi, I'm Luna." },
  { id: "Nova", label: "Nova", tagline: "Bright & energetic", genderHint: "female", pitch: 1.01, voiceHint: "female-nova", sampleLine: "Nova here. Ready when you are." },
  { id: "Orion", label: "Orion", tagline: "Deep & composed", genderHint: "male", pitch: 0.92, voiceHint: "male-orion", sampleLine: "Orion standing by." },
  { id: "Ruth", label: "Ruth", tagline: "Natural & balanced", genderHint: "female", pitch: 1.0, voiceHint: "female-ruth", sampleLine: "Hi, I'm Ruth." },
  { id: "Matthew", label: "Matthew", tagline: "Clear & direct", genderHint: "male", pitch: 0.97, voiceHint: "male-matthew", sampleLine: "Hello, I'm Matthew." },
];

export const BOT_VOICE_SPEED_OPTIONS: Array<{ value: number; label: string }> = [
  { value: 0.75, label: "0.75x" },
  { value: 1.0, label: "1.0x" },
  { value: 1.25, label: "1.25x" },
  { value: 1.5, label: "1.5x" },
  { value: 2.0, label: "2.0x" },
];

export interface BotVoiceLanguageOption {
  code: string;
  label: string;
}

export const BOT_VOICE_LANGUAGES: BotVoiceLanguageOption[] = [
  { code: "auto", label: "Auto-detect" },
  { code: "en-US", label: "English" },
  { code: "vi-VN", label: "Vietnamese" },
  { code: "ar-EG", label: "Arabic (Egypt)" },
  { code: "ar-SA", label: "Arabic (Saudi Arabia)" },
  { code: "ar-AE", label: "Arabic (UAE)" },
  { code: "bn-BD", label: "Bengali" },
  { code: "ca-ES", label: "Catalan" },
  { code: "zh-CN", label: "Chinese (Simplified)" },
  { code: "da-DK", label: "Danish" },
  { code: "fr-FR", label: "French" },
  { code: "de-DE", label: "German" },
  { code: "hi-IN", label: "Hindi" },
  { code: "id-ID", label: "Indonesian" },
  { code: "it-IT", label: "Italian" },
  { code: "ja-JP", label: "Japanese" },
  { code: "ko-KR", label: "Korean" },
  { code: "pt-BR", label: "Portuguese (Brazil)" },
  { code: "ru-RU", label: "Russian" },
  { code: "es-ES", label: "Spanish" },
  { code: "th-TH", label: "Thai" },
];

export interface BotVoicePrefs {
  voiceId: string;
  speed: number;
  language: string; // "auto" or BCP-47 code
}

export interface VoiceCallTurn {
  id: string;
  role: "user" | "assistant";
  text: string;
  timestampMs: number;
}

export interface VoiceCallRecord {
  id: string;
  botId: string;
  label: string;
  durationSecs: number;
  startedAtMs: number;
  endedAtMs: number;
  turns: VoiceCallTurn[];
  rating?: "up" | "down" | null;
}

const PREFS_STORAGE_PREFIX = "androidcode.bot.voice.v1.";
const HISTORY_STORAGE_PREFIX = "androidcode.bot.voice.history.v1.";

export function findVoicePersona(voiceId: string): BotVoicePersona {
  return (
    BOT_VOICE_PERSONAS.find((v) => v.id.toLowerCase() === voiceId.toLowerCase()) ??
    BOT_VOICE_PERSONAS.find((v) => v.id === "Carina") ??
    BOT_VOICE_PERSONAS[0]!
  );
}

export function formatVoiceLanguageLabel(code: string): string {
  const clean = (code || "auto").trim();
  const match = BOT_VOICE_LANGUAGES.find((l) => l.code.toLowerCase() === clean.toLowerCase());
  return match ? match.label : clean || "Auto-detect";
}

export function formatVoiceSpeedLabel(speed: number): string {
  if (!Number.isFinite(speed) || speed <= 0) return "1.0x";
  const rounded = Math.round(speed * 100) / 100;
  if (Number.isInteger(rounded)) return `${rounded.toFixed(1)}x`;
  return `${rounded.toFixed(2).replace(/(\.\d)0$/, "$1")}x`;
}

export function loadBotVoicePrefs(
  botId: string,
  defaults?: { voiceLocale?: string; voiceRate?: number },
): BotVoicePrefs {
  const fallbackLang =
    defaults?.voiceLocale && defaults.voiceLocale.trim() ? defaults.voiceLocale.trim() : "auto";
  const fallbackSpeed =
    defaults?.voiceRate && Number.isFinite(defaults.voiceRate) ? defaults.voiceRate : 1.0;

  try {
    const raw = window.localStorage.getItem(`${PREFS_STORAGE_PREFIX}${botId}`);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<BotVoicePrefs>;
      return {
        voiceId: parsed.voiceId && typeof parsed.voiceId === "string" ? parsed.voiceId : "Carina",
        speed:
          typeof parsed.speed === "number" && Number.isFinite(parsed.speed)
            ? Math.max(0.5, Math.min(2.0, parsed.speed))
            : fallbackSpeed,
        language:
          typeof parsed.language === "string" && parsed.language.trim()
            ? parsed.language.trim()
            : fallbackLang,
      };
    }
  } catch {
    // ignore storage errors
  }

  return {
    voiceId: "Carina",
    speed: Math.max(0.5, Math.min(2.0, fallbackSpeed)),
    language: fallbackLang,
  };
}

export function saveBotVoicePrefs(botId: string, prefs: BotVoicePrefs): void {
  try {
    window.localStorage.setItem(`${PREFS_STORAGE_PREFIX}${botId}`, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}

export function loadBotVoiceHistory(botId: string): VoiceCallRecord[] {
  try {
    const raw = window.localStorage.getItem(`${HISTORY_STORAGE_PREFIX}${botId}`);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as VoiceCallRecord[]) : [];
  } catch {
    return [];
  }
}

export function saveBotVoiceHistory(botId: string, records: VoiceCallRecord[]): void {
  try {
    window.localStorage.setItem(
      `${HISTORY_STORAGE_PREFIX}${botId}`,
      JSON.stringify(records.slice(-30)),
    );
  } catch {
    // ignore storage errors
  }
}

export function deriveVoiceCallLabel(turns: VoiceCallTurn[]): string {
  const firstUser = turns.find((t) => t.role === "user" && t.text.trim().length > 0);
  if (!firstUser) return "Voice chat";
  const clean = firstUser.text.replace(/\s+/g, " ").trim();
  return clean.length > 34 ? `${clean.slice(0, 34).trim()}...` : clean;
}

/**
 * Port of KiroCrew `voice_reply.py::strip_markdown` + credential redaction:
 * converts markdown replies into crisp, natural spoken prose.
 */
export function stripMarkdownForSpeech(raw: string): string {
  let t = raw;
  t = t.replace(/```diff[\s\S]*?```/gi, " (diff block) ");
  t = t.replace(/```[\s\S]*?```/g, " (code block) ");
  t = t.replace(/<decision[\s\S]*?<\/decision>/gi, " ");
  t = t.replace(/<mcwidget[\s\S]*?<\/mcwidget>/gi, " (widget) ");
  t = t.replace(/\[OPTIONS:.*?\]/gi, " ");
  t = t.replace(/(?:^\|.+\|$\n?){2,}/gm, " (table) ");
  t = t.replace(/`([^`]+)`/g, (_m, inner: string) =>
    inner.length > 32 || inner.includes("/") || inner.includes("\\") ? " file path " : inner,
  );
  t = t.replace(/\[([^\[\]]+)\]\([^)]+\)/g, "$1");
  t = t.replace(/https?:\/\/\S+/g, " link ");
  t = t.replace(/<\/?[a-zA-Z][^>]*>/g, "");
  t = t.replace(/^#+\s*/gm, "");
  t = t.replace(/^[-*•]\s+/gm, "");
  t = t.replace(/[*_~]+/g, "");
  t = t.replace(
    /\b(?:sk-[A-Za-z0-9_-]{12,}|AIza[A-Za-z0-9_-]{16,}|ghp_[A-Za-z0-9]{16,})\b/g,
    "redacted key",
  );
  t = t.replace(/[\u{1F300}-\u{1FAFF}\u{2700}-\u{27BF}\u{FE00}-\u{FE0F}]+/gu, "");
  t = t.replace(/\s+/g, " ").trim();
  return t.slice(0, 2900);
}

/**
 * Port of KiroCrew `voice_reply.py::_SENTENCE_SPLIT_RE`:
 * splits prose on Latin (.!?) + CJK (。！？；) + Devanagari/Arabic boundaries.
 */
export function splitSpeakableChunks(cleanText: string): string[] {
  if (!cleanText.trim()) return [];
  const rawParts = cleanText
    .split(/(?<=[.!?])\s+|(?<=[。！？；।॥؟۔])\s*|\n+/)
    .map((s) => s.trim())
    .filter(Boolean);

  const chunks: string[] = [];
  let current = "";
  for (const part of rawParts) {
    if (!current) {
      current = part;
    } else if (current.length + 1 + part.length <= 220) {
      current = `${current} ${part}`;
    } else {
      chunks.push(current);
      current = part;
    }
  }
  if (current) chunks.push(current);
  return chunks;
}

interface AndroidVoiceBridge {
  voiceInput?: (cbId: string, locale?: string) => void;
  stopVoiceInput?: () => void;
  speakText?: (text: string, locale?: string, rate?: number) => void;
  speakTextWithOptions?: (
    text: string,
    locale?: string,
    rate?: number,
    pitch?: number,
    voiceHint?: string,
    utteranceId?: string,
  ) => void;
  stopSpeaking?: () => void;
  getTtsVoices?: () => string;
}

type VoiceWindow = Window & {
  AndroidCodeBridge?: AndroidVoiceBridge;
  __androidCodeResolveCallback?: (id: string, val: unknown, err?: string) => void;
  __androidCodeTtsEvent?: (event: string, utteranceId: string) => void;
  __androidCodeVoiceLevel?: (level: number) => void;
  __androidCodeVoicePartial?: (text: string) => void;
  SpeechRecognition?: new () => WebSpeechRec;
  webkitSpeechRecognition?: new () => WebSpeechRec;
};

interface WebSpeechRec {
  lang: string;
  interimResults: boolean;
  continuous?: boolean;
  onresult: ((e: { results: ArrayLike<ArrayLike<{ transcript: string }> & { isFinal?: boolean }> }) => void) | null;
  onerror: ((e: { error?: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
  abort?: () => void;
}

let activeSpeechRunId = 0;
let activeWebRec: WebSpeechRec | null = null;
const pendingTtsResolvers = new Map<string, (event: string) => void>();

function ensureTtsBridgeListener(): void {
  const win = window as unknown as VoiceWindow;
  if (!win.__androidCodeTtsEvent) {
    win.__androidCodeTtsEvent = (event: string, utteranceId: string) => {
      if (event === "done" || event === "error") {
        const resolver = pendingTtsResolvers.get(utteranceId);
        if (resolver) {
          pendingTtsResolvers.delete(utteranceId);
          resolver(event);
        }
      }
    };
  }
}

export function stopBotSpeech(): void {
  activeSpeechRunId += 1;
  for (const [, resolve] of pendingTtsResolvers) {
    resolve("cancelled");
  }
  pendingTtsResolvers.clear();
  const win = window as unknown as VoiceWindow;
  try {
    win.AndroidCodeBridge?.stopSpeaking?.();
  } catch {
    // ignore
  }
  try {
    if (typeof window !== "undefined" && "speechSynthesis" in window) {
      window.speechSynthesis.cancel();
      if (window.speechSynthesis.paused) {
        window.speechSynthesis.resume();
      }
    }
  } catch {
    // ignore
  }
}

function speakSingleChunk(
  chunk: string,
  prefs: BotVoicePrefs,
  runId: number,
): Promise<boolean> {
  const win = window as unknown as VoiceWindow;
  const persona = findVoicePersona(prefs.voiceId);
  const bridge = win.AndroidCodeBridge;

  if (bridge?.speakTextWithOptions || bridge?.speakText) {
    ensureTtsBridgeListener();
    const utteranceId = `bot_utt_${runId}_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
    const estMs = Math.max(
      4500,
      Math.min(28000, Math.round((chunk.length * 95) / Math.max(0.5, prefs.speed)) + 3000),
    );

    return new Promise((resolve) => {
      const timer = window.setTimeout(() => {
        pendingTtsResolvers.delete(utteranceId);
        resolve(activeSpeechRunId === runId);
      }, estMs);

      pendingTtsResolvers.set(utteranceId, (evt) => {
        window.clearTimeout(timer);
        resolve(evt === "done" && activeSpeechRunId === runId);
      });

      try {
        if (bridge.speakTextWithOptions) {
          bridge.speakTextWithOptions(
            chunk,
            prefs.language || "auto",
            prefs.speed,
            persona.pitch,
            persona.voiceHint,
            utteranceId,
          );
        } else if (bridge.speakText) {
          bridge.speakText(
            chunk,
            prefs.language === "auto" ? undefined : prefs.language,
            prefs.speed,
          );
          window.setTimeout(() => {
            if (pendingTtsResolvers.has(utteranceId)) {
              pendingTtsResolvers.delete(utteranceId);
              window.clearTimeout(timer);
              resolve(activeSpeechRunId === runId);
            }
          }, Math.max(1200, Math.round((chunk.length * 65) / Math.max(0.5, prefs.speed))));
        }
      } catch {
        window.clearTimeout(timer);
        pendingTtsResolvers.delete(utteranceId);
        resolve(false);
      }
    });
  }

  if (typeof window !== "undefined" && "speechSynthesis" in window && "SpeechSynthesisUtterance" in window) {
    return new Promise((resolve) => {
      try {
        window.speechSynthesis.cancel();
        const utter = new SpeechSynthesisUtterance(chunk);
        utter.rate = Math.max(0.5, Math.min(2.0, prefs.speed));
        utter.pitch = persona.pitch;
        if (prefs.language && prefs.language !== "auto") {
          utter.lang = prefs.language;
        }
        const voices = window.speechSynthesis.getVoices?.() ?? [];
        if (voices.length > 0) {
          const langPrefix =
            (prefs.language === "auto" ? "en" : prefs.language).split("-")[0]?.toLowerCase() ?? "en";
          const pool = voices.filter((v) => v.lang.toLowerCase().startsWith(langPrefix));
          const list = pool.length > 0 ? pool : voices;
          const idx =
            Math.abs(persona.id.split("").reduce((acc, c) => acc * 31 + c.charCodeAt(0), 7)) %
            list.length;
          if (list[idx]) utter.voice = list[idx];
        }
        utter.onend = () => resolve(activeSpeechRunId === runId);
        utter.onerror = () => resolve(false);
        window.speechSynthesis.speak(utter);
      } catch {
        resolve(false);
      }
    });
  }

  return Promise.resolve(false);
}

export async function speakBotText(
  rawText: string,
  prefs: BotVoicePrefs,
  callbacks?: { onStart?: () => void; onEnd?: () => void },
): Promise<boolean> {
  const clean = stripMarkdownForSpeech(rawText);
  const chunks = splitSpeakableChunks(clean);
  if (chunks.length === 0) {
    callbacks?.onEnd?.();
    return false;
  }

  stopBotSpeech();
  const runId = activeSpeechRunId;
  callbacks?.onStart?.();

  let spokeAny = false;
  try {
    for (const chunk of chunks) {
      if (activeSpeechRunId !== runId) break;
      const ok = await speakSingleChunk(chunk, prefs, runId);
      if (ok) spokeAny = true;
      if (activeSpeechRunId !== runId) break;
    }
  } finally {
    if (activeSpeechRunId === runId) {
      callbacks?.onEnd?.();
    }
  }
  return spokeAny;
}

export function stopBotListening(): void {
  const win = window as unknown as VoiceWindow;
  win.__androidCodeVoiceLevel = undefined;
  win.__androidCodeVoicePartial = undefined;
  try {
    win.AndroidCodeBridge?.stopVoiceInput?.();
  } catch {
    // ignore
  }
  if (activeWebRec) {
    try {
      activeWebRec.abort ? activeWebRec.abort() : activeWebRec.stop();
    } catch {
      // ignore
    }
    activeWebRec = null;
  }
}

export interface ListenResult {
  transcript: string | null;
  error: string | null;
}

export function listenForSpeech(
  language: string,
  callbacks?: {
    onLevel?: (level01: number) => void;
    onPartial?: (partial: string) => void;
  },
): Promise<ListenResult> {
  return new Promise((resolve) => {
    const win = window as unknown as VoiceWindow;
    win.__androidCodeVoiceLevel = callbacks?.onLevel;
    win.__androidCodeVoicePartial = callbacks?.onPartial;

    const cleanup = () => {
      if (win.__androidCodeVoiceLevel === callbacks?.onLevel) {
        win.__androidCodeVoiceLevel = undefined;
      }
      if (win.__androidCodeVoicePartial === callbacks?.onPartial) {
        win.__androidCodeVoicePartial = undefined;
      }
      callbacks?.onLevel?.(0);
    };

    if (win.AndroidCodeBridge?.voiceInput) {
      const cbId = `bot_call_stt_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
      const prev = win.__androidCodeResolveCallback;
      const timer = window.setTimeout(() => {
        if (prev) win.__androidCodeResolveCallback = prev;
        cleanup();
        resolve({ transcript: null, error: "timeout" });
      }, 32_000);

      win.__androidCodeResolveCallback = (id: string, val: unknown, err?: string) => {
        if (id === cbId) {
          window.clearTimeout(timer);
          if (prev) win.__androidCodeResolveCallback = prev;
          cleanup();
          if (err) {
            resolve({ transcript: null, error: err });
          } else {
            const text = typeof val === "string" ? val.trim() : "";
            resolve({ transcript: text || null, error: text ? null : "no_speech" });
          }
          return;
        }
        prev?.(id, val, err);
      };

      try {
        win.AndroidCodeBridge.voiceInput(cbId, language || "auto");
      } catch {
        window.clearTimeout(timer);
        if (prev) win.__androidCodeResolveCallback = prev;
        cleanup();
        resolve({ transcript: null, error: "stt_unavailable" });
      }
      return;
    }

    const Rec = win.SpeechRecognition || win.webkitSpeechRecognition;
    if (Rec) {
      try {
        const rec = new Rec();
        activeWebRec = rec;
        rec.lang = language && language !== "auto" ? language : "en-US";
        rec.interimResults = true;
        let settled = false;
        let latest = "";
        rec.onresult = (e) => {
          const parts: string[] = [];
          let isFinal = false;
          for (let i = 0; i < e.results.length; i += 1) {
            const r = e.results[i];
            const piece = r?.[0]?.transcript ?? "";
            if (piece) parts.push(piece);
            if (r?.isFinal) isFinal = true;
          }
          latest = parts.join(" ").trim();
          if (latest) {
            callbacks?.onPartial?.(latest);
            callbacks?.onLevel?.(0.65);
          }
          if (isFinal && !settled) {
            settled = true;
            activeWebRec = null;
            cleanup();
            resolve({ transcript: latest || null, error: null });
          }
        };
        rec.onerror = (e) => {
          if (!settled) {
            settled = true;
            activeWebRec = null;
            cleanup();
            resolve({ transcript: latest || null, error: latest ? null : (e?.error ?? "error") });
          }
        };
        rec.onend = () => {
          if (!settled) {
            settled = true;
            activeWebRec = null;
            cleanup();
            resolve({ transcript: latest || null, error: latest ? null : "no_speech" });
          }
        };
        rec.start();
        return;
      } catch {
        // fallback below
      }
    }

    cleanup();
    resolve({ transcript: null, error: "stt_unavailable" });
  });
}

export function formatCallDuration(elapsedSecs: number): string {
  const safe = Math.max(0, Math.floor(elapsedSecs));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export function formatCallDurationPadded(elapsedSecs: number): string {
  const safe = Math.max(0, Math.floor(elapsedSecs));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${mins.toString().padStart(2, "0")}:${secs.toString().padStart(2, "0")}`;
}

export type LiveVoiceTelemetryPhase =
  | "idle"
  | "connecting"
  | "listening"
  | "thinking"
  | "speaking"
  | "ending";

export interface LiveVoiceTelemetry {
  botId: string | null;
  phase: LiveVoiceTelemetryPhase;
  micLevel: number;
  muted: boolean;
}

const EMPTY_VOICE_TELEMETRY: LiveVoiceTelemetry = {
  botId: null,
  phase: "idle",
  micLevel: 0,
  muted: false,
};

let currentVoiceTelemetry: LiveVoiceTelemetry = EMPTY_VOICE_TELEMETRY;
const voiceTelemetryListeners = new Set<() => void>();

function emitVoiceTelemetry(): void {
  for (const listener of voiceTelemetryListeners) {
    listener();
  }
}

export function publishLiveVoiceTelemetry(next: LiveVoiceTelemetry): void {
  const clamped = Math.max(0, Math.min(1, Number.isFinite(next.micLevel) ? next.micLevel : 0));
  const quantized = Math.round(clamped * 25) / 25;
  if (
    currentVoiceTelemetry.botId === next.botId &&
    currentVoiceTelemetry.phase === next.phase &&
    currentVoiceTelemetry.muted === next.muted &&
    currentVoiceTelemetry.micLevel === quantized
  ) {
    return;
  }
  currentVoiceTelemetry = {
    botId: next.botId,
    phase: next.phase,
    micLevel: quantized,
    muted: next.muted,
  };
  emitVoiceTelemetry();
}

export function clearLiveVoiceTelemetry(botId?: string): void {
  if (botId && currentVoiceTelemetry.botId !== botId) return;
  if (currentVoiceTelemetry === EMPTY_VOICE_TELEMETRY) return;
  currentVoiceTelemetry = EMPTY_VOICE_TELEMETRY;
  emitVoiceTelemetry();
}

export function useLiveVoiceTelemetry(botId: string | null): LiveVoiceTelemetry {
  return useSyncExternalStore(
    (cb) => {
      if (!botId) return () => {};
      voiceTelemetryListeners.add(cb);
      return () => voiceTelemetryListeners.delete(cb);
    },
    () => (botId && currentVoiceTelemetry.botId === botId ? currentVoiceTelemetry : EMPTY_VOICE_TELEMETRY),
    () => EMPTY_VOICE_TELEMETRY,
  );
}
