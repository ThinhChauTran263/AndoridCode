/**
 * Create / Customize Bot Sheet ("New Bot") matching Grok Bot mobile reference:
 * - Hero interactive living mascot (136px) reacting with spring bounce on every choice
 * - Rounded name input ("Name your Bot")
 * - 13 expressive mascot shapes arranged in 5 + 5 + 3 rows with animated selection ring
 * - 12 vibrant palette swatches arranged in 6 + 6 rows
 * - Collapsible Soul + App Connectors quick-attach drawer
 * - Full-width pill CTA ("Create")
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import { Check, ChevronDown, Plug2, X } from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { SoulPersonaIcon } from "./BotCustomIcons.js";
import { BotModelAndEffortFields } from "./BotModelEffortPicker.js";
import {
  botsApi,
  MASCOT_COLORS,
  MASCOT_SHAPES,
  MASCOT_SHAPE_LABELS,
  type AvailableModelsCatalogResponse,
  type BotDetailResponse,
  type ConnectorCatalogMini,
  type MascotShape,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";
import { ConnectorBrandIcon } from "../settings/ConnectorBrandIcons.js";

function connectorIconKey(id: string): string {
  const map: Record<string, string> = {
    "android.calendar": "calendar",
    "android.contacts": "contacts",
    "android.notifications": "notifications",
    "android.clipboard": "clipboard",
    "android.device_status": "device",
    "android.whatsapp": "whatsapp",
    "android.messenger": "messenger",
    "android.zalo": "zalo",
    "google.gmail": "gmail",
    "google.calendar": "gcalendar",
    "google.drive": "gdrive",
    "google.docs": "gdocs",
    "google.sheets": "gsheets",
    "social.telegram": "telegram",
    "social.x": "x",
    "social.facebook": "facebook",
    "social.instagram": "instagram",
    "mcp.firecrawl": "firecrawl",
    "mcp.exa": "exa",
    "mcp.context7": "context7",
    "mcp.deepwiki": "deepwiki",
    "mcp.github": "github",
    "mcp.vercel": "vercel",
    "mcp.cloudflare": "cloudflare",
    "mcp.supabase": "supabase",
    "mcp.sentry": "sentry",
    "mcp.figma": "figma",
    "mcp.canva": "canva",
    "mcp.notion": "notion",
    "mcp.linear": "linear",
    "mcp.stripe": "stripe",
    "mcp.datadog": "datadog",
    "mcp.neon": "neon",
  };
  return map[id] ?? id.split(".").pop() ?? "mcp";
}

function pickRandomExcept<T>(items: readonly T[], prev: T | null): T {
  if (items.length <= 1) return items[0]!;
  const pool = prev !== null ? items.filter((item) => item !== prev) : items;
  const list = pool.length > 0 ? pool : items;
  return list[Math.floor(Math.random() * list.length)]!;
}

export function CreateBotSheet({
  open,
  onClose,
  onCreated,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (detail: BotDetailResponse) => void;
}) {
  const [name, setName] = useState("");
  const [shape, setShape] = useState<MascotShape>(() => pickRandomExcept(MASCOT_SHAPES, null));
  const [color, setColor] = useState<string>(() => pickRandomExcept(MASCOT_COLORS, null));
  const [openSeq, setOpenSeq] = useState(1);
  const [introMood, setIntroMood] = useState<"receiving" | "happy" | "idle">("receiving");
  const [reactionTick, setReactionTick] = useState(0);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [description, setDescription] = useState("");
  const [soul, setSoul] = useState("");
  const [modelOverride, setModelOverride] = useState("");
  const [effortLevel, setEffortLevel] = useState("");
  const [modelsCatalog, setModelsCatalog] = useState<AvailableModelsCatalogResponse | null>(null);
  const [selectedConnectors, setSelectedConnectors] = useState<string[]>([]);
  const [connectors, setConnectors] = useState<ConnectorCatalogMini[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const lastRolledShapeRef = useRef<MascotShape>(shape);
  const lastRolledColorRef = useRef<string>(color);
  const needsFreshRollRef = useRef(false);
  const introTimersRef = useRef<number[]>([]);

  const clearIntroTimers = useCallback(() => {
    for (const id of introTimersRef.current) {
      window.clearTimeout(id);
    }
    introTimersRef.current = [];
  }, []);

  const rollFreshRandomAppearance = useCallback(() => {
    const nextShape = pickRandomExcept(MASCOT_SHAPES, lastRolledShapeRef.current);
    const nextColor = pickRandomExcept(MASCOT_COLORS, lastRolledColorRef.current);
    lastRolledShapeRef.current = nextShape;
    lastRolledColorRef.current = nextColor;
    setShape(nextShape);
    setColor(nextColor);
    setIntroMood("receiving");
    setOpenSeq((n) => n + 1);
    needsFreshRollRef.current = false;
  }, []);

  const triggerCustomizeHappy = useCallback(() => {
    clearIntroTimers();
    setIntroMood("happy");
    setReactionTick((n) => n + 1);
    const settleId = window.setTimeout(() => {
      setIntroMood("idle");
    }, 1900);
    introTimersRef.current.push(settleId);
  }, [clearIntroTimers]);

  useEffect(() => {
    clearIntroTimers();
    if (!open) {
      needsFreshRollRef.current = true;
      return;
    }
    if (needsFreshRollRef.current) {
      rollFreshRandomAppearance();
    } else {
      setIntroMood("receiving");
    }
    // Intro sequence from AndroidCode-Bot-Bieu-cam.html:
    // 1) `receiving` (packets flying inward into core dot, 850ms)
    // 2) `happy` (`Done_A` joyful bounce + curved ^^ eyes, 2400ms)
    // 3) settle smoothly into living `idle`
    const happyTimer = window.setTimeout(() => {
      setIntroMood("happy");
    }, 850);
    const idleTimer = window.setTimeout(() => {
      setIntroMood("idle");
    }, 3250);
    introTimersRef.current.push(happyTimer, idleTimer);

    setError(null);
    botsApi
      .listAvailableModels()
      .then((res) => setModelsCatalog(res))
      .catch(() => {});
    botsApi
      .listConnectorsCatalog()
      .then((list) => {
        setConnectors(list);
        // Pre-select already connected apps gently? Keep user in control, sort connected first
        setSelectedConnectors((prev) =>
          prev.length > 0
            ? prev
            : list
                .filter((c) => c.connected)
                .slice(0, 4)
                .map((c) => c.id),
        );
      })
      .catch(() => {});

    return () => {
      clearIntroTimers();
    };
  }, [open, clearIntroTimers, rollFreshRandomAppearance]);

  const colorRows: string[][] = [
    MASCOT_COLORS.slice(0, 6),
    MASCOT_COLORS.slice(6, 12),
  ];

  const toggleConnector = (cid: string) => {
    setSelectedConnectors((prev) =>
      prev.includes(cid) ? prev.filter((x) => x !== cid) : [...prev, cid],
    );
  };

  const handleSubmit = async () => {
    const trimmed = name.trim();
    if (!trimmed || submitting) return;
    setSubmitting(true);
    setError(null);
    try {
      const detail = await botsApi.create({
        name: trimmed,
        description: description.trim(),
        avatarShape: shape,
        avatarColor: color,
        soulMarkdown: soul.trim(),
        useSoulReplyStyle: soul.trim().length > 0,
        modelOverride,
        effortLevel,
        connectorIds: selectedConnectors,
      });
      setName("");
      setDescription("");
      setSoul("");
      setModelOverride("");
      setEffortLevel("");
      setShowAdvanced(false);
      onCreated(detail);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSubmitting(false);
    }
  };

  const sortedConnectors = [...connectors].sort(
    (a, b) => Number(b.connected) - Number(a.connected),
  );

  return (
    <AnimatePresence
      onExitComplete={() => {
        if (!open && needsFreshRollRef.current) {
          rollFreshRandomAppearance();
        }
      }}
    >
      {open ? (
        <motion.div
          key="create-bot-backdrop"
          className="fixed inset-0 z-[130] flex flex-col bg-background/95 backdrop-blur-md"
          initial={{ opacity: 0, y: 28 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 24 }}
          transition={botSprings.sheet}
          data-testid="bots-create-sheet"
        >
          {/* Top Bar */}
          <div className="flex items-center gap-3 px-4 pt-3 pb-2">
            <motion.button
              type="button"
              whileTap={{ scale: 0.92 }}
              onClick={onClose}
              aria-label="Close"
              data-testid="bots-create-close"
              className="flex size-10 items-center justify-center rounded-full border border-border/70 bg-card text-foreground shadow-sm"
            >
              <X className="size-5" />
            </motion.button>
            <h2 className="text-[19px] font-semibold tracking-tight text-foreground">
              New Bot
            </h2>
          </div>

          {/* Scrollable Body */}
          <div className="flex-1 overflow-y-auto px-5 pb-28">
            {/* Hero Living Mascot (`receiving` -> `happy` Done_A -> `idle`) */}
            <div className="flex flex-col items-center justify-center py-5">
              <BotMascotAvatar
                botId={`__create_bot_hero_${openSeq}`}
                shape={shape}
                color={color}
                size={132}
                mood={submitting ? "working" : error ? "error" : introMood}
                seed={`create-hero-${openSeq}`}
                interactive
                reactionTick={reactionTick}
              />
            </div>

            {/* Bot Name Input */}
            <div className="mx-auto max-w-md">
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && name.trim()) {
                    void handleSubmit();
                  }
                }}
                placeholder="Name your Bot"
                maxLength={120}
                data-testid="bots-create-name-input"
                className="w-full rounded-2xl border border-border/80 bg-card px-4 py-3.5 text-center text-[17px] font-medium text-foreground placeholder:text-foreground-subtle/70 outline-none transition-colors focus:border-foreground/40"
              />
              {error ? (
                <p className="mt-2 text-center text-xs text-red-500">{error}</p>
              ) : null}
            </div>

            {/* All 27 Expressive Mascot Shapes (full-width frameless, rows of 6, odd last row centered) */}
            <div className="mx-auto mt-6 w-full max-w-md space-y-2.5" data-testid="bots-create-shape-grid">
              {Array.from({ length: Math.ceil(MASCOT_SHAPES.length / 6) }, (_, rowIdx) =>
                MASCOT_SHAPES.slice(rowIdx * 6, rowIdx * 6 + 6),
              ).map((rowShapes, rowIdx) => (
                <div
                  key={rowIdx}
                  className="flex w-full items-center justify-center gap-1.5"
                >
                  {rowShapes.map((s) => {
                    const active = shape === s;
                    const label = MASCOT_SHAPE_LABELS[s] ?? s;
                    return (
                      <motion.button
                        key={s}
                        type="button"
                        whileTap={{ scale: 0.88 }}
                        onClick={() => {
                          setShape(s);
                          triggerCustomizeHappy();
                        }}
                        title={label}
                        aria-label={`Shape ${label}`}
                        data-testid={`bots-shape-${s}`}
                        className="relative flex aspect-square w-[calc((100%-30px)/6)] max-w-[60px] shrink-0 items-center justify-center rounded-2xl"
                      >
                        {active ? (
                          <motion.span
                            layoutId="bot-shape-active-ring"
                            transition={botSprings.snappy}
                            className="pointer-events-none absolute inset-0 rounded-[18px] border-2 border-foreground/45 bg-foreground/[0.04]"
                          />
                        ) : null}
                        <BotMascotAvatar
                          shape={s}
                          color={color}
                          size={44}
                          mood="still"
                          seed={`pick-${s}`}
                        />
                      </motion.button>
                    );
                  })}
                </div>
              ))}
            </div>

            {/* 12 Vibrant Palette Colors (full-width balanced 2x6 centered rows) */}
            <div className="mx-auto mt-7 w-full max-w-md space-y-3.5" data-testid="bots-create-color-grid">
              {colorRows.map((row, rIdx) => (
                <div key={rIdx} className="flex w-full items-center justify-center gap-3">
                  {row.map((c) => {
                    const active = color.toUpperCase() === c.toUpperCase();
                    return (
                      <motion.button
                        key={c}
                        type="button"
                        whileTap={{ scale: 0.86 }}
                        onClick={() => {
                          setColor(c);
                          triggerCustomizeHappy();
                        }}
                        aria-label={`Color ${c}`}
                        data-testid={`bots-color-${c.replace("#", "")}`}
                        className="relative flex aspect-square w-[calc((100%-60px)/6)] max-w-[52px] shrink-0 items-center justify-center rounded-full"
                      >
                        {active ? (
                          <motion.span
                            layoutId="bot-color-active-ring"
                            transition={botSprings.snappy}
                            className="pointer-events-none absolute inset-0 rounded-full border-2 border-foreground/55"
                          />
                        ) : null}
                        <span
                          className="size-[82%] rounded-full border border-black/12 shadow-inner"
                          style={{ backgroundColor: c }}
                        />
                      </motion.button>
                    );
                  })}
                </div>
              ))}
            </div>

            {/* Collapsible Instructions & App Connectors Setup (clean, frameless grouped fields) */}
            <div className="mx-auto mt-7 w-full max-w-md">
              <button
                type="button"
                onClick={() => setShowAdvanced((v) => !v)}
                data-testid="bots-create-advanced-toggle"
                className="flex w-full items-center justify-between rounded-[20px] border border-border/65 bg-card px-4 py-3.5 text-left text-[15px] font-medium text-foreground"
              >
                <span className="flex items-center gap-2.5">
                  <SoulPersonaIcon className="size-4.5 text-foreground-subtle" />
                  <span>Instructions &amp; Apps</span>
                  {selectedConnectors.length > 0 ? (
                    <span className="rounded-full bg-surface px-2.5 py-0.5 text-[12px] font-semibold text-foreground-subtle tabular-nums">
                      {selectedConnectors.length}
                    </span>
                  ) : null}
                </span>
                <ChevronDown
                  className={`size-4.5 text-foreground-subtle transition-transform duration-200 ${
                    showAdvanced ? "rotate-180" : ""
                  }`}
                />
              </button>

              <AnimatePresence initial={false}>
                {showAdvanced ? (
                  <motion.div
                    initial={{ opacity: 0, height: 0 }}
                    animate={{ opacity: 1, height: "auto" }}
                    exit={{ opacity: 0, height: 0 }}
                    transition={botSprings.snappy}
                    className="overflow-hidden"
                  >
                    <div className="mt-4 space-y-4">
                      <div>
                        <label className="mb-1.5 block px-2 text-[13px] font-medium text-foreground-subtle">
                          Short role
                        </label>
                        <input
                          type="text"
                          value={description}
                          onChange={(e) => setDescription(e.target.value)}
                          placeholder="e.g., AI research assistant"
                          className="w-full rounded-[18px] border border-border/65 bg-card px-4 py-3 text-[15px] text-foreground placeholder:text-foreground-subtle/60 outline-none focus:border-foreground/40"
                        />
                      </div>

                      <BotModelAndEffortFields
                        catalog={modelsCatalog}
                        modelValue={modelOverride}
                        effortValue={effortLevel}
                        onModelChange={setModelOverride}
                        onEffortChange={setEffortLevel}
                        modelTestId="bots-create-model-select"
                        effortTestId="bots-create-effort-slider"
                        variant="inline"
                      />

                      <div>
                        <label className="mb-1.5 block px-2 text-[13px] font-medium text-foreground-subtle">
                          Instructions
                        </label>
                        <textarea
                          value={soul}
                          onChange={(e) => setSoul(e.target.value)}
                          rows={3}
                          maxLength={4000}
                          placeholder="How should this Bot think and respond?"
                          className="w-full resize-none rounded-[18px] border border-border/65 bg-card px-4 py-3 text-[15px] leading-relaxed text-foreground placeholder:text-foreground-subtle/60 outline-none focus:border-foreground/40"
                        />
                      </div>

                      <div>
                        <div className="mb-2 flex items-center justify-between px-2">
                          <span className="flex items-center gap-1.5 text-[13px] font-medium text-foreground-subtle">
                            <Plug2 className="size-3.5" /> App Connectors
                          </span>
                          {selectedConnectors.length > 0 ? (
                            <span className="text-[12px] font-medium text-foreground-subtle tabular-nums">
                              {selectedConnectors.length} selected
                            </span>
                          ) : null}
                        </div>
                        <div className="flex max-h-40 flex-wrap gap-2 overflow-y-auto py-0.5">
                          {sortedConnectors.slice(0, 24).map((c) => {
                            const picked = selectedConnectors.includes(c.id);
                            return (
                              <button
                                key={c.id}
                                type="button"
                                onClick={() => toggleConnector(c.id)}
                                className={`inline-flex items-center gap-2 rounded-full border px-3 py-1.5 text-[13px] font-medium transition-colors ${
                                  picked
                                    ? "border-violet-500/45 bg-violet-600/12 text-violet-700 dark:border-violet-400/45 dark:bg-violet-500/20 dark:text-violet-200"
                                    : "border-border/70 bg-card text-foreground"
                                }`}
                              >
                                <ConnectorBrandIcon iconKey={connectorIconKey(c.id)} size="sm" />
                                <span>{c.name}</span>
                                {picked ? <Check className="size-3.5 shrink-0" /> : null}
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    </div>
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </div>
          </div>

          {/* Fixed Bottom Full-Width Pill CTA ("Create") */}
          <div className="border-t border-border/50 bg-background/95 px-5 pt-3 pb-5 backdrop-blur-md">
            <motion.button
              type="button"
              whileTap={name.trim() && !submitting ? { scale: 0.98 } : undefined}
              disabled={!name.trim() || submitting}
              onClick={() => void handleSubmit()}
              data-testid="bots-create-submit"
              className={`mx-auto flex w-full max-w-md items-center justify-center rounded-full py-3.5 text-[16px] font-semibold transition-colors ${
                name.trim() && !submitting
                  ? "bg-violet-600 text-white shadow-md hover:bg-violet-700 dark:bg-violet-500 dark:hover:bg-violet-400"
                  : "bg-surface text-foreground-subtle/60 border border-border/70"
              }`}
            >
              {submitting ? "Creating..." : "Create"}
            </motion.button>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
