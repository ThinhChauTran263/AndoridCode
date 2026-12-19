/**
 * Shared Live Bot Emotion & Expression Store
 * Complete 53-state machine from `AndroidCode-Bot-Bieu-cam.html` (`GB.hB` + `GB.wR` 9 canonical faces)
 * with exact hold/transition timings:
 * - `finished` -> `idle` after 8,000ms
 * - `waking` -> `idle` after 1,600ms
 * - `blocked` -> `drowsy` after 120,000ms
 * - `failed` / `error` -> `idle` after 2,400ms
 *
 * Broadcasts state + pokes directly to BOTH React subscribers AND the shared
 * `botBieuCamRenderer` controller registry so every mounted `<BotMascotAvatar botId={...} />`
 * across Bots Home, Chat Header, Voice Pill, Full-Screen Voice, Lightbox, and Activity Line
 * renders the EXACT SAME quaternion frame, eye expression, and morph indicator in lockstep.
 */
import { useSyncExternalStore } from "react";
import {
  pokeBotEngine,
  setBotEngineState,
  setBotGaze,
} from "./botBieuCamRenderer.js";

export type BotFaceName =
  | "neutral"
  | "happy"
  | "surprised"
  | "sad"
  | "sleepy"
  | "squinted"
  | "calm"
  | "inspecting"
  | "confused";

/** All 53 canonical states from `AndroidCode-Bot-Bieu-cam.html` (`GB.hB`) + friendly app aliases. */
export type BotExpressionState =
  // 17 Work states
  | "idle"
  | "listening"
  | "thinking"
  | "streaming"
  | "searching"
  | "reading"
  | "working"
  | "coding"
  | "running"
  | "computing"
  | "controlling"
  | "waiting"
  | "blocked"
  | "finished"
  | "failed"
  | "sleeping"
  | "waking"
  // 17 Reaction states
  | "happy"
  | "excited"
  | "laughing"
  | "proud"
  | "curious"
  | "playful"
  | "shy"
  | "surprised"
  | "suspicious"
  | "angry"
  | "confused"
  | "sad"
  | "drowsy"
  | "bored"
  | "scared"
  | "celebrate"
  | "approving"
  // 13 Morph states
  | "orbit"
  | "radar"
  | "progress"
  | "spawning"
  | "loading"
  | "dictating"
  | "sending"
  | "receiving"
  | "uploading"
  | "writing"
  | "alerting"
  | "bouncing"
  | "powering-down"
  // 6 Product/Brand states
  | "humming"
  | "notifying"
  | "dragging"
  | "logo"
  | "showcase"
  | "turntable"
  // App-friendly aliases
  | "speaking"
  | "connecting"
  | "ending"
  | "squinted"
  | "calm"
  | "paused"
  | "error"
  | "still";

export type BotPokeKind = "bounce" | "spin" | "nod";

export interface BotLiveEmotion {
  state: BotExpressionState;
  statusLabel?: string;
  activeVoice?: boolean;
  updatedAt: number;
  pokeTick: number;
  pokeKind: BotPokeKind;
}

export const BOT_STATUS_PHRASES = {
  thinking: ["Thinking it through", "Mulling it over", "Putting it together"],
  working: ["Getting it done", "Making progress", "Working on it", "Handling it", "Chipping away"],
  searching: ["Digging around", "Searching the web"],
  reading: ["Doing some reading", "Checking sources"],
  running: ["Running a few commands", "Executing step"],
  messaging: ["Checking with another Bot"],
  blocked: ["Needs your input"],
  writing: ["Jotting it down", "Drafting response"],
  computing: ["Clicking around"],
  connecting: ["Connecting voice"],
  ending: ["Wrapping up voice chat"],
} as const;

export function pickBotStatusPhrase(
  kind: keyof typeof BOT_STATUS_PHRASES,
  seed = Math.random(),
): string {
  const list = BOT_STATUS_PHRASES[kind];
  const idx = Math.min(list.length - 1, Math.floor(Math.abs(seed) * list.length));
  return list[idx] ?? list[0];
}

export function resolveFaceForState(state: BotExpressionState): BotFaceName {
  switch (state) {
    case "happy":
    case "excited":
    case "laughing":
    case "celebrate":
    case "finished":
    case "speaking":
      return "happy";
    case "surprised":
    case "waking":
    case "scared":
    case "notifying":
    case "dragging":
    case "connecting":
      return "surprised";
    case "sad":
    case "failed":
    case "error":
      return "sad";
    case "sleeping":
    case "drowsy":
    case "bored":
    case "paused":
      return "sleepy";
    case "squinted":
    case "suspicious":
    case "angry":
    case "streaming":
      return "squinted";
    case "calm":
    case "listening":
    case "shy":
    case "humming":
    case "proud":
    case "ending":
      return "calm";
    case "curious":
    case "reading":
    case "searching":
      return "inspecting";
    case "confused":
    case "blocked":
      return "confused";
    default:
      return "neutral";
  }
}

const DEFAULT_EMOTION: BotLiveEmotion = {
  state: "idle",
  updatedAt: 0,
  pokeTick: 0,
  pokeKind: "bounce",
};

const emotions = new Map<string, BotLiveEmotion>();
const timers = new Map<string, number>();
const listeners = new Set<() => void>();

function emitChange() {
  for (const fn of listeners) {
    fn();
  }
}

function clearAutoTimer(botId: string) {
  const existing = timers.get(botId);
  if (existing !== undefined) {
    window.clearTimeout(existing);
    timers.delete(botId);
  }
}

export function setBotEmotion(
  botId: string,
  state: BotExpressionState,
  opts?: { statusLabel?: string; activeVoice?: boolean },
): void {
  if (!botId) return;
  clearAutoTimer(botId);

  const prev = emotions.get(botId) ?? DEFAULT_EMOTION;
  const next: BotLiveEmotion = {
    state,
    statusLabel: opts?.statusLabel,
    activeVoice: opts?.activeVoice ?? prev.activeVoice,
    updatedAt: Date.now(),
    pokeTick: prev.pokeTick,
    pokeKind: prev.pokeKind,
  };
  emotions.set(botId, next);
  setBotEngineState(botId, state);
  emitChange();

  // Exact auto-transition timings from AndroidCode-Bot-Bieu-cam.html
  if (typeof window !== "undefined") {
    if (state === "finished") {
      timers.set(
        botId,
        window.setTimeout(() => {
          const cur = emotions.get(botId);
          if (cur && cur.state === "finished") {
            setBotEmotion(botId, "idle", { activeVoice: cur.activeVoice });
          }
        }, 8000),
      );
    } else if (state === "spawning") {
      // `botBieuCamCore.js` runs `gather` for 2.0s (`Dz.spawning = 2`), reveals the mascot for 1.5s,
      // then loops back unless transitioned out. Settle into `idle` right after the single 2.0s gather.
      timers.set(
        botId,
        window.setTimeout(() => {
          const cur = emotions.get(botId);
          if (cur && cur.state === "spawning") {
            setBotEmotion(botId, "idle", { activeVoice: cur.activeVoice });
          }
        }, 2100),
      );
    } else if (state === "waking") {
      timers.set(
        botId,
        window.setTimeout(() => {
          const cur = emotions.get(botId);
          if (cur && cur.state === "waking") {
            setBotEmotion(botId, "idle", { activeVoice: cur.activeVoice });
          }
        }, 1600),
      );
    } else if (state === "failed" || state === "error") {
      timers.set(
        botId,
        window.setTimeout(() => {
          const cur = emotions.get(botId);
          if (cur && (cur.state === "failed" || cur.state === "error")) {
            setBotEmotion(botId, "idle", { activeVoice: cur.activeVoice });
          }
        }, 2400),
      );
    } else if (state === "blocked") {
      timers.set(
        botId,
        window.setTimeout(() => {
          const cur = emotions.get(botId);
          if (cur && cur.state === "blocked") {
            setBotEmotion(botId, "drowsy", {
              statusLabel: cur.statusLabel,
              activeVoice: cur.activeVoice,
            });
          }
        }, 120_000),
      );
    }
  }
}

export function triggerBotPoke(botId: string, kind: BotPokeKind = "bounce"): void {
  if (!botId) return;
  const prev = emotions.get(botId) ?? DEFAULT_EMOTION;
  emotions.set(botId, {
    ...prev,
    pokeTick: prev.pokeTick + 1,
    pokeKind: kind,
    updatedAt: Date.now(),
  });
  pokeBotEngine(botId, kind, 1);
  emitChange();
}

export function clearBotEmotion(botId: string): void {
  if (!botId) return;
  clearAutoTimer(botId);
  emotions.delete(botId);
  emitChange();
}

export function getBotEmotionSnapshot(botId?: string): BotLiveEmotion {
  if (!botId) return DEFAULT_EMOTION;
  return emotions.get(botId) ?? DEFAULT_EMOTION;
}

function subscribe(cb: () => void): () => void {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}

export function useBotEmotion(botId?: string): BotLiveEmotion {
  return useSyncExternalStore(
    subscribe,
    () => getBotEmotionSnapshot(botId),
    () => DEFAULT_EMOTION,
  );
}

if (typeof window !== "undefined") {
  (window as unknown as Record<string, unknown>).__androidCodeBotEngine = {
    setEmotion: setBotEmotion,
    poke: triggerBotPoke,
    gaze: setBotGaze,
  };
}
