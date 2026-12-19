import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  ArrowLeft,
  Check,
  CheckCircle2,
  ChevronRight,
  Copy,
  ExternalLink,
  Eye,
  EyeOff,
  Gauge,
  KeyRound,
  Loader2,
  PauseCircle,
  Pencil,
  Play,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button.js";
import { Switch } from "@/components/ui/switch.js";
import { toast } from "@/components/ui/toast.js";
import { setPendingSettingsSectionIntent } from "@/lib/settingsNavigation.js";
import {
  isDevicePollFlow,
  modelOAuthApi,
  openOAuthBrowser,
  providerIconSrc,
  type ModelOAuthConnection,
  type OAuthProviderSummary,
  type OAuthStartOptions,
  type OAuthStartResult,
  type TestAllResult,
} from "./model-oauth/modelOAuthRpc.js";

type ProviderFilter = "all" | "connected" | "unconnected" | "error";
type ConnectTab = "oauth" | "direct";

const AWS_REGIONS = [
  "us-east-1",
  "us-west-2",
  "eu-west-1",
  "eu-central-1",
  "ap-southeast-1",
  "ap-northeast-1",
];

function ProviderLogo({
  iconFile,
  textIcon,
  color,
  name,
  size = "md",
}: {
  iconFile: string | null;
  textIcon: string;
  color: string;
  name: string;
  size?: "sm" | "md" | "lg";
}) {
  const [imgFailed, setImgFailed] = useState(false);
  const src = providerIconSrc(iconFile);
  const boxClass =
    size === "lg"
      ? "h-10 w-10 rounded-xl"
      : size === "sm"
        ? "h-7 w-7 rounded-lg"
        : "h-9 w-9 rounded-lg";
  const imgClass = size === "lg" ? "h-6 w-6" : size === "sm" ? "h-4 w-4" : "h-5 w-5";

  return (
    <div
      className={`${boxClass} shrink-0 flex items-center justify-center border border-border/60 bg-muted/40 overflow-hidden`}
      style={!src || imgFailed ? { backgroundColor: `${color}22`, borderColor: `${color}44` } : undefined}
    >
      {src && !imgFailed ? (
        <img
          src={src}
          alt={name}
          className={`${imgClass} object-contain`}
          loading="lazy"
          onError={() => setImgFailed(true)}
        />
      ) : (
        <span className="text-[11px] font-bold tracking-tight" style={{ color }}>
          {textIcon}
        </span>
      )}
    </div>
  );
}

const toastSuccess = (msg: string) => toast(msg, { variant: "success" });
const toastError = (msg: string) => toast(msg, { variant: "warning" });
const toastInfo = (msg: string) => toast(msg, { variant: "info" });
const toastWarning = (msg: string) => toast(msg, { variant: "warning" });

export function ModelOAuthSection() {
  const [providers, setProviders] = useState<OAuthProviderSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState<ProviderFilter>("all");
  const [selectedProviderId, setSelectedProviderId] = useState<string | null>(null);

  // Test All state
  const [testingAll, setTestingAll] = useState(false);
  const [testAllResult, setTestAllResult] = useState<TestAllResult | null>(null);
  const [testingConnId, setTestingConnId] = useState<string | null>(null);
  const [togglingProviderId, setTogglingProviderId] = useState<string | null>(null);

  // Inline rename state
  const [editingConnId, setEditingConnId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState("");

  // Connect flow state inside selected provider detail view
  const [connectTab, setConnectTab] = useState<ConnectTab>("oauth");
  const [startingAuth, setStartingAuth] = useState(false);
  const [activeSession, setActiveSession] = useState<OAuthStartResult | null>(null);
  const [pollStatusMsg, setPollStatusMsg] = useState<string | null>(null);
  const [manualInput, setManualInput] = useState("");
  const [submittingManual, setSubmittingManual] = useState(false);
  const [showManualBox, setShowManualBox] = useState(false);
  const [copiedCode, setCopiedCode] = useState(false);

  // Kiro / AWS Quick options
  const [awsRegion, setAwsRegion] = useState("us-east-1");
  const [kiroAuthMethod, setKiroAuthMethod] = useState<"builder-id" | "idc">("builder-id");
  const [kiroStartUrl, setKiroStartUrl] = useState("");

  // Direct import (cookie / API key / refresh token) state
  const [directAuthType, setDirectAuthType] = useState<"cookie" | "apikey" | "refresh_token">(
    "apikey",
  );
  const [directSecret, setDirectSecret] = useState("");
  const [showDirectSecret, setShowDirectSecret] = useState(false);
  const [directDisplayName, setDirectDisplayName] = useState("");
  const [directEmail, setDirectEmail] = useState("");
  const [connectingDirect, setConnectingDirect] = useState(false);

  const pollTimerRef = useRef<number | null>(null);

  const stopPolling = useCallback(() => {
    if (pollTimerRef.current !== null) {
      window.clearTimeout(pollTimerRef.current);
      pollTimerRef.current = null;
    }
  }, []);

  const loadProviders = useCallback(async (silent = false) => {
    if (silent) {
      setRefreshing(true);
    } else {
      setLoading(true);
    }
    setErrorMsg(null);
    try {
      const res = await modelOAuthApi.listProviders();
      setProviders(res.providers ?? []);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void loadProviders(false);
    const onUpdated = () => {
      void loadProviders(true);
    };
    window.addEventListener("androidcode:oauth-completed", onUpdated);
    window.addEventListener("androidcode:model-oauth-updated", onUpdated);
    return () => {
      window.removeEventListener("androidcode:oauth-completed", onUpdated);
      window.removeEventListener("androidcode:model-oauth-updated", onUpdated);
    };
  }, [loadProviders]);

  const selectedProvider = useMemo(
    () => providers.find((p) => p.id === selectedProviderId) ?? null,
    [providers, selectedProviderId],
  );

  // Reset connect panel defaults when switching selected provider
  useEffect(() => {
    stopPolling();
    setActiveSession(null);
    setPollStatusMsg(null);
    setManualInput("");
    setDirectSecret("");
    setDirectDisplayName("");
    setDirectEmail("");
    setEditingConnId(null);
    if (!selectedProvider) return;
    if (selectedProvider.flowType === "web_cookie") {
      setConnectTab("direct");
      setDirectAuthType("cookie");
    } else {
      setConnectTab("oauth");
      setDirectAuthType(selectedProvider.authModes.includes("cookie") ? "cookie" : "apikey");
    }
    setShowManualBox(selectedProvider.id === "claude");
  }, [selectedProvider?.id, stopPolling]);

  // Live poll loop for active OAuth / Device-Code session
  useEffect(() => {
    if (!activeSession) {
      stopPolling();
      return;
    }
    let cancelled = false;
    let currentIntervalMs = Math.max(2000, (activeSession.intervalSec || 2) * 1000);

    const tick = async () => {
      if (cancelled) return;
      try {
        const res = await modelOAuthApi.pollAuth(activeSession.sessionId);
        if (cancelled) return;
        if (res.status === "completed") {
          stopPolling();
          setActiveSession(null);
          setPollStatusMsg(null);
          toastSuccess(
            `Connected ${res.connection?.displayName || selectedProvider?.name || "account"}`,
          );
          await loadProviders(true);
          return;
        }
        if (res.status === "failed") {
          stopPolling();
          setActiveSession(null);
          setPollStatusMsg(null);
          toastError(res.error || "Authorization failed");
          return;
        }
        if (res.slowDown) {
          currentIntervalMs = Math.min(10_000, currentIntervalMs + 2000);
        }
      } catch {
        // Keep polling on transient local bridge hiccups
      }
      if (!cancelled) {
        pollTimerRef.current = window.setTimeout(tick, currentIntervalMs);
      }
    };

    pollTimerRef.current = window.setTimeout(tick, currentIntervalMs);

    const onReturnFromBrowser = () => {
      if (!cancelled) {
        void tick();
      }
    };
    window.addEventListener("androidcode:oauth-completed", onReturnFromBrowser);
    window.addEventListener("androidcode:model-oauth-updated", onReturnFromBrowser);
    return () => {
      cancelled = true;
      stopPolling();
      window.removeEventListener("androidcode:oauth-completed", onReturnFromBrowser);
      window.removeEventListener("androidcode:model-oauth-updated", onReturnFromBrowser);
    };
  }, [activeSession, loadProviders, selectedProvider?.name, stopPolling]);

  const totalConnected = useMemo(
    () => providers.reduce((acc, p) => acc + p.activeCount, 0),
    [providers],
  );

  const filteredProviders = useMemo(() => {
    const q = search.trim().toLowerCase();
    return providers.filter((p) => {
      if (filter === "connected" && p.activeCount === 0) return false;
      if (filter === "unconnected" && p.totalCount > 0) return false;
      if (filter === "error" && p.errorCount === 0) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.id.toLowerCase().includes(q) ||
        p.alias.toLowerCase().includes(q)
      );
    });
  }, [providers, search, filter]);

  const handleToggleProvider = async (provider: OAuthProviderSummary, nextActive: boolean) => {
    setTogglingProviderId(provider.id);
    try {
      await modelOAuthApi.toggleProvider(provider.id, nextActive);
      toastSuccess(
        nextActive ? `Enabled ${provider.name}` : `Disabled ${provider.name}`,
      );
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to toggle provider");
    } finally {
      setTogglingProviderId(null);
    }
  };

  const handleTestAll = async () => {
    setTestingAll(true);
    setTestAllResult(null);
    try {
      const res = await modelOAuthApi.testAll();
      setTestAllResult(res);
      if (res.total === 0) {
        toastInfo("No active OAuth connections to test");
      } else if (res.failed === 0) {
        toastSuccess(`All ${res.passed}/${res.total} connections verified`);
      } else {
        toastWarning(`${res.passed} passed, ${res.failed} failed`);
      }
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Test All failed");
    } finally {
      setTestingAll(false);
    }
  };

  const handleTestConnection = async (connId: string) => {
    setTestingConnId(connId);
    try {
      const res = await modelOAuthApi.testConnection(connId);
      if (res.ok) {
        toastSuccess(`${res.message} (${res.latencyMs}ms)`);
      } else {
        toastError(res.message || "Connection test failed");
      }
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Test failed");
    } finally {
      setTestingConnId(null);
    }
  };

  const handleStartAuth = async (provider: OAuthProviderSummary) => {
    setStartingAuth(true);
    setPollStatusMsg(null);
    try {
      const options: OAuthStartOptions = {};
      if (provider.id === "kiro") {
        options.region = awsRegion;
        options.authMethod = kiroAuthMethod;
        if (kiroAuthMethod === "idc" && kiroStartUrl.trim()) {
          options.startUrl = kiroStartUrl.trim();
        }
      } else if (provider.id === "aws-quick") {
        options.region = awsRegion;
      }
      const res = await modelOAuthApi.startAuth(provider.id, options);
      setActiveSession(res);
      const launchUrl = res.verificationUriComplete || res.authUrl || res.verificationUri;
      if (isDevicePollFlow(res.flowType)) {
        setPollStatusMsg(
          res.userCode
            ? "Copy the code below, open the verification page, and sign in."
            : "Open the verification page and sign in. Waiting for confirmation...",
        );
        if (launchUrl && !res.userCode) {
          openOAuthBrowser(launchUrl);
        }
      } else {
        setPollStatusMsg(
          provider.id === "claude"
            ? "Sign in in the browser, copy the authorization code, and paste it below."
            : "Complete sign-in in the browser. You will be returned to AndroidCode automatically.",
        );
        if (launchUrl) {
          openOAuthBrowser(launchUrl);
        }
      }
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to start OAuth sign-in");
    } finally {
      setStartingAuth(false);
    }
  };

  const handleCancelAuth = async () => {
    if (!activeSession) return;
    const sid = activeSession.sessionId;
    stopPolling();
    setActiveSession(null);
    setPollStatusMsg(null);
    try {
      await modelOAuthApi.cancelAuth(sid);
    } catch {
      // ignore cancel cleanup failure
    }
  };

  const handleSubmitManual = async () => {
    if (!activeSession || !manualInput.trim()) return;
    setSubmittingManual(true);
    try {
      const res = await modelOAuthApi.completeAuthManual(
        activeSession.sessionId,
        manualInput.trim(),
      );
      stopPolling();
      setActiveSession(null);
      setManualInput("");
      setPollStatusMsg(null);
      toastSuccess(`Connected ${res.connection.displayName}`);
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to complete sign-in");
    } finally {
      setSubmittingManual(false);
    }
  };

  const handleConnectDirect = async (provider: OAuthProviderSummary) => {
    if (!directSecret.trim()) {
      toastError("Please enter a credential value");
      return;
    }
    setConnectingDirect(true);
    try {
      const res = await modelOAuthApi.connectDirect({
        providerId: provider.id,
        authType: directAuthType,
        secret: directSecret.trim(),
        displayName: directDisplayName.trim() || undefined,
        email: directEmail.trim() || undefined,
      });
      setDirectSecret("");
      setDirectDisplayName("");
      setDirectEmail("");
      toastSuccess(`Connected ${res.connection.displayName}`);
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to connect credential");
    } finally {
      setConnectingDirect(false);
    }
  };

  const handleSaveRename = async (conn: ModelOAuthConnection) => {
    const next = editingName.trim();
    if (!next || next === conn.displayName) {
      setEditingConnId(null);
      return;
    }
    try {
      await modelOAuthApi.updateConnection({ connectionId: conn.id, displayName: next });
      toastSuccess("Account renamed");
      setEditingConnId(null);
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Rename failed");
    }
  };

  const handleToggleConnection = async (conn: ModelOAuthConnection, active: boolean) => {
    try {
      await modelOAuthApi.updateConnection({ connectionId: conn.id, isActive: active });
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to update connection");
    }
  };

  const handleDeleteConnection = async (conn: ModelOAuthConnection) => {
    try {
      await modelOAuthApi.deleteConnection(conn.id);
      toastSuccess(`Removed ${conn.displayName}`);
      await loadProviders(true);
    } catch (err) {
      toastError(err instanceof Error ? err.message : "Failed to remove connection");
    }
  };

  const handleCopyCode = async (code: string) => {
    try {
      await navigator.clipboard.writeText(code);
      setCopiedCode(true);
      toastSuccess("Code copied");
      window.setTimeout(() => setCopiedCode(false), 1800);
    } catch {
      toastError("Unable to copy to clipboard");
    }
  };

  // --------------------------------------------------------------------------
  // Provider Detail & Connect Sub-view
  // --------------------------------------------------------------------------
  if (selectedProvider) {
    const supportsOAuth = selectedProvider.flowType !== "web_cookie";
    const supportsDirect =
      selectedProvider.flowType === "web_cookie" ||
      selectedProvider.authModes.includes("apikey") ||
      selectedProvider.authModes.includes("cookie") ||
      selectedProvider.authModes.includes("refresh_token") ||
      selectedProvider.id === "kiro" ||
      selectedProvider.id === "cursor" ||
      selectedProvider.id === "devin" ||
      selectedProvider.id === "glm" ||
      selectedProvider.id === "kimi" ||
      selectedProvider.id === "xai";

    return (
      <div className="space-y-4">
        {/* Top back bar */}
        <div className="flex items-center justify-between gap-2">
          <button
            type="button"
            onClick={() => {
              void handleCancelAuth();
              setSelectedProviderId(null);
            }}
            className="inline-flex items-center gap-1.5 text-sm font-medium text-muted-foreground hover:text-foreground transition-colors"
          >
            <ArrowLeft className="h-4 w-4" />
            <span>Back to OAuth Providers</span>
          </button>
          <Button
            variant="outline"
            size="sm"
            onClick={() => setPendingSettingsSectionIntent("quotaTracker")}
            className="h-8 gap-1.5 text-xs"
          >
            <Gauge className="h-3.5 w-3.5" />
            <span>Quota Tracker</span>
          </Button>
        </div>

        {/* Provider Header Card */}
        <div className="rounded-xl border border-border bg-card/80 p-4 space-y-3">
          <div className="flex items-start justify-between gap-3">
            <div className="flex items-center gap-3 min-w-0">
              <ProviderLogo
                iconFile={selectedProvider.iconFile}
                textIcon={selectedProvider.textIcon}
                color={selectedProvider.color}
                name={selectedProvider.name}
                size="lg"
              />
              <div className="min-w-0">
                <h3 className="text-base font-semibold text-foreground truncate">
                  {selectedProvider.name}
                </h3>
                <div className="flex flex-wrap items-center gap-1.5 mt-1">
                  {selectedProvider.supportsDirectChat ? (
                    <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-medium text-emerald-400">
                      <ShieldCheck className="h-3 w-3" />
                      Direct Chat & Keystore
                    </span>
                  ) : (
                    <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2 py-0.5 text-[11px] font-medium text-amber-400">
                      Auth & Quota Sync
                    </span>
                  )}
                  {selectedProvider.usageSupported && (
                    <span className="inline-flex items-center gap-1 rounded-full bg-sky-500/15 px-2 py-0.5 text-[11px] font-medium text-sky-400">
                      <Gauge className="h-3 w-3" />
                      Live Quota
                    </span>
                  )}
                  {selectedProvider.hasFree && (
                    <span className="rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground">
                      Free Tier
                    </span>
                  )}
                </div>
              </div>
            </div>
            {selectedProvider.hasConnections && (
              <Switch
                checked={!selectedProvider.allDisabled}
                disabled={togglingProviderId === selectedProvider.id}
                onCheckedChange={(checked) => void handleToggleProvider(selectedProvider, checked)}
              />
            )}
          </div>

          {!selectedProvider.supportsDirectChat && (
            <p className="text-xs text-muted-foreground bg-muted/40 rounded-lg px-3 py-2 border border-border/60">
              This provider uses an IDE-proprietary transport protocol. Connecting it tracks account
              health and live quotas in Quota Tracker while keeping all tokens hardware-encrypted in
              Android Keystore.
            </p>
          )}
        </div>

        {/* Connected Accounts List */}
        {selectedProvider.connections.length > 0 && (
          <div className="rounded-xl border border-border bg-card/80 p-4 space-y-3">
            <div className="flex items-center justify-between">
              <h4 className="text-sm font-semibold text-foreground">
                Connected Accounts ({selectedProvider.connections.length})
              </h4>
            </div>
            <div className="space-y-2.5">
              {selectedProvider.connections.map((conn) => (
                <div
                  key={conn.id}
                  className={`rounded-lg border border-border/80 bg-background/60 p-3 space-y-2 ${
                    !conn.isActive ? "opacity-65" : ""
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="min-w-0 flex-1">
                      {editingConnId === conn.id ? (
                        <div className="flex items-center gap-1.5">
                          <input
                            type="text"
                            value={editingName}
                            onChange={(e) => setEditingName(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") void handleSaveRename(conn);
                              if (e.key === "Escape") setEditingConnId(null);
                            }}
                            autoFocus
                            className="h-7 flex-1 min-w-0 rounded-md border border-border bg-background px-2 text-xs text-foreground"
                          />
                          <Button
                            size="sm"
                            className="h-7 px-2 text-xs"
                            onClick={() => void handleSaveRename(conn)}
                          >
                            Save
                          </Button>
                          <Button
                            size="sm"
                            variant="ghost"
                            className="h-7 px-1.5"
                            onClick={() => setEditingConnId(null)}
                          >
                            <X className="h-3.5 w-3.5" />
                          </Button>
                        </div>
                      ) : (
                        <div className="flex items-center gap-2 min-w-0">
                          <span className="text-sm font-medium text-foreground truncate">
                            {conn.displayName}
                          </span>
                          {conn.plan && (
                            <span className="shrink-0 rounded-md bg-muted px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground">
                              {conn.plan}
                            </span>
                          )}
                          <span className="shrink-0 rounded-md border border-border px-1.5 py-0.5 text-[10px] uppercase text-muted-foreground">
                            {conn.authType}
                          </span>
                        </div>
                      )}
                      {conn.email && conn.email !== conn.displayName && (
                        <p className="text-xs text-muted-foreground truncate mt-0.5">{conn.email}</p>
                      )}
                    </div>

                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        title="Test connection"
                        disabled={testingConnId === conn.id}
                        onClick={() => void handleTestConnection(conn.id)}
                        className="h-7 w-7 inline-flex items-center justify-center rounded-md border border-border/70 text-muted-foreground hover:text-foreground hover:bg-muted/60"
                      >
                        {testingConnId === conn.id ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <RefreshCw className="h-3.5 w-3.5" />
                        )}
                      </button>
                      <button
                        type="button"
                        title="Rename"
                        onClick={() => {
                          setEditingConnId(conn.id);
                          setEditingName(conn.displayName);
                        }}
                        className="h-7 w-7 inline-flex items-center justify-center rounded-md border border-border/70 text-muted-foreground hover:text-foreground hover:bg-muted/60"
                      >
                        <Pencil className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        title="Remove account"
                        onClick={() => void handleDeleteConnection(conn)}
                        className="h-7 w-7 inline-flex items-center justify-center rounded-md border border-border/70 text-rose-400 hover:bg-rose-500/10"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                      <div className="pl-1">
                        <Switch
                          checked={conn.isActive}
                          onCheckedChange={(checked) => void handleToggleConnection(conn, checked)}
                        />
                      </div>
                    </div>
                  </div>

                  {conn.testStatus === "error" && conn.lastError && (
                    <div className="flex items-start gap-1.5 rounded-md bg-rose-500/10 border border-rose-500/20 px-2.5 py-1.5 text-xs text-rose-400">
                      <AlertCircle className="h-3.5 w-3.5 shrink-0 mt-0.5" />
                      <span className="break-words">{conn.lastError}</span>
                    </div>
                  )}
                </div>
              ))}
            </div>
          </div>
        )}

        {/* Connect / Add Account Panel */}
        <div className="rounded-xl border border-border bg-card/80 p-4 space-y-4">
          <div className="flex items-center justify-between gap-2">
            <h4 className="text-sm font-semibold text-foreground">
              {selectedProvider.connections.length > 0 ? "Add Another Account" : "Connect Account"}
            </h4>
            {supportsOAuth && supportsDirect && (
              <div className="inline-flex rounded-lg border border-border bg-muted/40 p-0.5 text-xs">
                <button
                  type="button"
                  onClick={() => setConnectTab("oauth")}
                  className={`rounded-md px-2.5 py-1 font-medium transition-colors ${
                    connectTab === "oauth"
                      ? "bg-background text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  OAuth Sign-In
                </button>
                <button
                  type="button"
                  onClick={() => setConnectTab("direct")}
                  className={`rounded-md px-2.5 py-1 font-medium transition-colors ${
                    connectTab === "direct"
                      ? "bg-background text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground"
                  }`}
                >
                  API Key / Token
                </button>
              </div>
            )}
          </div>

          {connectTab === "oauth" && supportsOAuth ? (
            <div className="space-y-3">
              {/* Optional AWS region / Kiro IDC controls */}
              {!activeSession && (selectedProvider.id === "kiro" || selectedProvider.id === "aws-quick") && (
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 rounded-lg border border-border/70 bg-muted/20 p-3">
                  <label className="space-y-1 text-xs">
                    <span className="text-muted-foreground">AWS Region</span>
                    <select
                      value={awsRegion}
                      onChange={(e) => setAwsRegion(e.target.value)}
                      className="w-full h-8 rounded-md border border-border bg-background px-2 text-xs text-foreground"
                    >
                      {AWS_REGIONS.map((r) => (
                        <option key={r} value={r}>
                          {r}
                        </option>
                      ))}
                    </select>
                  </label>
                  {selectedProvider.id === "kiro" && (
                    <label className="space-y-1 text-xs">
                      <span className="text-muted-foreground">Login Method</span>
                      <select
                        value={kiroAuthMethod}
                        onChange={(e) =>
                          setKiroAuthMethod(e.target.value as "builder-id" | "idc")
                        }
                        className="w-full h-8 rounded-md border border-border bg-background px-2 text-xs text-foreground"
                      >
                        <option value="builder-id">AWS Builder ID</option>
                        <option value="idc">IAM Identity Center (SSO)</option>
                      </select>
                    </label>
                  )}
                  {selectedProvider.id === "kiro" && kiroAuthMethod === "idc" && (
                    <label className="space-y-1 text-xs sm:col-span-2">
                      <span className="text-muted-foreground">IAM Identity Center Start URL</span>
                      <input
                        type="url"
                        placeholder="https://d-xxxxxxxxxx.awsapps.com/start"
                        value={kiroStartUrl}
                        onChange={(e) => setKiroStartUrl(e.target.value)}
                        className="w-full h-8 rounded-md border border-border bg-background px-2.5 text-xs text-foreground"
                      />
                    </label>
                  )}
                </div>
              )}

              {!activeSession ? (
                <Button
                  className="w-full h-10 gap-2 font-medium"
                  disabled={startingAuth}
                  onClick={() => void handleStartAuth(selectedProvider)}
                >
                  {startingAuth ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <KeyRound className="h-4 w-4" />
                  )}
                  <span>Connect with {selectedProvider.name}</span>
                </Button>
              ) : (
                <div className="rounded-lg border border-primary/30 bg-primary/5 p-3.5 space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2 text-xs font-medium text-foreground">
                      <Loader2 className="h-4 w-4 animate-spin text-primary shrink-0" />
                      <span>{pollStatusMsg || "Waiting for authorization..."}</span>
                    </div>
                    <Button
                      size="sm"
                      variant="ghost"
                      className="h-7 px-2 text-xs text-muted-foreground"
                      onClick={() => void handleCancelAuth()}
                    >
                      Cancel
                    </Button>
                  </div>

                  {/* Device Code Display */}
                  {activeSession.userCode && (
                    <div className="flex items-center justify-between gap-2 rounded-lg border border-border bg-background px-3.5 py-2.5">
                      <div>
                        <p className="text-[11px] text-muted-foreground">Verification Code</p>
                        <p className="font-mono text-lg font-bold tracking-widest text-foreground">
                          {activeSession.userCode}
                        </p>
                      </div>
                      <Button
                        size="sm"
                        variant="outline"
                        className="h-8 gap-1.5 text-xs"
                        onClick={() => void handleCopyCode(activeSession.userCode || "")}
                      >
                        {copiedCode ? (
                          <Check className="h-3.5 w-3.5 text-emerald-400" />
                        ) : (
                          <Copy className="h-3.5 w-3.5" />
                        )}
                        <span>{copiedCode ? "Copied" : "Copy"}</span>
                      </Button>
                    </div>
                  )}

                  {/* Re-open / Open Verification Page button */}
                  {(activeSession.verificationUriComplete ||
                    activeSession.authUrl ||
                    activeSession.verificationUri) && (
                    <Button
                      variant="secondary"
                      className="w-full h-9 gap-1.5 text-xs"
                      onClick={() => {
                        const target =
                          activeSession.verificationUriComplete ||
                          activeSession.authUrl ||
                          activeSession.verificationUri;
                        if (target) openOAuthBrowser(target);
                      }}
                    >
                      <ExternalLink className="h-3.5 w-3.5" />
                      <span>
                        {activeSession.userCode ? "Open Verification Page" : "Re-open Browser"}
                      </span>
                    </Button>
                  )}

                  {/* Manual callback paste (always shown for Claude, collapsible fallback for loopback flows) */}
                  {(activeSession.supportsManualCode || activeSession.supportsManualUrl) && (
                    <div className="space-y-2 pt-1 border-t border-border/60">
                      {selectedProvider.id !== "claude" && (
                        <button
                          type="button"
                          onClick={() => setShowManualBox((v) => !v)}
                          className="text-xs text-muted-foreground hover:text-foreground underline underline-offset-2"
                        >
                          {showManualBox
                            ? "Hide manual callback paste"
                            : "Browser didn't redirect back? Paste callback URL or code"}
                        </button>
                      )}
                      {(showManualBox || selectedProvider.id === "claude") && (
                        <div className="flex flex-col sm:flex-row gap-2">
                          <input
                            type="text"
                            value={manualInput}
                            onChange={(e) => setManualInput(e.target.value)}
                            placeholder={
                              selectedProvider.id === "claude"
                                ? "Paste code#state from console.anthropic.com..."
                                : "Paste full callback URL or authorization code..."
                            }
                            className="h-9 flex-1 rounded-md border border-border bg-background px-2.5 text-xs text-foreground"
                          />
                          <Button
                            size="sm"
                            className="h-9 px-3 text-xs shrink-0"
                            disabled={submittingManual || !manualInput.trim()}
                            onClick={() => void handleSubmitManual()}
                          >
                            {submittingManual ? (
                              <Loader2 className="h-3.5 w-3.5 animate-spin" />
                            ) : (
                              "Complete"
                            )}
                          </Button>
                        </div>
                      )}
                    </div>
                  )}
                </div>
              )}
            </div>
          ) : (
            <div className="space-y-3">
              {selectedProvider.flowType !== "web_cookie" && (
                <div className="flex flex-wrap gap-1.5 text-xs">
                  {(["apikey", "refresh_token", "cookie"] as const).map((mode) => (
                    <button
                      key={mode}
                      type="button"
                      onClick={() => setDirectAuthType(mode)}
                      className={`rounded-md border px-2.5 py-1 font-medium transition-colors ${
                        directAuthType === mode
                          ? "border-primary bg-primary/10 text-foreground"
                          : "border-border text-muted-foreground hover:text-foreground"
                      }`}
                    >
                      {mode === "apikey"
                        ? "API Key / Token"
                        : mode === "refresh_token"
                          ? "Refresh Token"
                          : "Web Cookie"}
                    </button>
                  ))}
                </div>
              )}

              <div className="space-y-1.5">
                <label className="text-xs text-muted-foreground">
                  {directAuthType === "cookie"
                    ? selectedProvider.id === "claude-web"
                      ? "Cookie header containing sessionKey=... from claude.ai"
                      : selectedProvider.id === "gemini-web"
                        ? "Cookie header containing __Secure-1PSID=... from gemini.google.com"
                        : "Session Cookie"
                    : directAuthType === "refresh_token"
                      ? "OAuth Refresh Token"
                      : `${selectedProvider.name} API Key / Access Token`}
                </label>
                <div className="relative">
                  <input
                    type={showDirectSecret ? "text" : "password"}
                    value={directSecret}
                    onChange={(e) => setDirectSecret(e.target.value)}
                    placeholder={
                      directAuthType === "cookie"
                        ? selectedProvider.id === "claude-web"
                          ? "sessionKey=..."
                          : "__Secure-1PSID=..."
                        : "Paste credential..."
                    }
                    className="h-9 w-full rounded-md border border-border bg-background pl-3 pr-9 text-xs text-foreground"
                  />
                  <button
                    type="button"
                    onClick={() => setShowDirectSecret((v) => !v)}
                    className="absolute right-2 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground"
                  >
                    {showDirectSecret ? (
                      <EyeOff className="h-4 w-4" />
                    ) : (
                      <Eye className="h-4 w-4" />
                    )}
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                <input
                  type="text"
                  value={directDisplayName}
                  onChange={(e) => setDirectDisplayName(e.target.value)}
                  placeholder="Account label (optional)"
                  className="h-9 rounded-md border border-border bg-background px-3 text-xs text-foreground"
                />
                <input
                  type="email"
                  value={directEmail}
                  onChange={(e) => setDirectEmail(e.target.value)}
                  placeholder="Email (optional)"
                  className="h-9 rounded-md border border-border bg-background px-3 text-xs text-foreground"
                />
              </div>

              <Button
                className="w-full h-9 text-xs font-medium"
                disabled={connectingDirect || !directSecret.trim()}
                onClick={() => void handleConnectDirect(selectedProvider)}
              >
                {connectingDirect ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin mr-1.5" />
                ) : null}
                Save to Android Keystore & Connect
              </Button>
            </div>
          )}
        </div>

        {/* Supported Models Preview */}
        {selectedProvider.models.length > 0 && (
          <div className="rounded-xl border border-border bg-card/60 p-4 space-y-2">
            <h4 className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              Available Models ({selectedProvider.models.length})
            </h4>
            <div className="flex flex-wrap gap-1.5">
              {selectedProvider.models.slice(0, 18).map((m) => (
                <span
                  key={m.id}
                  className="rounded-md border border-border/70 bg-background/70 px-2 py-0.5 text-[11px] font-mono text-foreground/85"
                >
                  {m.id}
                </span>
              ))}
              {selectedProvider.models.length > 18 && (
                <span className="rounded-md bg-muted px-2 py-0.5 text-[11px] text-muted-foreground">
                  +{selectedProvider.models.length - 18} more
                </span>
              )}
            </div>
          </div>
        )}
      </div>
    );
  }

  // --------------------------------------------------------------------------
  // Main 32-Provider OAuth Grid View (matches Screenshot 1)
  // --------------------------------------------------------------------------
  return (
    <div className="space-y-4">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-2.5">
        <div className="flex items-center gap-2">
          <h3 className="text-base font-semibold text-foreground">OAuth Providers</h3>
          <span className="inline-flex h-5 min-w-[22px] items-center justify-center rounded-full bg-muted px-2 text-xs font-semibold text-muted-foreground">
            {providers.length}
          </span>
          {totalConnected > 0 && (
            <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-xs font-medium text-emerald-400">
              <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
              {totalConnected} Active
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            onClick={() => setPendingSettingsSectionIntent("quotaTracker")}
            className="h-8 gap-1.5 text-xs"
          >
            <Gauge className="h-3.5 w-3.5" />
            <span>Quota Tracker</span>
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={testingAll || totalConnected === 0}
            onClick={() => void handleTestAll()}
            className="h-8 gap-1.5 text-xs"
          >
            {testingAll ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Play className="h-3.5 w-3.5" />
            )}
            <span>Test All</span>
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={refreshing}
            onClick={() => void loadProviders(true)}
            className="h-8 w-8 p-0"
            title="Refresh"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? "animate-spin" : ""}`} />
          </Button>
        </div>
      </div>

      {/* Test All Results Summary Banner */}
      {testAllResult && (
        <div className="rounded-xl border border-border bg-card/90 p-3 space-y-2">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-xs font-medium">
              {testAllResult.failed === 0 ? (
                <CheckCircle2 className="h-4 w-4 text-emerald-400" />
              ) : (
                <AlertCircle className="h-4 w-4 text-amber-400" />
              )}
              <span>
                Test All complete: {testAllResult.passed} passed, {testAllResult.failed} failed
              </span>
            </div>
            <button
              type="button"
              onClick={() => setTestAllResult(null)}
              className="text-muted-foreground hover:text-foreground"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
          {testAllResult.results.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {testAllResult.results.map((r) => (
                <span
                  key={r.connectionId}
                  className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] ${
                    r.ok
                      ? "bg-emerald-500/15 text-emerald-400"
                      : "bg-rose-500/15 text-rose-400"
                  }`}
                >
                  <span>{r.connection?.displayName || r.providerId}</span>
                  <span className="opacity-75">
                    {r.ok ? `${r.latencyMs}ms` : r.message.slice(0, 42)}
                  </span>
                </span>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Search + Filter Pills */}
      <div className="flex flex-col sm:flex-row gap-2">
        <div className="relative flex-1">
          <Search className="h-3.5 w-3.5 text-muted-foreground absolute left-3 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search OAuth providers..."
            className="h-9 w-full rounded-lg border border-border bg-background pl-8 pr-3 text-xs text-foreground placeholder:text-muted-foreground focus:outline-none focus:ring-1 focus:ring-ring"
          />
        </div>
        <div className="flex items-center gap-1 overflow-x-auto pb-0.5">
          {(
            [
              ["all", "All"],
              ["connected", "Connected"],
              ["unconnected", "Available"],
              ["error", "Errors"],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setFilter(id)}
              className={`h-8 shrink-0 rounded-lg border px-2.5 text-xs font-medium transition-colors ${
                filter === id
                  ? "border-primary bg-primary/15 text-foreground"
                  : "border-border bg-card/60 text-muted-foreground hover:text-foreground"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {/* Loading / Error / Grid */}
      {loading ? (
        <div className="flex items-center justify-center py-12 text-muted-foreground gap-2 text-sm">
          <Loader2 className="h-4 w-4 animate-spin" />
          <span>Loading OAuth providers...</span>
        </div>
      ) : errorMsg ? (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 p-4 text-xs text-rose-400 flex items-center justify-between gap-3">
          <span>{errorMsg}</span>
          <Button size="sm" variant="outline" onClick={() => void loadProviders(false)}>
            Retry
          </Button>
        </div>
      ) : filteredProviders.length === 0 ? (
        <div className="rounded-xl border border-border bg-card/60 py-10 text-center text-xs text-muted-foreground">
          No OAuth providers match your filter.
        </div>
      ) : (
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
          {filteredProviders.map((provider) => {
            const isDimmed = provider.allDisabled;
            return (
              <div
                key={provider.id}
                role="button"
                tabIndex={0}
                onClick={() => setSelectedProviderId(provider.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    setSelectedProviderId(provider.id);
                  }
                }}
                className={`group flex items-center justify-between gap-2.5 rounded-xl border border-border bg-card/80 px-3 py-2.5 text-left transition-all hover:border-foreground/25 hover:bg-card cursor-pointer ${
                  isDimmed ? "opacity-65" : ""
                }`}
              >
                <div className="flex items-center gap-2.5 min-w-0 flex-1">
                  <ProviderLogo
                    iconFile={provider.iconFile}
                    textIcon={provider.textIcon}
                    color={provider.color}
                    name={provider.name}
                  />
                  <div className="min-w-0 flex-1">
                    <p className="text-[13px] font-semibold text-foreground truncate">
                      {provider.name}
                    </p>
                    <div className="mt-0.5 flex flex-wrap items-center gap-1">
                      {provider.errorCount > 0 ? (
                        <span className="inline-flex items-center gap-1 rounded-full bg-rose-500/15 px-2 py-0.5 text-[11px] font-medium text-rose-400">
                          <span className="h-1.5 w-1.5 rounded-full bg-rose-400" />
                          {provider.errorCount} Error
                          {provider.lastErrorTag ? ` (${provider.lastErrorTag})` : ""}
                        </span>
                      ) : provider.activeCount > 0 ? (
                        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[11px] font-medium text-emerald-400">
                          <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                          {provider.activeCount} Connected
                        </span>
                      ) : provider.allDisabled ? (
                        <span className="inline-flex items-center gap-1 rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
                          <PauseCircle className="h-3 w-3" />
                          Disabled
                        </span>
                      ) : (
                        <span className="text-[11px] text-muted-foreground">No connections</span>
                      )}
                    </div>
                  </div>
                </div>

                <div
                  className="shrink-0 flex items-center"
                  onClick={(e) => e.stopPropagation()}
                >
                  {provider.hasConnections ? (
                    <Switch
                      checked={!provider.allDisabled}
                      disabled={togglingProviderId === provider.id}
                      onCheckedChange={(checked) => void handleToggleProvider(provider, checked)}
                    />
                  ) : (
                    <span className="inline-flex items-center gap-0.5 text-xs text-muted-foreground group-hover:text-primary transition-colors">
                      <span className="hidden group-hover:inline text-[11px] font-medium">
                        Connect
                      </span>
                      <ChevronRight className="h-4 w-4" />
                    </span>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
