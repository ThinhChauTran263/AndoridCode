import { isNoThoughtLevel } from "@/chat-input-toolbar/thoughtLevelOptions.js";

export interface EffortLevelItem {
  value: string;
  label: string;
}

export type EffortVisualTierKey =
  | "base"
  | "tier-green"
  | "tier-cyan"
  | "tier-blue"
  | "tier-teal"
  | "tier-sky"
  | "peak"
  | "highspeed"
  | "highspeed-peak";

export interface EffortVisualState {
  /** Whether the track shows a colored fill & moving particles (false at lowest stop index 0 or Off). */
  showFillAndParticles: boolean;
  /** True ONLY for the dynamic highest level of the current model (e.g. max, xhigh, high, enabled). */
  isPeak: boolean;
  tierKey: EffortVisualTierKey;
  /** CSS background for the filled slider bar. */
  fillBackground: string;
  /** Matching CSS background for the compact vertical meter pill next to the model name. */
  meterBackground: string;
}

const BASE_STATE: EffortVisualState = {
  showFillAndParticles: false,
  isPeak: false,
  tierKey: "base",
  fillBackground: "transparent",
  meterBackground: "var(--color-success)",
};

// The 3 component colors of ZCode's signature Peak gradient (Emerald Green -> Cyan/Teal -> Electric Blue).
const TIER_GREEN: Omit<EffortVisualState, "showFillAndParticles" | "isPeak"> = {
  tierKey: "tier-green",
  fillBackground: "#22c55e",
  meterBackground: "#22c55e",
};

const TIER_TEAL: Omit<EffortVisualState, "showFillAndParticles" | "isPeak"> = {
  tierKey: "tier-teal",
  fillBackground: "#14b8a6",
  meterBackground: "#14b8a6",
};

const TIER_CYAN: Omit<EffortVisualState, "showFillAndParticles" | "isPeak"> = {
  tierKey: "tier-cyan",
  fillBackground: "#06b6d4",
  meterBackground: "#06b6d4",
};

const TIER_SKY: Omit<EffortVisualState, "showFillAndParticles" | "isPeak"> = {
  tierKey: "tier-sky",
  fillBackground: "#0ea5e9",
  meterBackground: "#0ea5e9",
};

const TIER_BLUE: Omit<EffortVisualState, "showFillAndParticles" | "isPeak"> = {
  tierKey: "tier-blue",
  fillBackground: "#2563eb",
  meterBackground: "#2563eb",
};

// Exact ZCode Desktop Peak blend combining the 3 colors: Green -> Cyan/Teal -> Electric Blue.
const PEAK_STATE: EffortVisualState = {
  showFillAndParticles: true,
  isPeak: true,
  tierKey: "peak",
  fillBackground:
    "linear-gradient(90deg, #22c55e 0%, #10b981 22%, #06b6d4 52%, #0088ff 84%, #2563eb 100%)",
  meterBackground: "linear-gradient(180deg, #2563eb 0%, #06b6d4 52%, #22c55e 100%)",
};

const HIGHSPEED_INTERMEDIATE: EffortVisualState = {
  showFillAndParticles: true,
  isPeak: false,
  tierKey: "highspeed",
  fillBackground: "var(--color-blue-500)",
  meterBackground: "var(--color-blue-500)",
};

const HIGHSPEED_PEAK: EffortVisualState = {
  showFillAndParticles: true,
  isPeak: true,
  tierKey: "highspeed-peak",
  fillBackground: "linear-gradient(90deg, var(--color-blue-500) 0%, var(--color-purple-500) 100%)",
  meterBackground: "linear-gradient(180deg, var(--color-purple-500) 0%, var(--color-blue-500) 100%)",
};

function selectIntermediateColor(
  intermediateIndex: number,
  intermediateCount: number,
): Omit<EffortVisualState, "showFillAndParticles" | "isPeak"> {
  if (intermediateCount <= 1) {
    return TIER_GREEN;
  }
  if (intermediateCount === 2) {
    return intermediateIndex === 0 ? TIER_GREEN : TIER_CYAN;
  }
  if (intermediateCount === 3) {
    const trio = [TIER_GREEN, TIER_CYAN, TIER_BLUE] as const;
    return trio[Math.min(intermediateIndex, trio.length - 1)]!;
  }
  const spectrum = [TIER_GREEN, TIER_TEAL, TIER_CYAN, TIER_SKY, TIER_BLUE] as const;
  const scaled = Math.round(
    (intermediateIndex / Math.max(1, intermediateCount - 1)) * (spectrum.length - 1),
  );
  return spectrum[Math.max(0, Math.min(spectrum.length - 1, scaled))]!;
}

/**
 * Dynamically computes the Effort slider fill color & particle state purely from
 * the current model's ordered `levels` array (never hardcoding "max" or "ultra").
 *
 * Rules:
 * - Stop 0 (lowest effort, e.g. Low / Off / None / Disabled): clean neutral gray track, NO particles.
 * - Intermediate stops (1 .. N-2): each level gets its own distinct color (Green / Cyan / Blue) + particles.
 * - Final stop (N-1, dynamic highest per model — Max, XHigh, High, Enabled): 3-color blend + particles.
 */
export function resolveEffortVisualState({
  levels,
  value,
  highspeed = false,
}: {
  levels: readonly EffortLevelItem[];
  value: string;
  highspeed?: boolean;
}): EffortVisualState {
  const currentIndex = levels.findIndex((level) => level.value === value);
  if (currentIndex < 0) {
    return BASE_STATE;
  }
  const current = levels[currentIndex]!;
  if (isNoThoughtLevel(current)) {
    return BASE_STATE;
  }
  // Lowest slider position (index 0 when model has 2+ levels, e.g. Low in [low..max]):
  // stay clean neutral without particles, matching Desktop ZCode's Low state.
  if (levels.length > 1 && currentIndex === 0) {
    return BASE_STATE;
  }

  const isPeak = currentIndex === levels.length - 1;
  if (highspeed) {
    return isPeak ? HIGHSPEED_PEAK : HIGHSPEED_INTERMEDIATE;
  }
  if (isPeak) {
    return PEAK_STATE;
  }

  // Intermediate stops span indices 1 .. (levels.length - 2)
  const intermediateIndex = currentIndex - 1;
  const intermediateCount = Math.max(1, levels.length - 2);
  const color = selectIntermediateColor(intermediateIndex, intermediateCount);
  return {
    ...color,
    showFillAndParticles: true,
    isPeak: false,
  };
}
