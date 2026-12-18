/**
 * Shared motion tokens & physics springs for the AndroidCode Bots ecosystem.
 * Follows `motion-foundations`, `animate`, and `choreograph` standards:
 * - GPU-composited properties only (`transform`, `opacity`)
 * - Interruptible tactile springs
 * - Automatic `prefers-reduced-motion` degradation
 */
import { useEffect, useState } from "react";
import { useReducedMotion, type Transition } from "motion/react";

export const botSprings = {
  /** Snappy tactile controls: pills, swatches, shape picker, menu popovers */
  snappy: { type: "spring", stiffness: 480, damping: 32, mass: 0.7 } as const satisfies Transition,
  /** Playful mascot squish / reaction jump */
  mascotBounce: { type: "spring", stiffness: 420, damping: 20, mass: 0.65 } as const satisfies Transition,
  /** Smooth sheet & panel entrances */
  sheet: { type: "spring", stiffness: 360, damping: 34, mass: 0.85 } as const satisfies Transition,
  /** Gentle breathing / subtle hover */
  gentle: { type: "spring", stiffness: 220, damping: 24, mass: 1.0 } as const satisfies Transition,
  /** Fast exit */
  exit: { duration: 0.16, ease: [0.4, 0, 1, 1] } as const satisfies Transition,
} as const;

export const botDurations = {
  micro: 0.14,
  normal: 0.22,
  sheet: 0.28,
} as const;

export const botEasings = {
  decelerate: [0.0, 0.0, 0.2, 1.0] as const,
  accelerate: [0.4, 0.0, 1.0, 1.0] as const,
  standard: [0.22, 1.0, 0.36, 1.0] as const,
};

/**
 * Returns true when infinite ambient mascot animations should run:
 * disabled when `prefers-reduced-motion` is set OR when the document tab is hidden.
 */
export function useAmbientMotionEnabled(): boolean {
  const prefersReduced = useReducedMotion();
  const [visible, setVisible] = useState<boolean>(() =>
    typeof document === "undefined" ? true : document.visibilityState !== "hidden",
  );

  useEffect(() => {
    if (typeof document === "undefined") return;
    const onVis = () => setVisible(document.visibilityState !== "hidden");
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  return !prefersReduced && visible;
}
