import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowUpRight,
  Blocks,
  Check,
  Clock,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  Lock,
  Plus,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { Switch } from "@/components/ui/switch.js";
import { toast } from "@/components/ui/toast.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { ConnectorBrandIcon } from "./ConnectorBrandIcons.js";

type ConnectorRisk = "read" | "write" | "external" | "money";
type ConnectorCategory =
  | "on_device"
  | "social"
  | "google"
  | "microsoft"
  | "productivity"
  | "communication"
  | "design"
  | "developer"
  | "data_business";

interface ConnectorItem {
  id: string;
  name: string;
  category: ConnectorCategory;
  kind: "on_device" | "google_workspace_mcp" | "microsoft_graph" | "social_api" | "remote_mcp";
  authMode: "none" | "mcp_oauth" | "google_oauth" | "microsoft_oauth" | "api_key";
  descriptionEn: string;
  descriptionVi: string;
  iconKey: string;
  accentColor: string;
  endpointUrl: string;
  defaultScopes: string[];
  requiredAndroidPermissions: string[];
  missingAndroidPermissions: string[];
  defaultRisk: ConnectorRisk;
  sideloadOnly: boolean;
  availableOnBuild: boolean;
  bundleGroup: string | null;
  featured: boolean;
  enabled: boolean;
  authStatus: "disconnected" | "connected" | "needs_auth" | "error";
  accountLabel: string;
  clientId: string;
  hasToken: boolean;
  toolCount: number;
  custom: boolean;
}

interface CatalogResponse {
  connectedCount: number;
  totalCount: number;
  auditCount: number;
  isSideloadBuild: boolean;
  redirectUri: string;
  connectors: ConnectorItem[];
}

interface AuditEntry {
  id: number;
  ts_ms: number;
  session_id: string;
  connector_id: string;
  tool_name: string;
  risk: ConnectorRisk;
  tainted: boolean;
  args_redacted: string;
  args_sha256: string;
  decision: string;
  result: string;
  duration_ms: number;
}

interface RegistryServerItem {
  name: string;
  description: string;
  endpointUrl: string;
  version: string;
}

interface StartOAuthResponse {
  state: string;
  connectorId: string;
  authUrl: string;
  redirectUri: string;
}

interface PollOAuthResponse {
  state: string;
  connectorId?: string;
  status: "pending" | "succeeded" | "failed" | "expired";
  error?: string;
  accountLabel?: string;
}

type ActiveTab = "apps" | "registry" | "audit";

declare global {
  interface Window {
    __androidCodeExtensionsCall?: <T = unknown>(method: string, payload?: unknown) => Promise<T>;
  }
}

const ON_DEVICE_LOCALIZED_NAMES: Record<string, { en: string; vi: string }> = {
  "android.calendar": { en: "Device Calendar", vi: "Lịch trên máy" },
  "android.contacts": { en: "Contacts", vi: "Danh bạ" },
  "android.alarm": { en: "Alarms & Timers", vi: "Báo thức & Hẹn giờ" },
  "android.location": { en: "GPS Location", vi: "Vị trí GPS" },
  "android.maps": { en: "Google Maps", vi: "Google Maps" },
  "android.youtube": { en: "YouTube", vi: "YouTube" },
  "android.phone": { en: "Phone & SMS", vi: "Điện thoại & SMS" },
  "android.clipboard": { en: "Clipboard & Share", vi: "Bộ nhớ tạm & Chia sẻ" },
  "android.device": { en: "Device & Battery", vi: "Thiết bị & Pin" },
  "android.intent": { en: "Maps, Share & SMS", vi: "Bản đồ, Chia sẻ & SMS" },
  "android.notifications": { en: "Notifications & Reply", vi: "Thông báo & Trả lời nhanh" },
  "android.media": { en: "Media Player", vi: "Trình phát nhạc" },
  "android.ui": { en: "UI Automation", vi: "Tự động hóa giao diện" },
  "android.whatsapp": { en: "WhatsApp", vi: "WhatsApp" },
  "android.messenger": { en: "Messenger", vi: "Messenger" },
  "android.zalo": { en: "Zalo", vi: "Zalo" },
  "android.tiktok": { en: "TikTok", vi: "TikTok" },
  "android.spotify": { en: "Spotify", vi: "Spotify" },
};

function tokenPlaceholderForConnector(item: ConnectorItem, isVi: boolean): string {
  switch (item.id) {
    case "social.telegram":
      return isVi ? "Dán Bot Token từ @BotFather (vd: 123456:ABC...)" : "Paste Bot Token from @BotFather (e.g. 123456:ABC...)";
    case "social.discord":
      return isVi ? "Dán Discord Bot Token hoặc Bearer Token…" : "Paste Discord Bot Token or Bearer token…";
    case "social.x":
      return isVi ? "Dán X (Twitter) API v2 Bearer Token…" : "Paste X (Twitter) API v2 Bearer token…";
    case "social.facebook":
    case "social.instagram":
    case "social.threads":
      return isVi ? "Dán Meta Graph API Access Token…" : "Paste Meta Graph API access token…";
    case "social.linkedin":
      return isVi ? "Dán LinkedIn OAuth Access Token…" : "Paste LinkedIn OAuth access token…";
    default:
      return isVi ? "Dán Personal Access Token hoặc API Key…" : "Paste Personal Access Token or API key…";
  }
}

function localizedConnectorName(item: ConnectorItem, isVi: boolean): string {
  const mapped = ON_DEVICE_LOCALIZED_NAMES[item.id];
  if (mapped) return isVi ? mapped.vi : mapped.en;
  return item.name;
}

async function callConnectorsRpc<T>(method: string, payload?: unknown): Promise<T> {
  const fn = typeof window !== "undefined" ? window.__androidCodeExtensionsCall : undefined;
  if (!fn) {
    throw new Error("AndroidCode Core bridge is reconnecting…");
  }
  return fn<T>(method, payload ?? {});
}

function requestNativePermissions(permissions: string[]): Promise<Record<string, boolean>> {
  return new Promise((resolve) => {
    const bridge = (window as unknown as {
      AndroidCodeBridge?: {
        requestAndroidPermissions?: (csv: string, cbId: string) => void;
      };
    }).AndroidCodeBridge;
    if (!bridge?.requestAndroidPermissions || permissions.length === 0) {
      resolve({});
      return;
    }
    const cbId = `perm_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
    const prev = (window as unknown as { __androidCodeResolveCallback?: (id: string, val: unknown) => void })
      .__androidCodeResolveCallback;

    const timer = window.setTimeout(() => resolve({}), 60_000);
    const wrapped = (id: string, val: unknown) => {
      if (id === cbId) {
        window.clearTimeout(timer);
        if (prev) {
          (window as unknown as { __androidCodeResolveCallback?: typeof prev }).__androidCodeResolveCallback = prev;
        }
        try {
          resolve(typeof val === "string" ? (JSON.parse(val) as Record<string, boolean>) : {});
        } catch {
          resolve({});
        }
        return;
      }
      prev?.(id, val);
    };
    (window as unknown as { __androidCodeResolveCallback?: typeof wrapped }).__androidCodeResolveCallback = wrapped;
    bridge.requestAndroidPermissions(permissions.join(","), cbId);
  });
}

function openOAuthBrowser(authUrl: string): boolean {
  const bridge = (window as unknown as {
    AndroidCodeBridge?: {
      openOAuthCustomTab?: (url: string) => boolean;
      openExternal?: (url: string) => void;
    };
  }).AndroidCodeBridge;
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

function RiskBadge({ risk, tainted, isVi }: { risk: ConnectorRisk; tainted?: boolean; isVi: boolean }) {
  const styles: Record<ConnectorRisk, string> = {
    read: "bg-emerald-500/12 text-emerald-400 border-emerald-500/25",
    write: "bg-sky-500/12 text-sky-400 border-sky-500/25",
    external: "bg-amber-500/12 text-amber-400 border-amber-500/25",
    money: "bg-rose-500/12 text-rose-400 border-rose-500/25",
  };
  const labels: Record<ConnectorRisk, string> = {
    read: isVi ? "Chỉ đọc" : "Read only",
    write: isVi ? "Đọc & ghi" : "Read & write",
    external: isVi ? "Gửi ra ngoài" : "External action",
    money: isVi ? "Bảo vệ sinh trắc" : "High privilege",
  };
  return (
    <span className="inline-flex items-center gap-1.5">
      <span className={`inline-flex items-center rounded-full border px-2.5 py-0.5 text-[11px] font-medium ${styles[risk]}`}>
        {labels[risk]}
      </span>
      {tainted ? (
        <span className="inline-flex items-center rounded-full border border-rose-500/35 bg-rose-500/12 px-2 py-0.5 text-[10px] font-semibold text-rose-400">
          Taint guard
        </span>
      ) : null}
    </span>
  );
}

export function AppConnectorsSection() {
  const { locale } = useZCodeIntl();
  const isVi =
    String(locale || "").toLowerCase().startsWith("vi") ||
    (typeof navigator !== "undefined" && String(navigator.language || "").toLowerCase().startsWith("vi"));

  const [activeTab, setActiveTab] = useState<ActiveTab>("apps");
  const [catalog, setCatalog] = useState<CatalogResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedCategory, setSelectedCategory] = useState<"all" | "connected" | ConnectorCategory>("all");

  // Modals
  const [detailConnector, setDetailConnector] = useState<ConnectorItem | null>(null);
  const [detailNotice, setDetailNotice] = useState<string | null>(null);
  const [bundleModal, setBundleModal] = useState<"google_workspace" | "microsoft_365" | null>(null);
  const [bundleSelection, setBundleSelection] = useState<string[]>([]);
  const [bundleClientId, setBundleClientId] = useState("");
  const [bundleNotice, setBundleNotice] = useState<string | null>(null);
  const [customModalOpen, setCustomModalOpen] = useState(false);
  const [customName, setCustomName] = useState("");
  const [customUrl, setCustomUrl] = useState("");
  const [customToken, setCustomToken] = useState("");

  // OAuth live polling state
  const [pendingOAuth, setPendingOAuth] = useState<StartOAuthResponse | null>(null);
  const [oauthBusy, setOauthBusy] = useState(false);
  const [manualToken, setManualToken] = useState("");
  const [showManualBox, setShowManualBox] = useState(false);

  // Registry tab
  const [registryQuery, setRegistryQuery] = useState("");
  const [registryLoading, setRegistryLoading] = useState(false);
  const [registryResults, setRegistryResults] = useState<RegistryServerItem[]>([]);
  const [registryError, setRegistryError] = useState<string | null>(null);

  // Audit Log tab
  const [auditEntries, setAuditEntries] = useState<AuditEntry[]>([]);
  const [auditLoading, setAuditLoading] = useState(false);
  const [auditFilter, setAuditFilter] = useState("");

  const pollTimerRef = useRef<number | null>(null);

  const loadCatalog = useCallback(async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const res = await callConnectorsRpc<CatalogResponse>("connectors.listCatalog");
      setCatalog(res);
      setDetailConnector((prev) =>
        prev ? res.connectors.find((c) => c.id === prev.id) ?? prev : null,
      );
    } catch (err) {
      if (!silent) {
        toast.error(
          err instanceof Error
            ? err.message
            : isVi
              ? "Không tải được danh sách ứng dụng"
              : "Unable to load connectors",
        );
      }
    } finally {
      if (!silent) setLoading(false);
    }
  }, [isVi]);

  const loadAuditLog = useCallback(async (filterId = "") => {
    setAuditLoading(true);
    try {
      const res = await callConnectorsRpc<{ entries: AuditEntry[] }>("connectors.listAuditLog", {
        connectorId: filterId || undefined,
        limit: 120,
      });
      setAuditEntries(res.entries ?? []);
    } catch {
      setAuditEntries([]);
    } finally {
      setAuditLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadCatalog();
    const onUpdated = () => {
      void loadCatalog(true);
    };
    const onOAuthDone = () => {
      void loadCatalog(true);
    };
    window.addEventListener("androidcode:connectors-updated", onUpdated);
    window.addEventListener("androidcode:oauth-completed", onOAuthDone);
    return () => {
      window.removeEventListener("androidcode:connectors-updated", onUpdated);
      window.removeEventListener("androidcode:oauth-completed", onOAuthDone);
    };
  }, [loadCatalog]);

  useEffect(() => {
    if (activeTab === "audit") {
      void loadAuditLog(auditFilter);
    }
  }, [activeTab, auditFilter, loadAuditLog]);

  // Poll pending OAuth flow smoothly until user completes sign-in in Chrome Custom Tab
  useEffect(() => {
    if (!pendingOAuth) return;
    let cancelled = false;
    const poll = async () => {
      if (cancelled) return;
      try {
        const res = await callConnectorsRpc<PollOAuthResponse>("connectors.pollOAuth", {
          state: pendingOAuth.state,
        });
        if (cancelled) return;
        if (res.status === "succeeded") {
          setPendingOAuth(null);
          setOauthBusy(false);
          setBundleModal(null);
          setDetailNotice(null);
          toast.success(
            res.accountLabel
              ? isVi
                ? `Đã kết nối (${res.accountLabel})`
                : `Connected (${res.accountLabel})`
              : isVi
                ? "Đã kết nối và lưu khóa trong Android Keystore"
                : "Connected and saved in Android Keystore",
          );
          await loadCatalog(true);
          return;
        }
        if (res.status === "failed" || res.status === "expired") {
          setPendingOAuth(null);
          setOauthBusy(false);
          const errText =
            res.error || (isVi ? "Xác thực OAuth không thành công" : "OAuth sign-in did not complete");
          setDetailNotice(errText);
          setBundleNotice(errText);
          toast.error(errText);
          return;
        }
      } catch {
        // Keep polling while returning from Custom Tab
      }
      pollTimerRef.current = window.setTimeout(poll, 1000);
    };
    pollTimerRef.current = window.setTimeout(poll, 800);
    return () => {
      cancelled = true;
      if (pollTimerRef.current != null) {
        window.clearTimeout(pollTimerRef.current);
      }
    };
  }, [pendingOAuth, loadCatalog, isVi]);

  const openDetailModal = useCallback((item: ConnectorItem) => {
    setDetailConnector(item);
    setDetailNotice(null);
    setShowManualBox(item.authMode === "api_key");
    setManualToken("");
  }, []);

  const cancelPendingOAuth = useCallback(() => {
    if (pollTimerRef.current != null) {
      window.clearTimeout(pollTimerRef.current);
      pollTimerRef.current = null;
    }
    setOauthBusy(false);
    setPendingOAuth(null);
  }, []);

  const handleToggleOnDevice = async (item: ConnectorItem, nextEnabled: boolean) => {
    if (nextEnabled && item.missingAndroidPermissions.length > 0) {
      await requestNativePermissions(item.missingAndroidPermissions);
    }
    try {
      const updated = await callConnectorsRpc<CatalogResponse>("connectors.toggle", {
        connectorId: item.id,
        enabled: nextEnabled,
      });
      setCatalog(updated);
      setDetailConnector((prev) =>
        prev && prev.id === item.id ? updated.connectors.find((c) => c.id === item.id) ?? prev : prev,
      );
      const label = localizedConnectorName(item, isVi);
      toast.success(
        nextEnabled
          ? isVi
            ? `Đã bật ${label}`
            : `Enabled ${label}`
          : isVi
            ? `Đã tắt ${label}`
            : `Disabled ${label}`,
      );
    } catch (err) {
      toast.error(
        err instanceof Error
          ? err.message
          : isVi
            ? "Không cập nhật được trạng thái"
            : "Could not update connector",
      );
    }
  };

  const handleStartSingleOAuth = async (item: ConnectorItem, customClientId?: string) => {
    setDetailNotice(null);
    setOauthBusy(true);
    try {
      const started = await callConnectorsRpc<StartOAuthResponse>("connectors.startOAuth", {
        connectorId: item.id,
        endpointUrl: item.endpointUrl,
        clientId: customClientId?.trim() || undefined,
      });
      setPendingOAuth(started);
      openOAuthBrowser(started.authUrl);
    } catch (err) {
      setOauthBusy(false);
      const msg = err instanceof Error ? err.message : String(err);
      if (
        msg.includes("Dynamic Client Registration") ||
        msg.includes("pre-registered Client ID") ||
        msg.includes("API key") ||
        msg.includes("No RFC 9728")
      ) {
        setShowManualBox(true);
        setDetailNotice(
          isVi
            ? `${item.name} chưa mở đăng ký OAuth tự động — hãy dán Personal Access Token / API Key bên dưới để kết nối ngay.`
            : `${item.name} requires a Personal Access Token or API key. Paste your token below to connect directly.`,
        );
      } else if (
        msg.includes("Client ID") ||
        msg.includes("GOOGLE_CLIENT_ID") ||
        msg.includes("MICROSOFT_CLIENT_ID")
      ) {
        if (item.bundleGroup === "google_workspace" || item.bundleGroup === "microsoft_365") {
          openBundleSheet(item.bundleGroup as "google_workspace" | "microsoft_365", item.id);
        } else {
          setShowManualBox(true);
          setDetailNotice(msg);
        }
      } else {
        setDetailNotice(msg);
      }
    }
  };

  const openBundleSheet = (group: "google_workspace" | "microsoft_365", preselectId?: string) => {
    const groupItems = (catalog?.connectors ?? []).filter((c) => c.bundleGroup === group);
    const defaults = preselectId
      ? Array.from(new Set([preselectId, ...groupItems.filter((c) => c.featured).map((c) => c.id)]))
      : groupItems.filter((c) => c.featured || c.enabled).map((c) => c.id);
    setBundleSelection(defaults.length > 0 ? defaults : groupItems.map((c) => c.id));
    const existingCid = groupItems.find((c) => c.clientId)?.clientId ?? "";
    setBundleClientId(existingCid);
    setBundleNotice(null);
    setBundleModal(group);
  };

  const handleStartBundleOAuth = async () => {
    if (!bundleModal || bundleSelection.length === 0) return;
    setBundleNotice(null);
    setOauthBusy(true);
    try {
      const started = await callConnectorsRpc<StartOAuthResponse>("connectors.startOAuth", {
        connectorId: bundleModal,
        selectedConnectorIds: bundleSelection,
        clientId: bundleClientId.trim() || undefined,
      });
      setPendingOAuth(started);
      openOAuthBrowser(started.authUrl);
    } catch (err) {
      setOauthBusy(false);
      setBundleNotice(
        err instanceof Error
          ? err.message
          : isVi
            ? "Vui lòng nhập Client ID trước khi xác thực"
            : "Enter your OAuth Client ID to authorize",
      );
    }
  };

  const handleConnectManualToken = async () => {
    if (!detailConnector || !manualToken.trim()) return;
    try {
      const updated = await callConnectorsRpc<CatalogResponse>("connectors.connectManual", {
        connectorId: detailConnector.id,
        token: manualToken.trim(),
        accountLabel: "Token / API Key",
      });
      setCatalog(updated);
      setDetailConnector(updated.connectors.find((c) => c.id === detailConnector.id) ?? null);
      setDetailNotice(null);
      setManualToken("");
      setShowManualBox(false);
      toast.success(
        isVi
          ? `Đã kết nối ${detailConnector.name} và mã hóa khóa trong Android Keystore`
          : `Connected ${detailConnector.name} (stored in Android Keystore)`,
      );
    } catch (err) {
      setDetailNotice(err instanceof Error ? err.message : isVi ? "Lỗi lưu khóa" : "Failed to save token");
    }
  };

  const handleDisconnect = async (item: ConnectorItem) => {
    try {
      const updated = await callConnectorsRpc<CatalogResponse>("connectors.disconnect", {
        connectorId: item.id,
      });
      setCatalog(updated);
      setDetailConnector((prev) =>
        prev && prev.id === item.id ? updated.connectors.find((c) => c.id === item.id) ?? null : prev,
      );
      const label = localizedConnectorName(item, isVi);
      toast.success(isVi ? `Đã ngắt kết nối ${label}` : `Disconnected ${label}`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : isVi ? "Lỗi ngắt kết nối" : "Disconnect failed");
    }
  };

  const handleAddCustomMcp = async () => {
    if (!customName.trim() || !customUrl.trim()) return;
    try {
      const res = await callConnectorsRpc<{
        connectorId: string;
        connected?: boolean;
        discoveredTools?: number;
        catalog: CatalogResponse;
      }>("connectors.addCustomMcp", {
        name: customName.trim(),
        endpointUrl: customUrl.trim(),
        token: customToken.trim() || undefined,
      });
      setCatalog(res.catalog);
      setCustomModalOpen(false);
      setCustomName("");
      setCustomUrl("");
      setCustomToken("");
      const created = res.catalog.connectors.find((c) => c.id === res.connectorId);
      if (res.connected && (res.discoveredTools ?? 0) > 0) {
        toast.success(
          isVi
            ? `Đã kết nối ${created?.name ?? res.connectorId} (${res.discoveredTools} công cụ)`
            : `Connected ${created?.name ?? res.connectorId} (${res.discoveredTools} tools discovered)`,
        );
      } else {
        toast.success(
          isVi
            ? `Đã thêm ${created?.name ?? res.connectorId}`
            : `Added ${created?.name ?? res.connectorId}`,
        );
        if (created && created.authStatus !== "connected" && !created.hasToken) {
          openDetailModal(created);
        }
      }
    } catch (err) {
      toast.error(
        err instanceof Error
          ? err.message
          : isVi
            ? "URL Remote MCP không hợp lệ"
            : "Invalid Remote MCP URL",
      );
    }
  };

  const handleSearchRegistry = async (q = registryQuery) => {
    setRegistryLoading(true);
    setRegistryError(null);
    try {
      const res = await callConnectorsRpc<{ servers: RegistryServerItem[] }>(
        "connectors.searchRegistry",
        { query: q.trim() },
      );
      const seen = new Set<string>();
      const deduped: RegistryServerItem[] = [];
      for (const srv of res.servers ?? []) {
        const key = `${srv.name.trim().toLowerCase()}|${srv.endpointUrl.trim().toLowerCase()}`;
        if (seen.has(key)) continue;
        seen.add(key);
        deduped.push(srv);
      }
      setRegistryResults(deduped);
    } catch (err) {
      setRegistryError(
        err instanceof Error
          ? err.message
          : isVi
            ? "Không kết nối được Official MCP Registry"
            : "Unable to reach Official MCP Registry",
      );
    } finally {
      setRegistryLoading(false);
    }
  };

  const handleAddFromRegistry = async (srv: RegistryServerItem) => {
    try {
      const shortName = srv.name.split("/").pop() || srv.name;
      const res = await callConnectorsRpc<{ connectorId: string; catalog: CatalogResponse }>(
        "connectors.addCustomMcp",
        { name: shortName, endpointUrl: srv.endpointUrl },
      );
      setCatalog(res.catalog);
      const created = res.catalog.connectors.find((c) => c.id === res.connectorId);
      setActiveTab("apps");
      if (created) {
        openDetailModal(created);
        toast.success(
          isVi
            ? `Đã thêm ${shortName} — chạm Kết nối để xác thực`
            : `Added ${shortName} — tap Connect to authorize`,
        );
      }
    } catch (err) {
      toast.error(
        err instanceof Error
          ? err.message
          : isVi
            ? "Không thêm được server từ Registry"
            : "Could not add server from Registry",
      );
    }
  };

  const categories: Array<{ id: "all" | "connected" | ConnectorCategory; label: string }> = [
    { id: "all", label: isVi ? "Tất cả" : "All" },
    { id: "on_device", label: isVi ? "Trên máy" : "Phone" },
    { id: "social", label: isVi ? "Mạng xã hội" : "Social" },
    { id: "google", label: "Google" },
    { id: "microsoft", label: "Microsoft" },
    { id: "productivity", label: isVi ? "Năng suất" : "Productivity" },
    { id: "design", label: isVi ? "Thiết kế" : "Design" },
    { id: "developer", label: isVi ? "Lập trình" : "Developer" },
    { id: "data_business", label: isVi ? "Dữ liệu" : "Research" },
  ];

  const categoryTitles: Record<ConnectorCategory, string> = {
    on_device: isVi ? "Trên điện thoại" : "On this phone",
    social: isVi ? "Mạng xã hội & Nhắn tin" : "Social & Messaging",
    google: "Google Workspace",
    microsoft: "Microsoft 365",
    productivity: isVi ? "Năng suất & Tài liệu" : "Productivity",
    communication: isVi ? "Giao tiếp" : "Communication",
    design: isVi ? "Thiết kế & Đa phương tiện" : "Design & Media",
    developer: isVi ? "Công cụ lập trình & AI" : "Developer & AI",
    data_business: isVi ? "Nghiên cứu & Tài chính" : "Research & Finance",
  };

  const filteredConnectors = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return (catalog?.connectors ?? []).filter((item) => {
      if (selectedCategory === "connected") {
        if (!(item.enabled && item.authStatus === "connected")) return false;
      } else if (selectedCategory !== "all" && item.category !== selectedCategory) {
        return false;
      }
      if (!q) return true;
      const localName = localizedConnectorName(item, isVi).toLowerCase();
      return (
        item.name.toLowerCase().includes(q) ||
        localName.includes(q) ||
        item.id.toLowerCase().includes(q) ||
        item.descriptionVi.toLowerCase().includes(q) ||
        item.descriptionEn.toLowerCase().includes(q)
      );
    });
  }, [catalog, searchQuery, selectedCategory, isVi]);

  const groupedConnectors = useMemo(() => {
    const order: ConnectorCategory[] = [
      "on_device",
      "social",
      "google",
      "microsoft",
      "productivity",
      "communication",
      "design",
      "developer",
      "data_business",
    ];
    return order
      .map((cat) => ({
        category: cat,
        title: categoryTitles[cat],
        items: filteredConnectors.filter((c) => c.category === cat),
      }))
      .filter((g) => g.items.length > 0);
  }, [filteredConnectors, categoryTitles]);

  const googleTotalCount = useMemo(
    () => (catalog?.connectors ?? []).filter((c) => c.bundleGroup === "google_workspace").length || 10,
    [catalog],
  );
  const googleConnectedCount = useMemo(
    () =>
      (catalog?.connectors ?? []).filter(
        (c) => c.bundleGroup === "google_workspace" && c.authStatus === "connected" && c.enabled,
      ).length,
    [catalog],
  );
  const msTotalCount = useMemo(
    () => (catalog?.connectors ?? []).filter((c) => c.bundleGroup === "microsoft_365").length || 5,
    [catalog],
  );
  const msConnectedCount = useMemo(
    () =>
      (catalog?.connectors ?? []).filter(
        (c) => c.bundleGroup === "microsoft_365" && c.authStatus === "connected" && c.enabled,
      ).length,
    [catalog],
  );

  const showSuiteBento = selectedCategory === "all" && searchQuery.trim().length === 0;

  return (
    <div className="flex flex-col gap-3.5 pb-12" data-testid="app-connectors-section">
      {/* Compact Single-Row Utility Strip (frees vertical viewport for real apps!) */}
      <div className="flex items-center justify-between gap-2">
        <button
          type="button"
          data-testid="connectors-connected-pill"
          onClick={() =>
            setSelectedCategory((prev) => (prev === "connected" ? "all" : "connected"))
          }
          className={`inline-flex h-9 items-center gap-2 rounded-full border px-3.5 text-xs font-semibold tabular-nums transition-[transform,background-color,border-color] duration-150 ease-out active:scale-[0.97] ${
            selectedCategory === "connected"
              ? "border-emerald-500/50 bg-emerald-500/18 text-emerald-300"
              : "border-border/70 bg-card text-foreground"
          }`}
        >
          <span
            className={`size-2 rounded-full ${
              (catalog?.connectedCount ?? 0) > 0 ? "bg-emerald-400" : "bg-foreground-subtle/40"
            }`}
          />
          <span>
            {isVi
              ? `Đã kết nối ${catalog?.connectedCount ?? 0}`
              : `${catalog?.connectedCount ?? 0} connected`}
          </span>
        </button>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setCustomModalOpen(true)}
            className="inline-flex h-9 items-center gap-1.5 rounded-full border border-border/70 bg-card px-3.5 text-xs font-medium text-foreground transition-[transform,background-color] duration-150 ease-out hover:bg-surface active:scale-[0.97]"
          >
            <Plus className="size-3.5" />
            <span>{isVi ? "Thêm MCP" : "Add MCP"}</span>
          </button>
          <button
            type="button"
            onClick={() => void loadCatalog()}
            className="inline-flex size-9 items-center justify-center rounded-full border border-border/70 bg-card text-foreground-subtle transition-[transform,background-color,color] duration-150 ease-out hover:bg-surface hover:text-foreground active:scale-[0.95]"
            aria-label={isVi ? "Tải lại danh sách" : "Refresh connectors"}
          >
            <RefreshCw className={`size-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>
        </div>
      </div>

      {/* Concentric 3-Segment Control: Apps / MCP Registry / Activity */}
      <div className="grid grid-cols-3 gap-1 rounded-[14px] border border-border/60 bg-surface/80 p-1">
        <button
          type="button"
          onClick={() => setActiveTab("apps")}
          className={`flex h-9 items-center justify-center gap-1.5 rounded-[10px] text-xs font-medium transition-[background-color,color,box-shadow] duration-150 ease-out ${
            activeTab === "apps"
              ? "bg-card text-foreground shadow-xs"
              : "text-foreground-subtle hover:text-foreground"
          }`}
        >
          <Blocks className="size-3.5" />
          <span>{isVi ? "Ứng dụng" : "Apps"}</span>
        </button>
        <button
          type="button"
          onClick={() => {
            setActiveTab("registry");
            if (registryResults.length === 0 && !registryLoading) {
              void handleSearchRegistry("");
            }
          }}
          className={`flex h-9 items-center justify-center gap-1.5 rounded-[10px] text-xs font-medium transition-[background-color,color,box-shadow] duration-150 ease-out ${
            activeTab === "registry"
              ? "bg-card text-foreground shadow-xs"
              : "text-foreground-subtle hover:text-foreground"
          }`}
        >
          <Globe className="size-3.5" />
          <span>{isVi ? "Kho MCP" : "Registry"}</span>
        </button>
        <button
          type="button"
          onClick={() => setActiveTab("audit")}
          className={`flex h-9 items-center justify-center gap-1.5 rounded-[10px] text-xs font-medium tabular-nums transition-[background-color,color,box-shadow] duration-150 ease-out ${
            activeTab === "audit"
              ? "bg-card text-foreground shadow-xs"
              : "text-foreground-subtle hover:text-foreground"
          }`}
        >
          <ShieldCheck className="size-3.5" />
          <span>
            {isVi ? "Nhật ký" : "Activity"}
            {catalog && catalog.auditCount > 0 ? ` (${catalog.auditCount})` : ""}
          </span>
        </button>
      </div>

      {/* ── TAB 1: APPS CATALOG ────────────────────────────────────────────────────── */}
      {activeTab === "apps" ? (
        <>
          {/* Search Input & Category Filter Pills */}
          <div className="flex flex-col gap-2.5">
            <div className="relative">
              <Search className="pointer-events-none absolute left-3.5 top-1/2 size-4 -translate-y-1/2 text-foreground-subtle" />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder={
                  isVi
                    ? `Tìm trong ${catalog?.totalCount ?? 82} ứng dụng và dịch vụ...`
                    : `Search ${catalog?.totalCount ?? 82} apps and services...`
                }
                className="h-11 w-full rounded-full border border-border/70 bg-card pl-10 pr-10 text-sm text-foreground placeholder:text-foreground-subtle focus:border-primary focus:outline-none"
              />
              {searchQuery ? (
                <button
                  type="button"
                  onClick={() => setSearchQuery("")}
                  aria-label={isVi ? "Xóa tìm kiếm" : "Clear search"}
                  className="absolute right-2 top-1/2 flex size-8 -translate-y-1/2 items-center justify-center rounded-full text-foreground-subtle hover:text-foreground"
                >
                  <X className="size-4" />
                </button>
              ) : null}
            </div>

            <div className="flex gap-1.5 overflow-x-auto pb-0.5 no-scrollbar">
              {categories.map((cat) => (
                <button
                  key={cat.id}
                  type="button"
                  onClick={() => setSelectedCategory(cat.id)}
                  className={`h-8 shrink-0 rounded-full border px-3.5 text-xs font-medium transition-[transform,background-color,border-color,color] duration-150 ease-out active:scale-[0.97] ${
                    selectedCategory === cat.id
                      ? "border-foreground bg-foreground text-background"
                      : "border-border/70 bg-card text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  {cat.label}
                </button>
              ))}
            </div>
          </div>

          {/* 2-Up Bento Suite Cards: Google Workspace & Microsoft 365 with real mini icon clusters */}
          {showSuiteBento ? (
            <div className="grid grid-cols-2 gap-2.5">
              <div className="flex flex-col justify-between gap-3 rounded-[20px] border border-border/70 bg-card p-3.5">
                <div>
                  <div className="flex items-center gap-1.5">
                    <ConnectorBrandIcon iconKey="gmail" size="xs" />
                    <ConnectorBrandIcon iconKey="gdrive" size="xs" />
                    <ConnectorBrandIcon iconKey="gdocs" size="xs" />
                    <ConnectorBrandIcon iconKey="gsheets" size="xs" />
                  </div>
                  <div className="mt-2.5 text-sm font-semibold text-balance text-foreground">
                    Google Suite
                  </div>
                  <div className="mt-0.5 text-[11px] tabular-nums text-foreground-subtle">
                    {googleConnectedCount > 0
                      ? isVi
                        ? `${googleConnectedCount}/${googleTotalCount} đã kết nối`
                        : `${googleConnectedCount}/${googleTotalCount} connected`
                      : `Gmail, Drive, Docs +${Math.max(googleTotalCount - 3, 1)}`}
                  </div>
                </div>
                <button
                  type="button"
                  data-testid="bundle-google-authorize"
                  onClick={() => openBundleSheet("google_workspace")}
                  className="inline-flex h-8 w-full items-center justify-center rounded-full bg-blue-600 px-3 text-xs font-semibold text-white transition-[transform,background-color] duration-150 ease-out hover:bg-blue-500 active:scale-[0.97]"
                >
                  {googleConnectedCount > 0
                    ? isVi
                      ? "Quản lý"
                      : "Manage"
                    : isVi
                      ? "Kết nối"
                      : "Authorize"}
                </button>
              </div>

              <div className="flex flex-col justify-between gap-3 rounded-[20px] border border-border/70 bg-card p-3.5">
                <div>
                  <div className="flex items-center gap-1.5">
                    <ConnectorBrandIcon iconKey="outlook" size="xs" />
                    <ConnectorBrandIcon iconKey="onedrive" size="xs" />
                    <ConnectorBrandIcon iconKey="mstodo" size="xs" />
                    <ConnectorBrandIcon iconKey="teams" size="xs" />
                  </div>
                  <div className="mt-2.5 text-sm font-semibold text-balance text-foreground">
                    Microsoft 365
                  </div>
                  <div className="mt-0.5 text-[11px] tabular-nums text-foreground-subtle">
                    {msConnectedCount > 0
                      ? isVi
                        ? `${msConnectedCount}/${msTotalCount} đã kết nối`
                        : `${msConnectedCount}/${msTotalCount} connected`
                      : "Outlook, OneDrive, Teams"}
                  </div>
                </div>
                <button
                  type="button"
                  data-testid="bundle-microsoft-authorize"
                  onClick={() => openBundleSheet("microsoft_365")}
                  className="inline-flex h-8 w-full items-center justify-center rounded-full bg-blue-600 px-3 text-xs font-semibold text-white transition-[transform,background-color] duration-150 ease-out hover:bg-blue-500 active:scale-[0.97]"
                >
                  {msConnectedCount > 0
                    ? isVi
                      ? "Quản lý"
                      : "Manage"
                    : isVi
                      ? "Kết nối"
                      : "Authorize"}
                </button>
              </div>
            </div>
          ) : null}

          {/* Grouped Native-Style App List */}
          {loading && !catalog ? (
            <div className="flex flex-col gap-2.5">
              {[0, 1, 2, 3].map((k) => (
                <div
                  key={k}
                  className="flex items-center gap-3.5 rounded-[20px] border border-border/50 bg-card p-3.5"
                >
                  <div className="size-11 animate-pulse rounded-[12px] bg-surface" />
                  <div className="flex-1 space-y-2">
                    <div className="h-3.5 w-28 animate-pulse rounded bg-surface" />
                    <div className="h-3 w-48 animate-pulse rounded bg-surface/70" />
                  </div>
                </div>
              ))}
            </div>
          ) : groupedConnectors.length === 0 ? (
            <div className="flex flex-col items-center gap-2 rounded-[20px] border border-border/70 bg-card px-5 py-10 text-center">
              <p className="text-sm font-medium text-foreground">
                {isVi ? "Không tìm thấy ứng dụng phù hợp" : "No matching connectors"}
              </p>
              <p className="text-xs text-pretty text-foreground-subtle">
                {isVi
                  ? "Thử từ khóa khác hoặc thêm trực tiếp Remote MCP URL tùy chỉnh."
                  : "Try a different keyword or add any Remote MCP endpoint directly."}
              </p>
              <button
                type="button"
                onClick={() => {
                  setSearchQuery("");
                  setSelectedCategory("all");
                }}
                className="mt-1 inline-flex h-9 items-center rounded-full border border-border bg-surface px-4 text-xs font-semibold text-foreground"
              >
                {isVi ? "Hiện tất cả ứng dụng" : "Show all apps"}
              </button>
            </div>
          ) : (
            <div className="flex flex-col gap-5">
              {groupedConnectors.map((group) => (
                <section key={group.category} className="flex flex-col gap-2">
                  <div className="flex items-baseline justify-between px-1">
                    <h3 className="text-[15px] font-semibold text-foreground">{group.title}</h3>
                    <span className="text-xs tabular-nums text-foreground-subtle/75">
                      {group.items.length}
                    </span>
                  </div>
                  <div className="overflow-hidden rounded-[20px] border border-border/70 bg-card">
                    {group.items.map((item, idx) => {
                      const isConnected = item.enabled && item.authStatus === "connected";
                      const isZeroAuthToggle =
                        item.kind === "on_device" || item.authMode === "none";
                      const needsPerm =
                        item.kind === "on_device" && item.missingAndroidPermissions.length > 0;
                      const isSuiteAuth =
                        item.authMode === "google_oauth" || item.authMode === "microsoft_oauth";
                      const displayName = localizedConnectorName(item, isVi);
                      return (
                        <div key={item.id}>
                          {idx > 0 ? (
                            <div className="ml-[72px] border-t border-border/45" />
                          ) : null}
                          <div
                            onClick={() => openDetailModal(item)}
                            className="flex cursor-pointer items-center gap-3.5 px-3.5 py-3 transition-[background-color] duration-150 ease-out hover:bg-surface/40 active:bg-surface/70"
                          >
                            <ConnectorBrandIcon
                              iconKey={item.iconKey}
                              accentColor={item.accentColor}
                              size="md"
                            />
                            <div className="min-w-0 flex-1">
                              <div className="flex items-center gap-1.5">
                                <span className="truncate text-[14.5px] font-semibold text-foreground">
                                  {displayName}
                                </span>
                                {item.id === "android.notifications" ? (
                                  <span className="shrink-0 rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10px] font-medium text-emerald-400">
                                    OTP Guard
                                  </span>
                                ) : null}
                                {item.sideloadOnly ? (
                                  <span className="shrink-0 rounded-full bg-amber-500/12 px-2 py-0.5 text-[10px] font-medium text-amber-400">
                                    Sideload
                                  </span>
                                ) : null}
                              </div>
                              <p className="mt-0.5 line-clamp-2 text-xs leading-relaxed text-pretty text-foreground-subtle">
                                {isVi ? item.descriptionVi : item.descriptionEn}
                              </p>
                            </div>

                            {/* Right Action Pill / Switch */}
                            <div className="shrink-0" onClick={(e) => e.stopPropagation()}>
                              {!item.availableOnBuild ? (
                                <span className="rounded-full bg-surface px-2.5 py-1 text-[11px] text-foreground-subtle">
                                  Play N/A
                                </span>
                              ) : isZeroAuthToggle ? (
                                needsPerm && item.enabled ? (
                                  <button
                                    type="button"
                                    onClick={() => void handleToggleOnDevice(item, true)}
                                    className="inline-flex h-8 items-center rounded-full bg-amber-500/18 px-3 text-xs font-semibold text-amber-300 transition-[transform,background-color] duration-150 active:scale-[0.96]"
                                  >
                                    {isVi ? "Cấp quyền" : "Grant"}
                                  </button>
                                ) : (
                                  <Switch
                                    checked={item.enabled}
                                    onCheckedChange={(checked) =>
                                      void handleToggleOnDevice(item, checked)
                                    }
                                    aria-label={displayName}
                                  />
                                )
                              ) : isConnected ? (
                                <span className="inline-flex h-8 items-center rounded-full border border-emerald-500/30 bg-emerald-500/12 px-3.5 text-xs font-semibold text-emerald-400">
                                  {isVi ? "Đã kết nối" : "Connected"}
                                </span>
                              ) : (
                                <button
                                  type="button"
                                  onClick={() => {
                                    if (
                                      item.bundleGroup === "google_workspace" ||
                                      item.bundleGroup === "microsoft_365"
                                    ) {
                                      openBundleSheet(
                                        item.bundleGroup as "google_workspace" | "microsoft_365",
                                        item.id,
                                      );
                                    } else if (item.authMode === "api_key") {
                                      openDetailModal(item);
                                    } else {
                                      openDetailModal(item);
                                      void handleStartSingleOAuth(item);
                                    }
                                  }}
                                  className={`inline-flex h-8 items-center justify-center rounded-full px-3.5 text-xs font-semibold transition-[transform,background-color] duration-150 ease-out active:scale-[0.96] ${
                                    isSuiteAuth
                                      ? "bg-blue-600 text-white hover:bg-blue-500"
                                      : "bg-surface text-foreground hover:bg-hover"
                                  }`}
                                >
                                  {isSuiteAuth
                                    ? isVi
                                      ? "Authorize"
                                      : "Authorize"
                                    : isVi
                                      ? "Kết nối"
                                      : "Connect"}
                                </button>
                              )}
                            </div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </section>
              ))}
            </div>
          )}
        </>
      ) : null}

      {/* ── TAB 2: OFFICIAL MCP REGISTRY LIVE SEARCH ───────────────────────────────── */}
      {activeTab === "registry" ? (
        <div className="flex flex-col gap-3">
          <div className="flex gap-2">
            <div className="relative flex-1">
              <Search className="pointer-events-none absolute left-3.5 top-1/2 size-4 -translate-y-1/2 text-foreground-subtle" />
              <input
                type="text"
                value={registryQuery}
                onChange={(e) => setRegistryQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleSearchRegistry();
                }}
                placeholder={
                  isVi
                    ? "Tìm trên registry.modelcontextprotocol.io..."
                    : "Search registry.modelcontextprotocol.io..."
                }
                className="h-11 w-full rounded-full border border-border/70 bg-card pl-10 pr-4 text-sm text-foreground placeholder:text-foreground-subtle focus:border-primary focus:outline-none"
              />
            </div>
            <button
              type="button"
              onClick={() => void handleSearchRegistry()}
              className="h-11 shrink-0 rounded-full bg-foreground px-5 text-xs font-semibold text-background transition-[transform,opacity] duration-150 active:scale-[0.97]"
            >
              {isVi ? "Tìm" : "Search"}
            </button>
          </div>

          {registryLoading ? (
            <div className="flex items-center justify-center py-12 text-foreground-subtle">
              <Loader2 className="mr-2 size-4 animate-spin" />
              <span className="text-xs">
                {isVi ? "Đang truy vấn Official MCP Registry…" : "Querying Official MCP Registry…"}
              </span>
            </div>
          ) : registryError ? (
            <div className="rounded-[20px] border border-amber-500/30 bg-amber-500/10 p-4 text-xs text-amber-300">
              {registryError}
            </div>
          ) : registryResults.length === 0 ? (
            <div className="rounded-[20px] border border-border/70 bg-card p-6 text-center text-xs text-pretty text-foreground-subtle">
              {isVi
                ? "Nhập từ khóa để tìm hàng trăm Remote MCP Server công khai, hoặc chạm + Thêm MCP để dán URL bất kỳ."
                : "Search hundreds of public Remote MCP servers, or tap + Add MCP to paste any endpoint URL."}
            </div>
          ) : (
            <div className="overflow-hidden rounded-[20px] border border-border/70 bg-card">
              {registryResults.map((srv, idx) => (
                <div key={`${srv.name}-${srv.endpointUrl}`}>
                  {idx > 0 ? <div className="ml-[72px] border-t border-border/45" /> : null}
                  <div className="flex items-center gap-3.5 px-3.5 py-3">
                    <ConnectorBrandIcon iconKey="mcp" accentColor="#3B82F6" size="md" />
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-sm font-semibold text-foreground">{srv.name}</div>
                      <p className="mt-0.5 line-clamp-2 text-xs text-pretty text-foreground-subtle">
                        {srv.description || srv.endpointUrl}
                      </p>
                      <div className="mt-1 truncate font-mono text-[10.5px] text-foreground-subtle/70">
                        {srv.endpointUrl}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => void handleAddFromRegistry(srv)}
                      className="inline-flex h-8 shrink-0 items-center rounded-full bg-surface px-3.5 text-xs font-semibold text-foreground transition-[transform,background-color] duration-150 hover:bg-hover active:scale-[0.96]"
                    >
                      {isVi ? "Thêm" : "Add"}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      ) : null}

      {/* ── TAB 3: REDACTED SQLITE AUDIT LOG ───────────────────────────────────────── */}
      {activeTab === "audit" ? (
        <div className="flex flex-col gap-3">
          <div className="flex items-center justify-between gap-2">
            <select
              value={auditFilter}
              onChange={(e) => setAuditFilter(e.target.value)}
              className="h-9 rounded-full border border-border/70 bg-card px-3.5 text-xs text-foreground focus:outline-none"
            >
              <option value="">{isVi ? "Tất cả ứng dụng" : "All connectors"}</option>
              {(catalog?.connectors ?? []).map((c) => (
                <option key={c.id} value={c.id}>
                  {localizedConnectorName(c, isVi)}
                </option>
              ))}
            </select>
            <button
              type="button"
              onClick={async () => {
                await callConnectorsRpc("connectors.clearAuditLog");
                setAuditEntries([]);
                void loadCatalog(true);
                toast.success(isVi ? "Đã xóa nhật ký hoạt động" : "Activity log cleared");
              }}
              className="inline-flex h-9 items-center gap-1.5 rounded-full border border-border/70 bg-card px-3.5 text-xs text-foreground-subtle transition-[color] duration-150 hover:text-rose-400"
            >
              <Trash2 className="size-3.5" />
              <span>{isVi ? "Xóa nhật ký" : "Clear"}</span>
            </button>
          </div>

          <div className="flex items-start gap-2 rounded-2xl border border-emerald-500/20 bg-emerald-500/8 px-3.5 py-2.5 text-xs text-pretty text-emerald-300">
            <ShieldCheck className="mt-0.5 size-4 shrink-0" />
            <span>
              {isVi
                ? "Nội dung email, tin nhắn và token được tự động che trước khi lưu SQLite (chỉ giữ tham số đã lọc + mã băm SHA-256)."
                : "Message bodies, emails, and tokens are automatically redacted before saving to SQLite (only sanitized arguments and SHA-256 hashes are stored)."}
            </span>
          </div>

          {auditLoading ? (
            <div className="flex items-center justify-center py-10 text-foreground-subtle">
              <Loader2 className="mr-2 size-4 animate-spin" />
            </div>
          ) : auditEntries.length === 0 ? (
            <div className="rounded-[20px] border border-border/70 bg-card p-8 text-center text-xs text-pretty text-foreground-subtle">
              {isVi
                ? "Chưa có lệnh gọi ứng dụng nào. Khi Agent đọc Lịch, Danh bạ, Gmail, Outlook hoặc Notion, lịch sử kiểm toán sẽ hiển thị tại đây."
                : "No connector calls yet. When the agent uses Calendar, Contacts, Gmail, Outlook, or Notion, every redacted audit record appears here."}
            </div>
          ) : (
            <div className="flex flex-col gap-2">
              {auditEntries.map((entry) => (
                <div
                  key={entry.id}
                  className="rounded-[18px] border border-border/70 bg-card p-3.5 text-xs"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-mono font-semibold text-foreground">{entry.tool_name}</span>
                    <RiskBadge risk={entry.risk} tainted={entry.tainted} isVi={isVi} />
                  </div>
                  <div className="mt-1.5 flex flex-wrap items-center gap-2 text-[11px] tabular-nums text-foreground-subtle">
                    <span className="inline-flex items-center gap-1">
                      <Clock className="size-3" />
                      {new Date(entry.ts_ms).toLocaleTimeString()}
                    </span>
                    <span>{entry.duration_ms}ms</span>
                    <span>{entry.decision}</span>
                    <span
                      className={
                        entry.result === "ok"
                          ? "font-semibold text-emerald-400"
                          : "font-semibold text-rose-400"
                      }
                    >
                      {entry.result}
                    </span>
                  </div>
                  <div className="mt-2 rounded-[10px] bg-surface px-2.5 py-1.5 font-mono text-[11px] text-foreground-subtle break-all">
                    {entry.args_redacted}
                  </div>
                  <div className="mt-1 font-mono text-[10px] tabular-nums text-foreground-subtle/60">
                    sha256: {entry.args_sha256.slice(0, 20)}…
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      ) : null}

      {/* ── MODAL 1: CONNECTOR DETAIL SHEET ────────────────────────────────────────── */}
      {detailConnector ? (
        <div
          className="fixed inset-0 z-50 flex items-end justify-center bg-black/65 p-2.5 sm:items-center"
          onClick={() => {
            cancelPendingOAuth();
            setDetailConnector(null);
          }}
        >
          <div
            className="max-h-[88dvh] w-full max-w-md overflow-y-auto rounded-[28px] border border-border/80 bg-card px-5 pt-3 pb-[max(1.25rem,env(safe-area-inset-bottom))] shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            {/* Subtle bottom-sheet drag indicator */}
            <div className="mx-auto mb-3 h-1 w-9 rounded-full bg-border" />

            <div className="flex items-center justify-end">
              <button
                type="button"
                aria-label={isVi ? "Đóng" : "Close"}
                onClick={() => {
                  cancelPendingOAuth();
                  setDetailConnector(null);
                }}
                className="flex size-9 items-center justify-center rounded-full bg-surface text-foreground-subtle transition-[transform,color] duration-150 hover:text-foreground active:scale-[0.94]"
              >
                <X className="size-4" />
              </button>
            </div>

            <div className="mt-1 flex flex-col items-center text-center">
              <ConnectorBrandIcon
                iconKey={detailConnector.iconKey}
                accentColor={detailConnector.accentColor}
                size="lg"
              />
              <h3 className="mt-3.5 text-xl font-bold text-balance text-foreground">
                {localizedConnectorName(detailConnector, isVi)}
              </h3>

              {((detailConnector.kind === "on_device" || detailConnector.authMode === "none") &&
                detailConnector.enabled) ||
              (detailConnector.kind !== "on_device" &&
                detailConnector.authMode !== "none" &&
                detailConnector.authStatus === "connected") ? (
                <span className="mt-2 inline-flex items-center gap-1.5 rounded-full bg-emerald-500/12 px-3 py-1 text-xs font-medium tabular-nums text-emerald-400">
                  <span className="size-1.5 rounded-full bg-emerald-400" />
                  {detailConnector.toolCount > 0
                    ? isVi
                      ? `Đã kết nối · ${detailConnector.toolCount} công cụ`
                      : `Connected · ${detailConnector.toolCount} tools`
                    : detailConnector.kind === "on_device"
                      ? isVi
                        ? "Đang bật trên máy"
                        : "Connected"
                      : detailConnector.accountLabel &&
                          detailConnector.accountLabel !== "OAuth 2.1" &&
                          detailConnector.accountLabel !== "Token / API Key" &&
                          detailConnector.accountLabel !== "Public MCP"
                        ? `${isVi ? "Đã kết nối" : "Connected"} · ${detailConnector.accountLabel}`
                        : isVi
                          ? "Đã kết nối"
                          : "Connected"}
                </span>
              ) : null}

              <p className="mt-3 max-w-[32ch] text-sm leading-relaxed text-pretty text-foreground-subtle">
                {isVi ? detailConnector.descriptionVi : detailConnector.descriptionEn}
              </p>

              {detailConnector.custom && detailConnector.endpointUrl ? (
                <div className="mt-2.5 max-w-full truncate rounded-lg bg-surface px-2.5 py-1 font-mono text-[11px] text-foreground-subtle">
                  {detailConnector.endpointUrl}
                </div>
              ) : null}
            </div>

            {/* Inline error / guidance next to actions */}
            {detailNotice ? (
              <div className="mt-4 rounded-2xl border border-amber-500/30 bg-amber-500/10 px-3.5 py-2.5 text-xs leading-relaxed text-pretty text-amber-200">
                {detailNotice}
              </div>
            ) : null}

            {/* Primary Actions (Grok-clean minimal hierarchy) */}
            <div className="mt-6 flex flex-col gap-2.5">
              {detailConnector.kind === "on_device" || detailConnector.authMode === "none" ? (
                <>
                  <button
                    type="button"
                    onClick={() =>
                      void handleToggleOnDevice(detailConnector, !detailConnector.enabled)
                    }
                    className={`h-12 w-full rounded-full text-sm font-semibold transition-[transform,background-color] duration-150 ease-out active:scale-[0.98] ${
                      detailConnector.enabled
                        ? "bg-surface text-foreground hover:bg-hover"
                        : "bg-foreground text-background"
                    }`}
                  >
                    {detailConnector.enabled
                      ? isVi
                        ? "Tắt kết nối"
                        : "Turn off"
                      : detailConnector.kind === "on_device"
                        ? isVi
                          ? "Bật trên điện thoại"
                          : "Turn on"
                        : isVi
                          ? "Bật dùng ngay"
                          : "Enable now"}
                  </button>
                  {detailConnector.missingAndroidPermissions.length > 0 ? (
                    <button
                      type="button"
                      onClick={() => void handleToggleOnDevice(detailConnector, true)}
                      className="h-10 w-full rounded-full bg-amber-500/18 text-xs font-semibold text-amber-300"
                    >
                      {isVi
                        ? `Cấp quyền Android (${detailConnector.missingAndroidPermissions.length})`
                        : `Grant permissions (${detailConnector.missingAndroidPermissions.length})`}
                    </button>
                  ) : null}
                </>
              ) : detailConnector.authStatus === "connected" ? (
                <>
                  {detailConnector.authMode === "api_key" ? (
                    <button
                      type="button"
                      onClick={() => setShowManualBox((v) => !v)}
                      className="flex h-12 w-full items-center justify-center gap-2 rounded-full bg-surface text-sm font-semibold text-foreground transition-[transform,background-color] duration-150 ease-out hover:bg-hover active:scale-[0.98]"
                    >
                      <KeyRound className="size-4" />
                      <span>{isVi ? "Cập nhật Token / API Key" : "Update token / API key"}</span>
                    </button>
                  ) : (
                    <button
                      type="button"
                      onClick={() => {
                        if (oauthBusy) {
                          cancelPendingOAuth();
                          return;
                        }
                        if (
                          detailConnector.bundleGroup === "google_workspace" ||
                          detailConnector.bundleGroup === "microsoft_365"
                        ) {
                          const grp = detailConnector.bundleGroup as
                            | "google_workspace"
                            | "microsoft_365";
                          setDetailConnector(null);
                          openBundleSheet(grp, detailConnector.id);
                        } else {
                          void handleStartSingleOAuth(detailConnector);
                        }
                      }}
                      className="flex h-12 w-full items-center justify-center gap-2 rounded-full bg-surface text-sm font-semibold text-foreground transition-[transform,background-color] duration-150 ease-out hover:bg-hover active:scale-[0.98]"
                    >
                      {oauthBusy ? (
                        <>
                          <Loader2 className="size-4 animate-spin" />
                          <span>
                            {isVi ? "Đang chờ trình duyệt… (Hủy)" : "Waiting for browser… (Cancel)"}
                          </span>
                        </>
                      ) : (
                        <span>{isVi ? "Kết nối lại" : "Reconnect"}</span>
                      )}
                    </button>
                  )}
                  {showManualBox ? (
                    <div className="flex flex-col gap-2 rounded-2xl border border-border/70 bg-surface p-3">
                      <input
                        type="password"
                        value={manualToken}
                        onChange={(e) => setManualToken(e.target.value)}
                        placeholder={tokenPlaceholderForConnector(detailConnector, isVi)}
                        className="h-10 w-full rounded-[12px] border border-border bg-card px-3 text-xs text-foreground focus:border-primary focus:outline-none"
                      />
                      <button
                        type="button"
                        onClick={() => void handleConnectManualToken()}
                        className="h-10 rounded-[12px] bg-foreground text-xs font-semibold text-background transition-[transform] duration-150 active:scale-[0.98]"
                      >
                        {isVi ? "Lưu & Kết nối" : "Save & connect"}
                      </button>
                    </div>
                  ) : null}
                  <button
                    type="button"
                    onClick={() => void handleDisconnect(detailConnector)}
                    className="flex h-11 w-full items-center justify-center rounded-full text-sm font-semibold text-rose-400 transition-[background-color] duration-150 hover:bg-rose-500/10"
                  >
                    {isVi ? "Ngắt kết nối" : "Disconnect"}
                  </button>
                </>
              ) : detailConnector.authMode === "api_key" ? (
                <div className="flex flex-col gap-2.5">
                  <input
                    type="password"
                    value={manualToken}
                    onChange={(e) => setManualToken(e.target.value)}
                    placeholder={tokenPlaceholderForConnector(detailConnector, isVi)}
                    className="h-11 w-full rounded-2xl border border-border bg-surface px-3.5 text-sm text-foreground placeholder:text-foreground-subtle focus:border-primary focus:outline-none"
                  />
                  <button
                    type="button"
                    disabled={!manualToken.trim()}
                    onClick={() => void handleConnectManualToken()}
                    className="flex h-12 w-full items-center justify-center gap-2 rounded-full bg-foreground text-sm font-semibold text-background transition-[transform,opacity] duration-150 ease-out hover:opacity-90 active:scale-[0.98] disabled:opacity-40"
                  >
                    <KeyRound className="size-4" />
                    <span>{isVi ? "Lưu & Kết nối" : "Save & connect"}</span>
                  </button>
                </div>
              ) : (
                <>
                  <button
                    type="button"
                    onClick={() => {
                      if (oauthBusy) {
                        cancelPendingOAuth();
                        return;
                      }
                      if (
                        detailConnector.bundleGroup === "google_workspace" ||
                        detailConnector.bundleGroup === "microsoft_365"
                      ) {
                        const grp = detailConnector.bundleGroup as
                          | "google_workspace"
                          | "microsoft_365";
                        setDetailConnector(null);
                        openBundleSheet(grp, detailConnector.id);
                      } else {
                        void handleStartSingleOAuth(detailConnector);
                      }
                    }}
                    className="flex h-12 w-full items-center justify-center gap-2 rounded-full bg-foreground text-sm font-semibold text-background transition-[transform,opacity] duration-150 ease-out hover:opacity-90 active:scale-[0.98]"
                  >
                    {oauthBusy ? (
                      <>
                        <Loader2 className="size-4 animate-spin" />
                        <span>
                          {isVi
                            ? "Đang kết nối… (Chạm để hủy)"
                            : "Connecting… (Tap to cancel)"}
                        </span>
                      </>
                    ) : (
                      <>
                        <span>{isVi ? "Kết nối" : "Connect"}</span>
                        <ExternalLink className="size-4" />
                      </>
                    )}
                  </button>

                  <button
                    type="button"
                    onClick={() => setShowManualBox((v) => !v)}
                    className="flex h-10 w-full items-center justify-center gap-1.5 rounded-full text-xs font-medium text-foreground-subtle transition-[color] duration-150 hover:text-foreground"
                  >
                    <KeyRound className="size-3.5" />
                    <span>
                      {showManualBox
                        ? isVi
                          ? "Ẩn nhập API Key / Token"
                          : "Hide API key / token"
                        : isVi
                          ? "Hoặc dùng API Key / Token"
                          : "Use API key or token"}
                    </span>
                  </button>

                  {showManualBox ? (
                    <div className="flex flex-col gap-2 rounded-2xl border border-border/70 bg-surface p-3">
                      <input
                        type="password"
                        value={manualToken}
                        onChange={(e) => setManualToken(e.target.value)}
                        placeholder={tokenPlaceholderForConnector(detailConnector, isVi)}
                        className="h-10 w-full rounded-[12px] border border-border bg-card px-3 text-xs text-foreground focus:border-primary focus:outline-none"
                      />
                      <button
                        type="button"
                        onClick={() => void handleConnectManualToken()}
                        className="h-10 rounded-[12px] bg-foreground text-xs font-semibold text-background transition-[transform] duration-150 active:scale-[0.98]"
                      >
                        {isVi ? "Lưu & Kết nối" : "Save & connect"}
                      </button>
                    </div>
                  ) : null}

                  {detailConnector.custom ? (
                    <button
                      type="button"
                      onClick={() => void handleDisconnect(detailConnector)}
                      className="flex h-10 w-full items-center justify-center rounded-full text-xs font-semibold text-rose-400 transition-[background-color] duration-150 hover:bg-rose-500/10"
                    >
                      {isVi ? "Xóa kết nối này" : "Remove connector"}
                    </button>
                  ) : null}
                </>
              )}
            </div>

            {/* Quiet single-line hardware security caption */}
            <div className="mt-5 flex items-center justify-center gap-1.5 text-center text-[11px] text-foreground-subtle/75">
              <Lock className="size-3 shrink-0" />
              <span>
                {detailConnector.id === "android.notifications"
                  ? isVi
                    ? "Mã hóa phần cứng Keystore · Chặn cứng OTP/2FA"
                    : "Keystore encrypted · Hard OTP blocker on"
                  : detailConnector.id === "android.ui"
                    ? isVi
                      ? "Tự động chặn ứng dụng ngân hàng & ví điện tử"
                      : "Banking apps & wallets are strictly blocked"
                    : isVi
                      ? "Mã hóa trong Android Keystore · Bảo vệ Taint Guard"
                      : "Encrypted in Android Keystore · Taint Guard active"}
              </span>
            </div>
          </div>
        </div>
      ) : null}

      {/* ── MODAL 2: GOOGLE / MICROSOFT MULTI-APP BUNDLE PICKER ─────────────────────── */}
      {bundleModal ? (
        <div
          className="fixed inset-0 z-50 flex items-end justify-center bg-black/65 p-2.5 sm:items-center"
          onClick={() => {
            cancelPendingOAuth();
            setBundleModal(null);
          }}
        >
          <div
            className="max-h-[90dvh] w-full max-w-md overflow-y-auto rounded-[28px] border border-border/80 bg-card px-5 pt-3 pb-[max(1.25rem,env(safe-area-inset-bottom))] shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="mx-auto mb-3 h-1 w-9 rounded-full bg-border" />
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <ConnectorBrandIcon
                  iconKey={bundleModal === "google_workspace" ? "google" : "microsoft"}
                  size="sm"
                />
                <h3 className="text-base font-bold text-foreground">
                  {bundleModal === "google_workspace"
                    ? isVi
                      ? "Kết nối ứng dụng Google"
                      : "Connect Google apps"
                    : isVi
                      ? "Kết nối Microsoft 365"
                      : "Connect Microsoft 365"}
                </h3>
              </div>
              <button
                type="button"
                aria-label={isVi ? "Đóng" : "Close"}
                onClick={() => {
                  cancelPendingOAuth();
                  setBundleModal(null);
                }}
                className="flex size-9 items-center justify-center rounded-full bg-surface text-foreground-subtle"
              >
                <X className="size-4" />
              </button>
            </div>

            <div className="mt-4 flex flex-col gap-2">
              {(catalog?.connectors ?? [])
                .filter((c) => c.bundleGroup === bundleModal)
                .map((item) => {
                  const checked = bundleSelection.includes(item.id);
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => {
                        setBundleSelection((prev) =>
                          prev.includes(item.id)
                            ? prev.filter((id) => id !== item.id)
                            : [...prev, item.id],
                        );
                      }}
                      className={`flex items-center gap-3 rounded-[18px] border p-3 text-left transition-[border-color,background-color] duration-150 ease-out ${
                        checked
                          ? "border-blue-500/50 bg-blue-500/10"
                          : "border-border/70 bg-surface/50"
                      }`}
                    >
                      <ConnectorBrandIcon
                        iconKey={item.iconKey}
                        accentColor={item.accentColor}
                        size="sm"
                      />
                      <div className="min-w-0 flex-1">
                        <div className="text-sm font-semibold text-foreground">{item.name}</div>
                        <div className="truncate text-xs text-foreground-subtle">
                          {isVi ? item.descriptionVi : item.descriptionEn}
                        </div>
                      </div>
                      <div
                        className={`flex size-6 shrink-0 items-center justify-center rounded-full border ${
                          checked
                            ? "border-blue-500 bg-blue-600 text-white"
                            : "border-border bg-card"
                        }`}
                      >
                        {checked ? <Check className="size-3.5" /> : null}
                      </div>
                    </button>
                  );
                })}
            </div>

            {/* Client ID configuration box */}
            <div className="mt-4 rounded-2xl border border-border/70 bg-surface/65 p-3.5">
              <label className="block text-xs font-semibold text-foreground">
                {bundleModal === "google_workspace"
                  ? isVi
                    ? "Google OAuth Client ID (Personal Mode — miễn phí 0đ)"
                    : "Google OAuth Client ID (Personal Mode)"
                  : isVi
                    ? "Azure App Client ID (Personal + Work)"
                    : "Azure App Registration Client ID"}
              </label>
              <input
                type="text"
                value={bundleClientId}
                onChange={(e) => setBundleClientId(e.target.value)}
                placeholder={
                  bundleModal === "google_workspace"
                    ? "xxxxx.apps.googleusercontent.com"
                    : "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
                }
                className="mt-2 h-10 w-full rounded-[12px] border border-border bg-card px-3 font-mono text-xs text-foreground focus:border-blue-500 focus:outline-none"
              />
              <p className="mt-1.5 text-[11px] text-foreground-subtle">
                {isVi ? "Redirect URI cục bộ: " : "Local redirect URI: "}
                <code className="font-mono text-foreground">{catalog?.redirectUri}</code>
              </p>
            </div>

            {bundleNotice ? (
              <div className="mt-3 rounded-2xl border border-amber-500/30 bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200">
                {bundleNotice}
              </div>
            ) : null}

            <button
              type="button"
              disabled={bundleSelection.length === 0}
              onClick={() => {
                if (oauthBusy) {
                  cancelPendingOAuth();
                } else {
                  void handleStartBundleOAuth();
                }
              }}
              className="mt-4 flex h-12 w-full items-center justify-center gap-2 rounded-full bg-blue-600 text-sm font-semibold text-white transition-[transform,background-color] duration-150 ease-out hover:bg-blue-500 active:scale-[0.98] disabled:opacity-50"
            >
              {oauthBusy ? (
                <>
                  <Loader2 className="size-4 animate-spin" />
                  <span>
                    {isVi ? "Đang chờ trình duyệt… (Chạm để hủy)" : "Waiting for browser… (Cancel)"}
                  </span>
                </>
              ) : (
                <>
                  <span className="tabular-nums">
                    {isVi
                      ? `Kết nối ${bundleSelection.length} ứng dụng`
                      : `Connect ${bundleSelection.length} apps`}
                  </span>
                  <ArrowUpRight className="size-4" />
                </>
              )}
            </button>
          </div>
        </div>
      ) : null}

      {/* ── MODAL 3: ADD CUSTOM REMOTE MCP URL ─────────────────────────────────────── */}
      {customModalOpen ? (
        <div
          className="fixed inset-0 z-50 flex items-end justify-center bg-black/65 p-2.5 sm:items-center"
          onClick={() => setCustomModalOpen(false)}
        >
          <div
            className="w-full max-w-md rounded-[28px] border border-border/80 bg-card px-5 pt-3 pb-[max(1.25rem,env(safe-area-inset-bottom))] shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="mx-auto mb-3 h-1 w-9 rounded-full bg-border" />
            <div className="flex items-center justify-between">
              <h3 className="text-base font-bold text-foreground">
                {isVi ? "Thêm Remote MCP tùy chỉnh" : "Add custom Remote MCP"}
              </h3>
              <button
                type="button"
                aria-label={isVi ? "Đóng" : "Close"}
                onClick={() => setCustomModalOpen(false)}
                className="flex size-9 items-center justify-center rounded-full bg-surface text-foreground-subtle"
              >
                <X className="size-4" />
              </button>
            </div>
            <div className="mt-4 flex flex-col gap-3">
              <div>
                <label className="mb-1 block text-xs font-medium text-foreground-subtle">
                  {isVi ? "Tên dịch vụ" : "Service name"}
                </label>
                <input
                  type="text"
                  value={customName}
                  onChange={(e) => setCustomName(e.target.value)}
                  placeholder="My Internal MCP"
                  className="h-10 w-full rounded-[12px] border border-border bg-surface px-3 text-sm text-foreground focus:border-primary focus:outline-none"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs font-medium text-foreground-subtle">
                  Remote MCP URL
                </label>
                <input
                  type="url"
                  value={customUrl}
                  onChange={(e) => setCustomUrl(e.target.value)}
                  placeholder="https://mcp.example.com/mcp"
                  className="h-10 w-full rounded-[12px] border border-border bg-surface px-3 font-mono text-xs text-foreground focus:border-primary focus:outline-none"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs font-medium text-foreground-subtle">
                  {isVi
                    ? "Bearer Token / API Key (để trống nếu dùng OAuth 2.1 tự động)"
                    : "Bearer Token / API Key (leave blank for automatic OAuth 2.1)"}
                </label>
                <input
                  type="password"
                  value={customToken}
                  onChange={(e) => setCustomToken(e.target.value)}
                  placeholder={isVi ? "Tùy chọn…" : "Optional…"}
                  className="h-10 w-full rounded-[12px] border border-border bg-surface px-3 text-xs text-foreground focus:border-primary focus:outline-none"
                />
              </div>
              <button
                type="button"
                onClick={() => void handleAddCustomMcp()}
                className="mt-1 h-11 w-full rounded-full bg-foreground text-sm font-semibold text-background transition-[transform] duration-150 active:scale-[0.98]"
              >
                {isVi ? "Thêm kết nối" : "Add connector"}
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
