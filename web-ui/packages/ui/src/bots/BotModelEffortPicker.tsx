/**
 * Shared Real-Model & Dynamic Effort Picker for AndroidCode Bots:
 * - Zero hardcoded fake models: renders ONLY real system-configured providers & enabled models
 * - Displays real Provider Logo (`<ProviderLogo />`) + model name + Vision badge everywhere
 * - Reuses Code tab's dynamic electron-particle Effort slider (`resolveEffortVisualState` +
 *   `composer-thought-slider.css`), supporting `Auto` OR any real effort level supported by
 *   the selected model.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { motion, AnimatePresence } from "motion/react";
import { Check, ChevronDown, ChevronLeft, ChevronRight, Search, X } from "lucide-react";
import { ProviderLogo } from "@/settings/model-provider-section/ProviderLogo.js";
import { resolveEffortVisualState } from "@/chat-input-toolbar/effortVisuals.js";
import { isGlmHighspeedModel } from "@/chat-input-toolbar/ComposerModelMenu.js";
import "@/chat-input-toolbar/composer-thought-slider.css";
import { AutoModelRouterIcon } from "./BotCustomIcons.js";
import { BotCustomSelect, type BotSelectOption } from "./BotCustomSelect.js";
import type {
  AvailableModelOption,
  AvailableModelsCatalogResponse,
  BotProviderGroup,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

const EFFORT_BUBBLES = [
  { top: 4, size: 2, duration: 2.6, delay: -0.4 },
  { top: 14, size: 3, duration: 3.2, delay: -2.1 },
  { top: 8, size: 4, duration: 2.8, delay: -1.1 },
  { top: 18, size: 2, duration: 3.6, delay: -0.8 },
  { top: 3, size: 3, duration: 3, delay: -2.5 },
  { top: 12, size: 2, duration: 3.4, delay: -1.7 },
  { top: 6, size: 3, duration: 3.1, delay: -0.9 },
  { top: 17, size: 4, duration: 2.9, delay: -2.3 },
  { top: 10, size: 2, duration: 3.5, delay: -0.2 },
  { top: 2, size: 2, duration: 2.7, delay: -1.8 },
  { top: 15, size: 3, duration: 3.3, delay: -1.2 },
  { top: 7, size: 4, duration: 3.6, delay: -3.1 },
];

export function formatBotEffortLabel(value: string): string {
  const clean = value.trim().toLowerCase();
  if (!clean || clean === "auto") return "Auto";
  switch (clean) {
    case "disabled":
    case "off":
    case "none":
    case "no":
      return "Off";
    case "minimal":
      return "Minimal";
    case "low":
      return "Low";
    case "medium":
      return "Medium";
    case "high":
      return "High";
    case "xhigh":
    case "extra_high":
      return "XHigh";
    case "max":
      return "Max";
    case "ultra":
      return "Ultra";
    case "enabled":
      return "On";
    default:
      return value.charAt(0).toUpperCase() + value.slice(1);
  }
}

export function BotProviderIcon({
  logoKey,
  className = "size-4",
}: {
  logoKey?: string;
  className?: string;
}) {
  const clean = (logoKey ?? "").trim();
  if (!clean || clean === "custom" || clean === "auto") {
    return (
      <AutoModelRouterIcon
        className={`${className} shrink-0 text-foreground`}
        aria-hidden="true"
      />
    );
  }
  return (
    <ProviderLogo
      logo={{ type: "builtin", key: clean } as Parameters<typeof ProviderLogo>[0]["logo"]}
      className={className}
    />
  );
}

export interface ResolvedBotModelSelection {
  isAuto: boolean;
  /** Raw persisted value (`""`, `modelId`, or `providerId::modelId`). */
  rawValue: string;
  /** Real model name to show on trigger (never empty if at least 1 real model exists). */
  displayModelName: string;
  providerName: string;
  providerId: string;
  logoKey: string;
  apiBadge: string;
  supportsVision: boolean;
  configured: boolean;
  effortLevels: string[];
  matchedOption: AvailableModelOption | null;
}

export function resolveBotModelSelection(
  catalog: AvailableModelsCatalogResponse | null,
  modelOverride: string,
): ResolvedBotModelSelection {
  const raw = (modelOverride || "").trim();
  const models = catalog?.models ?? [];
  const autoEntry = models.find((m) => m.isAuto || m.id === "") ?? null;
  const realModels = models.filter((m) => !m.isAuto && Boolean(m.id));
  const defaultTarget =
    catalog?.defaultTarget ??
    realModels.find((m) => m.isDefaultModel) ??
    realModels.find((m) => m.configured) ??
    realModels[0] ??
    null;

  // Compute canonical union of effort levels across all currently enabled real models for Auto.
  const autoEfforts =
    catalog?.autoEffortLevels && catalog.autoEffortLevels.length > 0
      ? catalog.autoEffortLevels
      : autoEntry?.effortLevels && autoEntry.effortLevels.length > 0
        ? autoEntry.effortLevels
        : defaultTarget?.effortLevels ?? [];

  if (!raw || raw.toLowerCase() === "auto") {
    return {
      isAuto: true,
      rawValue: "",
      displayModelName: "Auto",
      providerName: "Smart routing",
      providerId: "",
      logoKey: "auto",
      apiBadge: "Auto",
      supportsVision: realModels.some((m) => m.supportsVision),
      configured: realModels.some((m) => m.configured),
      effortLevels: autoEfforts,
      matchedOption: autoEntry,
    };
  }

  const matched =
    realModels.find((m) => m.modelKey && m.modelKey === raw) ??
    realModels.find((m) => m.id === raw) ??
    realModels.find((m) => raw.endsWith(`::${m.id}`)) ??
    null;

  if (matched) {
    return {
      isAuto: false,
      rawValue: raw,
      displayModelName: matched.displayName || matched.id,
      providerName: matched.provider,
      providerId: matched.providerId || "",
      logoKey: matched.logoKey || "custom",
      apiBadge: matched.apiBadge || "API",
      supportsVision: Boolean(matched.supportsVision),
      configured: matched.configured,
      effortLevels: matched.effortLevels ?? [],
      matchedOption: matched,
    };
  }

  // Fallback when bot has a saved override not currently in enabled models
  const stripped = raw.includes("::") ? raw.split("::").pop() || raw : raw;
  return {
    isAuto: false,
    rawValue: raw,
    displayModelName: stripped,
    providerName: defaultTarget?.provider || "Custom",
    providerId: defaultTarget?.providerId || "",
    logoKey: defaultTarget?.logoKey || "custom",
    apiBadge: "API",
    supportsVision: false,
    configured: false,
    effortLevels: defaultTarget?.effortLevels ?? [],
    matchedOption: null,
  };
}

/**
 * Dynamic electron-particle Effort slider supporting `Auto` + the exact real levels
 * supported by the currently selected model (zero hardcoded tiers).
 */
export function BotEffortSlider({
  effortLevels,
  value,
  modelName = "",
  onChange,
  disabled = false,
  testId = "bots-effort-slider",
}: {
  effortLevels: readonly string[];
  value: string;
  modelName?: string;
  onChange: (nextValue: string) => void;
  disabled?: boolean;
  testId?: string;
}) {
  const draggingPointerIdRef = useRef<number | null>(null);
  const pendingValueRef = useRef<string | null>(null);

  const levelItems = useMemo(
    () =>
      effortLevels.map((lvl) => ({
        value: lvl,
        label: formatBotEffortLabel(lvl),
      })),
    [effortLevels],
  );

  if (levelItems.length === 0) return null;

  const isAuto = !value.trim() || value.trim().toLowerCase() === "auto";
  const currentIndex = isAuto
    ? -1
    : levelItems.findIndex((l) => l.value.toLowerCase() === value.trim().toLowerCase());
  const hasExplicitSelection = currentIndex >= 0;
  const highspeed = isGlmHighspeedModel(modelName);

  const sliderProgress =
    levelItems.length > 1 && hasExplicitSelection
      ? (currentIndex / (levelItems.length - 1)) * 100
      : 0;

  const effortVisual = resolveEffortVisualState({
    levels: levelItems,
    value: hasExplicitSelection ? levelItems[currentIndex]!.value : "",
    highspeed,
  });

  const showColoredBar = hasExplicitSelection && effortVisual.showFillAndParticles;
  const displayLabel = hasExplicitSelection ? levelItems[currentIndex]!.label : "Auto";

  const selectIndex = (index: number) => {
    const item = levelItems[index];
    if (!disabled && item && item.value !== value && item.value !== pendingValueRef.current) {
      pendingValueRef.current = item.value;
      onChange(item.value);
    }
  };

  const resolveIndexFromClientX = (clientX: number, el: HTMLElement): number => {
    const count = levelItems.length;
    if (count <= 1) return 0;
    const rect = el.getBoundingClientRect();
    const trackWidth = Math.max(1, rect.width - 28);
    const raw = ((clientX - rect.left - 14) / trackWidth) * (count - 1);
    return Math.max(0, Math.min(count - 1, Math.round(raw)));
  };

  return (
    <div className="space-y-1.5" data-testid={testId}>
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <span className="text-[13.5px] font-normal text-foreground-subtle">Effort</span>
          <span
            data-testid={`${testId}-label`}
            className="text-[14px] font-semibold text-foreground"
          >
            {displayLabel}
          </span>
        </div>
        <button
          type="button"
          disabled={disabled}
          data-testid={`${testId}-auto-btn`}
          onClick={() => onChange("")}
          className={`rounded-full px-2.5 py-0.5 text-[11.5px] font-semibold transition-colors ${
            isAuto
              ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 shadow-2xs dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
              : "border border-border/75 bg-surface/80 text-foreground-subtle hover:text-foreground"
          }`}
        >
          Auto
        </button>
      </div>

      {levelItems.length === 1 ? (
        <div className="flex items-center gap-1.5 pt-0.5">
          <button
            type="button"
            disabled={disabled}
            onClick={() => onChange(isAuto ? levelItems[0]!.value : "")}
            className={`rounded-full px-3 py-1 text-[12.5px] font-medium transition-colors ${
              !isAuto
                ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                : "border border-border/75 bg-surface/70 text-foreground"
            }`}
          >
            {levelItems[0]!.label}
          </button>
        </div>
      ) : (
        <div
          className="composer-thought-slider relative h-10 w-full rounded-full sm:h-8"
          data-disabled={disabled}
          data-effort-tier={effortVisual.tierKey}
        >
          <div aria-hidden="true" className="pointer-events-none absolute inset-0">
            <div
              data-testid={`${testId}-track`}
              data-progress={showColoredBar ? sliderProgress : 0}
              data-effort-tier={effortVisual.tierKey}
              className="absolute inset-x-0 top-2 h-6 overflow-hidden rounded-full bg-foreground/10 sm:top-1"
            >
              <div className="absolute inset-0 rounded-full border border-foreground/10" />
              <div
                className="composer-thought-slider-fill absolute inset-y-0 left-0 overflow-hidden rounded-full"
                data-max={effortVisual.isPeak}
                data-effort-tier={effortVisual.tierKey}
                style={{
                  width: showColoredBar
                    ? `calc(14px + (100% - 28px) * ${sliderProgress / 100})`
                    : 0,
                  background: showColoredBar ? effortVisual.fillBackground : undefined,
                }}
              >
                {showColoredBar && !disabled ? (
                  <div
                    data-testid={`${testId}-bubbles`}
                    data-effort-tier={effortVisual.tierKey}
                    className="composer-thought-bubbles absolute inset-0"
                  >
                    {EFFORT_BUBBLES.map((bubble, idx) => (
                      <span
                        key={idx}
                        className="composer-thought-bubble absolute inset-x-0"
                        style={{
                          top: bubble.top,
                          animationDuration: `${bubble.duration}s`,
                          animationDelay: `${bubble.delay}s`,
                        }}
                      >
                        <span
                          className="block rounded-full bg-white"
                          style={{ width: bubble.size, height: bubble.size }}
                        />
                      </span>
                    ))}
                  </div>
                ) : null}
              </div>
            </div>

            <div className="absolute inset-x-3.5 inset-y-0 flex items-center justify-between">
              {levelItems.map((lvl, idx) => (
                <span
                  key={lvl.value}
                  data-composer-thought-stop
                  data-filled={showColoredBar && idx <= currentIndex}
                  className="composer-thought-slider-stop size-1 shrink-0 rounded-full"
                />
              ))}
            </div>

            {hasExplicitSelection ? (
              <div
                className="composer-thought-slider-thumb absolute top-1.5 size-7 rounded-full shadow-sm sm:top-0.5"
                style={{ left: `calc((100% - 28px) * ${sliderProgress / 100})` }}
              />
            ) : null}
          </div>

          <input
            type="range"
            min={0}
            max={Math.max(0, levelItems.length - 1)}
            step={1}
            value={Math.max(0, currentIndex)}
            aria-disabled={disabled}
            aria-label="Effort"
            aria-valuetext={displayLabel}
            data-testid={`${testId}-range`}
            data-levels={JSON.stringify(levelItems.map((l) => l.value))}
            className="composer-thought-range absolute inset-0 z-[5] m-0 h-10 w-full cursor-pointer touch-none appearance-none bg-transparent outline-none sm:h-8"
            onPointerDown={(event) => {
              if (disabled) {
                event.preventDefault();
                return;
              }
              const idx = resolveIndexFromClientX(event.clientX, event.currentTarget);
              draggingPointerIdRef.current = event.pointerId;
              pendingValueRef.current = null;
              try {
                event.currentTarget.setPointerCapture?.(event.pointerId);
              } catch {
                // optional on older WebViews
              }
              selectIndex(idx);
            }}
            onPointerMove={(event) => {
              if (!disabled && draggingPointerIdRef.current === event.pointerId) {
                const idx = resolveIndexFromClientX(event.clientX, event.currentTarget);
                selectIndex(idx);
              }
            }}
            onPointerUp={(event) => {
              if (draggingPointerIdRef.current === event.pointerId) {
                draggingPointerIdRef.current = null;
                try {
                  event.currentTarget.releasePointerCapture?.(event.pointerId);
                } catch {
                  // ignore
                }
              }
              const idx = resolveIndexFromClientX(event.clientX, event.currentTarget);
              selectIndex(idx);
              pendingValueRef.current = null;
            }}
            onPointerCancel={(event) => {
              if (draggingPointerIdRef.current === event.pointerId) {
                draggingPointerIdRef.current = null;
              }
              pendingValueRef.current = null;
            }}
            onChange={(event) => {
              if (draggingPointerIdRef.current !== null) return;
              pendingValueRef.current = null;
              selectIndex(Number(event.currentTarget.value));
            }}
          />
        </div>
      )}
    </div>
  );
}

/**
 * Compact Composer Trigger + Code-Tab-Style Popover for Bot Chat View (`BotChatView.tsx`):
 * - Trigger shows `[ProviderLogo] Model Name` + Effort label/meter pill
 * - Popover mirrors Code tab's clean provider header (`[Icon] Anthropic [API] >`),
 *   `Models` + `Search models...`, ONLY real system models with `[ProviderLogo]` + `[Vision]`,
 *   and dynamic animated `BotEffortSlider` (`Auto` + model's real supported effort levels).
 */
export function BotComposerModelEffortTrigger({
  catalog,
  modelOverride,
  effortLevel,
  disabled = false,
  onSelectModel,
  onSelectEffort,
  onRefreshCatalog,
}: {
  catalog: AvailableModelsCatalogResponse | null;
  modelOverride: string;
  effortLevel: string;
  disabled?: boolean;
  onSelectModel: (nextModelOverride: string, nextEffort: string) => void;
  onSelectEffort: (nextEffort: string) => void;
  onRefreshCatalog?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [providerPageOpen, setProviderPageOpen] = useState(false);
  const [browsingProviderId, setBrowsingProviderId] = useState<string | null>(null);

  const resolved = useMemo(
    () => resolveBotModelSelection(catalog, modelOverride),
    [catalog, modelOverride],
  );

  const providers: BotProviderGroup[] = useMemo(() => {
    if (catalog?.providers && catalog.providers.length > 0) {
      return catalog.providers;
    }
    const real = (catalog?.models ?? []).filter((m) => !m.isAuto && Boolean(m.id));
    if (real.length === 0) return [];
    const byPid = new Map<string, BotProviderGroup>();
    for (const m of real) {
      const pid = m.providerId || m.provider || "default";
      const existing = byPid.get(pid);
      if (existing) {
        existing.models.push(m);
      } else {
        byPid.set(pid, {
          providerId: pid,
          providerName: m.provider,
          presetId: m.presetId || "",
          logoKey: m.logoKey || "custom",
          apiBadge: m.apiBadge || "API",
          configured: m.configured,
          isDefault: Boolean(m.isDefaultProvider),
          models: [m],
        });
      }
    }
    return Array.from(byPid.values());
  }, [catalog]);

  const activeProvider: BotProviderGroup | null = useMemo(() => {
    if (providers.length === 0) return null;
    if (browsingProviderId) {
      const found = providers.find((p) => p.providerId === browsingProviderId);
      if (found) return found;
    }
    if (resolved.providerId) {
      const found = providers.find((p) => p.providerId === resolved.providerId);
      if (found) return found;
    }
    return providers.find((p) => p.isDefault) ?? providers[0] ?? null;
  }, [providers, browsingProviderId, resolved.providerId]);

  useEffect(() => {
    if (!open) {
      setQuery("");
      setProviderPageOpen(false);
      setBrowsingProviderId(null);
      return;
    }
    onRefreshCatalog?.();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onRefreshCatalog]);

  const filteredModels = useMemo(() => {
    const base = activeProvider?.models ?? [];
    const q = query.trim().toLowerCase();
    if (!q) return base;
    return base.filter(
      (m) =>
        (m.displayName || m.id).toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q),
    );
  }, [activeProvider, query]);

  const levelItems = useMemo(
    () =>
      resolved.effortLevels.map((lvl) => ({
        value: lvl,
        label: formatBotEffortLabel(lvl),
      })),
    [resolved.effortLevels],
  );
  const currentEffortIdx =
    effortLevel && effortLevel !== "auto"
      ? levelItems.findIndex((l) => l.value.toLowerCase() === effortLevel.toLowerCase())
      : -1;
  const effortVisual = resolveEffortVisualState({
    levels: levelItems,
    value: currentEffortIdx >= 0 ? levelItems[currentEffortIdx]!.value : "",
    highspeed: isGlmHighspeedModel(resolved.displayModelName),
  });
  const effortShortLabel =
    resolved.effortLevels.length > 0
      ? currentEffortIdx >= 0
        ? levelItems[currentEffortIdx]!.label
        : "Auto"
      : null;

  const isMultiProvider = providers.length > 1;
  const computeNextModelValue = (m: AvailableModelOption) =>
    isMultiProvider && m.modelKey ? m.modelKey : m.id;

  const isModelSelected = (m: AvailableModelOption) => {
    if (resolved.isAuto) return false;
    return (
      (Boolean(m.modelKey) && resolved.rawValue === m.modelKey) ||
      resolved.rawValue === m.id ||
      (resolved.matchedOption?.id === m.id &&
        (!resolved.matchedOption?.providerId ||
          resolved.matchedOption.providerId === m.providerId))
    );
  };

  const handlePickModel = (nextRaw: string, nextModelOpt: AvailableModelOption | null) => {
    const nextLevels = nextModelOpt?.effortLevels ?? [];
    let nextEffort = effortLevel;
    if (nextEffort && nextEffort !== "auto") {
      const stillValid = nextLevels.some(
        (lvl) => lvl.toLowerCase() === nextEffort.toLowerCase(),
      );
      if (!stillValid) {
        nextEffort = "";
      }
    }
    onSelectModel(nextRaw, nextEffort);
  };

  const popoverPortal =
    typeof document !== "undefined"
      ? createPortal(
          <AnimatePresence>
            {open ? (
              <motion.div
                key="bots-composer-model-backdrop"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.14 }}
                onClick={() => setOpen(false)}
                data-testid="bots-composer-model-popover-backdrop"
                className="fixed inset-0 z-[230] flex items-end justify-center bg-black/25 px-4 pb-[122px] sm:pb-[112px] backdrop-blur-[1px]"
              >
                <motion.div
                  initial={{ opacity: 0, y: 14, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 10, scale: 0.96 }}
                  transition={botSprings.snappy}
                  onClick={(e) => e.stopPropagation()}
                  data-testid="bots-composer-model-popover"
                  className="w-full max-w-[344px] overflow-hidden rounded-[22px] border border-border/80 bg-card text-foreground shadow-[0_18px_48px_-10px_rgba(0,0,0,0.22)]"
                >
                  {providerPageOpen ? (
                    /* Provider Switcher Sub-View */
                    <div className="p-2">
                      <button
                        type="button"
                        onClick={() => setProviderPageOpen(false)}
                        className="flex w-full items-center gap-2 rounded-xl px-2.5 py-2 text-[14px] font-semibold text-foreground hover:bg-surface/80"
                      >
                        <ChevronLeft className="size-4 text-foreground-subtle" />
                        <span>Providers</span>
                      </button>
                      <div className="my-1 h-px bg-border/60" />
                      <div className="max-h-60 space-y-0.5 overflow-y-auto">
                        {providers.map((prov) => {
                          const isCurrent = prov.providerId === activeProvider?.providerId;
                          return (
                            <button
                              key={prov.providerId}
                              type="button"
                              data-testid={`bots-composer-provider-opt-${prov.providerId}`}
                              onClick={() => {
                                setBrowsingProviderId(prov.providerId);
                                setProviderPageOpen(false);
                              }}
                              className={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-2.5 text-left transition-colors ${
                                isCurrent ? "bg-surface font-semibold" : "hover:bg-surface/70"
                              }`}
                            >
                              <div className="flex min-w-0 items-center gap-2.5">
                                <BotProviderIcon logoKey={prov.logoKey} className="size-[18px]" />
                                <span className="truncate text-[14.5px] text-foreground">
                                  {prov.providerName}
                                </span>
                                <span className="shrink-0 rounded-full bg-surface px-1.5 py-0.5 text-[10px] font-medium text-foreground-subtle ring-1 ring-border/60">
                                  {prov.apiBadge || "API"}
                                </span>
                              </div>
                              {isCurrent ? (
                                <Check className="size-4 shrink-0 text-foreground" />
                              ) : null}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : (
                    <>
                      {/* Top Provider Row (exact Code-tab parity: [Icon] Anthropic [API] >) */}
                      {activeProvider ? (
                        <button
                          type="button"
                          disabled={providers.length <= 1}
                          onClick={() => {
                            if (providers.length > 1) setProviderPageOpen(true);
                          }}
                          data-testid="bots-composer-provider-header"
                          className={`flex w-full items-center justify-between gap-2 px-4 py-3 text-left transition-colors ${
                            providers.length > 1 ? "hover:bg-surface/65 active:bg-surface" : ""
                          }`}
                        >
                          <div className="flex min-w-0 items-center gap-2.5">
                            <BotProviderIcon
                              logoKey={activeProvider.logoKey}
                              className="size-[19px]"
                            />
                            <span className="truncate text-[15.5px] font-medium text-foreground">
                              {activeProvider.providerName}
                            </span>
                            <span className="shrink-0 rounded-full bg-surface px-2 py-0.5 text-[11px] font-medium text-foreground-subtle">
                              {activeProvider.apiBadge || "API"}
                            </span>
                          </div>
                          {providers.length > 1 ? (
                            <ChevronRight className="size-4 shrink-0 text-foreground-subtle" />
                          ) : null}
                        </button>
                      ) : null}

                      <div className="h-px bg-border/60" />

                      {/* Models Heading + Search */}
                      <div className="flex items-center gap-2 px-4 py-2">
                        <span className="shrink-0 text-[13.5px] text-foreground-subtle">
                          Models
                        </span>
                        <div className="relative flex min-w-0 flex-1 items-center">
                          <Search className="pointer-events-none absolute left-1.5 size-3.5 text-foreground-subtle/75" />
                          <input
                            type="text"
                            value={query}
                            onChange={(e) => setQuery(e.target.value)}
                            placeholder="Search models..."
                            data-testid="bots-composer-model-search"
                            className="w-full bg-transparent py-1 pl-6 pr-6 text-[13.5px] text-foreground placeholder:text-foreground-subtle/65 outline-none"
                          />
                          {query ? (
                            <button
                              type="button"
                              onClick={() => setQuery("")}
                              aria-label="Clear model search"
                              className="absolute right-0.5 rounded-full p-0.5 text-foreground-subtle"
                            >
                              <X className="size-3.5" />
                            </button>
                          ) : null}
                        </div>
                      </div>

                      {/* Real System Models List (Zero hardcoded models!) */}
                      <div
                        data-testid="bots-composer-model-list"
                        className="max-h-56 overflow-y-auto px-2 pb-2 space-y-0.5"
                      >
                        {!query.trim() ? (
                          <button
                            type="button"
                            data-testid="bots-composer-model-opt-auto"
                            onClick={() => {
                              const autoOpt =
                                catalog?.models.find((m) => m.isAuto || m.id === "") ?? null;
                              handlePickModel("", autoOpt);
                            }}
                            className={`flex min-h-[44px] w-full items-center justify-between gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors ${
                              resolved.isAuto ? "bg-surface/90" : "hover:bg-surface/65"
                            }`}
                          >
                            <div className="flex min-w-0 items-center gap-2">
                              <BotProviderIcon logoKey="auto" className="size-4" />
                              <div className="min-w-0">
                                <div className="flex items-center gap-1.5">
                                  <span className="truncate text-[14.5px] font-medium text-foreground">
                                    Auto
                                  </span>
                                  <span className="shrink-0 rounded-full border border-border/75 bg-background px-1.5 py-0.5 text-[10px] font-medium text-foreground-subtle">
                                    Smart
                                  </span>
                                </div>
                                <div className="truncate text-[11.5px] text-foreground-subtle">
                                  Best available model by complexity
                                </div>
                              </div>
                            </div>
                            {resolved.isAuto ? (
                              <Check className="size-4 shrink-0 text-foreground-subtle" />
                            ) : null}
                          </button>
                        ) : null}

                        {filteredModels.length === 0 ? (
                          <div className="px-3 py-5 text-center text-[13px] text-foreground-subtle">
                            No configured models found. Configure a provider in Settings → Providers.
                          </div>
                        ) : (
                          filteredModels.map((m) => {
                            const active = isModelSelected(m);
                            return (
                              <button
                                key={`${m.providerId || ""}:${m.id}`}
                                type="button"
                                data-testid={`bots-composer-model-opt-${m.id}`}
                                onClick={() => handlePickModel(computeNextModelValue(m), m)}
                                className={`flex min-h-[42px] w-full items-center justify-between gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors ${
                                  active ? "bg-surface/90" : "hover:bg-surface/65"
                                }`}
                              >
                                <div className="flex min-w-0 items-center gap-2">
                                  <BotProviderIcon logoKey={m.logoKey} className="size-4" />
                                  <span className="truncate text-[14.5px] font-medium text-foreground">
                                    {m.displayName || m.id}
                                  </span>
                                  {m.supportsVision ? (
                                    <span className="shrink-0 rounded-full border border-border/75 bg-background px-2 py-0.5 text-[10.5px] font-medium text-foreground-subtle">
                                      Vision
                                    </span>
                                  ) : null}
                                </div>
                                {active ? (
                                  <Check className="size-4 shrink-0 text-foreground-subtle" />
                                ) : null}
                              </button>
                            );
                          })
                        )}
                      </div>

                      {/* Dynamic Electron-Particle Effort Slider (only if model supports effort!) */}
                      {resolved.effortLevels.length > 0 ? (
                        <>
                          <div className="h-px bg-border/60" />
                          <div className="px-4 pt-2.5 pb-3">
                            <BotEffortSlider
                              effortLevels={resolved.effortLevels}
                              value={effortLevel}
                              modelName={resolved.displayModelName}
                              onChange={onSelectEffort}
                              testId="bots-composer-effort-slider"
                            />
                          </div>
                        </>
                      ) : null}
                    </>
                  )}
                </motion.div>
              </motion.div>
            ) : null}
          </AnimatePresence>,
          document.body,
        )
      : null;

  return (
    <>
      <button
        type="button"
        disabled={disabled}
        onClick={() => setOpen((v) => !v)}
        data-testid="bots-composer-model-trigger"
        aria-label={`Model ${resolved.displayModelName}${effortShortLabel ? `, Effort ${effortShortLabel}` : ""}`}
        className="inline-flex h-8 max-w-[235px] items-center gap-1.5 rounded-full border border-border/65 bg-surface/75 px-2.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-surface active:scale-[0.98] disabled:opacity-45"
      >
        <BotProviderIcon logoKey={resolved.logoKey} className="size-3.5" />
        <span className="truncate">{resolved.displayModelName}</span>
        {effortShortLabel ? (
          <>
            <span className="text-foreground-subtle/40">·</span>
            <span
              data-testid="bots-composer-effort-badge"
              className="shrink-0 text-[11.5px] text-foreground-subtle"
            >
              {effortShortLabel}
            </span>
            {effortVisual.showFillAndParticles ? (
              <span
                aria-hidden="true"
                className="h-3 w-1 shrink-0 rounded-full"
                style={{ background: effortVisual.meterBackground }}
              />
            ) : null}
          </>
        ) : null}
        <ChevronDown
          className={`size-3 shrink-0 text-foreground-subtle transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>
      {popoverPortal}
    </>
  );
}

/**
 * Builds `BotSelectOption[]` for `BotCustomSelect` from ONLY the real system-configured models,
 * attaching each provider's authentic `<ProviderLogo />` icon + Vision badge.
 */
export function buildRealBotModelSelectOptions(
  catalog: AvailableModelsCatalogResponse | null,
): BotSelectOption[] {
  const rawModels = catalog?.models ?? [];
  const realModels = rawModels.filter((m) => !m.isAuto && Boolean(m.id));
  const multiProvider =
    new Set(realModels.map((m) => m.providerId || m.provider)).size > 1;
  const defaultTarget =
    catalog?.defaultTarget ??
    realModels.find((m) => m.isDefaultModel) ??
    realModels.find((m) => m.configured) ??
    realModels[0] ??
    null;

  const opts: BotSelectOption[] = [
    {
      value: "",
      label: "Auto",
      description:
        realModels.length > 0
          ? `Picks best of ${realModels.length} available models by complexity`
          : "Picks best available model by complexity",
      badge: "Smart",
      leading: <BotProviderIcon logoKey="auto" className="size-[18px]" />,
    },
  ];

  for (const m of realModels) {
    const val = multiProvider && m.modelKey ? m.modelKey : m.id;
    opts.push({
      value: val,
      label: m.displayName || m.id,
      description: m.provider,
      badge: m.supportsVision ? "Vision" : m.configured ? undefined : "No key",
      leading: <BotProviderIcon logoKey={m.logoKey} className="size-[18px]" />,
    });
  }
  return opts;
}

/**
 * Reusable Model + Dynamic Effort form card section (for Instructions & Model, New Bot, etc.).
 */
export function BotModelAndEffortFields({
  catalog,
  modelValue,
  effortValue,
  onModelChange,
  onEffortChange,
  modelTestId = "bots-model-select",
  effortTestId = "bots-form-effort-slider",
  variant = "card",
}: {
  catalog: AvailableModelsCatalogResponse | null;
  modelValue: string;
  effortValue: string;
  onModelChange: (nextModel: string) => void;
  onEffortChange: (nextEffort: string) => void;
  modelTestId?: string;
  effortTestId?: string;
  variant?: "card" | "inline";
}) {
  const options = useMemo(() => buildRealBotModelSelectOptions(catalog), [catalog]);
  const resolved = useMemo(
    () => resolveBotModelSelection(catalog, modelValue),
    [catalog, modelValue],
  );

  const handleModelChange = (nextVal: string) => {
    onModelChange(nextVal);
    if (effortValue && effortValue !== "auto") {
      const nextResolved = resolveBotModelSelection(catalog, nextVal);
      const stillSupported = nextResolved.effortLevels.some(
        (lvl) => lvl.toLowerCase() === effortValue.toLowerCase(),
      );
      if (!stillSupported) {
        onEffortChange("");
      }
    }
  };

  if (variant === "inline") {
    return (
      <div className="space-y-3">
        <div className="flex items-center justify-between gap-3 rounded-[18px] border border-border/75 bg-card px-4 py-2.5">
          <span className="text-[14.5px] font-medium text-foreground">Model</span>
          <BotCustomSelect
            ariaLabel="Bot AI model"
            title="Choose Model"
            testId={modelTestId}
            variant="pill"
            value={modelValue}
            onChange={handleModelChange}
            options={options}
            className="max-w-[230px]"
          />
        </div>
        {resolved.effortLevels.length > 0 ? (
          <div className="rounded-[18px] border border-border/75 bg-card px-4 py-3">
            <BotEffortSlider
              effortLevels={resolved.effortLevels}
              value={effortValue}
              modelName={resolved.displayModelName}
              onChange={onEffortChange}
              testId={effortTestId}
            />
          </div>
        ) : null}
      </div>
    );
  }

  return (
    <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
      <div className="flex items-center justify-between gap-3 px-4 py-3">
        <span className="text-[15.5px] font-medium text-foreground">AI Model</span>
        <BotCustomSelect
          ariaLabel="Bot AI model"
          title="Choose Model"
          testId={modelTestId}
          variant="pill"
          value={modelValue}
          onChange={handleModelChange}
          options={options}
          className="max-w-[230px]"
        />
      </div>
      {resolved.effortLevels.length > 0 ? (
        <div className="px-4 py-3.5">
          <BotEffortSlider
            effortLevels={resolved.effortLevels}
            value={effortValue}
            modelName={resolved.displayModelName}
            onChange={onEffortChange}
            testId={effortTestId}
          />
        </div>
      ) : null}
    </div>
  );
}
