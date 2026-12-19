/**
 * Clean Apple / GrokBot Settings UI Primitives + Appearance Preferences Store
 *
 * - `BotBlueSwitch`: crisp vivid blue (#2563EB) rounded toggle (NEVER harsh black!)
 * - `BotInlineDropdown`: clean pill trigger ("Bot color v") + anchored floating popover card
 *   with soft neutral active row highlight & crisp checkmark
 * - `BotSettingsCard` / `BotSettingsSection`: calm grouped card containers
 * - `useBotAppearancePrefs`: persistent Accent (`blue` default | `bot_color`) & input preferences
 */
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import { Check, ChevronDown } from "lucide-react";
import { botSprings } from "./motionTokens.js";

export type BotAccentMode = "blue" | "bot_color";

export interface BotAppearancePrefs {
  accentMode: BotAccentMode;
  spellCheck: boolean;
}

const APPEARANCE_STORAGE_KEY = "androidcode_bot_appearance_v1";

const DEFAULT_APPEARANCE_PREFS: BotAppearancePrefs = {
  accentMode: "blue",
  spellCheck: true,
};

let cachedAppearancePrefs: BotAppearancePrefs | null = null;
const appearanceListeners = new Set<() => void>();

export function loadBotAppearancePrefs(): BotAppearancePrefs {
  if (cachedAppearancePrefs) return cachedAppearancePrefs;
  if (typeof window === "undefined") {
    cachedAppearancePrefs = { ...DEFAULT_APPEARANCE_PREFS };
    return cachedAppearancePrefs;
  }
  try {
    const raw = window.localStorage.getItem(APPEARANCE_STORAGE_KEY);
    if (!raw) {
      cachedAppearancePrefs = { ...DEFAULT_APPEARANCE_PREFS };
      return cachedAppearancePrefs;
    }
    const parsed = JSON.parse(raw) as Partial<BotAppearancePrefs>;
    cachedAppearancePrefs = {
      accentMode:
        parsed.accentMode === "bot_color" || parsed.accentMode === "blue"
          ? parsed.accentMode
          : DEFAULT_APPEARANCE_PREFS.accentMode,
      spellCheck:
        typeof parsed.spellCheck === "boolean"
          ? parsed.spellCheck
          : DEFAULT_APPEARANCE_PREFS.spellCheck,
    };
    return cachedAppearancePrefs;
  } catch {
    cachedAppearancePrefs = { ...DEFAULT_APPEARANCE_PREFS };
    return cachedAppearancePrefs;
  }
}

export function saveBotAppearancePrefs(
  patch: Partial<BotAppearancePrefs>,
): BotAppearancePrefs {
  const cur = loadBotAppearancePrefs();
  const next: BotAppearancePrefs = {
    accentMode:
      patch.accentMode === "bot_color" || patch.accentMode === "blue"
        ? patch.accentMode
        : cur.accentMode,
    spellCheck:
      typeof patch.spellCheck === "boolean" ? patch.spellCheck : cur.spellCheck,
  };
  cachedAppearancePrefs = next;
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(APPEARANCE_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore storage quota errors
    }
  }
  for (const fn of appearanceListeners) fn();
  return next;
}

export function useBotAppearancePrefs(): BotAppearancePrefs {
  return useSyncExternalStore(
    (cb) => {
      appearanceListeners.add(cb);
      return () => appearanceListeners.delete(cb);
    },
    loadBotAppearancePrefs,
    () => DEFAULT_APPEARANCE_PREFS,
  );
}

/** Avoids near-black / dull charcoal toggle tracks when `bot_color` is active on dark bots. */
export function resolveSafeBlueOrBotAccent(
  accentMode: BotAccentMode,
  botColor?: string | null,
): string {
  if (accentMode !== "bot_color" || !botColor) return "#2563EB";
  const clean = botColor.trim().replace("#", "");
  if (clean.length !== 6) return "#2563EB";
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return "#2563EB";
  const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  const maxC = Math.max(r, g, b);
  const minC = Math.min(r, g, b);
  const sat = maxC === 0 ? 0 : (maxC - minC) / maxC;
  // Never turn switches/CTAs harsh pitch-black or washed-out gray
  if (lum < 0.18 || (sat < 0.12 && lum < 0.45)) return "#2563EB";
  return `#${clean}`;
}

export interface BotBlueSwitchProps {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  ariaLabel: string;
  testId?: string;
  accentColor?: string;
  disabled?: boolean;
}

export function BotBlueSwitch({
  checked,
  onCheckedChange,
  ariaLabel,
  testId,
  accentColor,
  disabled = false,
}: BotBlueSwitchProps) {
  const activeBg = accentColor || "#2563EB";
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      data-testid={testId}
      data-state={checked ? "checked" : "unchecked"}
      disabled={disabled}
      onClick={() => onCheckedChange(!checked)}
      style={checked ? { backgroundColor: activeBg } : undefined}
      className={`relative inline-flex h-[24px] w-[42px] shrink-0 cursor-pointer items-center rounded-full transition-colors duration-200 before:absolute before:-inset-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2563EB]/35 disabled:cursor-not-allowed disabled:opacity-45 ${
        checked ? "" : "bg-black/[0.12] dark:bg-white/[0.18]"
      }`}
    >
      <span
        className={`pointer-events-none inline-block size-[18px] rounded-full bg-white shadow-[0_1px_2.5px_rgba(0,0,0,0.22)] transition-transform duration-200 ${
          checked ? "translate-x-[21px]" : "translate-x-[3px]"
        }`}
      />
    </button>
  );
}

export interface BotDropdownOption {
  value: string;
  label: string;
  description?: string;
  leading?: ReactNode;
}

export interface BotInlineDropdownProps {
  value: string;
  options: BotDropdownOption[];
  onChange: (value: string) => void;
  ariaLabel: string;
  testId?: string;
  disabled?: boolean;
  minMenuWidth?: number;
}

/**
 * Clean floating pill dropdown matching GrokBot / Apple Settings:
 * - Compact bordered pill trigger (`Follow system v`, `Bot color v`)
 * - Anchored rounded popover card right under/over the trigger with soft gray selected pill & check
 */
export function BotInlineDropdown({
  value,
  options,
  onChange,
  ariaLabel,
  testId,
  disabled = false,
  minMenuWidth = 188,
}: BotInlineDropdownProps) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const [pos, setPos] = useState<{
    top: number;
    right: number;
    openAbove: boolean;
    maxHeight: number;
  } | null>(null);

  const selected =
    options.find((o) => o.value === value) ??
    options.find((o) => o.value.toLowerCase() === value.toLowerCase()) ??
    options[0];

  const recomputePosition = () => {
    const el = triggerRef.current;
    if (!el || typeof window === "undefined") return;
    const rect = el.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom - 16;
    const spaceAbove = rect.top - 16;
    const estHeight = Math.min(options.length * 42 + 16, 280);
    const openAbove = spaceBelow < estHeight && spaceAbove > spaceBelow;
    setPos({
      top: openAbove ? rect.top - 6 : rect.bottom + 6,
      right: Math.max(12, window.innerWidth - rect.right),
      openAbove,
      maxHeight: Math.max(140, Math.min(280, openAbove ? spaceAbove - 8 : spaceBelow - 8)),
    });
  };

  useLayoutEffect(() => {
    if (!open) return;
    recomputePosition();
    const onResizeOrScroll = () => recomputePosition();
    window.addEventListener("resize", onResizeOrScroll);
    window.addEventListener("scroll", onResizeOrScroll, true);
    return () => {
      window.removeEventListener("resize", onResizeOrScroll);
      window.removeEventListener("scroll", onResizeOrScroll, true);
    };
  }, [open, options.length]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        data-testid={testId}
        onClick={() => setOpen((v) => !v)}
        className="inline-flex h-9 max-w-[205px] shrink-0 items-center justify-between gap-2 rounded-[10px] border border-black/[0.1] bg-background px-3 text-[13.5px] font-normal text-foreground transition-[background-color,border-color,transform] duration-150 hover:bg-surface/75 active:scale-[0.98] disabled:opacity-45 dark:border-white/[0.12]"
      >
        <span className="truncate">{selected?.label ?? value}</span>
        <ChevronDown
          className={`size-3.5 shrink-0 text-foreground-subtle transition-transform duration-150 ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {typeof document !== "undefined"
        ? createPortal(
            <AnimatePresence>
              {open && pos ? (
                <>
                  <div
                    className="fixed inset-0 z-[238]"
                    onClick={() => setOpen(false)}
                  />
                  <motion.div
                    key="bot-inline-dropdown-menu"
                    role="listbox"
                    aria-label={ariaLabel}
                    data-testid={testId ? `${testId}-menu` : undefined}
                    initial={{ opacity: 0, y: pos.openAbove ? 6 : -6, scale: 0.97 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: pos.openAbove ? 4 : -4, scale: 0.97 }}
                    transition={botSprings.snappy}
                    style={{
                      position: "fixed",
                      right: pos.right,
                      top: pos.openAbove ? undefined : pos.top,
                      bottom: pos.openAbove ? window.innerHeight - pos.top : undefined,
                      minWidth: minMenuWidth,
                      maxWidth: "min(290px, calc(100vw - 24px))",
                      maxHeight: pos.maxHeight,
                    }}
                    className="z-[240] overflow-y-auto rounded-[12px] border border-border/80 bg-card/98 p-1 shadow-[0_12px_32px_-8px_rgba(0,0,0,0.16)] backdrop-blur-xl space-y-0.5"
                  >
                    {options.map((opt) => {
                      const active =
                        opt.value === value ||
                        opt.value.toLowerCase() === value.toLowerCase();
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          role="option"
                          aria-selected={active}
                          data-testid={testId ? `${testId}-opt-${opt.value}` : undefined}
                          onClick={() => {
                            onChange(opt.value);
                            setOpen(false);
                          }}
                          className={`flex w-full items-center justify-between gap-3 rounded-[8px] px-2.5 py-2 text-left transition-colors ${
                            active
                              ? "bg-surface text-foreground font-medium"
                              : "text-foreground/90 hover:bg-surface/65 active:bg-surface"
                          }`}
                        >
                          <div className="flex min-w-0 flex-1 items-center gap-2">
                            {opt.leading ? (
                              <span className="shrink-0">{opt.leading}</span>
                            ) : null}
                            <div className="min-w-0 flex-1">
                              <div className="truncate text-[14px] leading-snug">
                                {opt.label}
                              </div>
                              {opt.description ? (
                                <div className="truncate text-[11px] font-normal text-foreground-subtle">
                                  {opt.description}
                                </div>
                              ) : null}
                            </div>
                          </div>
                          {active ? (
                            <Check className="size-4 shrink-0 text-foreground stroke-[2]" />
                          ) : null}
                        </button>
                      );
                    })}
                  </motion.div>
                </>
              ) : null}
            </AnimatePresence>,
            document.body,
          )
        : null}
    </>
  );
}

export function BotSettingsSection({
  title,
  action,
  testId,
  children,
}: {
  title: string;
  action?: ReactNode;
  testId?: string;
  children: ReactNode;
}) {
  return (
    <section className="space-y-2" data-testid={testId}>
      <div className="flex items-center justify-between px-0.5">
        <span className="text-[13px] font-medium text-foreground-subtle">{title}</span>
        {action}
      </div>
      <div className="overflow-hidden rounded-[14px] border border-black/[0.08] bg-card/70 divide-y divide-black/[0.06] dark:border-white/[0.1] dark:bg-white/[0.025] dark:divide-white/[0.07]">
        {children}
      </div>
    </section>
  );
}
