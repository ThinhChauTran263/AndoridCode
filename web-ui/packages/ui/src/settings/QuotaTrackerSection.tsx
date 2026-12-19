import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  Ban,
  CheckCircle2,
  Eye,
  EyeOff,
  Hourglass,
  KeyRound,
  Loader2,
  Pencil,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button.js";
import { Switch } from "@/components/ui/switch.js";
import { toast } from "@/components/ui/toast.js";
import { setPendingSettingsSectionIntent } from "@/lib/settingsNavigation.js";
import {
  computeRemainingPct,
  formatQuotaNumber,
  formatResetCountdown,
  getQuotaRowKey,
  getQuotaTone,
  isNoFiniteQuota,
  modelOAuthApi,
  providerIconSrc,
  type QuotaCard,
  type QuotaRow,
  type QuotaTone,
} from "./model-oauth/modelOAuthRpc.js";

type AccountStatusFilter = "all" | "active" | "disabled";

const AUTO_REFRESH_INTERVAL_SEC = 60;

const TONE_DOT_CLASSES: Record<QuotaTone, string> = {
  green: "bg-emerald-500",
  yellow: "bg-amber-500",
  red: "bg-rose-500",
  blue: "bg-sky-500",
  gray: "bg-zinc-400",
};

const TONE_BAR_CLASSES: Record<QuotaTone, string> = {
  green: "bg-emerald-500",
  yellow: "bg-amber-500",
  red: "bg-rose-500",
  blue: "bg-sky-500",
  gray: "bg-zinc-500",
};

const TONE_TEXT_CLASSES: Record<QuotaTone, string> = {
  green: "text-emerald-400",
  yellow: "text-amber-400",
  red: "text-rose-400",
  blue: "text-sky-400",
  gray: "text-muted-foreground",
};

function CardProviderIcon({
  iconFile,
  textIcon,
  color,
  name,
}: {
  iconFile: string | null;
  textIcon: string;
  color: string;
  name: string;
}) {
  const [failed, setFailed] = useState(false);
  const src = providerIconSrc(iconFile);
  return (
    <div
      className="h-9 w-9 shrink-0 rounded-lg border border-border/60 bg-muted/40 flex items-center justify-center overflow-hidden"
      style={!src || failed ? { backgroundColor: `${color}22`, borderColor: `${color}44` } : undefined}
    >
      {src && !failed ? (
        <img
          src={src}
          alt={name}
          className="h-5 w-5 object-contain"
          loading="lazy"
          onError={() => setFailed(true)}
        />
      ) : (
        <span className="text-[11px] font-bold" style={{ color }}>
          {textIcon}
        </span>
      )}
    </div>
  );
}

function earliestResetMs(card: QuotaCard): number {
  let min = Number.POSITIVE_INFINITY;
  for (const row of card.quotas) {
    const raw = row.resetAt || row.expiresAt;
    if (!raw) continue;
    const ms = Date.parse(raw);
    if (Number.isFinite(ms) && ms > 0 && ms < min) {
      min = ms;
    }
  }
  return min;
}

const toastSuccess = (msg: string) => toast(msg, { variant: "success" });
const toastError = (msg: string) => toast(msg, { variant: "warning" });
const toastInfo = (msg: string) => toast(msg, { variant: "info" });

export function QuotaTrackerSection() {
  const [cards, setCards] = useState<QuotaCard[]>([]);
  const [loading, setLoading] = useState(true);
  const [refreshingAll, setRefreshingAll] = useState(false);
  const [refreshingCardId, setRefreshingCardId] = useState<string | null>(null);
  const [bulkBusy, setBulkBusy] = useState<"turnOffEmpty" | "turnOnAvailable" | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Filters & sorting (exact parity with Screenshot 2)
  const [providerFilter, setProviderFilter] = useState<string>("all");
  const [statusFilter, setStatusFilter] = useState<AccountStatusFilter>("all");
  const [sortByExpiring, setSortByExpiring] = useState(true);
  const [codexSortByRemaining, setCodexSortByRemaining] = useState(false);

  // Auto-refresh countdown
  const [autoRefreshEnabled, setAutoRefreshEnabled] = useState(true);
  const [countdownSec, setCountdownSec] = useState(AUTO_REFRESH_INTERVAL_SEC);
  const [nowMs, setNowMs] = useState(() => Date.now());

  // Inline rename & show-hidden per card
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingLabel, setEditingLabel] = useState("");
  const [expandedHiddenCards, setExpandedHiddenCards] = useState<Record<string, boolean>>({});

  const autoRefreshLockRef = useRef(false);

  const loadCachedQuotas = useCallback(async (silent = false) => {
    if (!silent) setLoading(true);
    setErrorMsg(null);
    try {
      const res = await modelOAuthApi.getQuotas();
      setCards(res.cards ?? []);
      if (res.prefs) {
        if (res.prefs.autoRefreshEnabled !== undefined) {
          setAutoRefreshEnabled(res.prefs.autoRefreshEnabled !== "false");
        }
        if (res.prefs.sortByExpiring !== undefined) {
          setSortByExpiring(res.prefs.sortByExpiring !== "false");
        }
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      if (!silent) setLoading(false);
    }
  }, []);

  const handleRefreshAll = useCallback(async (force: boolean) => {
    if (autoRefreshLockRef.current) return;
    autoRefreshLockRef.current = true;
    setRefreshingAll(true);
    try {
      const res = await modelOAuthApi.refreshAllQuotas(force);
      setCards(res.cards ?? []);
      setCountdownSec(AUTO_REFRESH_INTERVAL_SEC);
    } catch (err) {
      if (force) {
        toastError(err instanceof Error ? err.message : "Failed to refresh quotas");
      }
    } finally {
      setRefreshingAll(false);
      autoRefreshLockRef.current = false;
    }
  }, []);

  // Initial load + non-forced live refresh for stale accounts
  useEffect(() => {
    let active = true;
    void (async () => {
      await loadCachedQuotas(false);
      if (active) {
        void handleRefreshAll(false);
      }
    })();

    const onUpdated = () => {
      void loadCachedQuotas(true);
    };
    window.addEventListener("androidcode:oauth-completed", onUpdated);
    window.addEventListener("androidcode:model-oauth-updated", onUpdated);
    return () => {
      active = false;
      window.removeEventListener("androidcode:oauth-completed", onUpdated);
      window.removeEventListener("androidcode:model-oauth-updated", onUpdated);
    };
  }, [loadCachedQuotas, handleRefreshAll]);

  // 1-second timer for both countdown display and auto-refresh trigger
  useEffect(() => {
    const id = window.setInterval(() => {
      setNowMs(Date.now());
      if (autoRefreshEnabled) {
        setCountdownSec((prev) => {
          if (prev <= 1) {
            void handleRefreshAll(false);
            return AUTO_REFRESH_INTERVAL_SEC;
          }
          return prev - 1;
        });
      }
    }, 1000);
    return () => window.clearInterval(id);
  }, [autoRefreshEnabled, handleRefreshAll]);

  const connectedProviderOptions = useMemo(() => {
    const map = new Map<string, string>();
    for (const c of cards) {
      if (!map.has(c.providerId)) {
        map.set(c.providerId, c.providerName);
      }
    }
    return Array.from(map.entries()).sort((a, b) => a[1].localeCompare(b[1]));
  }, [cards]);

  const filteredCards = useMemo(() => {
    const base = cards.filter((c) => {
      if (providerFilter !== "all" && c.providerId !== providerFilter) return false;
      if (statusFilter === "active" && !c.isActive) return false;
      if (statusFilter === "disabled" && c.isActive) return false;
      return true;
    });

    return [...base].sort((a, b) => {
      if (providerFilter === "codex" && codexSortByRemaining) {
        const ra = a.minRemainingPct ?? -1;
        const rb = b.minRemainingPct ?? -1;
        if (ra !== rb) return rb - ra;
      }
      if (sortByExpiring) {
        const ea = earliestResetMs(a);
        const eb = earliestResetMs(b);
        if (ea !== eb) return ea - eb;
      }
      if (a.isActive !== b.isActive) return a.isActive ? -1 : 1;
      return a.providerName.localeCompare(b.providerName);
    });
  }, [cards, providerFilter, statusFilter, sortByExpiring, codexSortByRemaining]);

  const handleToggleAutoRefresh = async () => {
    const next = !autoRefreshEnabled;
    setAutoRefreshEnabled(next);
    setCountdownSec(AUTO_REFRESH_INTERVAL_SEC);
    try {
      await modelOAuthApi.setPrefs({ autoRefreshEnabled: next });
    } catch {
      // non-fatal preference persistence error
    }
  };

  const handleToggleSortExpiring = async () => {
    const next = !sortByExpiring;
    setSortByExpiring(next);
    try {
      await modelOAuthApi.setPrefs({ sortByExpiring: next });
    } catch {
      // non-fatal preference persistence error
    }
  };

  const handleBulkToggle = async (action: "turnOffEmpty" | "turnOnAvailable") => {
    setBulkBusy(action);
    try {
      const res = await modelOAuthApi.bulkToggleByQuota(action);
      if (res.updatedCount === 0) {
        toastInfo(
          action === "turnOffEmpty"
            ? "No depleted active accounts to turn off"
            : "No available disabled accounts to turn on",
        );
      } else {
        toastSuccess(
          action === "turnOffEmpty"
            ? `Turned off ${res.updatedCount} empty account(s)`
            : `Turned on ${res.updatedCount} available account(s)`,
        );
      }
      await loadCachedQuotas(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Bulk action failed");
    } finally {
      setBulkBusy(null);
    }
  };

  const handleRefreshCard = async (card: QuotaCard) => {
    setRefreshingCardId(card.connectionId);
    try {
      const res = await modelOAuthApi.refreshQuota(card.connectionId, true);
      if (res.ok === false && res.error) {
        toastError(res.error);
      }
      await loadCachedQuotas(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Refresh failed");
    } finally {
      setRefreshingCardId(null);
    }
  };

  const handleToggleCardActive = async (card: QuotaCard, nextActive: boolean) => {
    try {
      await modelOAuthApi.updateConnection({
        connectionId: card.connectionId,
        isActive: nextActive,
      });
      await loadCachedQuotas(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to toggle account");
    }
  };

  const handleSaveRename = async (card: QuotaCard) => {
    const trimmed = editingLabel.trim();
    if (!trimmed || trimmed === card.displayName) {
      setEditingId(null);
      return;
    }
    try {
      await modelOAuthApi.updateConnection({
        connectionId: card.connectionId,
        displayName: trimmed,
      });
      setEditingId(null);
      toastSuccess("Account renamed");
      await loadCachedQuotas(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Rename failed");
    }
  };

  const handleDeleteCard = async (card: QuotaCard) => {
    try {
      await modelOAuthApi.deleteConnection(card.connectionId);
      toastSuccess(`Removed ${card.displayName || card.providerName}`);
      await loadCachedQuotas(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to remove account");
    }
  };

  const handleToggleQuotaRowHidden = async (
    card: QuotaCard,
    row: QuotaRow,
    hidden: boolean,
  ) => {
    const key = getQuotaRowKey(row);
    try {
      await modelOAuthApi.setQuotaVisibility(card.connectionId, key, hidden);
      await loadCachedQuotas(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to update quota visibility");
    }
  };

  return (
    <div className="space-y-4">
      {/* Toolbar (matches Screenshot 2 cleanly, wraps responsively on mobile) */}
      <div className="flex flex-wrap items-center gap-2">
        <select
          value={providerFilter}
          onChange={(e) => setProviderFilter(e.target.value)}
          className="h-8 rounded-lg border border-border bg-card px-2.5 text-xs text-foreground focus:outline-none focus:ring-1 focus:ring-ring"
        >
          <option value="all">All providers</option>
          {connectedProviderOptions.map(([id, name]) => (
            <option key={id} value={id}>
              {name}
            </option>
          ))}
        </select>

        <select
          value={statusFilter}
          onChange={(e) => setStatusFilter(e.target.value as AccountStatusFilter)}
          className="h-8 rounded-lg border border-border bg-card px-2.5 text-xs text-foreground focus:outline-none focus:ring-1 focus:ring-ring"
        >
          <option value="all">All accounts</option>
          <option value="active">Active</option>
          <option value="disabled">Turned off</option>
        </select>

        <button
          type="button"
          onClick={() => void handleToggleSortExpiring()}
          className={`h-8 inline-flex items-center gap-1.5 rounded-lg border px-2.5 text-xs font-medium transition-colors ${
            sortByExpiring
              ? "border-primary/50 bg-primary/15 text-foreground"
              : "border-border bg-card text-muted-foreground hover:text-foreground"
          }`}
        >
          <Hourglass className="h-3.5 w-3.5" />
          <span>Expiring first</span>
        </button>

        {providerFilter === "codex" && (
          <button
            type="button"
            onClick={() => setCodexSortByRemaining((v) => !v)}
            className={`h-8 inline-flex items-center gap-1 rounded-lg border px-2.5 text-xs font-medium transition-colors ${
              codexSortByRemaining
                ? "border-primary/50 bg-primary/15 text-foreground"
                : "border-border bg-card text-muted-foreground hover:text-foreground"
            }`}
          >
            <span>% quota</span>
          </button>
        )}

        <button
          type="button"
          disabled={bulkBusy !== null || cards.length === 0}
          onClick={() => void handleBulkToggle("turnOffEmpty")}
          className="h-8 inline-flex items-center gap-1.5 rounded-lg border border-rose-500/35 bg-rose-500/10 px-2.5 text-xs font-medium text-rose-400 hover:bg-rose-500/20 disabled:opacity-45 transition-colors"
        >
          {bulkBusy === "turnOffEmpty" ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <Ban className="h-3.5 w-3.5" />
          )}
          <span>Turn off Empty</span>
        </button>

        <button
          type="button"
          disabled={bulkBusy !== null || cards.length === 0}
          onClick={() => void handleBulkToggle("turnOnAvailable")}
          className="h-8 inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/35 bg-emerald-500/10 px-2.5 text-xs font-medium text-emerald-400 hover:bg-emerald-500/20 disabled:opacity-45 transition-colors"
        >
          {bulkBusy === "turnOnAvailable" ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <CheckCircle2 className="h-3.5 w-3.5" />
          )}
          <span>Turn on Available</span>
        </button>

        <button
          type="button"
          onClick={() => void handleToggleAutoRefresh()}
          className={`h-8 inline-flex items-center gap-1.5 rounded-lg border px-2.5 text-xs font-medium transition-colors ${
            autoRefreshEnabled
              ? "border-amber-500/40 bg-amber-500/15 text-amber-400"
              : "border-border bg-card text-muted-foreground hover:text-foreground"
          }`}
        >
          <span
            className={`h-2 w-2 rounded-full ${
              autoRefreshEnabled ? "bg-amber-400" : "bg-muted-foreground/50"
            }`}
          />
          <span>
            {autoRefreshEnabled ? `Auto-refresh (${countdownSec}s)` : "Auto-refresh off"}
          </span>
        </button>

        <Button
          variant="outline"
          size="sm"
          disabled={refreshingAll || cards.length === 0}
          onClick={() => void handleRefreshAll(true)}
          className="h-8 w-8 p-0"
          title="Refresh all quotas now"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${refreshingAll ? "animate-spin" : ""}`} />
        </Button>
      </div>

      {/* Main Content */}
      {loading ? (
        <div className="flex items-center justify-center py-12 text-muted-foreground gap-2 text-sm">
          <Loader2 className="h-4 w-4 animate-spin" />
          <span>Loading quota tracker...</span>
        </div>
      ) : errorMsg ? (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 p-4 text-xs text-rose-400 flex items-center justify-between gap-3">
          <span>{errorMsg}</span>
          <Button size="sm" variant="outline" onClick={() => void loadCachedQuotas(false)}>
            Retry
          </Button>
        </div>
      ) : cards.length === 0 ? (
        <div className="rounded-xl border border-border bg-card/70 p-8 text-center space-y-3">
          <div className="mx-auto flex h-11 w-11 items-center justify-center rounded-full bg-muted text-muted-foreground">
            <KeyRound className="h-5 w-5" />
          </div>
          <div className="space-y-1">
            <h4 className="text-sm font-semibold text-foreground">No OAuth Providers Connected</h4>
            <p className="text-xs text-muted-foreground max-w-sm mx-auto">
              Connect Claude Code, OpenAI Codex, GitHub Copilot, Antigravity, Devin, Qoder, or any
              other OAuth provider to monitor live quotas and reset timers here.
            </p>
          </div>
          <Button
            size="sm"
            onClick={() => setPendingSettingsSectionIntent("modelOAuth")}
            className="gap-1.5 text-xs"
          >
            <KeyRound className="h-3.5 w-3.5" />
            <span>Open Model OAuth</span>
          </Button>
        </div>
      ) : filteredCards.length === 0 ? (
        <div className="rounded-xl border border-border bg-card/60 py-10 text-center text-xs text-muted-foreground">
          No accounts match the selected filter.
        </div>
      ) : (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
          {filteredCards.map((card) => {
            const hiddenSet = new Set(card.hiddenQuotaKeys ?? []);
            const visibleRows = card.quotas.filter((r) => !hiddenSet.has(getQuotaRowKey(r)));
            const hiddenRows = card.quotas.filter((r) => hiddenSet.has(getQuotaRowKey(r)));
            const showHidden = Boolean(expandedHiddenCards[card.connectionId]);
            const rowsToRender = showHidden ? card.quotas : visibleRows;
            const subtitle =
              card.email && card.email !== card.providerName ? card.email : card.displayName;

            return (
              <div
                key={card.connectionId}
                className={`rounded-xl border border-border bg-card/85 p-4 space-y-3 transition-opacity ${
                  !card.isActive ? "opacity-65" : ""
                }`}
              >
                {/* Card Header */}
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-2.5 min-w-0 flex-1">
                    <CardProviderIcon
                      iconFile={card.iconFile}
                      textIcon={card.textIcon}
                      color={card.providerColor}
                      name={card.providerName}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5 min-w-0">
                        <h4 className="text-sm font-semibold text-foreground truncate">
                          {card.providerName}
                        </h4>
                        {card.plan && (
                          <span className="shrink-0 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-400">
                            {card.plan}
                          </span>
                        )}
                      </div>
                      {editingId === card.connectionId ? (
                        <div className="flex items-center gap-1 mt-1">
                          <input
                            type="text"
                            value={editingLabel}
                            onChange={(e) => setEditingLabel(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") void handleSaveRename(card);
                              if (e.key === "Escape") setEditingId(null);
                            }}
                            autoFocus
                            className="h-6 flex-1 min-w-0 rounded border border-border bg-background px-1.5 text-xs text-foreground"
                          />
                          <Button
                            size="sm"
                            className="h-6 px-2 text-[11px]"
                            onClick={() => void handleSaveRename(card)}
                          >
                            Save
                          </Button>
                          <button
                            type="button"
                            onClick={() => setEditingId(null)}
                            className="text-muted-foreground hover:text-foreground"
                          >
                            <X className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      ) : (
                        <p className="text-xs text-muted-foreground truncate mt-0.5">{subtitle}</p>
                      )}
                    </div>
                  </div>

                  {/* Card Actions */}
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      title="Refresh quota"
                      disabled={refreshingCardId === card.connectionId}
                      onClick={() => void handleRefreshCard(card)}
                      className="h-7 w-7 inline-flex items-center justify-center rounded-md border border-border/70 text-muted-foreground hover:text-foreground hover:bg-muted/60"
                    >
                      <RefreshCw
                        className={`h-3.5 w-3.5 ${
                          refreshingCardId === card.connectionId ? "animate-spin" : ""
                        }`}
                      />
                    </button>
                    <button
                      type="button"
                      title="Rename account"
                      onClick={() => {
                        setEditingId(card.connectionId);
                        setEditingLabel(card.displayName || card.email || card.providerName);
                      }}
                      className="h-7 w-7 inline-flex items-center justify-center rounded-md border border-border/70 text-muted-foreground hover:text-foreground hover:bg-muted/60"
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      title="Delete account"
                      onClick={() => void handleDeleteCard(card)}
                      className="h-7 w-7 inline-flex items-center justify-center rounded-md border border-border/70 text-rose-400 hover:bg-rose-500/10"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                    <div className="pl-1">
                      <Switch
                        checked={card.isActive}
                        onCheckedChange={(checked) => void handleToggleCardActive(card, checked)}
                      />
                    </div>
                  </div>
                </div>

                {/* Quota Count + Hidden Toggle */}
                <div className="flex items-center justify-between text-[11px] text-muted-foreground border-b border-border/50 pb-2">
                  <span>
                    {visibleRows.length} {visibleRows.length === 1 ? "quota" : "quotas"}
                  </span>
                  {hiddenRows.length > 0 && (
                    <button
                      type="button"
                      onClick={() =>
                        setExpandedHiddenCards((prev) => ({
                          ...prev,
                          [card.connectionId]: !prev[card.connectionId],
                        }))
                      }
                      className="inline-flex items-center gap-1 text-[11px] text-primary hover:underline"
                    >
                      <Eye className="h-3 w-3" />
                      <span>
                        {showHidden
                          ? "Hide hidden rows"
                          : `Show ${hiddenRows.length} hidden`}
                      </span>
                    </button>
                  )}
                </div>

                {/* Quota Rows */}
                {!card.usageSupported ? (
                  <p className="text-xs text-muted-foreground py-1">
                    Usage quota endpoint is not exposed by {card.providerName}.
                  </p>
                ) : card.errorMessage && rowsToRender.length === 0 ? (
                  <div className="flex items-start gap-1.5 rounded-lg bg-rose-500/10 border border-rose-500/20 px-2.5 py-2 text-xs text-rose-400">
                    <AlertCircle className="h-3.5 w-3.5 shrink-0 mt-0.5" />
                    <span className="break-words">{card.errorMessage}</span>
                  </div>
                ) : rowsToRender.length === 0 ? (
                  <p className="text-xs text-muted-foreground py-1">
                    {card.message || "Tap refresh to fetch live quota metrics."}
                  </p>
                ) : (
                  <div className="space-y-2.5">
                    {rowsToRender.map((row, idx) => {
                      const rowKey = getQuotaRowKey(row);
                      const isRowHidden = hiddenSet.has(rowKey);
                      const tone = getQuotaTone(row);
                      const pct = computeRemainingPct(row);
                      const noFinite = isNoFiniteQuota(row);
                      const countdown = row.expiresAt
                        ? formatResetCountdown(row.expiresAt, nowMs, "expires in ")
                        : formatResetCountdown(row.resetAt, nowMs, "in ");
                      const hasCounts =
                        typeof row.total === "number" && Number.isFinite(row.total) && row.total > 0;

                      return (
                        <div
                          key={`${rowKey}-${idx}`}
                          className={`flex items-center gap-2.5 text-xs ${
                            isRowHidden ? "opacity-55" : ""
                          }`}
                        >
                          {/* Dot + Label */}
                          <div className="flex items-center gap-2 min-w-0 w-[124px] sm:w-[140px] shrink-0">
                            <span
                              className={`h-2 w-2 rounded-full shrink-0 ${TONE_DOT_CLASSES[tone]}`}
                            />
                            <span
                              className="font-medium text-foreground truncate"
                              title={row.name}
                            >
                              {row.name}
                            </span>
                          </div>

                          {/* Middle: Progress Bar + Used/Total + % */}
                          <div className="flex-1 min-w-0">
                            {noFinite ? (
                              <span className="text-[11px] text-muted-foreground">
                                {row.unlimited ? "No finite quota reported" : "0 / 0"}
                              </span>
                            ) : row.displayValue ? (
                              <div className="flex items-center justify-between gap-2">
                                <span className={`font-medium ${TONE_TEXT_CLASSES[tone]}`}>
                                  {row.displayValue}
                                </span>
                                {pct !== null && (
                                  <span className={`font-semibold ${TONE_TEXT_CLASSES[tone]}`}>
                                    {pct}%
                                  </span>
                                )}
                              </div>
                            ) : (
                              <div className="space-y-1">
                                <div className="h-1.5 w-full rounded-full bg-muted overflow-hidden">
                                  <div
                                    className={`h-full rounded-full transition-all duration-300 ${TONE_BAR_CLASSES[tone]}`}
                                    style={{ width: `${Math.max(0, Math.min(100, pct ?? 0))}%` }}
                                  />
                                </div>
                                <div className="flex items-center justify-between text-[11px] leading-none">
                                  <span className="text-muted-foreground truncate">
                                    {hasCounts
                                      ? `${formatQuotaNumber(row.used)} / ${formatQuotaNumber(row.total)}${row.unit ? ` ${row.unit}` : ""}`
                                      : row.subtitle || ""}
                                  </span>
                                  {pct !== null && (
                                    <span
                                      className={`font-semibold tabular-nums ${TONE_TEXT_CLASSES[tone]}`}
                                    >
                                      {pct}%
                                    </span>
                                  )}
                                </div>
                              </div>
                            )}
                          </div>

                          {/* Right: Reset Countdown + Hide Eye */}
                          <div className="flex items-center gap-1.5 shrink-0">
                            <span className="text-[11px] text-muted-foreground tabular-nums text-right min-w-[54px]">
                              {countdown}
                            </span>
                            <button
                              type="button"
                              title={isRowHidden ? "Show quota row" : "Hide quota row"}
                              onClick={() =>
                                void handleToggleQuotaRowHidden(card, row, !isRowHidden)
                              }
                              className="p-1 rounded text-muted-foreground/70 hover:text-foreground hover:bg-muted/60"
                            >
                              {isRowHidden ? (
                                <Eye className="h-3.5 w-3.5" />
                              ) : (
                                <EyeOff className="h-3.5 w-3.5" />
                              )}
                            </button>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}

                {card.errorMessage && rowsToRender.length > 0 && (
                  <div className="text-[11px] text-amber-400/90 pt-1">
                    Last refresh note: {card.errorMessage}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
