/**
 * Settings -> Bot Personalization Tab
 *
 * Calm Apple / GrokBot design language (zero Cloud computer bloat — AndroidCode runs natively on-device):
 * - Time zone: searchable IANA dropdown with `Auto-detect (<local>)` pinned at top + live GMT offsets,
 *   persisted both locally and in Rust daemon (`bots.setTimezone`) so Bots & cron jobs respect it.
 * - Import memory from another AI assistant: 2-step modal (1. Copy structured export prompt,
 *   2. Paste output -> Add to memory via real Rust `bots.importExternalMemory`).
 * - Compact Shared Memory list so users can review or delete imported memories anytime.
 */
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  Check,
  CheckCircle2,
  ChevronDown,
  Copy,
  Globe,
  Search,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import { copyTextReliably } from "./BotMessageContextMenu.js";
import { BotSettingsSection } from "./BotSettingsPrimitives.js";
import { botsApi, type UserSharedMemory } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

const TZ_LOCAL_STORAGE_KEY = "androidcode_bot_timezone_v1";

const MEMORY_EXPORT_PROMPT = `Export all of my stored memories and any context you've learned about me from past conversations. Preserve my words verbatim where possible, especially for instructions and preferences.

## Categories (output in this order):
1. Instructions & communication style (how I like you to respond, tone, language, formatting)
2. Identity & background (role, projects, tools, tech stack, timezone, location)
3. Preferences & habits (working style, favorite apps, workflows, food/travel/lifestyle)
4. Active projects & goals (what I'm building or working toward)
5. Key facts & relationships (teams, recurring contacts, context to remember)

Output as clean bullet points under each heading. Do NOT include any passwords, API keys, or payment card numbers.`;

interface TimezoneCatalogEntry {
  iana: string;
  offsetLabel: string;
  offsetMinutes: number;
  title: string;
  city: string;
  searchText: string;
}

const FALLBACK_IANA_ZONES: string[] = [
  "Pacific/Midway",
  "Pacific/Niue",
  "Pacific/Pago_Pago",
  "America/Adak",
  "Pacific/Honolulu",
  "Pacific/Rarotonga",
  "Pacific/Tahiti",
  "Pacific/Marquesas",
  "America/Anchorage",
  "Pacific/Gambier",
  "America/Juneau",
  "America/Metlakatla",
  "America/Nome",
  "America/Los_Angeles",
  "America/Vancouver",
  "America/Denver",
  "America/Phoenix",
  "America/Chicago",
  "America/Mexico_City",
  "America/New_York",
  "America/Toronto",
  "America/Bogota",
  "America/Caracas",
  "America/Halifax",
  "America/Santiago",
  "America/Sao_Paulo",
  "America/Argentina/Buenos_Aires",
  "Atlantic/Azores",
  "UTC",
  "Europe/London",
  "Europe/Dublin",
  "Europe/Lisbon",
  "Africa/Casablanca",
  "Europe/Paris",
  "Europe/Berlin",
  "Europe/Amsterdam",
  "Europe/Madrid",
  "Europe/Rome",
  "Europe/Zurich",
  "Europe/Stockholm",
  "Europe/Warsaw",
  "Africa/Lagos",
  "Europe/Athens",
  "Europe/Bucharest",
  "Europe/Helsinki",
  "Europe/Kyiv",
  "Africa/Cairo",
  "Africa/Johannesburg",
  "Asia/Jerusalem",
  "Europe/Istanbul",
  "Europe/Moscow",
  "Asia/Riyadh",
  "Africa/Nairobi",
  "Asia/Tehran",
  "Asia/Dubai",
  "Asia/Baku",
  "Asia/Kabul",
  "Asia/Karachi",
  "Asia/Tashkent",
  "Asia/Kolkata",
  "Asia/Colombo",
  "Asia/Kathmandu",
  "Asia/Dhaka",
  "Asia/Almaty",
  "Asia/Yangon",
  "Asia/Bangkok",
  "Asia/Ho_Chi_Minh",
  "Asia/Jakarta",
  "Asia/Phnom_Penh",
  "Asia/Vientiane",
  "Asia/Singapore",
  "Asia/Kuala_Lumpur",
  "Asia/Hong_Kong",
  "Asia/Shanghai",
  "Asia/Taipei",
  "Asia/Manila",
  "Australia/Perth",
  "Asia/Seoul",
  "Asia/Tokyo",
  "Australia/Adelaide",
  "Australia/Darwin",
  "Australia/Sydney",
  "Australia/Melbourne",
  "Australia/Brisbane",
  "Pacific/Guam",
  "Pacific/Noumea",
  "Pacific/Auckland",
  "Pacific/Fiji",
  "Pacific/Tongatapu",
  "Pacific/Kiritimati",
];

function detectLocalIanaTimezone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  } catch {
    return "UTC";
  }
}

function getTimezoneOffsetInfo(iana: string, refDate: Date): {
  offsetLabel: string;
  offsetMinutes: number;
  longName: string;
} {
  let offsetLabel = "GMT+00:00";
  let offsetMinutes = 0;
  let longName = "";
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: iana,
      timeZoneName: "longOffset",
    }).formatToParts(refDate);
    const raw = parts.find((p) => p.type === "timeZoneName")?.value ?? "GMT";
    if (raw === "GMT" || raw === "UTC") {
      offsetLabel = "GMT+00:00";
      offsetMinutes = 0;
    } else {
      const m = raw.match(/GMT([+-])(\d{2}):(\d{2})/);
      if (m) {
        const sign = m[1] === "-" ? -1 : 1;
        const hrs = Number.parseInt(m[2] ?? "0", 10);
        const mins = Number.parseInt(m[3] ?? "0", 10);
        offsetMinutes = sign * (hrs * 60 + mins);
        offsetLabel = `GMT${m[1]}${m[2]}:${m[3]}`;
      }
    }
  } catch {
    // keep default
  }
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: iana,
      timeZoneName: "long",
    }).formatToParts(refDate);
    longName = parts.find((p) => p.type === "timeZoneName")?.value ?? "";
  } catch {
    // ignore
  }
  return { offsetLabel, offsetMinutes, longName };
}

function formatCityFromIana(iana: string): string {
  const seg = iana.split("/").pop() ?? iana;
  return seg.replace(/_/g, " ");
}

let cachedTzCatalog: TimezoneCatalogEntry[] | null = null;

function getTimezoneCatalog(): TimezoneCatalogEntry[] {
  if (cachedTzCatalog) return cachedTzCatalog;
  const refDate = new Date();
  let zoneList: string[] = FALLBACK_IANA_ZONES;
  try {
    const intlAny = Intl as unknown as { supportedValuesOf?: (key: string) => string[] };
    if (typeof intlAny.supportedValuesOf === "function") {
      const supported = intlAny.supportedValuesOf("timeZone");
      if (Array.isArray(supported) && supported.length > 40) {
        // Ensure Ho Chi Minh & Bangkok are always present even on stripped ICU builds
        const merged = new Set<string>(supported);
        for (const z of FALLBACK_IANA_ZONES) merged.add(z);
        zoneList = Array.from(merged);
      }
    }
  } catch {
    zoneList = FALLBACK_IANA_ZONES;
  }

  const out: TimezoneCatalogEntry[] = [];
  for (const iana of zoneList) {
    try {
      const { offsetLabel, offsetMinutes, longName } = getTimezoneOffsetInfo(iana, refDate);
      const city = formatCityFromIana(iana);
      const title = longName && !longName.startsWith("GMT") ? `${longName} – ${city}` : iana;
      out.push({
        iana,
        offsetLabel,
        offsetMinutes,
        title,
        city,
        searchText: `${offsetLabel} ${iana} ${title} ${city}`.toLowerCase(),
      });
    } catch {
      // skip invalid ICU entries
    }
  }
  out.sort((a, b) => {
    if (a.offsetMinutes !== b.offsetMinutes) return a.offsetMinutes - b.offsetMinutes;
    return a.title.localeCompare(b.title);
  });
  cachedTzCatalog = out;
  return out;
}

function loadCachedTimezone(): string {
  if (typeof window === "undefined") return "auto";
  try {
    return window.localStorage.getItem(TZ_LOCAL_STORAGE_KEY)?.trim() || "auto";
  } catch {
    return "auto";
  }
}

function saveCachedTimezone(tz: string): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(TZ_LOCAL_STORAGE_KEY, tz);
  } catch {
    // ignore
  }
}

export const BotPersonalizationTab = memo(function BotPersonalizationTab() {
  const localIana = useMemo(() => detectLocalIanaTimezone(), []);
  const localOffset = useMemo(() => getTimezoneOffsetInfo(localIana, new Date()), [localIana]);
  const localCity = useMemo(() => formatCityFromIana(localIana), [localIana]);

  const [timezone, setTimezone] = useState<string>(loadCachedTimezone);
  const [tzOpen, setTzOpen] = useState(false);
  const [tzQuery, setTzQuery] = useState("");
  const tzTriggerRef = useRef<HTMLButtonElement | null>(null);
  const tzSearchRef = useRef<HTMLInputElement | null>(null);
  const [tzPos, setTzPos] = useState<{
    top: number;
    right: number;
    width: number;
    maxHeight: number;
    openAbove: boolean;
  } | null>(null);

  const [importOpen, setImportOpen] = useState(false);
  const [copiedPrompt, setCopiedPrompt] = useState(false);
  const [pasteText, setPasteText] = useState("");
  const [importing, setImporting] = useState(false);
  const [importResult, setImportResult] = useState<{
    ok: boolean;
    message: string;
  } | null>(null);

  const [memories, setMemories] = useState<UserSharedMemory[]>([]);
  const [memoriesLoaded, setMemoriesLoaded] = useState(false);
  const [memoriesExpanded, setMemoriesExpanded] = useState(false);

  useEffect(() => {
    let active = true;
    void botsApi
      .getPersonalization()
      .then((res) => {
        if (!active) return;
        if (res?.timezone) {
          setTimezone(res.timezone);
          saveCachedTimezone(res.timezone);
        }
      })
      .catch(() => {});
    void botsApi
      .listSharedMemories()
      .then((res) => {
        if (!active) return;
        setMemories(res?.memories ?? []);
        setMemoriesLoaded(true);
      })
      .catch(() => {
        if (active) setMemoriesLoaded(true);
      });
    return () => {
      active = false;
    };
  }, []);

  const recomputeTzPosition = useCallback(() => {
    const el = tzTriggerRef.current;
    if (!el || typeof window === "undefined") return;
    const rect = el.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom - 18;
    const spaceAbove = rect.top - 18;
    const desiredHeight = 360;
    const openAbove = spaceBelow < 240 && spaceAbove > spaceBelow;
    const width = Math.min(370, Math.max(296, window.innerWidth - 28));
    const right = Math.max(12, Math.min(window.innerWidth - width - 12, window.innerWidth - rect.right));
    setTzPos({
      top: openAbove ? rect.top - 6 : rect.bottom + 6,
      right,
      width,
      openAbove,
      maxHeight: Math.max(190, Math.min(desiredHeight, openAbove ? spaceAbove - 10 : spaceBelow - 10)),
    });
  }, []);

  useLayoutEffect(() => {
    if (!tzOpen) return;
    recomputeTzPosition();
    const onResize = () => recomputeTzPosition();
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onResize, true);
    const t = window.setTimeout(() => tzSearchRef.current?.focus(), 60);
    return () => {
      window.clearTimeout(t);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onResize, true);
    };
  }, [tzOpen, recomputeTzPosition]);

  useEffect(() => {
    if (!tzOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setTzOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [tzOpen]);

  const filteredZones = useMemo(() => {
    if (!tzOpen) return [];
    const catalog = getTimezoneCatalog();
    const q = tzQuery.trim().toLowerCase();
    if (!q) return catalog;
    return catalog.filter((entry) => entry.searchText.includes(q));
  }, [tzOpen, tzQuery]);

  const handleSelectTimezone = useCallback((nextTz: string) => {
    setTimezone(nextTz);
    saveCachedTimezone(nextTz);
    setTzOpen(false);
    setTzQuery("");
    void botsApi.setTimezone(nextTz).catch(() => {});
  }, []);

  const triggerLabel =
    timezone === "auto" ? `Auto-detect (${localIana})` : timezone;

  const handleCopyPrompt = async () => {
    const ok = await copyTextReliably(MEMORY_EXPORT_PROMPT);
    if (ok) {
      setCopiedPrompt(true);
      window.setTimeout(() => setCopiedPrompt(false), 2200);
    }
  };

  const handleAddMemory = async () => {
    const cleaned = pasteText.trim();
    if (!cleaned || importing) return;
    setImporting(true);
    setImportResult(null);
    try {
      const res = await botsApi.importExternalMemory({
        rawText: cleaned,
        source: "auto",
      });
      const updated = await botsApi.listSharedMemories().catch(() => null);
      if (updated?.memories) setMemories(updated.memories);
      const count = res?.importedCount ?? 0;
      const skippedDup = res?.skippedExisting ?? 0;
      const skippedSec = res?.skippedSecrets ?? 0;
      const parts: string[] = [];
      if (count > 0) parts.push(`Imported ${count} ${count === 1 ? "memory" : "memories"}`);
      else parts.push("No new memories added");
      if (skippedDup > 0) parts.push(`${skippedDup} already saved`);
      if (skippedSec > 0) parts.push(`${skippedSec} secret-like skipped`);
      setImportResult({
        ok: count > 0 || skippedDup > 0,
        message: `${parts.join(" · ")}.`,
      });
      if (count > 0) {
        setPasteText("");
        setMemoriesExpanded(true);
      }
    } catch (err) {
      setImportResult({
        ok: false,
        message: err instanceof Error ? err.message : "Failed to import memory.",
      });
    } finally {
      setImporting(false);
    }
  };

  const handleDeleteMemory = async (id: string) => {
    try {
      const res = await botsApi.deleteSharedMemory(id);
      setMemories(res?.memories ?? memories.filter((m) => m.id !== id));
    } catch {
      // ignore
    }
  };

  return (
    <div className="mx-auto max-w-xl space-y-6 md:mx-0 md:max-w-none" data-testid="bots-settings-bot-tab">
      {/* Personalization card matching GrokBot Settings -> Bot */}
      <BotSettingsSection title="Personalization" testId="bots-settings-personalization">
        {/* Time zone row */}
        <div className="flex items-center justify-between gap-3 px-4 py-3.5">
          <div className="min-w-0">
            <div className="text-[14.5px] font-medium text-foreground">Time zone</div>
            <p className="mt-0.5 text-[12px] text-foreground-subtle">
              Used for schedules, check-ins, and Bot reminders
            </p>
          </div>
          <button
            ref={tzTriggerRef}
            type="button"
            aria-haspopup="listbox"
            aria-expanded={tzOpen}
            data-testid="bots-settings-timezone-trigger"
            onClick={() => setTzOpen((v) => !v)}
            className="inline-flex max-w-[215px] shrink-0 items-center gap-1.5 rounded-xl border border-border/80 bg-card px-3 py-1.5 text-[13px] font-medium text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.03)] transition-colors hover:bg-surface active:scale-[0.98]"
          >
            <span className="truncate">{triggerLabel}</span>
            <ChevronDown
              className={`size-3.5 shrink-0 text-foreground-subtle transition-transform duration-150 ${
                tzOpen ? "rotate-180" : ""
              }`}
            />
          </button>
        </div>

        {/* Import memory from another AI assistant row */}
        <div className="flex items-center justify-between gap-3 px-4 py-3.5">
          <div className="min-w-0">
            <div className="text-[14.5px] font-medium text-foreground">
              Import memory from another AI assistant
            </div>
            <p className="mt-0.5 text-[12px] text-foreground-subtle">
              Bring preferences and context from ChatGPT, Claude, or Grok
            </p>
          </div>
          <button
            type="button"
            data-testid="bots-settings-import-memory-btn"
            onClick={() => {
              setImportResult(null);
              setImportOpen(true);
            }}
            className="shrink-0 rounded-full border border-border/80 bg-surface/90 px-4 py-1.5 text-[13px] font-medium text-foreground transition-colors hover:bg-surface active:scale-95"
          >
            Import
          </button>
        </div>
      </BotSettingsSection>

      {/* Shared Memory Summary (clean, optional expand so user sees real imported items) */}
      <BotSettingsSection
        title="Shared Memory"
        testId="bots-settings-shared-memory"
        action={
          memories.length > 0 ? (
            <button
              type="button"
              data-testid="bots-settings-toggle-memories"
              onClick={() => setMemoriesExpanded((v) => !v)}
              className="text-[12px] font-medium text-[#2563EB] hover:underline dark:text-[#60A5FA]"
            >
              {memoriesExpanded ? "Hide" : `View ${memories.length}`}
            </button>
          ) : null
        }
      >
        <div className="flex items-center justify-between gap-3 px-4 py-3.5">
          <div className="flex min-w-0 items-center gap-3">
            <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-[#2563EB]/10 text-[#2563EB] dark:bg-[#2563EB]/20 dark:text-[#60A5FA]">
              <Sparkles className="size-4" />
            </span>
            <div className="min-w-0">
              <div className="text-[14px] font-medium text-foreground">
                {memoriesLoaded
                  ? memories.length === 0
                    ? "No shared memories yet"
                    : `${memories.length} shared ${memories.length === 1 ? "memory" : "memories"} active`
                  : "Loading shared memories…"}
              </div>
              <p className="text-[12px] text-foreground-subtle">
                Shared across all Bots with Shared Memory enabled
              </p>
            </div>
          </div>
          <span
            data-testid="bots-settings-shared-memory-count"
            className="rounded-full bg-[#2563EB]/10 px-2.5 py-0.5 text-[12px] font-semibold tabular-nums text-[#2563EB] dark:bg-[#2563EB]/20 dark:text-[#60A5FA]"
          >
            {memories.length}
          </span>
        </div>

        {memoriesExpanded && memories.length > 0 ? (
          <div className="max-h-64 divide-y divide-border/45 overflow-y-auto px-4 py-1">
            {memories.map((m) => (
              <div
                key={m.id}
                data-testid={`shared-memory-row-${m.id}`}
                className="flex items-start justify-between gap-2.5 py-2.5"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span className="rounded-md bg-surface px-1.5 py-0.5 text-[10.5px] font-semibold uppercase tracking-wide text-foreground-subtle">
                      {m.category || "fact"}
                    </span>
                    {m.sourceImport ? (
                      <span className="text-[10.5px] text-foreground-subtle">
                        · {m.sourceImport}
                      </span>
                    ) : null}
                  </div>
                  <p className="mt-1 text-[13px] leading-snug text-foreground">{m.content}</p>
                </div>
                <button
                  type="button"
                  aria-label="Delete memory"
                  onClick={() => void handleDeleteMemory(m.id)}
                  className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg text-foreground-subtle hover:bg-rose-500/10 hover:text-rose-600"
                >
                  <Trash2 className="size-3.5" />
                </button>
              </div>
            ))}
          </div>
        ) : null}
      </BotSettingsSection>

      {/* Searchable Timezone Popover (Portal) */}
      {typeof document !== "undefined"
        ? createPortal(
            <AnimatePresence>
              {tzOpen && tzPos ? (
                <>
                  <div
                    className="fixed inset-0 z-[190]"
                    onClick={() => setTzOpen(false)}
                    aria-hidden="true"
                  />
                  <motion.div
                    initial={{ opacity: 0, scale: 0.96, y: tzPos.openAbove ? 6 : -6 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.96, y: tzPos.openAbove ? 4 : -4 }}
                    transition={botSprings.snappy}
                    role="listbox"
                    data-testid="bots-settings-timezone-menu"
                    style={{
                      position: "fixed",
                      top: tzPos.top,
                      right: tzPos.right,
                      width: tzPos.width,
                      maxHeight: tzPos.maxHeight,
                      transform: tzPos.openAbove ? "translateY(-100%)" : undefined,
                    }}
                    className="z-[195] flex flex-col overflow-hidden rounded-2xl border border-border/80 bg-card text-foreground shadow-[0_18px_46px_rgba(0,0,0,0.22)]"
                  >
                    {/* Search bar */}
                    <div className="flex shrink-0 items-center gap-2 border-b border-border/60 px-3 py-2.5">
                      <Search className="size-4 shrink-0 text-foreground-subtle" />
                      <input
                        ref={tzSearchRef}
                        type="text"
                        value={tzQuery}
                        onChange={(e) => setTzQuery(e.target.value)}
                        placeholder="Search timezone"
                        data-testid="bots-settings-timezone-search"
                        className="min-w-0 flex-1 bg-transparent text-[13.5px] text-foreground placeholder:text-foreground-subtle/75 focus:outline-none"
                      />
                      {tzQuery ? (
                        <button
                          type="button"
                          onClick={() => setTzQuery("")}
                          aria-label="Clear timezone search"
                          className="text-foreground-subtle hover:text-foreground"
                        >
                          <X className="size-3.5" />
                        </button>
                      ) : null}
                    </div>

                    {/* Pinned Auto-detect row */}
                    {!tzQuery.trim() ||
                    `auto-detect ${localIana} ${localCity} ${localOffset.offsetLabel}`
                      .toLowerCase()
                      .includes(tzQuery.trim().toLowerCase()) ? (
                      <div className="shrink-0 border-b border-border/50 p-1.5">
                        <button
                          type="button"
                          role="option"
                          aria-selected={timezone === "auto"}
                          data-testid="bots-settings-timezone-opt-auto"
                          onClick={() => handleSelectTimezone("auto")}
                          className={`flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13px] transition-colors ${
                            timezone === "auto"
                              ? "bg-surface font-semibold text-foreground"
                              : "text-foreground hover:bg-surface/70"
                          }`}
                        >
                          <span className="flex w-4 shrink-0 items-center justify-center">
                            {timezone === "auto" ? (
                              <Check className="size-3.5 text-[#2563EB] dark:text-[#60A5FA]" />
                            ) : null}
                          </span>
                          <span className="w-[74px] shrink-0 font-mono text-[12px] text-foreground-subtle">
                            {localOffset.offsetLabel}
                          </span>
                          <span className="truncate font-medium text-foreground">
                            Auto-detect{" "}
                            <span className="font-normal text-foreground-subtle">{localCity}</span>
                          </span>
                        </button>
                      </div>
                    ) : null}

                    {/* Scrollable IANA catalog */}
                    <div className="flex-1 overflow-y-auto p-1.5">
                      {filteredZones.length === 0 ? (
                        <div className="flex flex-col items-center gap-1.5 py-6 text-center text-[12.5px] text-foreground-subtle">
                          <Globe className="size-4 opacity-60" />
                          <span>No matching timezones</span>
                        </div>
                      ) : (
                        filteredZones.map((entry) => {
                          const active = timezone === entry.iana;
                          return (
                            <button
                              key={entry.iana}
                              type="button"
                              role="option"
                              aria-selected={active}
                              data-testid={`bots-settings-timezone-opt-${entry.iana}`}
                              onClick={() => handleSelectTimezone(entry.iana)}
                              className={`flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13px] transition-colors ${
                                active
                                  ? "bg-surface font-semibold text-foreground"
                                  : "text-foreground hover:bg-surface/70"
                              }`}
                            >
                              <span className="flex w-4 shrink-0 items-center justify-center">
                                {active ? (
                                  <Check className="size-3.5 text-[#2563EB] dark:text-[#60A5FA]" />
                                ) : null}
                              </span>
                              <span className="w-[74px] shrink-0 font-mono text-[12px] text-foreground-subtle">
                                {entry.offsetLabel}
                              </span>
                              <span className="min-w-0 flex-1 truncate">{entry.title}</span>
                            </button>
                          );
                        })
                      )}
                    </div>
                  </motion.div>
                </>
              ) : null}
            </AnimatePresence>,
            document.body,
          )
        : null}

      {/* 2-Step Import Memory Modal (Portal — matches Screenshot 3) */}
      {typeof document !== "undefined"
        ? createPortal(
            <AnimatePresence>
              {importOpen ? (
                <motion.div
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  data-testid="bots-import-memory-modal"
                  className="fixed inset-0 z-[196] flex items-end justify-center bg-black/50 p-0 backdrop-blur-[2px] sm:items-center sm:p-4"
                  onClick={(e) => {
                    if (e.target === e.currentTarget) setImportOpen(false);
                  }}
                >
                  <motion.div
                    initial={{ opacity: 0, y: 24, scale: 0.98 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: 18, scale: 0.98 }}
                    transition={botSprings.sheet}
                    className="flex max-h-[88dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-[26px] border border-border/80 bg-background text-foreground shadow-[0_24px_70px_rgba(0,0,0,0.34)] sm:rounded-[24px]"
                  >
                    {/* Header */}
                    <div className="flex items-start justify-between gap-3 px-5 pt-5 pb-3">
                      <div className="min-w-0">
                        <h3 className="text-[17px] font-semibold tracking-tight text-foreground">
                          Import memory to AndroidCode
                        </h3>
                        <p className="mt-0.5 text-[13px] text-foreground-subtle">
                          Transfer your preferences and context from another AI assistant
                        </p>
                      </div>
                      <button
                        type="button"
                        aria-label="Close Import memory"
                        onClick={() => setImportOpen(false)}
                        className="flex size-8 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                      >
                        <X className="size-4.5" />
                      </button>
                    </div>

                    {/* Body */}
                    <div className="flex-1 space-y-4 overflow-y-auto px-5 py-2">
                      {/* Step 1: Copy export prompt */}
                      <div className="space-y-2">
                        <div className="flex items-center gap-2 text-[13.5px] font-medium text-foreground">
                          <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-surface text-[11.5px] font-semibold text-foreground-subtle">
                            1
                          </span>
                          <span>Copy this prompt into a chat with your other AI assistant</span>
                        </div>
                        <div className="relative rounded-2xl border border-border/75 bg-card">
                          <pre className="max-h-36 overflow-y-auto whitespace-pre-wrap break-words px-3.5 pt-3 pb-11 font-sans text-[13px] leading-relaxed text-foreground-subtle">
                            {MEMORY_EXPORT_PROMPT}
                          </pre>
                          <button
                            type="button"
                            data-testid="bots-import-memory-copy"
                            onClick={() => void handleCopyPrompt()}
                            className="absolute right-2.5 bottom-2.5 inline-flex items-center gap-1.5 rounded-xl border border-border/80 bg-background/95 px-3 py-1.5 text-[12.5px] font-medium text-foreground shadow-xs backdrop-blur-sm transition-colors hover:bg-surface active:scale-95"
                          >
                            {copiedPrompt ? (
                              <>
                                <Check className="size-3.5 text-emerald-600 dark:text-emerald-400" />
                                <span>Copied</span>
                              </>
                            ) : (
                              <>
                                <Copy className="size-3.5" />
                                <span>Copy</span>
                              </>
                            )}
                          </button>
                        </div>
                      </div>

                      {/* Step 2: Paste output */}
                      <div className="space-y-2">
                        <div className="flex items-center gap-2 text-[13.5px] font-medium text-foreground">
                          <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-surface text-[11.5px] font-semibold text-foreground-subtle">
                            2
                          </span>
                          <span>Paste the results below to add them to AndroidCode&apos;s memory</span>
                        </div>
                        <textarea
                          rows={5}
                          value={pasteText}
                          onChange={(e) => setPasteText(e.target.value)}
                          placeholder="Paste your memory details here"
                          data-testid="bots-import-memory-textarea"
                          className="w-full resize-none rounded-2xl border border-border/80 bg-card px-3.5 py-3 text-[13.5px] leading-relaxed text-foreground placeholder:text-foreground-subtle/75 focus:border-[#2563EB] focus:outline-none focus:ring-2 focus:ring-[#2563EB]/20"
                        />
                      </div>

                      {importResult ? (
                        <div
                          data-testid="bots-import-memory-result"
                          className={`flex items-center gap-2 rounded-xl px-3.5 py-2.5 text-[13px] font-medium ${
                            importResult.ok
                              ? "bg-emerald-500/12 text-emerald-700 dark:text-emerald-300"
                              : "bg-rose-500/12 text-rose-700 dark:text-rose-300"
                          }`}
                        >
                          {importResult.ok ? (
                            <CheckCircle2 className="size-4 shrink-0" />
                          ) : null}
                          <span>{importResult.message}</span>
                        </div>
                      ) : null}
                    </div>

                    {/* Footer */}
                    <div className="flex items-center justify-end gap-2.5 border-t border-border/55 px-5 py-3.5">
                      <button
                        type="button"
                        data-testid="bots-import-memory-cancel"
                        onClick={() => setImportOpen(false)}
                        className="rounded-full bg-surface px-4 py-2 text-[13px] font-medium text-foreground hover:bg-surface/80"
                      >
                        {importResult?.ok ? "Done" : "Cancel"}
                      </button>
                      <button
                        type="button"
                        disabled={!pasteText.trim() || importing}
                        data-testid="bots-import-memory-submit"
                        onClick={() => void handleAddMemory()}
                        className="rounded-full bg-[#2563EB] px-4.5 py-2 text-[13px] font-semibold text-white transition-colors hover:bg-[#1D4ED8] disabled:bg-surface disabled:text-foreground-subtle/60"
                      >
                        {importing ? "Adding…" : "Add to memory"}
                      </button>
                    </div>
                  </motion.div>
                </motion.div>
              ) : null}
            </AnimatePresence>,
            document.body,
          )
        : null}
    </div>
  );
});
