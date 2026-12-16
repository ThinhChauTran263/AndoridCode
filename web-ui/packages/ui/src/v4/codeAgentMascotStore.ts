import { useSyncExternalStore } from "react";
import { MASCOT_COLORS, MASCOT_SHAPES, type MascotShape } from "@/bots/botsRpc.js";
import { setBotEmotion, type BotExpressionState } from "@/bots/botEmotionStore.js";
import type { AssistantWorkRow } from "@/v4/conversationTurnFlowItems.js";

export const CODE_AGENT_BOT_ID = "androidcode-code-agent";
export const OPEN_CODE_MASCOT_CUSTOMIZER_EVENT = "androidcode:open-code-mascot-customizer";

const STORAGE_KEY = "androidcode.code_agent_mascot.v1";

export interface CodeAgentMascotConfig {
  shape: MascotShape;
  color: string;
  imageUrl?: string;
  /** Keep the live 15-morph pill indicator (thinking dots / radar / pencil / orbit) beside the full character */
  showMorphIndicator: boolean;
}

export const DEFAULT_CODE_AGENT_MASCOT: CodeAgentMascotConfig = {
  shape: "circle",
  color: "#8B5CF6",
  showMorphIndicator: true,
};

let cachedConfig: CodeAgentMascotConfig = loadInitialConfig();
const listeners = new Set<() => void>();

function loadInitialConfig(): CodeAgentMascotConfig {
  if (typeof window === "undefined") return DEFAULT_CODE_AGENT_MASCOT;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_CODE_AGENT_MASCOT;
    const parsed = JSON.parse(raw) as Partial<CodeAgentMascotConfig>;
    const validShape =
      typeof parsed.shape === "string" &&
      (MASCOT_SHAPES as readonly string[]).includes(parsed.shape)
        ? (parsed.shape as MascotShape)
        : DEFAULT_CODE_AGENT_MASCOT.shape;
    const validColor =
      typeof parsed.color === "string" && parsed.color.trim().length >= 4
        ? parsed.color.trim()
        : DEFAULT_CODE_AGENT_MASCOT.color;
    return {
      shape: validShape,
      color: validColor,
      imageUrl:
        typeof parsed.imageUrl === "string" && parsed.imageUrl.trim().length > 0
          ? parsed.imageUrl.trim()
          : undefined,
      showMorphIndicator: parsed.showMorphIndicator !== false,
    };
  } catch {
    return DEFAULT_CODE_AGENT_MASCOT;
  }
}

function persistConfig(next: CodeAgentMascotConfig): void {
  cachedConfig = next;
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Ignore storage quota errors (e.g. very large custom data URL)
    }
  }
  for (const fn of listeners) fn();
}

export function getCodeAgentMascot(): CodeAgentMascotConfig {
  return cachedConfig;
}

export function updateCodeAgentMascot(patch: Partial<CodeAgentMascotConfig>): void {
  persistConfig({
    ...cachedConfig,
    ...patch,
  });
}

export function resetCodeAgentMascot(): void {
  persistConfig({ ...DEFAULT_CODE_AGENT_MASCOT });
}

export function randomizeCodeAgentMascot(): void {
  const shapes = MASCOT_SHAPES.filter((s) => s !== cachedConfig.shape);
  const colors = MASCOT_COLORS.filter((c) => c.toLowerCase() !== cachedConfig.color.toLowerCase());
  const nextShape = shapes[Math.floor(Math.random() * shapes.length)] ?? cachedConfig.shape;
  const nextColor = colors[Math.floor(Math.random() * colors.length)] ?? cachedConfig.color;
  persistConfig({
    ...cachedConfig,
    shape: nextShape,
    color: nextColor,
    imageUrl: undefined,
  });
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function useCodeAgentMascot(): CodeAgentMascotConfig {
  return useSyncExternalStore(subscribe, getCodeAgentMascot, getCodeAgentMascot);
}

export function openCodeAgentMascotCustomizer(): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(new CustomEvent(OPEN_CODE_MASCOT_CUSTOMIZER_EVENT));
}

export interface CodeTurnLiveActivity {
  /** Expressive character clip state (always renders full 3D body + eyes: Working_A..F, Streaming_A..C, Done_A/B, Blocked_A/B, Idle) */
  characterMood: BotExpressionState;
  /** Authentic AndroidCode-Bot-Bieu-cam.html morph indicator state (thinking dots, radar, writing pencil, spawning, progress, orbit, etc.) */
  morphMood: BotExpressionState;
  /** Human-readable live phase label */
  label: string;
}

function classifyToolActivity(toolName: string): CodeTurnLiveActivity {
  const t = toolName.toLowerCase();
  if (
    t.includes("write") ||
    t.includes("edit") ||
    t.includes("patch") ||
    t.includes("replace") ||
    t.includes("notebook") ||
    t.includes("create_file")
  ) {
    return { characterMood: "coding", morphMood: "writing", label: "Coding" };
  }
  if (
    t.includes("search") ||
    t.includes("grep") ||
    t.includes("glob") ||
    t.includes("find") ||
    t.includes("exa") ||
    t.includes("fetch") ||
    t.includes("web") ||
    t.includes("context7")
  ) {
    return { characterMood: "curious", morphMood: "radar", label: "Searching" };
  }
  if (
    t.includes("read") ||
    t.includes("view") ||
    t.includes("list") ||
    t.includes("outline") ||
    t.includes("inspect")
  ) {
    return { characterMood: "reading", morphMood: "progress", label: "Reading" };
  }
  if (
    t.includes("bash") ||
    t.includes("shell") ||
    t.includes("term") ||
    t.includes("exec") ||
    t.includes("command") ||
    t.includes("run")
  ) {
    return { characterMood: "running", morphMood: "progress", label: "Running" };
  }
  if (t.includes("browser") || t.includes("click") || t.includes("navigate") || t.includes("cua")) {
    return { characterMood: "controlling", morphMood: "orbit", label: "Controlling" };
  }
  if (t.includes("upload") || t.includes("attach") || t.includes("transfer")) {
    return { characterMood: "working", morphMood: "uploading", label: "Uploading" };
  }
  if (t.includes("subagent") || t.includes("agent") || t.includes("task") || t.includes("swarm")) {
    return { characterMood: "excited", morphMood: "spawning", label: "Spawning" };
  }
  return { characterMood: "working", morphMood: "progress", label: "Working" };
}

/**
 * Derives the exact authentic AndroidCode-Bot-Bieu-cam.html character & morph state
 * directly from live Code Mode protocol rows (zero fake timers).
 */
export function deriveCodeTurnActivity(params: {
  isRunning: boolean;
  rows?: readonly AssistantWorkRow[];
  blockedByInteraction?: boolean;
  hasApiRetry?: boolean;
  turnHeaderState?: string;
}): CodeTurnLiveActivity {
  const { isRunning, rows = [], blockedByInteraction = false, hasApiRetry = false, turnHeaderState } =
    params;

  if (blockedByInteraction) {
    return { characterMood: "blocked", morphMood: "orbit", label: "Needs input" };
  }
  if (hasApiRetry) {
    return { characterMood: "confused", morphMood: "loading", label: "Reconnecting" };
  }
  if (!isRunning) {
    if (turnHeaderState === "failed" || turnHeaderState === "error") {
      return { characterMood: "failed", morphMood: "alerting", label: "Failed" };
    }
    if (turnHeaderState === "completed") {
      return { characterMood: "finished", morphMood: "bouncing", label: "Done" };
    }
    return { characterMood: "idle", morphMood: "idle", label: "Ready" };
  }

  // Inspect newest rows from tail backwards to detect exact live tool / subagent / stream / reasoning phase
  for (let i = rows.length - 1; i >= 0; i -= 1) {
    const row = rows[i];
    if (!row) continue;

    if (row.kind === "subagent") {
      const status = (row as { status?: string }).status;
      if (status === "running") {
        return { characterMood: "excited", morphMood: "spawning", label: "Running subagent" };
      }
    }

    if (row.kind === "toolCall") {
      const status = (row as { status?: string }).status;
      const toolName = (row as { toolName?: string }).toolName ?? "";
      if (status === "pendingApproval") {
        return { characterMood: "blocked", morphMood: "alerting", label: "Awaiting approval" };
      }
      if (status === "running" || status === "inputStreaming") {
        return classifyToolActivity(toolName);
      }
    }

    if (row.kind === "reasoning") {
      const status = (row as { status?: string }).status;
      if (status === "running" || status === "streaming" || i === rows.length - 1) {
        return { characterMood: "curious", morphMood: "thinking", label: "Thinking" };
      }
    }

    if (row.kind === "assistantText") {
      const text = (row as { text?: string }).text ?? "";
      if (text.trim().length > 0) {
        return { characterMood: "streaming", morphMood: "receiving", label: "Streaming" };
      }
    }
  }

  return { characterMood: "working", morphMood: "thinking", label: "Working" };
}

/**
 * Syncs Code Mode's living Bot emotion store so Top Bar, Welcome Screen, and Chat Activity
 * stay 100% locked in step across all 53 states from AndroidCode-Bot-Bieu-cam.html.
 */
export function syncCodeAgentEmotion(mood: BotExpressionState, statusLabel?: string): void {
  setBotEmotion(CODE_AGENT_BOT_ID, mood, {
    statusLabel,
    activeVoice: false,
  });
}
