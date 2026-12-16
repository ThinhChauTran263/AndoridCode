/**
 * Authentic Living Bot Mascot Avatar
 * Powered directly by the exact `AndroidCode-Bot-Bieu-cam.html` motion & 3D vector engine:
 * - All 53 states, 28 motion clips, 9 canonical 3D spherical faces, 15 morph indicators
 * - All 27 body silhouettes (`sphere` + 26 live-rotating `S3D` shapes) & exact 12 Light/Dark gradients
 * - Razor-sharp HiDPI `<canvas>` (`RS = 2.25..3.5x`) with clipped `destination-out` knockout eyes
 * - Synchronized across every location sharing the same `botId` (Bots Home, Chat Header,
 *   Voice Pill, Full-Screen Voice, Lightbox Dock, Activity Line)
 * - Supports live 3D gaze tracking (`setBotGaze`), pokes (`bounce` / `spin` / `nod`), and `blink()`
 */
import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
} from "react";
import type { MascotShape } from "./botsRpc.js";
import {
  triggerBotPoke,
  useBotEmotion,
  type BotExpressionState,
  type BotFaceName,
} from "./botEmotionStore.js";
import {
  pokeBotEngine,
  registerBotCanvas,
  resolveBieuCamShape,
  resolveBieuCamState,
  setBotEngineState,
  setBotFaceOverride,
  setBotGaze,
  updateBotCanvasStyle,
} from "./botBieuCamRenderer.js";

export type MascotMood = BotExpressionState;

export interface BotMascotAvatarProps {
  /** Pass `botId` to synchronize every instance of this Bot in 100% identical motion & expression */
  botId?: string;
  shape?: MascotShape | string;
  color?: string;
  imageUrl?: string;
  size?: number;
  mood?: MascotMood;
  /** Optional explicit face override (one of the 9 canonical Bieu-cam faces) */
  faceOverride?: BotFaceName;
  seed?: string;
  interactive?: boolean;
  /** Increment to trigger an authentic bounce/celebrate poke (e.g. shape/color pick or Bot created) */
  reactionTick?: number;
  /** When true (e.g. Bots Home list / pinned grid), active work/reply states morph cleanly into the 3 pulsing dots (`thinking` morph) or `searching` radar so activity is unmistakable from outside the chat. */
  preferThinkingMorph?: boolean;
  className?: string;
  onClick?: () => void;
}

export const BotMascotAvatar = memo(function BotMascotAvatar({
  botId,
  shape = "circle",
  color = "#8B5CF6",
  imageUrl,
  size = 44,
  mood = "idle",
  faceOverride,
  seed = "bot",
  interactive = false,
  reactionTick = 0,
  preferThinkingMorph = false,
  className = "",
  onClick,
}: BotMascotAvatarProps) {
  const liveEmotion = useBotEmotion(botId);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLSpanElement | null>(null);
  const pokeCountRef = useRef(0);

  const effectiveMood: BotExpressionState = useMemo(() => {
    if (mood === "still") return "still";
    if (mood === "paused" || mood === "sleeping") return mood;
    const raw = botId && liveEmotion.state !== "idle" ? liveEmotion.state : mood;
    if (preferThinkingMorph) {
      if (raw === "searching") return "searching";
      if (
        raw === "thinking" ||
        raw === "working" ||
        raw === "coding" ||
        raw === "running" ||
        raw === "computing" ||
        raw === "controlling" ||
        raw === "reading" ||
        raw === "writing" ||
        raw === "streaming" ||
        raw === "connecting" ||
        raw === "dictating"
      ) {
        return "thinking";
      }
    }
    return raw;
  }, [mood, botId, liveEmotion.state, preferThinkingMorph]);

  const shapeKey = useMemo(() => resolveBieuCamShape(shape), [shape]);
  const engineState = useMemo(() => resolveBieuCamState(effectiveMood), [effectiveMood]);
  const isStill = effectiveMood === "still";
  const initialStateRef = useRef(engineState);
  initialStateRef.current = engineState;

  // Deterministic shared controller key: all live avatars with the same `botId` share one engine!
  const syncKey = useMemo(() => {
    if (botId) return `bot:${botId}`;
    return `local:${seed}:${shapeKey}:${color}`;
  }, [botId, seed, shapeKey, color]);

  // Canvas bleed factor (1.48x) matches `GB.Fz = 0.60` so the Bot body fills ~89% of `size`
  // while leaving generous breathing room for bounces, radar rings, orbits, and writing pencil!
  const canvasCss = useMemo(() => Math.round(size * 1.48), [size]);

  const initialStyleRef = useRef({ canvasCss, shapeKey, color, faceOverride });
  initialStyleRef.current = { canvasCss, shapeKey, color, faceOverride };

  useEffect(() => {
    const cv = canvasRef.current;
    if (!cv || imageUrl) return;
    const style = initialStyleRef.current;
    return registerBotCanvas({
      syncKey,
      canvas: cv,
      cssSize: style.canvasCss,
      shapeKey: style.shapeKey,
      color: style.color,
      state: initialStateRef.current,
      faceOverride: style.faceOverride ?? null,
      still: isStill,
    });
  }, [syncKey, isStill, imageUrl]);

  // Update shape / color / size in-place without tearing down or resetting live 3D physics!
  useEffect(() => {
    const cv = canvasRef.current;
    if (!cv || imageUrl) return;
    updateBotCanvasStyle(cv, {
      cssSize: canvasCss,
      shapeKey,
      color,
    });
  }, [syncKey, canvasCss, shapeKey, color, isStill, imageUrl]);

  // Seamlessly morph to new state / face without resetting or tearing down the 3D physics engine!
  useEffect(() => {
    if (isStill || imageUrl) return;
    setBotEngineState(syncKey, engineState);
  }, [syncKey, engineState, isStill, imageUrl]);

  useEffect(() => {
    if (isStill || imageUrl) return;
    setBotFaceOverride(syncKey, faceOverride ?? null);
  }, [syncKey, faceOverride, isStill, imageUrl]);

  // Trigger authentic bounce poke when `reactionTick` increments
  useEffect(() => {
    if (reactionTick <= 0 || isStill) return;
    pokeBotEngine(syncKey, "bounce", 1);
  }, [reactionTick, isStill, syncKey]);

  // Live 3D pointer gaze tracking for `interactive` hero mascots (matching Bot-Bieu-cam.html line 394)
  useEffect(() => {
    if (!interactive || isStill) return;
    const onPointerMove = (e: PointerEvent) => {
      const el = wrapRef.current;
      if (!el) return;
      const r = el.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      const dx = e.clientX - cx;
      const dy = e.clientY - cy;
      const dist = Math.hypot(dx, dy);
      if (dist > Math.max(240, r.width * 3.2)) {
        setBotGaze(syncKey, null);
        return;
      }
      const scale = Math.max(48, r.width * 0.9);
      const gx = Math.max(-1, Math.min(1, dx / scale));
      const gy = Math.max(-1, Math.min(1, -dy / scale));
      setBotGaze(syncKey, [gx, gy]);
    };
    const onPointerCancel = () => setBotGaze(syncKey, null);
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    window.addEventListener("pointerup", onPointerCancel, { passive: true });
    return () => {
      setBotGaze(syncKey, null);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerCancel);
    };
  }, [interactive, isStill, syncKey]);

  const handleClick = useCallback(() => {
    if (interactive && !isStill) {
      const seq = pokeCountRef.current++;
      const kind = seq % 3 === 2 ? "spin" : seq % 3 === 1 ? "nod" : "bounce";
      if (botId) {
        triggerBotPoke(botId, kind);
      } else {
        pokeBotEngine(syncKey, kind, 1);
      }
    }
    onClick?.();
  }, [interactive, isStill, botId, syncKey, onClick]);

  if (imageUrl) {
    return (
      <span
        onClick={onClick ? handleClick : undefined}
        style={{ width: size, height: size }}
        className={`relative inline-flex shrink-0 items-center justify-center overflow-hidden rounded-full border border-border/60 bg-card shadow-xs ${
          onClick ? "cursor-pointer" : ""
        } ${className}`}
      >
        <img
          src={imageUrl}
          alt="Bot avatar"
          className="h-full w-full object-cover"
          draggable={false}
        />
      </span>
    );
  }

  return (
    <span
      ref={wrapRef}
      onClick={interactive || onClick ? handleClick : undefined}
      style={{ width: size, height: size }}
      data-mascot-engine="bieu-cam"
      data-mascot-state={engineState}
      data-mascot-shape={shapeKey}
      className={`relative inline-flex shrink-0 select-none items-center justify-center overflow-visible ${
        interactive || onClick ? "cursor-pointer" : ""
      } ${className}`}
    >
      <canvas
        ref={canvasRef}
        aria-hidden="true"
        style={{
          width: canvasCss,
          height: canvasCss,
          left: "50%",
          top: "50%",
          transform: "translate(-50%, -50%)",
        }}
        className="pointer-events-none absolute block"
      />
    </span>
  );
});
