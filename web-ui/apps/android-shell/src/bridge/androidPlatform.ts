import type {
  DesktopTitleBarTheme,
  IPlatformService,
  LoadCliMcpFromUserDirectoryRequest,
  LoadCliMcpFromUserDirectoryResult,
  MigrateLegacyCommonMcpResult,
  SaveCliMcpToUserDirectoryRequest,
  SaveFileRequest,
  SaveFileResult,
  WebRemoteControlStatus,
} from "@zcode/shared";
import type { IMcpSyncService } from "@zcode/services";
import {
  isTaskNotificationEnabled,
  isTaskNotificationSoundPreferenceEnabled,
} from "@/lib/taskNotificationPreferences.js";
import { getDefaultFileDisplayBasePath } from "@/lib/fileDisplay.js";
import {
  buildLoopbackLocalPreviewUrl,
  getNativeBridge,
  invokeAsyncBridge,
  type AndroidCodeBootConfig,
} from "./androidBridge.js";

const DEVICE_ID_STORAGE_KEY = "androidcode:device-id";

function readOrCreateStableDeviceId(boot: AndroidCodeBootConfig): string {
  const fromBridge = getNativeBridge()?.getDeviceId?.();
  if (fromBridge && fromBridge.trim()) return fromBridge.trim();
  if (boot.deviceId && boot.deviceId.trim()) return boot.deviceId.trim();
  try {
    const existing = window.localStorage.getItem(DEVICE_ID_STORAGE_KEY);
    if (existing) return existing;
    const generated =
      typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
        ? `androidcode-${crypto.randomUUID()}`
        : `androidcode-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
    window.localStorage.setItem(DEVICE_ID_STORAGE_KEY, generated);
    return generated;
  } catch {
    return "androidcode-local-device";
  }
}

async function saveBrowserOrAndroidFile(payload: SaveFileRequest): Promise<SaveFileResult> {
  try {
    let href: string;
    let revoke = false;
    if (payload.data) {
      const blob = new Blob([payload.data]);
      href = URL.createObjectURL(blob);
      revoke = true;
    } else if (payload.sourceUrl) {
      href = payload.sourceUrl;
    } else {
      return { success: false, error: "missing_file_payload" };
    }

    const anchor = document.createElement("a");
    anchor.href = href;
    anchor.download = payload.suggestedName || "download";
    anchor.rel = "noopener";
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    if (revoke) {
      window.setTimeout(() => URL.revokeObjectURL(href), 10_000);
    }
    return { success: true };
  } catch (error) {
    return {
      success: false,
      error: error instanceof Error ? error.message : String(error),
    };
  }
}

export async function copyToClipboardNativeOrWeb(text: string): Promise<boolean> {
  const bridge = getNativeBridge();
  if (bridge?.copyClipboard) {
    try {
      if (bridge.copyClipboard(text)) return true;
    } catch {
      // fall through to browser clipboard
    }
  }
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // fall through
  }
  return false;
}

export async function requestNativeVoiceInput(locale?: string): Promise<string | null> {
  const bridge = getNativeBridge();
  if (!bridge?.voiceInput) {
    throw new Error("stt_unavailable");
  }
  const transcript = await invokeAsyncBridge<string | null>((cbId) =>
    bridge.voiceInput!(cbId, locale ?? document.documentElement.lang ?? "en-US"),
  );
  return typeof transcript === "string" && transcript.trim().length > 0 ? transcript.trim() : null;
}

export function openNativeTerminal(workspacePath?: string, initialCommand?: string): boolean {
  const bridge = getNativeBridge();
  if (!bridge?.openNativeTerminal) return false;
  bridge.openNativeTerminal(workspacePath, initialCommand);
  return true;
}

export function openNativePreview(url?: string): boolean {
  const bridge = getNativeBridge();
  if (!bridge?.openNativePreview) return false;
  bridge.openNativePreview(url);
  return true;
}

export function openNativeRuntimeEnvironments(): boolean {
  const bridge = getNativeBridge();
  if (!bridge?.openRuntimeEnvironments) return false;
  bridge.openRuntimeEnvironments();
  return true;
}

export function openNativeStorageSettings(): boolean {
  const bridge = getNativeBridge();
  if (!bridge?.openStorageSettings) return false;
  bridge.openStorageSettings();
  return true;
}

export function shareNativeFile(filePath: string, mimeType?: string): boolean {
  const bridge = getNativeBridge();
  if (!bridge?.shareFile) return false;
  bridge.shareFile(filePath, mimeType);
  return true;
}

function fileUrlToLocalPath(rawUrl: string): string | null {
  const trimmed = rawUrl.trim();
  if (!/^file:\/\//i.test(trimmed)) return null;
  try {
    const parsed = new URL(trimmed);
    return decodeURIComponent(parsed.pathname);
  } catch {
    return trimmed.replace(/^file:\/\//i, "");
  }
}

function isBrowserPreviewablePath(filePath: string): boolean {
  return /\.(?:html?|svg|xhtml)$/i.test(filePath.trim());
}

export function triggerSafImportWorkspace(): boolean {
  const bridge = getNativeBridge();
  if (!bridge?.importWorkspaceSaf) return false;
  bridge.importWorkspaceSaf();
  return true;
}

export function triggerSafExportWorkspace(workspacePath?: string): boolean {
  const bridge = getNativeBridge();
  if (!bridge?.exportWorkspaceSaf) return false;
  bridge.exportWorkspaceSaf(workspacePath);
  return true;
}

function resolveAndroidWorkspaceFilePath(rawPath: string, boot: AndroidCodeBootConfig): string {
  const trimmed = rawPath.trim();
  if (!trimmed) return trimmed;
  const activeWs = getDefaultFileDisplayBasePath()?.trim() || boot.workspace?.trim() || "";
  if (!activeWs) return trimmed;
  const normalizedWs = activeWs.replace(/\/+$/, "");
  // Already inside an Android/Unix workspace or app home path
  if (
    trimmed.startsWith(`${normalizedWs}/`) ||
    trimmed === normalizedWs ||
    trimmed.startsWith("/data/") ||
    trimmed.startsWith("/storage/") ||
    /^[A-Za-z]:[\\/]/.test(trimmed)
  ) {
    return trimmed;
  }
  const rel = trimmed.replace(/^\/+/, "");
  if (!rel || rel.split("/").some((seg) => seg === "." || seg === "..")) {
    return trimmed;
  }
  return `${normalizedWs}/${rel}`;
}

function triggerAndroidSafSync(path?: string): void {
  try {
    getNativeBridge()?.syncWorkspaceSaf?.(path);
  } catch {
    // non-fatal
  }
}

export function createAndroidPlatform(
  boot: AndroidCodeBootConfig,
  getMcpSync?: () => Pick<
    IMcpSyncService,
    "loadMcpFromUserDirectory" | "saveMcpToUserDirectory"
  > | null,
): IPlatformService & {
  requestNativeVoiceTranscript?: (locale?: string) => Promise<string | null>;
} {
  const deviceId = readOrCreateStableDeviceId(boot);
  const noopDisposer = () => () => {};
  const notificationClickListeners = new Set<(taskId: string) => void>();
  let pendingNotificationTaskId: string | null = null;

  try {
    getNativeBridge()?.syncTaskNotificationPrefs?.(
      isTaskNotificationEnabled(),
      isTaskNotificationSoundPreferenceEnabled(),
    );
  } catch {
    // non-fatal outside Android WebView
  }

  if (typeof window !== "undefined") {
    window.__androidCodeOpenSession = (sessionId: string) => {
      const cleaned = String(sessionId ?? "").trim();
      if (!cleaned) return;
      if (notificationClickListeners.size === 0) {
        pendingNotificationTaskId = cleaned;
        return;
      }
      for (const listener of notificationClickListeners) {
        try {
          listener(cleaned);
        } catch {
          // non-fatal listener error
        }
      }
    };
  }

  return {
    canSelectFilePath: Boolean(
      getNativeBridge()?.selectDirectoryAsync || getNativeBridge()?.selectDirectory,
    ),
    canOpenLocalFiles: Boolean(
      getNativeBridge()?.openFileInBrowser ||
        getNativeBridge()?.openLocalFile ||
        getNativeBridge()?.openInFileManager ||
        getNativeBridge()?.openInFileManagerAsync ||
        getNativeBridge()?.shareFile,
    ),
    requestNativeVoiceTranscript: getNativeBridge()?.voiceInput
      ? (locale?: string) => requestNativeVoiceInput(locale)
      : undefined,
    saveFile: saveBrowserOrAndroidFile,

    async selectDirectory(): Promise<string | null> {
      const bridge = getNativeBridge();
      if (bridge?.selectDirectoryAsync) {
        try {
          const result = await invokeAsyncBridge<string | null>((cbId) =>
            bridge.selectDirectoryAsync!(cbId),
          );
          return typeof result === "string" && result.trim() ? result.trim() : null;
        } catch {
          return null;
        }
      }
      if (bridge?.selectDirectory) {
        try {
          const result = bridge.selectDirectory();
          return typeof result === "string" && result.trim() ? result.trim() : null;
        } catch {
          return null;
        }
      }
      return null;
    },

    async selectDirectories(): Promise<string[]> {
      const single = await this.selectDirectory();
      return single ? [single] : [];
    },

    async selectFile(): Promise<string | null> {
      const bridge = getNativeBridge();
      if (bridge?.selectFileAsync) {
        try {
          const result = await invokeAsyncBridge<string | null>((cbId) =>
            bridge.selectFileAsync!(cbId),
          );
          return typeof result === "string" && result.trim() ? result.trim() : null;
        } catch {
          return null;
        }
      }
      if (bridge?.selectFile) {
        try {
          const result = bridge.selectFile();
          return typeof result === "string" && result.trim() ? result.trim() : null;
        } catch {
          return null;
        }
      }
      return null;
    },

    async selectFiles(): Promise<string[]> {
      const single = await this.selectFile();
      return single ? [single] : [];
    },

    getPathForFile: () => null,

    onRemoteConnectionLog: noopDisposer,
    onRemoteSessionClosed: noopDisposer,
    activateOrSetWorkspace: () => Promise.resolve({ activated: false }),
    connectRemote: (options) =>
      Promise.resolve({
        success: false,
        error: `Remote connection (${options.kind}) is managed in AndroidCode Runtime settings`,
      }),
    cancelPendingRemoteConnection: () => Promise.resolve(),
    startWebRemoteControl: () =>
      Promise.reject(new Error("Web remote control host is disabled on Android")),
    stopWebRemoteControl: () => Promise.resolve(),
    getWebRemoteControlStatus: () => Promise.resolve<WebRemoteControlStatus>({ status: "idle" }),
    disposeRemoteSession: () => Promise.resolve(),

    isDockerAvailable: () => Promise.resolve(false),
    listWSLDistros: () => Promise.resolve([]),
    listDockerContainers: () => Promise.resolve([]),
    listSSHConfigAliases: () => Promise.resolve([]),

    async loadMcpFromUserDirectory(
      payload?: LoadCliMcpFromUserDirectoryRequest,
    ): Promise<LoadCliMcpFromUserDirectoryResult> {
      const mcpSync = getMcpSync?.();
      if (!mcpSync) {
        return { servers: [] };
      }
      return await mcpSync.loadMcpFromUserDirectory(payload);
    },

    async saveMcpToUserDirectory(
      payload: SaveCliMcpToUserDirectoryRequest,
    ): Promise<{ success: boolean; error?: string }> {
      const mcpSync = getMcpSync?.();
      if (!mcpSync) {
        return { success: false, error: "Local daemon MCP bridge is not connected" };
      }
      try {
        await mcpSync.saveMcpToUserDirectory(payload);
        return { success: true };
      } catch (err) {
        return {
          success: false,
          error: err instanceof Error ? err.message : String(err),
        };
      }
    },

    migrateLegacyCommonMcp: (): Promise<MigrateLegacyCommonMcpResult> =>
      Promise.resolve({ servers: {}, totalCount: 0, importedCount: 0, skippedCount: 0 }),

    openExternal(url: string): void {
      const trimmed = url?.trim();
      if (!trimmed || trimmed === "about:blank") return;
      const localFromFileUrl = fileUrlToLocalPath(trimmed);
      const bridge = getNativeBridge();
      if (localFromFileUrl) {
        const resolvedLocal = resolveAndroidWorkspaceFilePath(localFromFileUrl, boot);
        triggerAndroidSafSync(resolvedLocal);
        if (bridge?.openFileInBrowser?.(resolvedLocal)) {
          return;
        }
        const previewUrl = buildLoopbackLocalPreviewUrl(boot, resolvedLocal);
        if (previewUrl && bridge?.openExternal) {
          bridge.openExternal(previewUrl);
          return;
        }
      }
      if (bridge?.openExternal) {
        try {
          bridge.openExternal(trimmed);
          return;
        } catch {
          // fallback below
        }
      }
      window.open(trimmed, "_blank", "noopener,noreferrer");
    },

    openFeedback: () => Promise.resolve(),
    openCommunity: () => Promise.resolve(),
    canOpenCommunity: () => Promise.resolve(false),

    async openInFileManager(path: string) {
      const rawCleaned = fileUrlToLocalPath(path) ?? path?.trim();
      if (!rawCleaned) {
        return { success: false, error: "Invalid path" };
      }
      const cleaned = resolveAndroidWorkspaceFilePath(rawCleaned, boot);
      triggerAndroidSafSync(cleaned);
      const bridge = getNativeBridge();
      if (bridge?.openInFileManagerAsync) {
        try {
          await invokeAsyncBridge<string>((cbId) => bridge.openInFileManagerAsync!(cbId, cleaned));
          return { success: true };
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          if (msg === "canceled") {
            return { success: true };
          }
          return { success: false, error: msg };
        }
      }
      if (bridge?.openInFileManager) {
        bridge.openInFileManager(cleaned);
        return { success: true };
      }
      return { success: false, error: "File manager bridge unavailable" };
    },

    async openExternalFile(path: string) {
      const rawCleaned = fileUrlToLocalPath(path) ?? path?.trim();
      if (!rawCleaned) {
        return { success: false, error: "Invalid file path" };
      }
      const cleaned = resolveAndroidWorkspaceFilePath(rawCleaned, boot);
      triggerAndroidSafSync(cleaned);
      const bridge = getNativeBridge();
      if (isBrowserPreviewablePath(cleaned)) {
        if (bridge?.openFileInBrowser?.(cleaned)) {
          return { success: true };
        }
        const previewUrl = buildLoopbackLocalPreviewUrl(boot, cleaned);
        if (previewUrl && bridge?.openExternal) {
          bridge.openExternal(previewUrl);
          return { success: true };
        }
      }
      if (bridge?.openLocalFile?.(cleaned)) {
        return { success: true };
      }
      return { success: false, error: "Unable to open file on device" };
    },

    registerOAuthState: () => {},
    onOAuthCallback: noopDisposer,
    onPaymentCallback: noopDisposer,
    onShareImport: noopDisposer,

    notifyRendererReady(): void {
      try {
        getNativeBridge()?.notifyReady?.();
      } catch {
        // non-fatal
      }
    },

    // Strictly zero cloud telemetry or ARMS uploads.
    reportTelemetryEvent: () => Promise.resolve(),
    reportArmsCustomEvent: () => Promise.resolve(),

    showTaskNotification(payload): void {
      // Background heads-up notifications (with dynamic actions & Direct Reply) are delivered
      // directly from `:core` (`CoreForegroundService`), even when WebView JS is frozen.
      // Avoid duplicate Toasts or double-sounds when backgrounded.
      if (!document.hasFocus()) {
        return;
      }
      const bridge = getNativeBridge();
      if (bridge?.showToast) {
        bridge.showToast(payload.body ? `${payload.title}: ${payload.body}` : payload.title);
      }
    },

    syncWindowTabs: () => {},
    syncWindowUnreadCount: () => {},
    syncActiveTaskSession: () => {},
    syncAppSettings: () => {},
    setShortcutRecordingActive: () => {},
    getCloseToTrayCapability: () =>
      Promise.resolve({ supported: false, gnomeLikeWithoutTray: false }),
    getAutoUpdatePreferences: () => Promise.resolve({ autoDownloadAndInstallUpdates: false }),
    setAutoDownloadAndInstallUpdates: () => Promise.resolve(),
    getSystemLocale: () => {
      const lang = (navigator.language || "en-US").toLowerCase();
      return Promise.resolve(lang.startsWith("zh") ? "zh-CN" : "en-US");
    },
    getSystemLanguageTag: () => Promise.resolve(navigator.language || "en-US"),
    onFocusTab: noopDisposer,
    onNewTab: noopDisposer,
    onCloseActiveContextRequest: noopDisposer,
    onOpenBrowserUrl: noopDisposer,
    onNewTask: noopDisposer,
    onOpenWorkspace: noopDisposer,
    onWindowFullscreenChanged: noopDisposer,
    onTaskNotificationClick: (listener: (taskId: string) => void) => {
      notificationClickListeners.add(listener);
      if (pendingNotificationTaskId) {
        const queued = pendingNotificationTaskId;
        pendingNotificationTaskId = null;
        window.setTimeout(() => {
          try {
            listener(queued);
          } catch {
            // non-fatal
          }
        }, 0);
      }
      return () => {
        notificationClickListeners.delete(listener);
      };
    },

    exportLogs: () => Promise.resolve({ success: false, error: "Use AndroidCode Diagnostics export" }),
    captureWindowScreenshot: () => Promise.resolve(null),

    onUpdateReady: noopDisposer,
    onUpdateCheckResult: noopDisposer,
    onUpdateStateChanged: noopDisposer,
    getUpdateState: () => Promise.resolve({ kind: "idle", enabled: false }),
    downloadUpdate: () => Promise.resolve(),
    cancelUpdateDownload: () => Promise.resolve(),
    skipUpdateVersion: () => Promise.resolve(),
    quitAndInstallUpdate: () => Promise.resolve(),
    onPostUpdateReleaseNotes: noopDisposer,
    acknowledgePostUpdateReleaseNotes: () => Promise.resolve(),

    getDesktopSessionActivity: () => Promise.resolve({ runningAgentSessionCount: 0 }),
    getDesktopZoomLevel: () => Promise.resolve({ zoomLevel: 0 }),
    onDesktopZoomLevelChanged: noopDisposer,

    getInstalledEditors: () => Promise.resolve([]),
    getFileApplications: () => Promise.resolve([]),
    openFileWithApplication: () => Promise.resolve({ success: false, error: "not_supported" }),
    openInEditor: () => Promise.resolve({ success: false, error: "not_supported" }),
    executeDesktopCommand: () => Promise.resolve(),
    setApplicationLocale: () => Promise.resolve(),

    setTitleBarTheme(theme: DesktopTitleBarTheme): Promise<void> {
      try {
        const resolved =
          theme === "system"
            ? window.matchMedia?.("(prefers-color-scheme: dark)").matches
              ? "dark"
              : "light"
            : theme;
        getNativeBridge()?.setTheme?.(resolved);
      } catch {
        // non-fatal
      }
      return Promise.resolve();
    },

    getDeviceId: () => deviceId,
  };
}
