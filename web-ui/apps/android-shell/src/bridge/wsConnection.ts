import {
  ChannelClient,
  Emitter,
  ProtocolMessageType,
  SocketProtocol,
  VSBuffer,
  type IChannel,
  type ISocket,
} from "@zcode/rpc";
import { RemoteServiceAccess } from "@zcode/client";
import type { IServiceAccessor } from "@zcode/services";
import { getNativeBridge } from "./androidBridge.js";

const MASKED_API_KEY_SENTINEL = "••••••••";
const WS_HANDSHAKE_TIMEOUT_MS = 5_000;
const WS_PING_DEFAULT_TIMEOUT_MS = 2_500;
const KEEP_ALIVE_FRAME = new Uint8Array([
  ProtocolMessageType.KeepAlive,
  0, 0, 0, 0,
  0, 0, 0, 0,
  0, 0, 0, 0,
]);

export const ANDROIDCODE_EXTENSIONS_CHANNEL = "androidcode-extensions";

export interface AndroidWsConnection {
  services: IServiceAccessor;
  channelClient: ChannelClient;
  extensionsChannel: IChannel;
  socket: WebSocket;
  /** Sends a lightweight SocketProtocol KeepAlive frame and verifies a reply within timeoutMs. */
  ping: (timeoutMs?: number) => Promise<boolean>;
  dispose: () => void;
}

export interface ConnectAndroidWsOptions {
  wsUrl: string;
  onClose?: (event: { code: number; reason: string; wasClean: boolean }) => void;
}

function wrapWebSocketAsRpcSocket(ws: WebSocket): ISocket {
  const onData = new Emitter<VSBuffer>();
  const onClose = new Emitter<void>();
  const onEnd = new Emitter<void>();

  ws.binaryType = "arraybuffer";
  ws.addEventListener("message", (event) => {
    if (event.data instanceof ArrayBuffer) {
      onData.fire(VSBuffer.wrap(new Uint8Array(event.data)));
    } else if (event.data instanceof Blob) {
      void event.data.arrayBuffer().then((buf) => {
        onData.fire(VSBuffer.wrap(new Uint8Array(buf)));
      });
    }
  });
  ws.addEventListener("close", () => {
    onClose.fire();
    onEnd.fire();
  });
  ws.addEventListener("error", () => {
    onClose.fire();
    onEnd.fire();
  });

  return {
    onData: onData.event,
    onClose: onClose.event,
    onEnd: onEnd.event,
    write(buffer: VSBuffer) {
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(buffer.buffer as Uint8Array<ArrayBuffer>);
      }
    },
    end() {
      ws.close();
    },
    drain() {
      return Promise.resolve();
    },
    dispose() {
      ws.close();
    },
  };
}

const OFFLINE_DISPOSABLE = { dispose: () => {} };
const OFFLINE_EVENT = () => OFFLINE_DISPOSABLE;

const EMPTY_SOURCE_SERVER_SNAPSHOT = {
  generation: 0,
  profiles: [],
  servers: [],
  workspaceHistory: [],
  states: [],
  failedPathCount: 0,
  abandonedPathCount: 0,
  migrationCounts: [],
};

const EMPTY_OAUTH_AVAILABILITY = {
  loginProvider: null,
  userId: null,
  sessionRevision: null,
  families: [],
};

/**
 * Wraps optional/cloud-only services so if the local offline Rust bridge returns
 * an unimplemented/disabled error (or a target service is undefined offline),
 * the UI receives clean schema-valid empty/disabled defaults instead of throwing TypeError.
 */
function createOfflineFallbackProxy<T extends object>(
  target: T | undefined | null,
  defaults: Record<string, unknown>,
): T {
  const safeTarget = (target && typeof target === "object" ? target : {}) as T;
  return new Proxy(safeTarget, {
    get(obj, prop, receiver) {
      if (prop === "then" || typeof prop === "symbol") {
        return undefined;
      }
      const key = String(prop);
      if (key in defaults) {
        const val = defaults[key];
        return typeof val === "function" ? val : () => Promise.resolve(val);
      }
      const orig = Reflect.get(obj, prop, receiver);
      if (typeof orig === "function") {
        if (key.startsWith("onDynamic")) {
          return (...args: unknown[]) => {
            try {
              const ev = orig.apply(obj, args);
              return typeof ev === "function" ? ev : OFFLINE_EVENT;
            } catch {
              return OFFLINE_EVENT;
            }
          };
        }
        if (key.startsWith("on")) {
          return (...args: unknown[]) => {
            try {
              return orig.apply(obj, args);
            } catch {
              return OFFLINE_DISPOSABLE;
            }
          };
        }
        return (...args: unknown[]) => {
          try {
            const result = orig.apply(obj, args);
            if (result && typeof (result as Promise<unknown>).catch === "function") {
              return (result as Promise<unknown>).catch(() => null);
            }
            return result;
          } catch {
            return Promise.resolve(null);
          }
        };
      }
      if (orig !== undefined) {
        return orig;
      }
      if (key.startsWith("onDynamic")) {
        return () => OFFLINE_EVENT;
      }
      if (key.startsWith("on")) {
        return OFFLINE_EVENT;
      }
      return () => Promise.resolve(null);
    },
  });
}

function extractApiKeyMutation(
  payload: unknown,
): { kind: "set"; secret: string } | { kind: "clear" } | { kind: "unchanged" } {
  if (!payload || typeof payload !== "object") return { kind: "unchanged" };
  const record = payload as Record<string, unknown>;
  const initialConfig =
    record.initialConfig && typeof record.initialConfig === "object"
      ? (record.initialConfig as Record<string, unknown>)
      : undefined;
  const access =
    record.access && typeof record.access === "object"
      ? (record.access as Record<string, unknown>)
      : initialConfig?.access && typeof initialConfig.access === "object"
        ? (initialConfig.access as Record<string, unknown>)
        : undefined;
  const api =
    record.api && typeof record.api === "object"
      ? (record.api as Record<string, unknown>)
      : initialConfig?.api && typeof initialConfig.api === "object"
        ? (initialConfig.api as Record<string, unknown>)
        : undefined;

  const sources: Array<Record<string, unknown> | undefined> = [record, access, api];
  for (const src of sources) {
    if (!src || !("apiKey" in src)) continue;
    const raw = src.apiKey;
    if (raw === null) return { kind: "clear" };
    if (typeof raw === "string") {
      const trimmed = raw.trim();
      if (trimmed.length === 0) return { kind: "clear" };
      if (trimmed === MASKED_API_KEY_SENTINEL) return { kind: "unchanged" };
      return { kind: "set", secret: trimmed };
    }
  }
  return { kind: "unchanged" };
}

function cacheProviderCredentialRefs(view: unknown, refCache: Map<string, string>): void {
  if (!view || typeof view !== "object") return;
  const providers = (view as { providers?: unknown }).providers;
  if (!Array.isArray(providers)) return;
  for (const item of providers) {
    if (!item || typeof item !== "object") continue;
    const rec = item as Record<string, unknown>;
    const pid =
      typeof rec.providerId === "string"
        ? rec.providerId.trim()
        : typeof rec.id === "string"
          ? rec.id.trim()
          : "";
    const credRef = typeof rec.credentialRef === "string" ? rec.credentialRef.trim() : "";
    if (pid && credRef) {
      refCache.set(pid, credRef);
    }
  }
}

function resolveCredentialRefForProvider(
  view: unknown,
  providerId: string | undefined,
  refCache: Map<string, string>,
): string | null {
  cacheProviderCredentialRefs(view, refCache);
  const pid = providerId?.trim() ?? "";
  if (!pid) return null;
  return refCache.get(pid) ?? `cred_${pid}`;
}

function mirrorSecretPutToAndroidKeystore(credentialRef: string, secret: string): void {
  const ref = credentialRef.trim();
  const val = secret.trim();
  if (!ref || !val || val === MASKED_API_KEY_SENTINEL) return;
  try {
    getNativeBridge()?.putCredentialSecret?.(ref, val);
  } catch {
    // Non-fatal: Rust in-memory SecretStore still holds the live session secret.
  }
}

function mirrorSecretDeleteToAndroidKeystore(credentialRef: string): void {
  const ref = credentialRef.trim();
  if (!ref) return;
  try {
    getNativeBridge()?.deleteCredentialSecret?.(ref);
  } catch {
    // Non-fatal cleanup.
  }
}

function wrapServicesWithOfflineSafety(
  raw: RemoteServiceAccess,
  channelClient: ChannelClient,
): IServiceAccessor {
  const zcodeAgentChannel = channelClient.getChannel("zcode-agent");
  const providerCredRefCache = new Map<string, string>();

  const mirroredProviderSettings = raw.providerSettingsService
    ? new Proxy(raw.providerSettingsService, {
        get(target, prop, receiver) {
          if (prop === "getView") {
            return async (...args: unknown[]) => {
              const view = await (target.getView as (...a: unknown[]) => Promise<unknown>)(...args);
              cacheProviderCredentialRefs(view, providerCredRefCache);
              return view;
            };
          }
          if (prop === "createPersonalProvider") {
            return async (input?: unknown) => {
              const mutation = extractApiKeyMutation(input);
              const result = await target.createPersonalProvider(input as never);
              const createdId =
                typeof result?.providerId === "string" ? result.providerId : undefined;
              const credRef = resolveCredentialRefForProvider(
                result?.view,
                createdId,
                providerCredRefCache,
              );
              if (credRef && mutation.kind === "set") {
                mirrorSecretPutToAndroidKeystore(credRef, mutation.secret);
              }
              return result;
            };
          }
          if (prop === "savePersonalProviderOverlay") {
            return async (providerId: string, config: unknown, metadata?: unknown) => {
              const mutation = extractApiKeyMutation(config);
              const view = await target.savePersonalProviderOverlay(
                providerId,
                config as never,
                metadata as never,
              );
              const credRef = resolveCredentialRefForProvider(
                view,
                providerId,
                providerCredRefCache,
              );
              if (credRef) {
                if (mutation.kind === "set") {
                  mirrorSecretPutToAndroidKeystore(credRef, mutation.secret);
                } else if (mutation.kind === "clear") {
                  mirrorSecretDeleteToAndroidKeystore(credRef);
                }
              }
              return view;
            };
          }
          if (prop === "deletePersonalProvider") {
            return async (providerId: string) => {
              const credRef =
                providerCredRefCache.get(providerId.trim()) ?? `cred_${providerId.trim()}`;
              const view = await target.deletePersonalProvider(providerId);
              providerCredRefCache.delete(providerId.trim());
              cacheProviderCredentialRefs(view, providerCredRefCache);
              if (providerId.trim()) {
                mirrorSecretDeleteToAndroidKeystore(credRef);
              }
              return view;
            };
          }
          const orig = Reflect.get(target, prop, receiver);
          return typeof orig === "function" ? orig.bind(target) : orig;
        },
      })
    : raw.providerSettingsService;

  const mirroredCredentialService = raw.credentialService
    ? new Proxy(raw.credentialService, {
        get(target, prop, receiver) {
          if (prop === "save" || prop === "set") {
            return async (key: string, value: string) => {
              const orig = Reflect.get(target, prop, receiver) as (
                k: string,
                v: string,
              ) => Promise<void>;
              const res = await orig.call(target, key, value);
              if (typeof key === "string" && typeof value === "string") {
                mirrorSecretPutToAndroidKeystore(key, value);
              }
              return res;
            };
          }
          if (prop === "delete" || prop === "remove") {
            return async (key: string) => {
              const orig = Reflect.get(target, prop, receiver) as (k: string) => Promise<void>;
              const res = await orig.call(target, key);
              if (typeof key === "string") {
                mirrorSecretDeleteToAndroidKeystore(key);
              }
              return res;
            };
          }
          const orig = Reflect.get(target, prop, receiver);
          return typeof orig === "function" ? orig.bind(target) : orig;
        },
      })
    : raw.credentialService;

  const safeOAuth = createOfflineFallbackProxy(raw.oauthService, {
    onDidChangeSession: OFFLINE_EVENT,
    onDidChange: OFFLINE_EVENT,
    getProviders: () => Promise.resolve([]),
    getActiveProvider: () => Promise.resolve(null),
    getAccountAvailability: () => Promise.resolve(EMPTY_OAUTH_AVAILABILITY),
    getWebsiteSession: () => Promise.resolve(null),
    refreshAccountProfile: () => Promise.resolve(EMPTY_OAUTH_AVAILABILITY),
    restoreCachedSession: () => Promise.resolve(null),
    restoreCachedSessionState: () => Promise.resolve({ status: "signed-out" }),
    restoreSession: () => Promise.resolve(null),
    pollPendingOAuth: () => Promise.resolve(null),
    handleCallback: () => Promise.resolve({ kind: "duplicate", provider: "bigmodel" }),
    refreshToken: () => Promise.resolve(null),
    logout: () => Promise.resolve(),
    logoutAll: () => Promise.resolve(),
    cancelPending: () => Promise.resolve(),
    getStatus: () => Promise.resolve({ authenticated: false, provider: null, userInfo: null }),
    getAccessToken: () => Promise.resolve(null),
    getZCodeJwtToken: () => Promise.resolve(null),
  });

  const safeOnboarding = createOfflineFallbackProxy(raw.onboardingRecordService, {
    shouldOnboard: () => Promise.resolve(false),
    shouldShowOnboarding: () => Promise.resolve(false),
    getLatestEntry: () =>
      Promise.resolve({ occupation: "developer", interfaceMode: "coding", completed: true }),
    appendRecord: () => Promise.resolve(),
    dismissOnboarding: () => Promise.resolve(),
    claimAnonymousRecord: () => Promise.resolve(),
    syncSettingsFromRecord: () => Promise.resolve(null),
    updateRecordPreferences: () => Promise.resolve(),
    getRecords: () => Promise.resolve(null),
    clearRecords: () => Promise.resolve(),
  });

  const safeMarketing = createOfflineFallbackProxy(raw.marketingTouchService, {
    query: () => Promise.resolve({ deliveries: [] }),
    report: () => Promise.resolve(),
  });

  const safeCloudContent = createOfflineFallbackProxy(raw.cloudContentService, {
    readPublishedMedia: () => Promise.resolve(""),
    prepare: () => Promise.resolve(null),
    release: () => Promise.resolve(),
    prepareAsset: () => Promise.resolve(null),
    releaseAsset: () => Promise.resolve(),
  });

  const safeCodingPlan = createOfflineFallbackProxy(raw.codingPlanSubscriptionService, {
    getOffPeakClientConfig: () =>
      Promise.resolve({
        enabled: false,
        modelSelectionView: { revision: 0, providers: [] },
      }),
    getDynamicWorkflowClientConfig: () =>
      Promise.resolve({
        mode: "enabled",
        enabled: true,
        source: "default",
        offeredMode: "enabled",
      }),
    getStartPlanPreview: () => Promise.resolve(null),
    getManualClaimPlanPreviews: () => Promise.resolve({ items: [], fetchedAt: 0 }),
    getStaticProducts: () => Promise.resolve({ products: [] }),
    getStaticTeamProducts: () => Promise.resolve({ products: [] }),
    getModelContextBudgetStrategy: () => Promise.resolve(null),
    getBillingDiscount: () => Promise.resolve(null),
    getRequestVerificationConfig: () => Promise.resolve(null),
    getForceUpdateConfig: () => Promise.resolve(null),
    checkPendingOrders: () => Promise.resolve({ orders: [] }),
    queryStripeCards: () => Promise.resolve({ cards: [] }),
    checkPaypalSupport: () => Promise.resolve({ supported: false }),
    getEnterprisePendingOrders: () => Promise.resolve({ orders: [] }),
    getStatus: () => Promise.resolve({ subscribed: false, plan: null }),
    getDynamicWorkflowAvailability: () => Promise.resolve({ enabled: true, source: "local" }),
    getOffPeakConfig: () => Promise.resolve({ enabled: false }),
    onDidChange: OFFLINE_EVENT,
  });

  const safeCua = createOfflineFallbackProxy(raw.cuaPermissionService, {
    getStatus: () => Promise.resolve({ available: false, reason: "android_local_shell" }),
    restartHelper: () => Promise.resolve({ ok: false, reason: "unsupported_on_android" }),
  });

  const safeHighspeed = createOfflineFallbackProxy(raw.highspeedCardService, {
    prepareTurn: () =>
      Promise.resolve({ kind: "fallback", reason: "unavailable", nextDrawAt: null }),
    getSnapshot: () => Promise.resolve({ card: null, nextDrawAt: null, drawing: false }),
    invalidateCard: () => Promise.resolve(false),
    getCurrentOwnerKey: () => Promise.resolve(null),
    healthy: () => Promise.resolve(null),
    getState: () => Promise.resolve({ enabled: false, cards: [] }),
    onDidChange: OFFLINE_EVENT,
  });

  const safeOffPeak = createOfflineFallbackProxy(raw.offPeakTaskService, {
    list: () => Promise.resolve([]),
    listTasks: () => Promise.resolve([]),
    get: () => Promise.resolve(null),
    getCodingPlanSupport: () => Promise.resolve({ supported: false }),
    getTakeNumberAvailability: () => Promise.resolve({ available: false }),
    onDidChange: OFFLINE_EVENT,
  });

  const safeFeedback = createOfflineFallbackProxy(raw.feedbackService, {
    list: () => Promise.resolve({ items: [], total: 0 }),
    listTickets: () => Promise.resolve({ items: [], total: 0 }),
    onDynamicUploadProgress: () => OFFLINE_EVENT,
    onProgress: OFFLINE_EVENT,
    cleanupPreparedLogArchive: () => Promise.resolve(),
    revealLogArchive: () => Promise.resolve(false),
  });

  const safeShare = createOfflineFallbackProxy(raw.conversationShareService, {
    getImportedConversation: () => Promise.resolve(null),
    listManagedShares: () => Promise.resolve({ items: [], total: 0 }),
    getCapabilities: () => Promise.resolve({ publish: false, import: false }),
    isSupported: () => Promise.resolve(false),
    onDynamicPublishProgress: () => OFFLINE_EVENT,
    onDynamicImportProgress: () => OFFLINE_EVENT,
    onProgress: OFFLINE_EVENT,
  });

  const safeSourceServerManagement = createOfflineFallbackProxy(raw.sourceServerManagementService, {
    getSnapshot: () => Promise.resolve(EMPTY_SOURCE_SERVER_SNAPSHOT),
    getRecentOperationLogs: () => Promise.resolve([]),
    getSourceRunningTasks: () => Promise.resolve([]),
    cancelSourceUpdate: () => Promise.resolve({ cancelled: false }),
    connectProfile: () => Promise.resolve(EMPTY_SOURCE_SERVER_SNAPSHOT),
    disconnectSource: () => Promise.resolve(EMPTY_SOURCE_SERVER_SNAPSHOT),
    confirmIdentityChange: () => Promise.resolve(EMPTY_SOURCE_SERVER_SNAPSHOT),
    updateSource: () => Promise.resolve(EMPTY_SOURCE_SERVER_SNAPSHOT),
    onDidChangeState: OFFLINE_EVENT,
    onDidChangeDirectory: OFFLINE_EVENT,
    onDidAppendOperationLog: OFFLINE_EVENT,
    onOperationLog: OFFLINE_EVENT,
  });

  const safeDeviceSyncState = createOfflineFallbackProxy(raw.deviceSyncStateService, {
    getDeviceSyncStates: () => Promise.resolve({}),
    recordDeviceSyncResult: () => Promise.resolve(),
    getState: () => Promise.resolve({ devices: [] }),
    listDevices: () => Promise.resolve([]),
    onDidChange: OFFLINE_EVENT,
  });

  const safeSettingsSync = createOfflineFallbackProxy(raw.settingsSyncService, {
    getStatus: () => Promise.resolve({ enabled: false }),
    onDidChange: OFFLINE_EVENT,
  });

  // Route local MCP directory & workspace status operations through `zcode-agent`
  // so they persist in ac-daemon instead of hitting static offline defaults.
  const liveMcpSync = createOfflineFallbackProxy(raw.mcpSyncService, {
    loadMcpFromUserDirectory: (payload?: unknown) =>
      zcodeAgentChannel
        .call("loadMcpFromUserDirectory", payload ?? {})
        .catch(() => ({ servers: [], existingNames: [] })),
    saveMcpToUserDirectory: (payload: unknown) =>
      zcodeAgentChannel
        .call("saveMcpToUserDirectory", payload ?? {})
        .then(() => undefined),
    listWorkspaceMcpServerStatuses: (payload: unknown) =>
      zcodeAgentChannel
        .call("listWorkspaceMcpServerStatuses", payload ?? {})
        .catch(() => ({ statuses: {} })),
    setWorkspaceMcpTrust: (payload: unknown) =>
      zcodeAgentChannel
        .call("setWorkspaceMcpTrust", payload ?? {})
        .catch(() => ({ accepted: false })),
    migrateLegacyCommonMcp: () =>
      Promise.resolve({ migrated: false, migratedNames: [], skippedNames: [] }),
    exportMcpDataSync: () => Promise.resolve({ sourceHomeDir: "", items: [] }),
    importMcpDataSync: () => Promise.resolve({ imported: 0, skipped: 0 }),
  });

  const overrides: Partial<IServiceAccessor> = {
    oauthService: safeOAuth,
    onboardingRecordService: safeOnboarding,
    marketingTouchService: safeMarketing,
    cloudContentService: safeCloudContent,
    codingPlanSubscriptionService: safeCodingPlan,
    cuaPermissionService: safeCua,
    highspeedCardService: safeHighspeed,
    offPeakTaskService: safeOffPeak,
    feedbackService: safeFeedback,
    conversationShareService: safeShare,
    sourceServerManagementService: safeSourceServerManagement,
    deviceSyncStateService: safeDeviceSyncState,
    settingsSyncService: safeSettingsSync,
    mcpSyncService: liveMcpSync,
    providerSettingsService: mirroredProviderSettings,
    credentialService: mirroredCredentialService,
  };

  return new Proxy(raw, {
    get(target, prop, receiver) {
      if (prop in overrides) {
        return overrides[prop as keyof IServiceAccessor];
      }
      return Reflect.get(target, prop, receiver);
    },
  });
}

export function connectAndroidLoopbackWs(
  options: ConnectAndroidWsOptions,
): Promise<AndroidWsConnection> {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(options.wsUrl);
    ws.binaryType = "arraybuffer";
    let settled = false;

    const clearHandshakeTimer = () => {
      if (handshakeTimer !== null) {
        window.clearTimeout(handshakeTimer);
        handshakeTimer = null;
      }
    };

    let handshakeTimer: number | null = window.setTimeout(() => {
      handshakeTimer = null;
      if (!settled) {
        settled = true;
        try {
          ws.close();
        } catch {
          // ignore
        }
        reject(new Error(`Timed out connecting to local AndroidCode bridge (${options.wsUrl.split("?")[0]})`));
      }
    }, WS_HANDSHAKE_TIMEOUT_MS);

    ws.addEventListener("error", () => {
      clearHandshakeTimer();
      if (!settled) {
        settled = true;
        reject(new Error(`Unable to connect to local AndroidCode bridge (${options.wsUrl.split("?")[0]})`));
      }
    });

    ws.addEventListener("close", (event) => {
      clearHandshakeTimer();
      if (settled) {
        options.onClose?.({
          code: event.code,
          reason: event.reason,
          wasClean: event.wasClean,
        });
      } else {
        settled = true;
        reject(
          new Error(
            event.reason
              ? `Bridge closed before ready: ${event.reason}`
              : `Bridge closed before ready (code ${event.code})`,
          ),
        );
      }
    });

    ws.addEventListener("open", () => {
      if (settled) {
        try {
          ws.close();
        } catch {
          // ignore
        }
        return;
      }
      clearHandshakeTimer();
      settled = true;
      const rpcSocket = wrapWebSocketAsRpcSocket(ws);
      const protocol = new SocketProtocol(rpcSocket);
      const channelClient = new ChannelClient(protocol);
      const rawServices = new RemoteServiceAccess(channelClient, {
        managedWorktreeService: true,
        managedWorktreeInventoryService: true,
      });
      const services = wrapServicesWithOfflineSafety(rawServices, channelClient);
      const extensionsChannel = channelClient.getChannel(ANDROIDCODE_EXTENSIONS_CHANNEL);

      const ping = (timeoutMs = WS_PING_DEFAULT_TIMEOUT_MS): Promise<boolean> => {
        if (ws.readyState !== WebSocket.OPEN) {
          return Promise.resolve(false);
        }
        return new Promise<boolean>((resolvePing) => {
          let done = false;
          const finish = (ok: boolean) => {
            if (done) return;
            done = true;
            window.clearTimeout(timer);
            ws.removeEventListener("message", onAlive);
            ws.removeEventListener("close", onDead);
            ws.removeEventListener("error", onDead);
            resolvePing(ok);
          };
          const onAlive = () => finish(true);
          const onDead = () => finish(false);
          const timer = window.setTimeout(() => finish(false), Math.max(300, timeoutMs));

          ws.addEventListener("message", onAlive, { once: true });
          ws.addEventListener("close", onDead, { once: true });
          ws.addEventListener("error", onDead, { once: true });
          try {
            ws.send(KEEP_ALIVE_FRAME);
          } catch {
            finish(false);
          }
        });
      };

      resolve({
        services,
        channelClient,
        extensionsChannel,
        socket: ws,
        ping,
        dispose: () => {
          try {
            channelClient.dispose();
          } catch {
            // ignore
          }
          try {
            ws.close();
          } catch {
            // ignore
          }
        },
      });
    });
  });
}
