/**
 * Custom Animated Mobile-First Select Picker (`BotCustomSelect`)
 * Replaces every ugly native Android `<select>` radio AlertDialog across the Bots ecosystem
 * with a sleek, portal-mounted elevated rounded sheet/popover featuring:
 * - Framer Motion spring entrance/exit
 * - Automatic instant search bar for long lists (e.g., 21 Languages, Models, Voices)
 * - Optional per-item descriptions & badges
 * - Crisp animated checkmarks, full Light/Dark theme harmony & >=44px touch targets
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { motion, AnimatePresence } from "motion/react";
import { Check, ChevronDown, Search, X } from "lucide-react";
import { botSprings } from "./motionTokens.js";

export interface BotSelectOption {
  value: string;
  label: string;
  description?: string;
  badge?: string;
  leading?: ReactNode;
}

export interface BotCustomSelectProps {
  value: string;
  onChange: (value: string) => void;
  options: BotSelectOption[];
  placeholder?: string;
  title?: string;
  searchable?: boolean;
  ariaLabel?: string;
  testId?: string;
  className?: string;
  variant?: "field" | "compact" | "pill";
  activeAccent?: boolean;
  disabled?: boolean;
}

export function BotCustomSelect({
  value,
  onChange,
  options,
  placeholder = "Select...",
  title,
  searchable,
  ariaLabel,
  testId,
  className = "",
  variant = "field",
  activeAccent = false,
  disabled = false,
}: BotCustomSelectProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const activeItemRef = useRef<HTMLButtonElement | null>(null);

  const selectedOption = useMemo(
    () =>
      options.find((o) => o.value === value) ??
      options.find((o) => o.value.toLowerCase() === value.toLowerCase()) ??
      null,
    [options, value],
  );

  const showSearch = searchable ?? options.length >= 10;

  const filteredOptions = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter(
      (o) =>
        o.label.toLowerCase().includes(q) ||
        o.value.toLowerCase().includes(q) ||
        (o.description ?? "").toLowerCase().includes(q),
    );
  }, [options, query]);

  useEffect(() => {
    if (!open) {
      setQuery("");
      return;
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    const scrollTimer = window.setTimeout(() => {
      activeItemRef.current?.scrollIntoView({ block: "nearest" });
    }, 60);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.clearTimeout(scrollTimer);
    };
  }, [open]);

  const baseTriggerClass =
    variant === "pill"
      ? `inline-flex items-center justify-between gap-1.5 rounded-full py-1.5 pr-2.5 pl-3 text-[11.5px] font-semibold transition-colors ${
          activeAccent
            ? "bg-[#2563EB] text-white shadow-xs"
            : "border border-border/75 bg-card text-foreground hover:bg-surface/80"
        }`
      : variant === "compact"
        ? "inline-flex items-center justify-between gap-1.5 rounded-xl border border-border/75 bg-background px-2.5 py-1.5 text-xs font-medium text-foreground transition-colors hover:bg-surface/70"
        : "flex w-full items-center justify-between gap-2 rounded-xl border border-border/80 bg-background px-3 py-2 text-xs font-medium text-foreground transition-colors hover:bg-surface/60";

  const portalContent =
    typeof document !== "undefined"
      ? createPortal(
          <AnimatePresence>
            {open ? (
              <motion.div
                key="bot-custom-select-backdrop"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                transition={{ duration: 0.16 }}
                onClick={() => setOpen(false)}
                data-testid={testId ? `${testId}-sheet` : "bot-custom-select-sheet"}
                className="fixed inset-0 z-[240] flex items-end sm:items-center justify-center bg-black/45 p-3 backdrop-blur-[2px]"
              >
                <motion.div
                  initial={{ opacity: 0, y: 28, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 20, scale: 0.96 }}
                  transition={botSprings.snappy}
                  onClick={(e) => e.stopPropagation()}
                  className="flex max-h-[72vh] w-full max-w-sm flex-col overflow-hidden rounded-[26px] border border-border/85 bg-card text-foreground shadow-2xl"
                >
                  {/* Grabber + Title Header */}
                  <div className="flex flex-col items-center pt-2.5 pb-1 px-4">
                    <span className="mb-2 h-1 w-9 rounded-full bg-foreground-subtle/25" />
                    <div className="flex w-full items-center justify-between gap-2 pb-1.5">
                      <h3 className="truncate text-[15px] font-semibold text-foreground">
                        {title || ariaLabel || "Choose option"}
                      </h3>
                      <button
                        type="button"
                        onClick={() => setOpen(false)}
                        aria-label="Close picker"
                        className="flex size-8 items-center justify-center rounded-full bg-surface text-foreground-subtle hover:text-foreground"
                      >
                        <X className="size-4" />
                      </button>
                    </div>
                  </div>

                  {/* Optional Instant Search */}
                  {showSearch ? (
                    <div className="px-3.5 pb-2">
                      <div className="flex items-center gap-2 rounded-2xl border border-border/75 bg-background px-3 py-2">
                        <Search className="size-3.5 shrink-0 text-foreground-subtle" />
                        <input
                          type="text"
                          value={query}
                          onChange={(e) => setQuery(e.target.value)}
                          placeholder="Search..."
                          data-testid={testId ? `${testId}-search` : undefined}
                          className="min-w-0 flex-1 bg-transparent text-[13.5px] text-foreground placeholder:text-foreground-subtle/70 outline-none"
                        />
                        {query ? (
                          <button
                            type="button"
                            onClick={() => setQuery("")}
                            aria-label="Clear search"
                            className="rounded-full p-0.5 text-foreground-subtle"
                          >
                            <X className="size-3.5" />
                          </button>
                        ) : null}
                      </div>
                    </div>
                  ) : null}

                  {/* Scrollable Options List */}
                  <div className="flex-1 overflow-y-auto px-2 pb-3 space-y-0.5">
                    {filteredOptions.length === 0 ? (
                      <div className="py-8 text-center text-xs text-foreground-subtle">
                        No matching options
                      </div>
                    ) : (
                      filteredOptions.map((opt) => {
                        const isSelected =
                          opt.value === value ||
                          opt.value.toLowerCase() === value.toLowerCase();
                        return (
                          <button
                            key={opt.value || "__empty"}
                            ref={isSelected ? activeItemRef : undefined}
                            type="button"
                            data-testid={
                              testId ? `${testId}-opt-${opt.value || "empty"}` : undefined
                            }
                            onClick={() => {
                              onChange(opt.value);
                              setOpen(false);
                            }}
                            className={`flex min-h-[44px] w-full items-center justify-between gap-3 rounded-2xl px-3.5 py-2.5 text-left transition-colors ${
                              isSelected
                                ? "bg-surface text-foreground font-semibold"
                                : "text-foreground/90 hover:bg-surface/65 active:bg-surface"
                            }`}
                          >
                            <div className="flex min-w-0 flex-1 items-center gap-2.5">
                              {opt.leading ? (
                                <span className="flex shrink-0 items-center justify-center">
                                  {opt.leading}
                                </span>
                              ) : null}
                              <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-2">
                                  <span className="truncate text-[14.5px]">{opt.label}</span>
                                  {opt.badge ? (
                                    <span className="shrink-0 rounded-full bg-surface px-2 py-0.5 text-[10.5px] font-medium text-foreground-subtle ring-1 ring-border/60">
                                      {opt.badge}
                                    </span>
                                  ) : null}
                                </div>
                                {opt.description ? (
                                  <div className="mt-0.5 truncate text-[11.5px] font-normal text-foreground-subtle">
                                    {opt.description}
                                  </div>
                                ) : null}
                              </div>
                            </div>
                            <span
                              className={`flex size-5 shrink-0 items-center justify-center transition-transform ${
                                isSelected
                                  ? "text-foreground scale-100"
                                  : "scale-75 opacity-0"
                              }`}
                            >
                              <Check className="size-4 stroke-[2.2]" />
                            </span>
                          </button>
                        );
                      })
                    )}
                  </div>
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
        aria-label={ariaLabel || title || placeholder}
        aria-haspopup="listbox"
        aria-expanded={open}
        data-testid={testId}
        onClick={() => setOpen(true)}
        className={`${baseTriggerClass} disabled:opacity-50 ${className}`}
      >
        <span className="flex min-w-0 items-center gap-1.5">
          {selectedOption?.leading ? (
            <span className="flex shrink-0 items-center justify-center">
              {selectedOption.leading}
            </span>
          ) : null}
          <span className="truncate">{selectedOption ? selectedOption.label : placeholder}</span>
        </span>
        <ChevronDown
          className={`size-3.5 shrink-0 transition-transform duration-150 ${
            open ? "rotate-180" : ""
          } ${variant === "pill" && activeAccent ? "text-white/90" : "text-foreground-subtle"}`}
        />
      </button>
      {portalContent}
    </>
  );
}
