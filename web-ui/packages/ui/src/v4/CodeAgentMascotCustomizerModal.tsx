/**
 * Code Mode Living Bot Mascot Customizer
 * Gives Code Mode the full authentic AndroidCode-Bot-Bieu-cam.html experience:
 * - All 27 live-rotating 3D body silhouettes
 * - All 12 official Light/Dark dual-tone color gradients
 * - Optional custom photo upload + 1-tap Randomize / Reset
 * - Interactive 53-state Expression Playground (Spin, Bounce, Nod, Tap-to-Poke + all 53 states)
 */
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  Camera,
  Check,
  Palette,
  RotateCcw,
  Shuffle,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-react";
import { BotMascotAvatar, type MascotMood } from "@/bots/BotMascotAvatar.js";
import { GB } from "@/bots/botBieuCamCore.js";
import { pokeBotEngine } from "@/bots/botBieuCamRenderer.js";
import { MASCOT_COLORS, MASCOT_SHAPES, MASCOT_SHAPE_LABELS } from "@/bots/botsRpc.js";
import { botSprings } from "@/bots/motionTokens.js";
import { Switch } from "@/components/ui/switch.js";
import {
  CODE_AGENT_BOT_ID,
  OPEN_CODE_MASCOT_CUSTOMIZER_EVENT,
  randomizeCodeAgentMascot,
  resetCodeAgentMascot,
  updateCodeAgentMascot,
  useCodeAgentMascot,
} from "@/v4/codeAgentMascotStore.js";

const ALL_53_STATES = Object.keys(GB.hB);

export function CodeAgentMascotCustomizerModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const config = useCodeAgentMascot();
  const [tab, setTab] = useState<"customize" | "expressions">("customize");
  const [previewState, setPreviewState] = useState<string>("idle");
  const [reactionTick, setReactionTick] = useState(0);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setPreviewState("happy");
    const t = window.setTimeout(() => setPreviewState("idle"), 1500);
    return () => window.clearTimeout(t);
  }, [open]);

  const handlePhotoUpload = (file: File | undefined) => {
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = typeof reader.result === "string" ? reader.result : "";
      if (dataUrl) {
        updateCodeAgentMascot({ imageUrl: dataUrl });
        setReactionTick((n) => n + 1);
      }
    };
    reader.readAsDataURL(file);
  };

  const previewSyncKey = "code-mascot-customizer-stage";

  if (typeof document === "undefined") return null;

  return createPortal(
    <AnimatePresence>
      {open ? (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.18 }}
          data-testid="code-mascot-customizer-modal"
          className="fixed inset-0 z-[260] flex flex-col bg-background text-foreground"
        >
          {/* Top Header */}
          <div className="flex shrink-0 items-center justify-between border-b border-border/70 bg-card/95 px-4 py-3 backdrop-blur-md">
            <div className="flex items-center gap-2.5">
              <span className="flex size-8 items-center justify-center rounded-xl bg-violet-600/12 text-violet-700 dark:bg-violet-500/20 dark:text-violet-200">
                <Palette className="size-4.5" />
              </span>
              <div>
                <h2 className="text-[16px] font-semibold leading-tight text-foreground">
                  Code Agent Mascot
                </h2>
                <p className="text-[11.5px] text-foreground-subtle">
                  27 shapes · 12 themes · 53 live expressions
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={onClose}
              aria-label="Close Code Agent Mascot Customizer"
              data-testid="code-mascot-customizer-close"
              className="flex size-9 items-center justify-center rounded-full border border-border/75 bg-surface text-foreground-subtle transition-colors hover:text-foreground"
            >
              <X className="size-4.5" />
            </button>
          </div>

          {/* Pinned Interactive Living Hero Stage — ALWAYS visible while picking 27 shapes, 12 colors, or 53 expressions! */}
          <div className="shrink-0 border-b border-border/60 bg-background px-4 pt-3 pb-2.5">
            <div className="mx-auto max-w-md space-y-2.5">
              <div className="flex flex-col items-center rounded-[22px] border border-border/75 bg-card px-4 py-3 text-center shadow-[0_2px_10px_rgba(0,0,0,0.03)]">
                <div className="relative flex items-center justify-center">
                  <BotMascotAvatar
                    shape={config.shape}
                    color={config.color}
                    imageUrl={config.imageUrl}
                    size={76}
                    mood={previewState as MascotMood}
                    seed={previewSyncKey}
                    interactive
                    reactionTick={reactionTick}
                  />
                </div>
                <div className="mt-1 text-[14px] font-semibold text-foreground">
                  {MASCOT_SHAPE_LABELS[config.shape] ?? config.shape}
                  <span className="mx-1.5 text-foreground-subtle/60">·</span>
                  <span className="font-mono text-[12.5px] text-violet-600 dark:text-violet-300">
                    {previewState}
                  </span>
                </div>

                {/* Compact Motion Poke + Randomize Bar */}
                <div className="mt-2 flex flex-wrap items-center justify-center gap-1.5">
                  {(["spin", "bounce", "nod"] as const).map((kind) => (
                    <button
                      key={kind}
                      type="button"
                      onClick={() => {
                        pokeBotEngine(
                          `local:${previewSyncKey}:${config.shape === "circle" ? "sphere" : config.shape}:${config.color}`,
                          kind,
                        );
                        setReactionTick((n) => n + 1);
                      }}
                      className="rounded-full border border-border/75 bg-surface px-2.5 py-1 text-[11.5px] font-medium capitalize text-foreground transition-colors active:scale-95 hover:bg-card"
                    >
                      {kind}
                    </button>
                  ))}
                  <button
                    type="button"
                    data-testid="code-mascot-randomize-btn"
                    onClick={() => {
                      randomizeCodeAgentMascot();
                      setPreviewState("celebrate");
                      setReactionTick((n) => n + 1);
                      window.setTimeout(() => setPreviewState("idle"), 1600);
                    }}
                    className="inline-flex items-center gap-1 rounded-full border border-violet-500/30 bg-violet-600/10 px-2.5 py-1 text-[11.5px] font-semibold text-violet-700 active:scale-95 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                  >
                    <Shuffle className="size-3" />
                    Random
                  </button>
                  <button
                    type="button"
                    data-testid="code-mascot-reset-btn"
                    onClick={() => {
                      resetCodeAgentMascot();
                      setPreviewState("waking");
                      setReactionTick((n) => n + 1);
                    }}
                    className="inline-flex items-center gap-1 rounded-full border border-border/75 bg-surface px-2.5 py-1 text-[11.5px] font-medium text-foreground-subtle active:scale-95 hover:text-foreground"
                  >
                    <RotateCcw className="size-3" />
                    Reset
                  </button>
                </div>
              </div>

              {/* Segmented Tabs */}
              <div className="grid grid-cols-2 gap-1.5 rounded-2xl bg-surface p-1">
                <button
                  type="button"
                  onClick={() => setTab("customize")}
                  data-testid="code-mascot-tab-customize"
                  className={`rounded-xl py-2 text-[13px] font-semibold transition-colors ${
                    tab === "customize"
                      ? "bg-card text-foreground shadow-2xs ring-1 ring-border/70"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  Customize (27 · 12)
                </button>
                <button
                  type="button"
                  onClick={() => setTab("expressions")}
                  data-testid="code-mascot-tab-expressions"
                  className={`rounded-xl py-2 text-[13px] font-semibold transition-colors ${
                    tab === "expressions"
                      ? "bg-card text-foreground shadow-2xs ring-1 ring-border/70"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  Expressions ({ALL_53_STATES.length})
                </button>
              </div>
            </div>
          </div>

          {/* Scrollable Body */}
          <div className="flex-1 overflow-y-auto px-4 pt-3 pb-6">
            <div className="mx-auto max-w-md space-y-3.5">

              {tab === "customize" ? (
                <>
                  {/* 12 Official Light/Dark Dual-Tone Colors */}
                  <div className="rounded-[22px] border border-border/75 bg-card p-4 space-y-3">
                    <div className="flex items-center justify-between">
                      <span className="text-[12px] font-semibold uppercase tracking-wider text-foreground-subtle">
                        Color Palette (12)
                      </span>
                      <span className="font-mono text-[11px] text-foreground-subtle">
                        {config.color.toUpperCase()}
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center justify-center gap-2.5">
                      {MASCOT_COLORS.map((hex) => {
                        const selected =
                          !config.imageUrl && config.color.toLowerCase() === hex.toLowerCase();
                        return (
                          <motion.button
                            key={hex}
                            type="button"
                            whileTap={{ scale: 0.9 }}
                            data-testid={`code-mascot-color-${hex.replace("#", "").toLowerCase()}`}
                            onClick={() => {
                              updateCodeAgentMascot({ color: hex, imageUrl: undefined });
                              setPreviewState("happy");
                              setReactionTick((n) => n + 1);
                            }}
                            aria-label={`Select color ${hex}`}
                            className={`relative flex size-9 items-center justify-center rounded-full transition-transform ${
                              selected
                                ? "scale-110 ring-2 ring-violet-600 ring-offset-2 ring-offset-card dark:ring-violet-400"
                                : "ring-1 ring-border/70"
                            }`}
                            style={{ backgroundColor: hex }}
                          >
                            {selected ? (
                              <Check
                                className={`size-4 ${
                                  hex.toLowerCase() === "#ffd60a" || hex.toLowerCase() === "#ffd400"
                                    ? "text-zinc-900"
                                    : "text-white"
                                }`}
                              />
                            ) : null}
                          </motion.button>
                        );
                      })}
                    </div>
                  </div>

                  {/* All 27 Authentic AndroidCode-Bot-Bieu-cam.html Silhouettes */}
                  <div className="rounded-[22px] border border-border/75 bg-card p-4 space-y-3">
                    <div className="flex items-center justify-between">
                      <span className="text-[12px] font-semibold uppercase tracking-wider text-foreground-subtle">
                        Body Shapes ({MASCOT_SHAPES.length})
                      </span>
                      <span className="text-[11.5px] font-medium text-violet-600 dark:text-violet-300">
                        {MASCOT_SHAPE_LABELS[config.shape]}
                      </span>
                    </div>
                    <div className="grid grid-cols-4 gap-2 sm:grid-cols-5">
                      {MASCOT_SHAPES.map((shapeKey) => {
                        const active = !config.imageUrl && config.shape === shapeKey;
                        return (
                          <motion.button
                            key={shapeKey}
                            type="button"
                            whileTap={{ scale: 0.93 }}
                            transition={botSprings.snappy}
                            data-testid={`code-mascot-shape-${shapeKey}`}
                            onClick={() => {
                              updateCodeAgentMascot({ shape: shapeKey, imageUrl: undefined });
                              setPreviewState("happy");
                              setReactionTick((n) => n + 1);
                            }}
                            className={`flex flex-col items-center gap-1 rounded-[18px] border p-2 transition-colors ${
                              active
                                ? "border-violet-500/50 bg-violet-600/10 ring-1 ring-violet-500/25 dark:border-violet-400/50 dark:bg-violet-500/18"
                                : "border-border/65 bg-surface/55 hover:bg-surface"
                            }`}
                          >
                            <BotMascotAvatar
                              shape={shapeKey}
                              color={config.color}
                              size={36}
                              mood={active ? "happy" : "still"}
                              seed={`code-shape-pick-${shapeKey}`}
                            />
                            <span
                              className={`max-w-full truncate text-[10.5px] font-medium ${
                                active
                                  ? "text-violet-700 dark:text-violet-200"
                                  : "text-foreground-subtle"
                              }`}
                            >
                              {MASCOT_SHAPE_LABELS[shapeKey]}
                            </span>
                          </motion.button>
                        );
                      })}
                    </div>
                  </div>

                  {/* Live Morph Indicator Toggle + Custom Photo */}
                  <div className="rounded-[22px] border border-border/75 bg-card divide-y divide-border/60">
                    <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5 text-[13.5px] font-semibold text-foreground">
                          <SlidersHorizontal className="size-3.5 text-violet-600 dark:text-violet-300" />
                          <span>Pair live morph indicator</span>
                        </div>
                        <p className="mt-0.5 text-[11.5px] text-foreground-subtle">
                          Show pulsing dots / radar / pencil / orbit morph beside your Bot while working
                        </p>
                      </div>
                      <Switch
                        data-testid="code-mascot-morph-switch"
                        checked={config.showMorphIndicator}
                        onCheckedChange={(checked) =>
                          updateCodeAgentMascot({ showMorphIndicator: checked })
                        }
                      />
                    </div>
                    <div className="flex items-center justify-between gap-2 px-4 py-3">
                      <input
                        ref={fileInputRef}
                        type="file"
                        accept="image/*"
                        className="hidden"
                        onChange={(e) => {
                          handlePhotoUpload(e.target.files?.[0]);
                          e.target.value = "";
                        }}
                      />
                      <button
                        type="button"
                        onClick={() => fileInputRef.current?.click()}
                        className="inline-flex items-center gap-1.5 rounded-full border border-border/75 bg-surface px-3.5 py-1.5 text-[12px] font-medium text-foreground hover:bg-card"
                      >
                        <Camera className="size-3.5" />
                        Upload Custom Photo
                      </button>
                      {config.imageUrl ? (
                        <button
                          type="button"
                          onClick={() => updateCodeAgentMascot({ imageUrl: undefined })}
                          className="inline-flex items-center gap-1 rounded-full border border-rose-500/30 bg-rose-500/10 px-3 py-1.5 text-[12px] font-medium text-rose-600 dark:text-rose-300"
                        >
                          <Trash2 className="size-3.5" />
                          Remove
                        </button>
                      ) : null}
                    </div>
                  </div>
                </>
              ) : (
                /* All 53 Authentic AndroidCode-Bot-Bieu-cam.html States */
                <div className="rounded-[22px] border border-border/75 bg-card p-4 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="text-[12px] font-semibold uppercase tracking-wider text-foreground-subtle">
                      All {ALL_53_STATES.length} Live Expressions & Morphs
                    </span>
                    <span className="font-mono text-[11px] text-violet-600 dark:text-violet-300">
                      {previewState}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {ALL_53_STATES.map((st) => {
                      const active = previewState === st;
                      return (
                        <button
                          key={st}
                          type="button"
                          data-testid={`code-mascot-state-${st}`}
                          onClick={() => setPreviewState(st)}
                          className={`rounded-full px-3 py-1.5 text-[12px] font-medium transition-colors active:scale-95 ${
                            active
                              ? "border border-violet-500/40 bg-violet-600/14 text-violet-700 dark:border-violet-400/45 dark:bg-violet-500/22 dark:text-violet-200"
                              : "border border-border/70 bg-surface/65 text-foreground-subtle hover:text-foreground"
                          }`}
                        >
                          {st}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Bottom Done CTA */}
          <div className="shrink-0 border-t border-border/60 bg-background/95 px-4 pt-3 pb-5 backdrop-blur-md">
            <motion.button
              type="button"
              whileTap={{ scale: 0.98 }}
              data-testid="code-mascot-customizer-done"
              onClick={onClose}
              className="mx-auto flex w-full max-w-md items-center justify-center rounded-full bg-violet-600 py-3 text-[15px] font-semibold text-white shadow-sm hover:bg-violet-700 dark:bg-violet-500 dark:hover:bg-violet-400"
            >
              Done
            </motion.button>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>,
    document.body,
  );
}

/**
 * Global host mounted once in App.tsx so tapping the Code Agent mascot anywhere
 * (Welcome screen, Top Bar, Chat activity row, or Code Settings) opens the customizer.
 */
export function CodeAgentMascotCustomizerHost() {
  const [open, setOpen] = useState(false);

  useEffect(() => {
    const handler = () => setOpen(true);
    window.addEventListener(OPEN_CODE_MASCOT_CUSTOMIZER_EVENT, handler);
    return () => window.removeEventListener(OPEN_CODE_MASCOT_CUSTOMIZER_EVENT, handler);
  }, []);

  return <CodeAgentMascotCustomizerModal open={open} onClose={() => setOpen(false)} />;
}

export { CODE_AGENT_BOT_ID };
