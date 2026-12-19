/**
 * Typed RPC client and pure formatting helpers for AndroidCode's
 * Model OAuth & Quota Tracker settings (`ac-daemon::ModelOAuthManager`).
 */

export interface OAuthModelSpec {
  id: string;
  name: string;
}

export interface ModelOAuthConnection {
  id: string;
  providerId: string;
  authType: "oauth" | "apikey" | "cookie" | string;
  displayName: string;
  email: string;
  accountId: string;
  plan: string;
  metadata: Record<string, unknown>;
  isActive: boolean;
  priority: number;
  testStatus: "active" | "error" | "untested" | string;
  lastError: string;
  lastErrorCode: string;
  lastErrorType: string;
  lastErrorAtMs: number | null;
  expiresAtMs: number | null;
  lastTestedAtMs: number | null;
  createdAtMs: number;
  updatedAtMs: number;
  hasSecret: boolean;
  providerProfileId: string;
}

export interface OAuthProviderSummary {
  id: string;
  alias: string;
  name: string;
  color: string;
  textIcon: string;
  iconFile: string | null;
  category: string;
  priority: number;
  flowType: string;
  fixedPort: number | null;
  callbackPath: string;
  authModes: string[];
  hasFree: boolean;
  usageSupported: boolean;
  executionMode: string;
  supportsDirectChat: boolean;
  apiFormat: string;
  defaultModel: string;
  models: OAuthModelSpec[];
  totalCount: number;
  activeCount: number;
  disabledCount: number;
  errorCount: number;
  hasConnections: boolean;
  allDisabled: boolean;
  lastErrorTag: string | null;
  connections: ModelOAuthConnection[];
}

export interface ListProvidersResponse {
  totalProviders: number;
  connectedProviders: number;
  totalConnections: number;
  providers: OAuthProviderSummary[];
}

export interface OAuthStartOptions {
  region?: string;
  startUrl?: string;
  authMethod?: string;
  clientId?: string;
  clientSecret?: string;
  stage?: string;
}

export interface OAuthStartResult {
  sessionId: string;
  state: string;
  providerId: string;
  flowType: string;
  authUrl: string | null;
  verificationUri: string | null;
  verificationUriComplete: string | null;
  userCode: string | null;
  intervalSec: number;
  expiresInSec: number;
  redirectUri: string | null;
  supportsManualCode: boolean;
  supportsManualUrl: boolean;
}

export interface OAuthPollResult {
  status: "pending" | "completed" | "failed";
  slowDown?: boolean;
  connection?: ModelOAuthConnection;
  error?: string;
}

export interface TestConnectionResult {
  ok: boolean;
  connectionId: string;
  providerId: string;
  latencyMs: number;
  message: string;
  connection: ModelOAuthConnection;
}

export interface TestAllResult {
  total: number;
  passed: number;
  failed: number;
  results: TestConnectionResult[];
}

export interface QuotaRow {
  name: string;
  quotaKey?: string;
  used?: number;
  total?: number;
  remaining?: number;
  remainingPercentage?: number | null;
  unlimited?: boolean;
  resetAt?: string | null;
  expiresAt?: string | null;
  isCreditBalance?: boolean;
  displayValue?: string;
  unit?: string;
  subtitle?: string;
}

export interface QuotaCard {
  connectionId: string;
  providerId: string;
  providerName: string;
  providerColor: string;
  textIcon: string;
  iconFile: string | null;
  usageSupported: boolean;
  displayName: string;
  email: string;
  accountId: string;
  plan: string;
  isActive: boolean;
  testStatus: string;
  lastError: string;
  quotas: QuotaRow[];
  hiddenQuotaKeys: string[];
  message: string;
  errorMessage: string;
  fetchedAtMs: number | null;
  nextAllowedAtMs: number | null;
  isDepleted: boolean;
  minRemainingPct: number | null;
}

export interface QuotasResponse {
  cards: QuotaCard[];
  prefs: Record<string, string>;
  serverTimeMs: number;
}

export interface BulkToggleResult {
  action: "turnOffEmpty" | "turnOnAvailable";
  updatedCount: number;
  connectionIds: string[];
}

declare global {
  interface Window {
    __androidCodeExtensionsCall?: <T = unknown>(method: string, payload?: unknown) => Promise<T>;
  }
}

export async function callModelOAuthRpc<T>(method: string, payload?: unknown): Promise<T> {
  const fn = typeof window !== "undefined" ? window.__androidCodeExtensionsCall : undefined;
  if (!fn) {
    throw new Error("AndroidCode Core bridge is reconnecting...");
  }
  return fn<T>(method, payload ?? {});
}

export function openOAuthBrowser(authUrl: string): boolean {
  const bridge = (
    window as unknown as {
      AndroidCodeBridge?: {
        openOAuthCustomTab?: (url: string) => boolean;
        openExternal?: (url: string) => void;
      };
    }
  ).AndroidCodeBridge;

  if (bridge?.openOAuthCustomTab) {
    return bridge.openOAuthCustomTab(authUrl);
  }
  if (bridge?.openExternal) {
    bridge.openExternal(authUrl);
    return true;
  }
  window.open(authUrl, "_blank", "noopener,noreferrer");
  return true;
}

export function isDevicePollFlow(flowType: string): boolean {
  return (
    flowType === "device_code" ||
    flowType === "kiro_device" ||
    flowType === "kilocode_device" ||
    flowType === "codebuddy_state" ||
    flowType === "glm_cli_poll" ||
    flowType === "grok_cli_session" ||
    flowType === "muse_poll" ||
    flowType === "cursor_poll"
  );
}

export function providerIconSrc(iconFile: string | null | undefined): string | null {
  if (!iconFile) return null;
  const clean = iconFile.replace(/^\/+/, "");
  return `./providers/${clean}`;
}

export function getQuotaRowKey(row: QuotaRow): string {
  return (row.quotaKey || row.name || "quota").trim();
}

export function computeRemainingPct(row: QuotaRow): number | null {
  if (row.unlimited) return null;
  if (typeof row.remainingPercentage === "number" && Number.isFinite(row.remainingPercentage)) {
    return Math.max(0, Math.min(100, Math.round(row.remainingPercentage)));
  }
  const total = typeof row.total === "number" && Number.isFinite(row.total) ? row.total : 0;
  const used = typeof row.used === "number" && Number.isFinite(row.used) ? row.used : 0;
  if (total <= 0) return null;
  return Math.max(0, Math.min(100, Math.round(((total - used) / total) * 100)));
}

export function isNoFiniteQuota(row: QuotaRow): boolean {
  if (row.unlimited) return true;
  const pct = computeRemainingPct(row);
  const total = typeof row.total === "number" ? row.total : 0;
  const used = typeof row.used === "number" ? row.used : 0;
  return pct === null && total <= 0 && used <= 0 && !row.displayValue;
}

export type QuotaTone = "green" | "yellow" | "red" | "blue" | "gray";

export function getQuotaTone(row: QuotaRow): QuotaTone {
  if (row.isCreditBalance) return "blue";
  if (isNoFiniteQuota(row)) return "gray";
  const pct = computeRemainingPct(row);
  if (pct === null) return "gray";
  if (pct > 70) return "green";
  if (pct >= 30) return "yellow";
  return "red";
}

export function formatResetCountdown(
  resetAt: string | null | undefined,
  nowMs: number,
  prefix = "in ",
): string {
  if (!resetAt) return "-";
  const targetMs = Date.parse(resetAt);
  if (!Number.isFinite(targetMs)) return "-";
  const diffMs = targetMs - nowMs;
  if (diffMs <= 0) return "Resetting...";
  const totalMins = Math.floor(diffMs / 60_000);
  if (totalMins < 1) return `${prefix}< 1m`;
  const days = Math.floor(totalMins / 1440);
  const hours = Math.floor((totalMins % 1440) / 60);
  const mins = totalMins % 60;
  const parts: string[] = [];
  if (days > 0) parts.push(`${days}d`);
  if (hours > 0 || days > 0) parts.push(`${hours}h`);
  parts.push(`${mins}m`);
  return `${prefix}${parts.join(" ")}`;
}

export function formatQuotaNumber(n: number | undefined): string {
  if (typeof n !== "number" || !Number.isFinite(n)) return "0";
  if (Math.abs(n - Math.round(n)) < 0.005) {
    return Math.round(n).toLocaleString("en-US");
  }
  return n.toLocaleString("en-US", { maximumFractionDigits: 2 });
}

export const modelOAuthApi = {
  listProviders: () => callModelOAuthRpc<ListProvidersResponse>("modelOAuth.listProviders"),
  listConnections: (providerId?: string) =>
    callModelOAuthRpc<{ connections: ModelOAuthConnection[] }>(
      "modelOAuth.listConnections",
      providerId ? { providerId } : {},
    ),
  startAuth: (providerId: string, options?: OAuthStartOptions) =>
    callModelOAuthRpc<OAuthStartResult>("modelOAuth.startAuth", { providerId, options }),
  pollAuth: (sessionId: string) =>
    callModelOAuthRpc<OAuthPollResult>("modelOAuth.pollAuth", { sessionId }),
  completeAuthManual: (sessionId: string, input: string) =>
    callModelOAuthRpc<{ status: string; connection: ModelOAuthConnection }>(
      "modelOAuth.completeAuthManual",
      { sessionId, input },
    ),
  connectDirect: (params: {
    providerId: string;
    authType: "apikey" | "cookie" | "refresh_token";
    secret: string;
    displayName?: string;
    email?: string;
    metadata?: Record<string, unknown>;
  }) =>
    callModelOAuthRpc<{ connection: ModelOAuthConnection }>("modelOAuth.connectDirect", params),
  cancelAuth: (sessionId: string) =>
    callModelOAuthRpc<{ cancelled: boolean }>("modelOAuth.cancelAuth", { sessionId }),
  updateConnection: (params: {
    connectionId: string;
    displayName?: string;
    isActive?: boolean;
    priority?: number;
  }) =>
    callModelOAuthRpc<{ connection: ModelOAuthConnection }>("modelOAuth.updateConnection", params),
  toggleProvider: (providerId: string, active: boolean) =>
    callModelOAuthRpc<{ providerId: string; active: boolean; updatedCount: number }>(
      "modelOAuth.toggleProvider",
      { providerId, active },
    ),
  deleteConnection: (connectionId: string) =>
    callModelOAuthRpc<{ deleted: boolean; connectionId: string }>("modelOAuth.deleteConnection", {
      connectionId,
    }),
  testConnection: (connectionId: string) =>
    callModelOAuthRpc<TestConnectionResult>("modelOAuth.testConnection", { connectionId }),
  testAll: (providerId?: string) =>
    callModelOAuthRpc<TestAllResult>("modelOAuth.testAll", providerId ? { providerId } : {}),
  getQuotas: () => callModelOAuthRpc<QuotasResponse>("modelOAuth.getQuotas"),
  refreshQuota: (connectionId: string, force = true) =>
    callModelOAuthRpc<{ connectionId: string; ok?: boolean; throttled?: boolean; error?: string }>(
      "modelOAuth.refreshQuota",
      { connectionId, force },
    ),
  refreshAllQuotas: (force = false) =>
    callModelOAuthRpc<QuotasResponse>("modelOAuth.refreshAllQuotas", { force }),
  setQuotaVisibility: (connectionId: string, quotaKey: string, hidden: boolean) =>
    callModelOAuthRpc<{ connectionId: string; quotaKey: string; hidden: boolean }>(
      "modelOAuth.setQuotaVisibility",
      { connectionId, quotaKey, hidden },
    ),
  bulkToggleByQuota: (action: "turnOffEmpty" | "turnOnAvailable") =>
    callModelOAuthRpc<BulkToggleResult>("modelOAuth.bulkToggleByQuota", { action }),
  setPrefs: (prefs: Record<string, string | boolean | number>) =>
    callModelOAuthRpc<{ prefs: Record<string, string> }>("modelOAuth.setPrefs", { prefs }),
};
