/**
 * Grok Bot & Plugin Marketplace Browser:
 * - Tab 1: Bot Templates (Official + Community living mascots, category filter, 1-tap clone + Import JSON)
 * - Tab 2: Plugins (xAI Official + Official Partner + MCP + Agent Skills, authentic brand icons,
 *          merged 1-row Source + Category filter, auto-binding to App Connectors)
 *
 * Uses automatic scroll-triggered infinite pagination (IntersectionObserver + scroll threshold)
 * so new cards stream in effortlessly as you scroll with zero "Load more" button.
 */
import { useCallback, useEffect, useMemo, useRef, useState, type ChangeEvent } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  BadgeCheck,
  Blocks,
  Check,
  ClipboardPaste,
  Download,
  FileJson,
  RefreshCw,
  Search,
  Upload,
  X,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { BotTemplatesIcon } from "./BotCustomIcons.js";
import { BotCustomSelect } from "./BotCustomSelect.js";
import { PluginBrandIcon } from "./PluginBrandIcon.js";
import {
  botsApi,
  type BotDetailResponse,
  type MarketplaceResponse,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

const PAGE_SIZE = 30;

export function BotMarketplaceSheet({
  open,
  targetBotId,
  targetBotName,
  onClose,
  onClonedBot,
  onPluginChanged,
}: {
  open: boolean;
  targetBotId?: string;
  targetBotName?: string;
  onClose: () => void;
  onClonedBot: (detail: BotDetailResponse) => void;
  onPluginChanged?: () => void;
}) {
  const [tab, setTab] = useState<"templates" | "plugins">("templates");
  const [data, setData] = useState<MarketplaceResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState("");
  const [botCategory, setBotCategory] = useState<string>("all");
  const [pluginCategory, setPluginCategory] = useState<string>("all");
  const [pluginSource, setPluginSource] = useState<string>("all");
  const [visibleTemplates, setVisibleTemplates] = useState(PAGE_SIZE);
  const [visiblePlugins, setVisiblePlugins] = useState(PAGE_SIZE);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [showImportJson, setShowImportJson] = useState(false);
  const [importJsonText, setImportJsonText] = useState("");
  const [importError, setImportError] = useState<string | null>(null);
  const importFileInputRef = useRef<HTMLInputElement | null>(null);

  const parsedImportPreview = useMemo(() => {
    const raw = importJsonText.trim();
    if (!raw) return null;
    if (raw.startsWith("androidcode://bot-template/")) {
      return { valid: true as const, name: "Shared Bot Template Link", desc: raw };
    }
    try {
      const obj = JSON.parse(raw) as Record<string, unknown>;
      const bp = (
        obj && typeof obj === "object" && obj.blueprint && typeof obj.blueprint === "object"
          ? obj.blueprint
          : obj && typeof obj === "object" && obj.bot && typeof obj.bot === "object"
            ? obj.bot
            : obj
      ) as Record<string, unknown>;
      const name = String(bp?.name || bp?.title || "Imported Bot").trim();
      const desc = String(bp?.description || bp?.soul_markdown || bp?.soulMarkdown || "").trim();
      return { valid: true as const, name, desc };
    } catch (err) {
      return {
        valid: false as const,
        error: err instanceof Error ? err.message : "Invalid JSON syntax",
      };
    }
  }, [importJsonText]);

  const scrollRef = useRef<HTMLDivElement | null>(null);
  const sentinelRef = useRef<HTMLDivElement | null>(null);

  const load = async (force = false) => {
    setLoading(true);
    try {
      const res = await botsApi.marketplaceList(force);
      setData(res);
    } catch (e) {
      setToast(e instanceof Error ? e.message : "Failed to load Marketplace");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      void load(false);
      if (targetBotId) {
        setTab("plugins");
      }
    }
  }, [open, targetBotId]);

  // Reset pagination & scroll position whenever filters/search/tab change
  useEffect(() => {
    setVisibleTemplates(PAGE_SIZE);
    setVisiblePlugins(PAGE_SIZE);
    if (scrollRef.current) {
      scrollRef.current.scrollTop = 0;
    }
  }, [query, botCategory, pluginCategory, pluginSource, tab]);

  const showToastMsg = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3200);
  };

  const botCategories = useMemo(() => {
    if (!data) return ["all", "official"];
    const set = new Set<string>();
    for (const t of data.templates) {
      if (t.category) set.add(t.category);
    }
    return ["all", "official", ...Array.from(set).sort()];
  }, [data]);

  const pluginCategories = useMemo(() => {
    if (!data) return ["all"];
    const set = new Set<string>();
    for (const p of data.plugins) {
      if (p.category) set.add(p.category);
    }
    return ["all", ...Array.from(set).sort()];
  }, [data]);

  const pluginSources = useMemo(() => {
    if (!data) return ["all"];
    const counts = new Map<string, number>();
    for (const p of data.plugins) {
      const key = p.sourceBadge.startsWith("xAI Official") ? "xAI Official" : p.sourceBadge;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return [
      "all",
      ...Array.from(counts.entries())
        .sort((a, b) => {
          if (a[0] === "xAI Official") return -1;
          if (b[0] === "xAI Official") return 1;
          return b[1] - a[1];
        })
        .map(([k]) => k),
    ];
  }, [data]);

  const filteredTemplates = useMemo(() => {
    if (!data) return [];
    const q = query.trim().toLowerCase();
    return data.templates.filter((t) => {
      if (botCategory === "official" && !t.official) return false;
      if (botCategory !== "all" && botCategory !== "official" && t.category !== botCategory) {
        return false;
      }
      if (!q) return true;
      return (
        t.blueprint.name.toLowerCase().includes(q) ||
        t.tagline.toLowerCase().includes(q) ||
        t.category.toLowerCase().includes(q) ||
        (t.author ?? "").toLowerCase().includes(q)
      );
    });
  }, [data, query, botCategory]);

  const filteredPlugins = useMemo(() => {
    if (!data) return [];
    const q = query.trim().toLowerCase();
    return data.plugins.filter((p) => {
      if (pluginSource !== "all") {
        const normalizedBadge = p.sourceBadge.startsWith("xAI Official")
          ? "xAI Official"
          : p.sourceBadge;
        if (normalizedBadge !== pluginSource) return false;
      }
      if (pluginCategory !== "all" && p.category !== pluginCategory) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.id.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.category.toLowerCase().includes(q) ||
        (p.author ?? "").toLowerCase().includes(q) ||
        p.skills.some((s) => s.name.toLowerCase().includes(q))
      );
    });
  }, [data, query, pluginCategory, pluginSource]);

  const hasMore =
    tab === "templates"
      ? visibleTemplates < filteredTemplates.length
      : visiblePlugins < filteredPlugins.length;

  const loadNextBatch = useCallback(() => {
    if (tab === "templates") {
      setVisibleTemplates((n) =>
        n < filteredTemplates.length ? Math.min(n + PAGE_SIZE, filteredTemplates.length) : n,
      );
    } else {
      setVisiblePlugins((n) =>
        n < filteredPlugins.length ? Math.min(n + PAGE_SIZE, filteredPlugins.length) : n,
      );
    }
  }, [tab, filteredTemplates.length, filteredPlugins.length]);

  // Automatic infinite scroll via IntersectionObserver
  useEffect(() => {
    if (!open || !hasMore) return;
    const root = scrollRef.current;
    const target = sentinelRef.current;
    if (!root || !target || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          loadNextBatch();
        }
      },
      { root, rootMargin: "360px 0px" },
    );
    observer.observe(target);
    return () => observer.disconnect();
  }, [open, hasMore, loadNextBatch, visibleTemplates, visiblePlugins]);

  // Scroll threshold fallback for ultra-fast fling gestures on Android WebView
  const handleListScroll = useCallback(() => {
    if (!hasMore) return;
    const el = scrollRef.current;
    if (!el) return;
    if (el.scrollHeight - el.scrollTop - el.clientHeight < 420) {
      loadNextBatch();
    }
  }, [hasMore, loadNextBatch]);

  const handleCloneTemplate = async (templateId: string) => {
    setBusyId(templateId);
    try {
      const detail = await botsApi.importTemplate({ templateId });
      onClonedBot(detail);
    } catch (e) {
      showToastMsg(e instanceof Error ? e.message : "Failed to clone template");
    } finally {
      setBusyId(null);
    }
  };

  const handleImportFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (file.size > 2 * 1024 * 1024) {
      setImportError("JSON file is too large (max 2 MB)");
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setImportJsonText(reader.result);
        setImportError(null);
      }
    };
    reader.onerror = () => setImportError("Could not read selected file");
    reader.readAsText(file);
  };

  const handlePasteImportJson = async () => {
    try {
      const clip = await navigator.clipboard?.readText();
      if (clip && clip.trim()) {
        setImportJsonText(clip);
        setImportError(null);
      } else {
        setImportError("Clipboard is empty — paste or choose a .json file");
      }
    } catch {
      setImportError("Paste directly into the box below or pick a .json file");
    }
  };

  const handleImportJson = async () => {
    if (!importJsonText.trim()) {
      setImportError("Paste Bot JSON or choose a .json file first");
      return;
    }
    setBusyId("import-json");
    setImportError(null);
    try {
      const detail = await botsApi.importTemplate({ blueprintJson: importJsonText });
      setImportJsonText("");
      setImportError(null);
      setShowImportJson(false);
      showToastMsg(`Imported ${detail.bot.name}`);
      onClonedBot(detail);
    } catch (e) {
      const msg = e instanceof Error ? e.message : "Invalid template JSON";
      setImportError(msg);
      showToastMsg(msg);
    } finally {
      setBusyId(null);
    }
  };

  const handleTogglePlugin = async (pluginId: string, currentlyInstalled: boolean) => {
    setBusyId(pluginId);
    try {
      if (currentlyInstalled && !targetBotId) {
        await botsApi.marketplaceUninstall(pluginId);
        showToastMsg(`Removed ${pluginId} plugin & skills`);
      } else {
        const res = await botsApi.marketplaceInstall(pluginId, targetBotId);
        const extra = res.matchedConnectorId ? ` + linked ${res.matchedConnectorId}` : "";
        const skillLabel = res.skillCount === 1 ? "skill" : "skills";
        showToastMsg(
          targetBotName
            ? `Attached ${pluginId} (${res.skillCount} ${skillLabel}${extra}) to ${targetBotName}`
            : `Installed ${pluginId} (${res.skillCount} ${skillLabel}${extra})`,
        );
      }
      await load(false);
      onPluginChanged?.();
    } catch (e) {
      showToastMsg(e instanceof Error ? e.message : "Failed to update plugin");
    } finally {
      setBusyId(null);
    }
  };

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="marketplace-sheet"
          className="fixed inset-0 z-[135] flex flex-col bg-background"
          initial={{ opacity: 0, y: 24 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 20 }}
          transition={botSprings.sheet}
          data-testid="bots-marketplace-sheet"
        >
          {/* Header */}
          <div className="flex items-center justify-between gap-2 border-b border-border/60 px-4 pt-3 pb-2.5">
            <div className="flex items-center gap-2.5 min-w-0">
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={onClose}
                aria-label="Close Marketplace"
                data-testid="bots-marketplace-close"
                className="flex size-9 shrink-0 items-center justify-center rounded-full border border-border/70 bg-card text-foreground"
              >
                <X className="size-4" />
              </motion.button>
              <div className="min-w-0">
                <h2 className="truncate text-[17px] font-semibold text-foreground leading-tight">
                  Bot Marketplace
                </h2>
                <p className="truncate text-[11px] text-foreground-subtle">
                  {targetBotName
                    ? `Installing directly to ${targetBotName}`
                    : data
                      ? data.live
                        ? "Templates & Plugins · xAI Live"
                        : "Templates & Plugins · Offline Ready"
                      : "Loading catalog..."}
                </p>
              </div>
            </div>
            <motion.button
              type="button"
              whileTap={{ scale: 0.92 }}
              onClick={() => void load(true)}
              aria-label="Refresh"
              className="flex size-9 shrink-0 items-center justify-center rounded-full border border-border/70 bg-card text-foreground-subtle"
            >
              <RefreshCw className={`size-4 ${loading ? "animate-spin" : ""}`} />
            </motion.button>
          </div>

          {/* Tabs + Search + Single-Row Filters */}
          <div className="space-y-2.5 px-4 pt-3 pb-2">
            <div className="grid grid-cols-2 gap-1 rounded-2xl bg-surface p-1 border border-border/70">
              <button
                type="button"
                onClick={() => setTab("templates")}
                data-testid="bots-marketplace-tab-templates"
                className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-xs font-semibold transition-all ${
                  tab === "templates"
                    ? "bg-card text-foreground shadow-xs ring-1 ring-border/70"
                    : "text-foreground-subtle hover:text-foreground"
                }`}
              >
                <BotTemplatesIcon className="size-3.5" />
                Bot Templates
              </button>
              <button
                type="button"
                onClick={() => setTab("plugins")}
                data-testid="bots-marketplace-tab-plugins"
                className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-xs font-semibold transition-all ${
                  tab === "plugins"
                    ? "bg-card text-foreground shadow-xs ring-1 ring-border/70"
                    : "text-foreground-subtle hover:text-foreground"
                }`}
              >
                <Blocks className="size-3.5" />
                Plugins
              </button>
            </div>

            <div className="flex items-center gap-2">
              <div className="relative flex-1">
                <Search className="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-foreground-subtle" />
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={
                    tab === "templates"
                      ? "Search bot templates (Chief of Staff, Sales, SEO...)"
                      : "Search plugins (vercel, mongodb, figma, slack...)"
                  }
                  className="w-full rounded-full border border-border/80 bg-card py-2.5 pr-4 pl-10 text-sm text-foreground placeholder:text-foreground-subtle/75 outline-none focus:border-violet-500/50"
                />
              </div>
              {tab === "templates" ? (
                <button
                  type="button"
                  data-testid="bots-marketplace-import-json-btn"
                  onClick={() => {
                    setImportError(null);
                    setShowImportJson(true);
                  }}
                  className="flex shrink-0 items-center gap-1.5 rounded-full border border-border/80 bg-card px-3.5 py-2.5 text-xs font-semibold text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.03)] active:scale-95"
                >
                  <Upload className="size-3.5" />
                  Import JSON
                </button>
              ) : null}
            </div>

            {tab === "templates" ? (
              <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5 no-scrollbar">
                {botCategories.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => setBotCategory(cat)}
                    className={`shrink-0 rounded-full px-3 py-1 text-[11px] font-semibold transition-colors ${
                      botCategory === cat
                        ? "border border-violet-500/30 bg-violet-600/12 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                        : "border border-border/70 bg-card text-foreground-subtle"
                    }`}
                  >
                    {cat === "all" ? "All" : cat === "official" ? "Official" : cat}
                  </button>
                ))}
              </div>
            ) : (
              /* Merged single compact filter row: Source dropdown pill + hairline divider + scrollable categories */
              <div
                className="flex items-center gap-1.5 overflow-x-auto pb-0.5 no-scrollbar"
                data-testid="bots-plugins-merged-filter-row"
              >
                <BotCustomSelect
                  ariaLabel="Filter by source"
                  title="Plugin source"
                  testId="bots-plugins-source-select"
                  variant="pill"
                  activeAccent={pluginSource !== "all"}
                  className="shrink-0"
                  value={pluginSource}
                  onChange={(v) => setPluginSource(v)}
                  options={pluginSources.map((src) => ({
                    value: src,
                    label: src === "all" ? "All Sources" : src,
                  }))}
                />
                <span className="h-4 w-px shrink-0 bg-border/80" aria-hidden="true" />
                {pluginCategories.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => setPluginCategory(cat)}
                    className={`shrink-0 rounded-full px-3 py-1 text-[11px] font-semibold transition-colors ${
                      pluginCategory === cat
                        ? "border border-violet-500/30 bg-violet-600/12 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                        : "border border-border/70 bg-card text-foreground-subtle"
                    }`}
                  >
                    {cat === "all" ? "All" : cat}
                  </button>
                ))}
              </div>
            )}
          </div>

          {/* Toast */}
          <AnimatePresence>
            {toast ? (
              <motion.div
                initial={{ opacity: 0, y: -6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                className="mx-4 mb-2 rounded-xl bg-emerald-500/15 border border-emerald-500/30 px-3 py-2 text-xs font-medium text-emerald-500"
              >
                {toast}
              </motion.div>
            ) : null}
          </AnimatePresence>

          {/* Content List with seamless infinite scroll */}
          <div
            ref={scrollRef}
            onScroll={handleListScroll}
            className="flex-1 overflow-y-auto px-4 pb-8"
          >
            {tab === "templates" ? (
              <div className="space-y-2.5 pt-1">
                {filteredTemplates.slice(0, visibleTemplates).map((tpl) => (
                  <div
                    key={tpl.id}
                    className="rounded-2xl border border-border/75 bg-card/90 p-3.5"
                    data-testid={`bots-template-card-${tpl.id}`}
                  >
                    <div className="flex items-start gap-3">
                      <BotMascotAvatar
                        shape={tpl.blueprint.avatar_shape}
                        color={tpl.blueprint.avatar_color}
                        size={46}
                        mood="idle"
                        seed={tpl.id}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <h3 className="truncate text-[15px] font-semibold text-foreground">
                            {tpl.blueprint.name}
                          </h3>
                          {tpl.official ? (
                            <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-blue-500/14 px-2 py-0.5 text-[10px] font-semibold text-blue-600 dark:bg-blue-400/18 dark:text-blue-300">
                              <BadgeCheck className="size-3" />
                              Official
                            </span>
                          ) : (
                            <span className="shrink-0 rounded-full bg-violet-500/12 px-2 py-0.5 text-[10px] font-medium text-violet-600 dark:bg-violet-400/18 dark:text-violet-300">
                              {tpl.popularity_badge}
                            </span>
                          )}
                        </div>
                        <p className="mt-1 text-xs leading-relaxed text-foreground-subtle line-clamp-2">
                          {tpl.tagline}
                        </p>
                        <div className="mt-2 flex flex-wrap items-center gap-1.5">
                          <span className="rounded-full bg-surface px-2 py-0.5 text-[10px] font-medium text-foreground-subtle">
                            {tpl.category}
                          </span>
                          {tpl.author ? (
                            <span className="text-[10px] text-foreground-subtle/80">
                              by {tpl.author}
                            </span>
                          ) : null}
                          <span className="rounded-full bg-surface px-2 py-0.5 text-[10px] font-medium text-foreground-subtle">
                            {tpl.blueprint.suggested_connectors.length} Apps
                          </span>
                          {tpl.blueprint.sample_schedules.length > 0 ? (
                            <span className="rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10px] font-medium text-emerald-600 dark:bg-emerald-400/18 dark:text-emerald-300">
                              Auto Schedule
                            </span>
                          ) : null}
                        </div>
                      </div>
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.94 }}
                        disabled={busyId === tpl.id}
                        onClick={() => void handleCloneTemplate(tpl.id)}
                        data-testid={`bots-template-use-${tpl.id}`}
                        className="shrink-0 rounded-full bg-violet-600 px-3.5 py-2 text-xs font-semibold text-white shadow-xs transition-colors hover:bg-violet-700"
                      >
                        {busyId === tpl.id ? "..." : "Use Template"}
                      </motion.button>
                    </div>
                  </div>
                ))}

                {hasMore ? <div ref={sentinelRef} className="h-8 w-full" aria-hidden="true" /> : null}
              </div>
            ) : (
              <div className="space-y-2.5 pt-1">
                {filteredPlugins.slice(0, visiblePlugins).map((p) => (
                  <div
                    key={p.id}
                    className="rounded-2xl border border-border/75 bg-card/90 p-3.5"
                    data-testid={`bots-plugin-card-${p.id}`}
                  >
                    <div className="flex items-start gap-3">
                      <PluginBrandIcon
                        name={p.name}
                        iconKey={p.iconKey}
                        iconUrl={p.iconUrl}
                        faviconUrl={p.faviconUrl}
                        size="md"
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="truncate text-[15px] font-semibold text-foreground">
                            {p.name}
                          </span>
                          {p.sourceBadge.startsWith("xAI Official") ? (
                            <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-blue-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-blue-500 dark:text-blue-400">
                              <BadgeCheck className="size-2.5" />
                              xAI
                            </span>
                          ) : null}
                          <span className="rounded-full bg-surface px-2 py-0.5 text-[10px] font-medium text-foreground-subtle">
                            {p.category}
                          </span>
                        </div>
                        <p className="mt-1 text-xs leading-relaxed text-foreground-subtle line-clamp-2">
                          {p.description}
                        </p>
                        <div className="mt-2 flex flex-wrap items-center gap-1.5">
                          {p.skillCount > 0 ? (
                            <span className="rounded-full bg-blue-500/12 px-2 py-0.5 text-[10px] font-medium text-blue-500 dark:text-blue-400">
                              {p.skillCount} {p.skillCount === 1 ? "skill" : "skills"}
                            </span>
                          ) : null}
                          {p.mcpServers.length > 0 ? (
                            <span className="rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10px] font-medium text-emerald-600 dark:text-emerald-400">
                              MCP: {p.mcpServers[0]}
                            </span>
                          ) : null}
                          {p.matchedConnectorId ? (
                            <span className="rounded-full bg-violet-500/12 px-2 py-0.5 text-[10px] font-medium text-violet-500 dark:text-violet-400">
                              Auto-link App
                            </span>
                          ) : null}
                          {p.author && !p.sourceBadge.startsWith("xAI Official") ? (
                            <span className="text-[10px] text-foreground-subtle/75">
                              {p.sourceBadge} · {p.author}
                            </span>
                          ) : null}
                        </div>
                      </div>
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.94 }}
                        disabled={busyId === p.id}
                        onClick={() => void handleTogglePlugin(p.id, Boolean(p.installed))}
                        data-testid={`bots-plugin-install-${p.id}`}
                        className={`flex shrink-0 items-center gap-1 rounded-full px-3.5 py-2 text-xs font-semibold transition-colors ${
                          p.installed && !targetBotId
                            ? "border border-emerald-500/40 bg-emerald-500/12 text-emerald-600 dark:text-emerald-400"
                            : "bg-violet-600 text-white shadow-xs hover:bg-violet-700"
                        }`}
                      >
                        {busyId === p.id ? (
                          "..."
                        ) : p.installed && !targetBotId ? (
                          <>
                            <Check className="size-3.5" /> Installed
                          </>
                        ) : (
                          <>
                            <Download className="size-3.5" />{" "}
                            {targetBotId ? "Attach to Bot" : "Install"}
                          </>
                        )}
                      </motion.button>
                    </div>
                  </div>
                ))}

                {hasMore ? <div ref={sentinelRef} className="h-8 w-full" aria-hidden="true" /> : null}
              </div>
            )}
          </div>

          {/* Foreground Import JSON Modal (File Picker + Clipboard Paste + Live Validation) */}
          <AnimatePresence>
            {showImportJson ? (
              <motion.div
                key="import-json-modal"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                onClick={() => setShowImportJson(false)}
                className="fixed inset-0 z-[150] flex items-end sm:items-center justify-center bg-black/45 p-3 backdrop-blur-[2px]"
              >
                <motion.div
                  initial={{ opacity: 0, y: 24, scale: 0.97 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 16, scale: 0.97 }}
                  transition={botSprings.sheet}
                  onClick={(e) => e.stopPropagation()}
                  data-testid="bots-import-json-modal"
                  className="w-full max-w-md rounded-[26px] border border-border/80 bg-card p-4 shadow-2xl space-y-3"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span className="flex size-8 items-center justify-center rounded-xl bg-violet-600/12 text-violet-600 dark:bg-violet-500/20 dark:text-violet-300">
                        <FileJson className="size-4.5" />
                      </span>
                      <div>
                        <h3 className="text-[15.5px] font-semibold text-foreground">
                          Import Bot JSON
                        </h3>
                        <p className="text-[11.5px] text-foreground-subtle">
                          Pick a .json file or paste a template link / blueprint
                        </p>
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => setShowImportJson(false)}
                      data-testid="bots-import-json-close"
                      className="flex size-8 items-center justify-center rounded-full bg-surface text-foreground-subtle"
                    >
                      <X className="size-4" />
                    </button>
                  </div>

                  {/* Quick File Picker + Paste Bar */}
                  <div className="flex items-center gap-2">
                    <input
                      ref={importFileInputRef}
                      type="file"
                      accept=".json,application/json,text/plain,*/*"
                      onChange={handleImportFileChange}
                      data-testid="bots-import-json-file-input"
                      className="hidden"
                    />
                    <button
                      type="button"
                      data-testid="bots-import-json-pick-file"
                      onClick={() => importFileInputRef.current?.click()}
                      className="flex flex-1 items-center justify-center gap-1.5 rounded-2xl border border-border/80 bg-surface/80 px-3 py-2 text-xs font-semibold text-foreground active:scale-95"
                    >
                      <Upload className="size-3.5" />
                      Choose .json file
                    </button>
                    <button
                      type="button"
                      data-testid="bots-import-json-paste"
                      onClick={() => void handlePasteImportJson()}
                      className="flex flex-1 items-center justify-center gap-1.5 rounded-2xl border border-border/80 bg-surface/80 px-3 py-2 text-xs font-semibold text-foreground active:scale-95"
                    >
                      <ClipboardPaste className="size-3.5" />
                      Paste clipboard
                    </button>
                  </div>

                  <textarea
                    value={importJsonText}
                    onChange={(e) => {
                      setImportJsonText(e.target.value);
                      setImportError(null);
                    }}
                    rows={5}
                    data-testid="bots-import-json-textarea"
                    placeholder='{"name":"My Assistant","description":"Helps with coding & daily tasks"}'
                    className="w-full rounded-2xl border border-border/80 bg-background p-3 font-mono text-xs text-foreground placeholder:text-foreground-subtle/60 outline-none focus:border-violet-500/60"
                  />

                  {/* Live Validation Preview */}
                  {parsedImportPreview ? (
                    parsedImportPreview.valid ? (
                      <div
                        data-testid="bots-import-json-preview"
                        className="rounded-2xl border border-emerald-500/30 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-700 dark:text-emerald-300"
                      >
                        <div className="font-semibold">Ready to import: {parsedImportPreview.name}</div>
                        {parsedImportPreview.desc ? (
                          <div className="truncate opacity-80">{parsedImportPreview.desc}</div>
                        ) : null}
                      </div>
                    ) : (
                      <div className="rounded-2xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-600 dark:text-rose-400">
                        {parsedImportPreview.error}
                      </div>
                    )
                  ) : null}

                  {importError ? (
                    <div className="rounded-2xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-xs text-rose-600 dark:text-rose-400">
                      {importError}
                    </div>
                  ) : null}

                  <div className="flex justify-end gap-2 pt-1">
                    <button
                      type="button"
                      onClick={() => setShowImportJson(false)}
                      className="rounded-full border border-border/75 bg-surface px-4 py-2 text-xs font-semibold text-foreground"
                    >
                      Cancel
                    </button>
                    <button
                      type="button"
                      data-testid="bots-import-json-submit"
                      onClick={() => void handleImportJson()}
                      disabled={
                        busyId === "import-json" ||
                        !importJsonText.trim() ||
                        (parsedImportPreview !== null && !parsedImportPreview.valid)
                      }
                      className="rounded-full bg-violet-600 px-5 py-2 text-xs font-semibold text-white shadow-xs transition-colors hover:bg-violet-700 disabled:opacity-45"
                    >
                      {busyId === "import-json" ? "Importing..." : "Import & Create Bot"}
                    </button>
                  </div>
                </motion.div>
              </motion.div>
            ) : null}
          </AnimatePresence>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
