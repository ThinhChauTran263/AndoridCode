import { cn } from "@/components/lib/utils.js";
import { faceState } from "@/components/workflow-timeline/workflow-face-motion.js";
import type { StepRunStatus } from "@/components/workflow-graph/types.js";
import { BotMascotAvatar, type MascotMood } from "@/bots/BotMascotAvatar.js";
import type { MascotShape } from "@/bots/botsRpc.js";

export { faceState } from "@/components/workflow-timeline/workflow-face-motion.js";

/**
 * Unified AndroidCode Agent Avatar (replaces legacy ZCode rounded-square tile face).
 * Uses the exact same living Bot-Bieu-cam mascot engine across Code subagents,
 * status pills, side-pane tabs, workflow runs, and Bots mode.
 */
export const FACE_COLORS = [
  "#7C3AED",
  "#2563EB",
  "#0EA5E9",
  "#10B981",
  "#F59E0B",
  "#EC4899",
  "#F97316",
  "#14B8A6",
  "#EF4444",
] as const;

const AGENT_SHAPES: readonly MascotShape[] = [
  "circle",
  "squircle",
  "clover",
  "cloud",
  "hexagon",
  "four_star",
  "droplet",
  "crystal",
  "flower",
] as const;

export function avatarColor(name: string): string {
  let hash = 0;
  for (const char of name) hash = (hash * 31 + (char.codePointAt(0) ?? 0)) % 360;
  return FACE_COLORS[hash % FACE_COLORS.length]!;
}

export function agentColor(avatarIndex: number | undefined, name: string): string {
  if (avatarIndex === undefined) return avatarColor(name);
  return FACE_COLORS[
    ((avatarIndex % FACE_COLORS.length) + FACE_COLORS.length) % FACE_COLORS.length
  ]!;
}

function agentShape(avatarIndex: number | undefined, name: string): MascotShape {
  if (avatarIndex !== undefined) {
    return AGENT_SHAPES[
      ((avatarIndex % AGENT_SHAPES.length) + AGENT_SHAPES.length) % AGENT_SHAPES.length
    ]!;
  }
  let hash = 0;
  for (const char of name) hash = (hash * 31 + (char.codePointAt(0) ?? 0)) % 997;
  return AGENT_SHAPES[hash % AGENT_SHAPES.length]!;
}

function resolveCanvasColor(raw: string | undefined, fallback: string): string {
  if (!raw || !raw.trim()) return fallback;
  const trimmed = raw.trim();
  if (trimmed.startsWith("#") || trimmed.startsWith("rgb") || trimmed.startsWith("hsl")) {
    return trimmed;
  }
  if (trimmed.startsWith("var(") && typeof window !== "undefined") {
    const varName = trimmed.slice(4, -1).split(",")[0]?.trim();
    if (varName) {
      const computed = getComputedStyle(document.documentElement).getPropertyValue(varName).trim();
      if (computed) return computed;
    }
  }
  return "#64748B";
}

function inferPixelSize(className?: string): number {
  if (!className) return 20;
  if (/\bsize-9\b|\bw-9\b/.test(className)) return 36;
  if (/\bsize-8\b|\bw-8\b/.test(className)) return 32;
  if (/\bsize-7\b|\bw-7\b/.test(className)) return 28;
  if (/\bsize-6\b|\bw-6\b/.test(className)) return 24;
  if (/\bsize-5\b|\bw-5\b/.test(className)) return 22;
  if (/\bsize-3\.5\b|\bw-3\.5\b/.test(className)) return 16;
  if (/\bsize-4\b|\bw-4\b/.test(className)) return 18;
  return 20;
}

function mapFaceStateToBotMood(
  state: ReturnType<typeof faceState>,
  result: AgentResult | undefined,
  motionPaused: boolean,
): MascotMood {
  if (result === "completed") return "happy";
  if (result === "failed") return "failed";
  if (result === "stopped") return "sleeping";
  if (motionPaused) return "still";
  if (state === "scanning") return "working";
  if (state === "waiting") return "waiting";
  if (state === "sad") return "failed";
  if (state === "content") return "happy";
  return "idle";
}

export type AgentResult = "completed" | "stopped" | "failed";

/** Kept SVG-compatible so ConversationStatusPanel SVG badge overlays remain exact. */
export function AgentResultBadge({ result }: { result: AgentResult }) {
  const fill =
    result === "completed"
      ? "var(--color-success)"
      : result === "failed"
        ? "var(--color-destructive)"
        : "var(--color-foreground-subtle)";
  const foreground =
    result === "completed"
      ? "var(--color-success-foreground)"
      : result === "failed"
        ? "var(--color-destructive-foreground)"
        : "var(--color-background)";
  return (
    <g
      data-agent-result-badge={result}
      data-subagent-completion-badge={result === "completed" ? "" : undefined}
    >
      <circle cx={3} cy={17} r={5.5} fill="var(--color-background)" />
      <circle
        cx={3}
        cy={17}
        r={5.5}
        fill={fill}
        stroke="var(--color-background)"
        strokeWidth={1.5}
      />
      {result === "completed" ? (
        <path
          d="m0.5 17 1.7 1.7 3.3-3.4"
          fill="none"
          stroke={foreground}
          strokeWidth={1.5}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      ) : result === "stopped" ? (
        <rect x={1} y={15} width={4} height={4} rx={0.5} fill={foreground} />
      ) : (
        <g fill={foreground}>
          <rect x={2.25} y={13.7} width={1.5} height={4} rx={0.75} />
          <circle cx={3} cy={19.4} r={0.8} />
        </g>
      )}
    </g>
  );
}

export function WorkflowAgentFace({
  avatarIndex,
  className,
  name,
  status,
  idle = false,
  motionPaused = false,
  showCompletionMark = false,
  result,
  color,
  outlineColor,
}: {
  avatarIndex: number | undefined;
  className?: string;
  name: string;
  status: StepRunStatus | undefined;
  idle?: boolean;
  motionPaused?: boolean;
  showCompletionMark?: boolean;
  result?: AgentResult;
  color?: string;
  outlineColor?: string;
}) {
  const badgeResult = result ?? (showCompletionMark ? "completed" : undefined);
  const state = idle ? "idle" : faceState(status);
  const resolvedColor = resolveCanvasColor(color, agentColor(avatarIndex, name));
  const shape = agentShape(avatarIndex, name || "agent");
  const pixelSize = inferPixelSize(className);
  const mood = mapFaceStateToBotMood(state, badgeResult, motionPaused);

  return (
    <span
      aria-hidden="true"
      data-face-state={state}
      data-subagent-avatar=""
      data-androidcode-bot-avatar="true"
      className={cn("relative inline-flex shrink-0 items-center justify-center overflow-visible", className)}
      style={
        outlineColor
          ? {
              borderRadius: "9999px",
              boxShadow: `0 0 0 1.5px ${outlineColor}`,
            }
          : undefined
      }
    >
      <BotMascotAvatar
        shape={shape}
        color={resolvedColor}
        size={pixelSize}
        mood={mood}
        preferThinkingMorph={state === "scanning"}
        seed={name || `subagent-${avatarIndex ?? 0}`}
      />
      {badgeResult ? (
        <svg
          aria-hidden="true"
          viewBox="0 0 20 20"
          className="pointer-events-none absolute inset-0 size-full overflow-visible"
        >
          <AgentResultBadge result={badgeResult} />
        </svg>
      ) : null}
    </span>
  );
}

export function SubagentCollectionIcon({ className }: { className?: string }) {
  return (
    <WorkflowAgentFace
      avatarIndex={0}
      name="subagent-collection"
      status={undefined}
      idle
      motionPaused
      color="#7C3AED"
      className={className}
    />
  );
}
