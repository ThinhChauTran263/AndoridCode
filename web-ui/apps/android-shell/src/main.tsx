// Polyfills must execute before any downstream module evaluation so Android
// System WebViews (Chrome 109-131) never crash on Response.bytes / Array / Object helpers.
import "./polyfills.js";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { RefreshCw, Terminal as TerminalIcon, WifiOff } from "lucide-react";
import {
  AppErrorBoundary,
  Root,
  ZCodeIntlProvider,
  generateMobileDeviceFingerprint,
  setStreamClientId,
} from "@zcode/ui";
import { isLocale, resolveLocaleFromLanguageTag, type Locale } from "@zcode/shared";
import "./styles.css";
import {
  buildLoopbackWsUrl,
  installAndroidCallbackRegistry,
  resolveBootConfig,
  type AndroidCodeBootConfig,
} from "./bridge/androidBridge.js";
import { createAndroidPlatform, openNativeTerminal } from "./bridge/androidPlatform.js";
import { installInstantPreviewBridge } from "./bridge/instantPreviewBridge.js";
import { connectAndroidLoopbackWs, type AndroidWsConnection } from "./bridge/wsConnection.js";
import { AndroidCodeExtensionsPanel } from "./extensions/AndroidCodeExtensionsPanel.js";

const CLOSE_ACTIVE_CONTEXT_EVENT = "zcode:close-active-context-request";

// Initialize stable callback registry & streaming client ID before mounting React.
installAndroidCallbackRegistry();
setStreamClientId(generateMobileDeviceFingerprint());

/**
 * Guards editable focus (chat composer, settings <input>, xterm textarea) against
 * Chromium WebView's async `SetInitialFocus(kForward)` when Android exits touch mode
 * on the first physical PC/Bluetooth keyboard press (`window.blur` -> `window.focus`
 * followed ~30-50ms later by Blink jumping focus to DOM button #0 without any user tap
 * or Tab/Escape navigation).
 */
function installAndroidEditableFocusGuard(): () => void {
  const isEditable = (el: Element | null): el is HTMLElement => {
    if (!el || !(el instanceof HTMLElement)) return false;
    if (el.isContentEditable) return true;
    const tag = el.tagName.toUpperCase();
    if (tag === "TEXTAREA") return !(el as HTMLTextAreaElement).disabled && !(el as HTMLTextAreaElement).readOnly;
    if (tag === "INPUT") {
      const inp = el as HTMLInputElement;
      if (inp.disabled || inp.readOnly) return false;
      const t = (inp.type || "text").toLowerCase();
      return !["button", "checkbox", "color", "file", "hidden", "image", "radio", "range", "reset", "submit"].includes(t);
    }
    return false;
  };

  let lastEditable: HTMLElement | null = null;
  let guardUntilMs = 0;

  const disarm = () => {
    guardUntilMs = 0;
  };
  const onPointerOrTouch = () => {
    disarm();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Tab" || event.key === "Escape") {
      disarm();
    }
  };
  const onWindowBlur = () => {
    const active = document.activeElement;
    if (isEditable(active)) {
      lastEditable = active;
      guardUntilMs = performance.now() + 250;
    }
  };
  const onWindowFocus = () => {
    if (lastEditable && lastEditable.isConnected && performance.now() <= guardUntilMs) {
      guardUntilMs = performance.now() + 200;
    }
  };
  const onFocusIn = (event: FocusEvent) => {
    const target = event.target instanceof Element ? event.target : null;
    if (isEditable(target)) {
      lastEditable = target;
      return;
    }
    if (
      lastEditable &&
      lastEditable.isConnected &&
      performance.now() <= guardUntilMs
    ) {
      const restoreTarget = lastEditable;
      guardUntilMs = 0;
      restoreTarget.focus({ preventScroll: true });
    }
  };

  window.addEventListener("pointerdown", onPointerOrTouch, true);
  window.addEventListener("touchstart", onPointerOrTouch, true);
  window.addEventListener("keydown", onKeyDown, true);
  window.addEventListener("blur", onWindowBlur);
  window.addEventListener("focus", onWindowFocus);
  document.addEventListener("focusin", onFocusIn, true);

  return () => {
    window.removeEventListener("pointerdown", onPointerOrTouch, true);
    window.removeEventListener("touchstart", onPointerOrTouch, true);
    window.removeEventListener("keydown", onKeyDown, true);
    window.removeEventListener("blur", onWindowBlur);
    window.removeEventListener("focus", onWindowFocus);
    document.removeEventListener("focusin", onFocusIn, true);
  };
}

const ACTIVE_MODAL_SELECTORS = [
  '[data-slot="dialog-content"][data-state="open"]',
  '[data-slot="alert-dialog-content"][data-state="open"]',
  '[data-slot="bottom-sheet-content"][data-state="open"]',
  '[data-slot="sheet-content"][data-state="open"]',
  '[data-slot="dropdown-menu-content"][data-state="open"]',
  '[data-slot="context-menu-content"][data-state="open"]',
  '[data-slot="select-content"][data-state="open"]',
  '[data-slot="popover-content"][data-state="open"]',
  '[role="dialog"]:not([data-state="closed"])',
  '[role="alertdialog"]:not([data-state="closed"])',
  '[role="menu"][data-state="open"]',
  '[role="listbox"][data-state="open"]',
  '[cmdk-dialog]',
  '[data-androidcode-sidebar-scrim="true"]',
  '.ac-ext-backdrop',
  '.ac-ext-drawer',
].join(", ");

const CLOSED_OVERLAY_SELECTORS = [
  '[data-slot="dialog-overlay"][data-state="closed"]',
  '[data-slot="alert-dialog-overlay"][data-state="closed"]',
  '[data-slot="bottom-sheet-overlay"][data-state="closed"]',
  '[data-slot="sheet-overlay"][data-state="closed"]',
].join(", ");

function isElementVisiblyMounted(el: Element): boolean {
  if (!(el instanceof HTMLElement) || !el.isConnected) return false;
  const style = window.getComputedStyle(el);
  if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") {
    return false;
  }
  return el.getClientRects().length > 0;
}

function hasActiveModalOverlay(): boolean {
  const candidates = document.querySelectorAll(ACTIVE_MODAL_SELECTORS);
  for (let i = 0; i < candidates.length; i++) {
    const candidate = candidates[i];
    if (candidate && isElementVisiblyMounted(candidate)) {
      return true;
    }
  }
  return false;
}

/**
 * Clears orphaned Radix UI modal locks (`body.style.pointerEvents = "none"`,
 * `body[data-scroll-locked]`, `#root[aria-hidden="true"]`, `#root[inert]`, or a
 * `data-state="closed"` overlay whose CSS `animationend` was dropped during screen-off).
 * Prevents the entire Android WebView from becoming untouchable while looking visually normal.
 */
function clearStaleModalLocks(forceFinishClosedOverlays = false): boolean {
  if (hasActiveModalOverlay()) {
    return false;
  }

  let cleared = false;
  if (document.body.style.pointerEvents === "none") {
    document.body.style.pointerEvents = "";
    cleared = true;
  }
  if (document.documentElement.style.pointerEvents === "none") {
    document.documentElement.style.pointerEvents = "";
    cleared = true;
  }
  if (document.body.hasAttribute("data-scroll-locked")) {
    document.body.removeAttribute("data-scroll-locked");
    cleared = true;
  }

  const rootEl = document.getElementById("root");
  if (rootEl) {
    if (rootEl.getAttribute("aria-hidden") === "true") {
      rootEl.removeAttribute("aria-hidden");
      cleared = true;
    }
    if (rootEl.getAttribute("data-aria-hidden") === "true") {
      rootEl.removeAttribute("data-aria-hidden");
      cleared = true;
    }
    if (rootEl.hasAttribute("inert")) {
      rootEl.removeAttribute("inert");
      cleared = true;
    }
  }

  for (const child of Array.from(document.body.children)) {
    if (child.getAttribute("data-aria-hidden") === "true") {
      child.removeAttribute("data-aria-hidden");
      if (child.getAttribute("aria-hidden") === "true") {
        child.removeAttribute("aria-hidden");
      }
      if (child.hasAttribute("inert")) {
        child.removeAttribute("inert");
      }
      cleared = true;
    }
  }

  const closedOverlays = document.querySelectorAll<HTMLElement>(CLOSED_OVERLAY_SELECTORS);
  closedOverlays.forEach((overlay) => {
    if (overlay.style.pointerEvents !== "none") {
      overlay.style.pointerEvents = "none";
      cleared = true;
    }
    if (forceFinishClosedOverlays) {
      try {
        overlay.dispatchEvent(new AnimationEvent("animationend", { bubbles: true }));
      } catch {
        overlay.dispatchEvent(new Event("animationend", { bubbles: true }));
      }
    }
  });

  return cleared;
}

/**
 * Installs a global, low-overhead watchdog covering all Radix Dialog, AlertDialog,
 * DropdownMenu, ContextMenu, Select, Popover, and BottomSheet instances across `@zcode/ui`.
 */
function installAndroidModalLockRecovery(): () => void {
  let shortTimer: number | null = null;
  let settleTimer: number | null = null;

  const scheduleAudit = (forceClosedOverlays = false) => {
    if (shortTimer !== null) window.clearTimeout(shortTimer);
    if (settleTimer !== null) window.clearTimeout(settleTimer);
    shortTimer = window.setTimeout(() => {
      shortTimer = null;
      clearStaleModalLocks(forceClosedOverlays);
    }, 180);
    settleTimer = window.setTimeout(() => {
      settleTimer = null;
      clearStaleModalLocks(true);
    }, 450);
  };

  const onImmediatePointerOrTouch = () => {
    if (
      document.body.style.pointerEvents === "none" ||
      document.documentElement.style.pointerEvents === "none" ||
      document.body.hasAttribute("data-scroll-locked")
    ) {
      clearStaleModalLocks(true);
    }
  };

  const onWake = () => {
    if (document.visibilityState === "hidden") return;
    clearStaleModalLocks(true);
    scheduleAudit(true);
  };

  const observer = new MutationObserver(() => {
    const locked =
      document.body.style.pointerEvents === "none" ||
      document.body.hasAttribute("data-scroll-locked") ||
      document.getElementById("root")?.getAttribute("aria-hidden") === "true" ||
      document.getElementById("root")?.hasAttribute("inert") === true;
    if (locked || document.querySelector(CLOSED_OVERLAY_SELECTORS)) {
      scheduleAudit(false);
    }
  });

  observer.observe(document.body, {
    attributes: true,
    attributeFilter: ["style", "data-scroll-locked"],
    childList: true,
  });
  const rootEl = document.getElementById("root");
  if (rootEl) {
    observer.observe(rootEl, {
      attributes: true,
      attributeFilter: ["aria-hidden", "data-aria-hidden", "inert"],
    });
  }

  window.addEventListener("pointerdown", onImmediatePointerOrTouch, true);
  window.addEventListener("touchstart", onImmediatePointerOrTouch, true);
  document.addEventListener("visibilitychange", onWake);
  window.addEventListener("pageshow", onWake);
  window.addEventListener("focus", onWake);
  window.addEventListener("androidcode:host-resume", onWake);

  return () => {
    observer.disconnect();
    if (shortTimer !== null) window.clearTimeout(shortTimer);
    if (settleTimer !== null) window.clearTimeout(settleTimer);
    window.removeEventListener("pointerdown", onImmediatePointerOrTouch, true);
    window.removeEventListener("touchstart", onImmediatePointerOrTouch, true);
    document.removeEventListener("visibilitychange", onWake);
    window.removeEventListener("pageshow", onWake);
    window.removeEventListener("focus", onWake);
    window.removeEventListener("androidcode:host-resume", onWake);
  };
}

/**
 * Tracks viewport height and keyboard insets.
 * Inside the native Android WebView host (`window.AndroidCodeBridge`), Kotlin drives
 * `--ac-ime-bottom-native` at 60/120Hz via `WindowInsetsAnimationCompat` with `adjustNothing`
 * so the WebView surface never reallocates tiles during IME animation; in that mode we keep
 * `--ac-viewport-height` pinned to `window.innerHeight` (only changing on rotation/fold) and
 * avoid conflicting `visualViewport.resize` overrides.
 */
function installVisualViewportTracker(): () => void {
  const hasNativeBridge = Boolean(window.AndroidCodeBridge);
  const vv = window.visualViewport;
  const update = () => {
    const layoutHeight = window.innerHeight || document.documentElement.clientHeight || 0;
    if (hasNativeBridge) {
      if (layoutHeight > 0) {
        document.documentElement.style.setProperty("--ac-viewport-height", `${Math.round(layoutHeight)}px`);
      }
      return;
    }

    const visualHeight = vv ? vv.height : layoutHeight;
    const keyboardInset = Math.max(0, Math.round(layoutHeight - visualHeight));
    const nativeImeInset =
      parseFloat(document.documentElement.style.getPropertyValue("--ac-ime-bottom-native")) || 0;
    const isKeyboardOpen = keyboardInset > 120 || nativeImeInset > 80;

    document.documentElement.style.setProperty("--ac-viewport-height", `${Math.round(visualHeight)}px`);
    document.documentElement.style.setProperty(
      "--ac-keyboard-inset",
      `${Math.max(keyboardInset, Math.round(nativeImeInset))}px`,
    );
    document.documentElement.setAttribute("data-keyboard-open", isKeyboardOpen ? "true" : "false");
  };

  update();
  if (!hasNativeBridge) {
    vv?.addEventListener("resize", update);
    vv?.addEventListener("scroll", update);
  }
  window.addEventListener("resize", update);

  return () => {
    if (!hasNativeBridge) {
      vv?.removeEventListener("resize", update);
      vv?.removeEventListener("scroll", update);
    }
    window.removeEventListener("resize", update);
  };
}

function resolveInitialLocale(bootLocale?: string): Locale | undefined {
  if (!bootLocale) return undefined;
  if (isLocale(bootLocale)) return bootLocale;
  return resolveLocaleFromLanguageTag(bootLocale);
}

/**
 * Attempts to close any open Radix dialog, popover, sheet, or command menu.
 * Returns true if an overlay element was present and dismissed.
 */
function dismissOpenOverlayElement(): boolean {
  const overlaySelectors = [
    '[role="alertdialog"]',
    '[role="dialog"]',
    '[cmdk-dialog]',
    '[data-slot="sheet-content"]',
    '[data-radix-popper-content-wrapper]',
    '[data-slot="popover-content"]',
    '[data-slot="dropdown-menu-content"]',
  ];

  const openOverlay = document.querySelector<HTMLElement>(overlaySelectors.join(", "));
  if (!openOverlay) {
    return false;
  }

  const escapeEvent = new KeyboardEvent("keydown", {
    key: "Escape",
    code: "Escape",
    bubbles: true,
    cancelable: true,
  });
  document.dispatchEvent(escapeEvent);
  window.dispatchEvent(escapeEvent);

  // If a custom dialog didn't bind Escape, fall back to clicking its close button.
  const closeButton = openOverlay.querySelector<HTMLElement>(
    '[data-slot="dialog-close"], button[aria-label="Close"], button[aria-label="关闭"]',
  );
  if (closeButton && document.body.contains(openOverlay)) {
    closeButton.click();
  }
  return true;
}

function AndroidShellApp({ boot }: { boot: AndroidCodeBootConfig }) {
  const connectionRef = useRef<AndroidWsConnection | null>(null);
  const platform = useMemo(
    () =>
      createAndroidPlatform(
        boot,
        () => connectionRef.current?.services.mcpSyncService ?? null,
      ),
    [boot],
  );
  const wsUrl = useMemo(() => buildLoopbackWsUrl(boot), [boot]);
  const initialLocale = useMemo(() => resolveInitialLocale(boot.locale), [boot.locale]);

  const [connection, setConnection] = useState<AndroidWsConnection | null>(null);
  connectionRef.current = connection;
  const [resolvedWorkspace, setResolvedWorkspace] = useState<string | undefined>(boot.workspace);
  const [status, setStatus] = useState<"connecting" | "connected" | "reconnecting">("connecting");
  const [lastError, setLastError] = useState<string | null>(null);
  const [reconnectStalled, setReconnectStalled] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [extensionsOpen, setExtensionsOpen] = useState(false);

  const extensionsOpenRef = useRef(extensionsOpen);
  extensionsOpenRef.current = extensionsOpen;

  useEffect(() => installVisualViewportTracker(), []);
  useEffect(() => installAndroidEditableFocusGuard(), []);
  useEffect(() => installAndroidModalLockRecovery(), []);

  useEffect(() => {
    window.__androidCodeOnHostResume = () => {
      clearStaleModalLocks(true);
      window.dispatchEvent(new Event("androidcode:host-resume"));
      return "ok";
    };
    return () => {
      delete window.__androidCodeOnHostResume;
    };
  }, []);

  useEffect(() => {
    if (connection || status !== "reconnecting") {
      setReconnectStalled(false);
      return;
    }
    const timer = window.setTimeout(() => setReconnectStalled(true), 3_000);
    return () => window.clearTimeout(timer);
  }, [connection, status]);

  // Wire top-bar / sidebar Pro Terminal triggers directly to Kotlin native PTY Terminal,
  // and keep the optional extensions drawer lazy-mounted so it never overlays ZCode's chat screen.
  useEffect(() => {
    const onOpenTerminal = () => {
      openNativeTerminal(resolvedWorkspace ?? boot.workspace);
    };
    const onOpenExtensions = () => {
      setExtensionsOpen(true);
    };
    window.addEventListener("androidcode:open-terminal", onOpenTerminal);
    window.addEventListener("androidcode:open-extensions", onOpenExtensions);
    return () => {
      window.removeEventListener("androidcode:open-terminal", onOpenTerminal);
      window.removeEventListener("androidcode:open-extensions", onOpenExtensions);
    };
  }, [resolvedWorkspace, boot.workspace]);

  // Expose Android hardware Back button handler cleanly to Kotlin WebView.
  useEffect(() => {
    window.__androidCodeHandleBack = (): boolean => {
      // 1. AndroidCode Extensions Drawer
      if (extensionsOpenRef.current) {
        setExtensionsOpen(false);
        return true;
      }

      // 2. Open Radix modals / dialogs / popovers / sheets / command center
      if (dismissOpenOverlayElement()) {
        return true;
      }

      // 3. Root-level overlays (Floating Mods Replay Theater, DirectoryBrowser, RemoteConnectionDialog, Settings tab)
      const rootBackEvent = new Event("androidcode:back-request", { cancelable: true });
      window.dispatchEvent(rootBackEvent);
      if (rootBackEvent.defaultPrevented) {
        return true;
      }

      // 4. Active Side Pane tab (Files / Git / Terminal / Preview / Doc Viewer)
      const closeContextEvent = new Event(CLOSE_ACTIVE_CONTEXT_EVENT, { cancelable: true });
      window.dispatchEvent(closeContextEvent);
      if (closeContextEvent.defaultPrevented) {
        return true;
      }

      // 5. Nothing left to dismiss -> let Android minimize or navigate natively.
      return false;
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && extensionsOpenRef.current) {
        event.preventDefault();
        setExtensionsOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
      delete window.__androidCodeHandleBack;
    };
  }, []);

  // Auto-reconnecting loopback WebSocket transport to Rust `ac-zcode-bridge`,
  // including screen-unlock / foreground resume KeepAlive verification so half-open
  // sockets left behind after Android Doze never freeze RPC calls.
  useEffect(() => {
    let disposed = false;
    let activeConn: AndroidWsConnection | null = null;
    let retryTimer: number | null = null;
    let connecting = false;
    let resumingProbeInFlight = false;
    let backoffMs = 450;

    const scheduleReconnect = (delayMs: number) => {
      if (disposed) return;
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      retryTimer = window.setTimeout(() => {
        retryTimer = null;
        void connectLoop();
      }, delayMs);
    };

    const connectLoop = async () => {
      if (disposed || connecting) return;
      connecting = true;
      setStatus((prev) => (prev === "connected" ? "reconnecting" : prev));
      try {
        const conn = await connectAndroidLoopbackWs({
          wsUrl,
          onClose: () => {
            if (disposed) return;
            if (activeConn === conn) {
              activeConn = null;
            }
            setStatus("reconnecting");
            setConnection((current) => (current === conn ? null : current));
            scheduleReconnect(backoffMs);
            backoffMs = Math.min(4_000, Math.round(backoffMs * 1.6));
          },
        });

        if (disposed) {
          conn.dispose();
          return;
        }

        // Proactively resolve an initial workspace before mounting <Root /> so
        // non-desktop mobile boots always have a concrete local workspace path on frame 1.
        let initialWs = boot.workspace?.trim() || undefined;
        if (!initialWs) {
          try {
            const ensured = await Promise.race([
              conn.services.fileService.ensureConversationWorkspace(),
              new Promise<null>((resolve) => window.setTimeout(() => resolve(null), 4_000)),
            ]);
            if (ensured && typeof ensured.path === "string" && ensured.path.trim()) {
              initialWs = ensured.path.trim();
            }
          } catch (wsErr) {
            console.warn("[AndroidShell] ensureConversationWorkspace failed:", wsErr);
          }
        }
        if (disposed) {
          conn.dispose();
          return;
        }

        backoffMs = 450;
        activeConn = conn;
        connectionRef.current = conn;
        setResolvedWorkspace(initialWs);
        setConnection(conn);
        setStatus("connected");
        setLastError(null);
        platform.notifyRendererReady?.();
      } catch (error) {
        if (disposed) return;
        setLastError(error instanceof Error ? error.message : String(error));
        setStatus("reconnecting");
        scheduleReconnect(backoffMs);
        backoffMs = Math.min(4_000, Math.round(backoffMs * 1.6));
      } finally {
        connecting = false;
      }
    };

    const verifyConnectionOnResume = async () => {
      if (disposed || document.visibilityState === "hidden") return;
      const conn = activeConn;
      if (!conn) {
        backoffMs = 450;
        if (!connecting) {
          scheduleReconnect(0);
        }
        return;
      }
      if (resumingProbeInFlight) return;
      resumingProbeInFlight = true;
      try {
        const alive = await conn.ping(2_500);
        if (!disposed && !alive && activeConn === conn) {
          console.warn("[AndroidShell] Loopback WS stalled after resume; reconnecting");
          activeConn = null;
          backoffMs = 450;
          setStatus("reconnecting");
          setConnection((current) => (current === conn ? null : current));
          conn.dispose();
          scheduleReconnect(150);
        }
      } finally {
        resumingProbeInFlight = false;
      }
    };

    const onResumeEvent = () => {
      void verifyConnectionOnResume();
    };

    document.addEventListener("visibilitychange", onResumeEvent);
    window.addEventListener("androidcode:host-resume", onResumeEvent);

    void connectLoop();

    return () => {
      disposed = true;
      document.removeEventListener("visibilitychange", onResumeEvent);
      window.removeEventListener("androidcode:host-resume", onResumeEvent);
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      activeConn?.dispose();
    };
  }, [wsUrl, attempt, boot.workspace, platform]);

  // Lightweight startup sanity probe: logs once if Root hasn't rendered its workspace frame.
  useEffect(() => {
    if (!connection) return;
    const timer = window.setTimeout(() => {
      const frame = document.querySelector("[data-desktop-window-frame]");
      if (!frame) {
        const rootEl = document.getElementById("root");
        console.warn("[AndroidShell] Root workspace frame not mounted after 2s", {
          resolvedWorkspace,
          rootChildren: rootEl?.childElementCount ?? 0,
          rootHtmlLen: rootEl?.innerHTML.length ?? 0,
        });
      }
    }, 2_000);
    return () => window.clearTimeout(timer);
  }, [connection, resolvedWorkspace]);

  useEffect(() => {
    if (!connection) {
      delete window.__androidCodeExtensionsCall;
      return;
    }
    window.__androidCodeExtensionsCall = <T = unknown,>(
      method: string,
      payload?: unknown,
    ): Promise<T> => {
      return connection.extensionsChannel.call<T>(method, payload ?? {});
    };
    return () => {
      delete window.__androidCodeExtensionsCall;
    };
  }, [connection]);

  useEffect(() => {
    if (!connection) return;
    return installInstantPreviewBridge(connection.extensionsChannel);
  }, [connection]);

  const handleManualRetry = useCallback(() => {
    setLastError(null);
    setStatus("connecting");
    setAttempt((n) => n + 1);
  }, []);

  if (!connection) {
    if (status === "reconnecting" && (lastError || reconnectStalled)) {
      return (
        <div className="flex h-full w-full flex-col items-center justify-center bg-background px-6 text-foreground">
          <div className="w-full max-w-sm rounded-2xl border border-border bg-card p-6 text-center">
            <div className="mx-auto mb-4 flex size-12 items-center justify-center rounded-xl bg-surface text-foreground-subtle">
              <WifiOff className="size-6" aria-hidden="true" />
            </div>
            <h1 className="text-balance text-base font-semibold text-foreground">
              Reconnecting to Local Daemon
            </h1>
            <p className="mt-1.5 text-pretty text-ui-sm text-foreground-subtle">
              Loopback bridge on <code className="font-mono tabular-nums">127.0.0.1:{boot.wsPort}</code>
            </p>
            {lastError ? (
              <p className="mt-2.5 rounded-xl bg-surface px-3 py-2 text-pretty text-ui-xs text-foreground-subtle">
                {lastError}
              </p>
            ) : null}
            <div className="mt-5 flex items-center justify-center gap-2">
              <button
                type="button"
                onClick={handleManualRetry}
                className="ac-touch-target inline-flex items-center gap-1.5 rounded-xl bg-primary px-4 py-2 text-ui-sm font-medium text-primary-foreground transition-[transform,background-color] duration-150 active:scale-[0.98]"
              >
                <RefreshCw className="size-4" aria-hidden="true" />
                <span>Retry Now</span>
              </button>
              <button
                type="button"
                onClick={() => openNativeTerminal(boot.workspace)}
                className="ac-touch-target inline-flex items-center gap-1.5 rounded-xl border border-border bg-surface px-3.5 py-2 text-ui-sm font-medium text-foreground transition-[transform,background-color] duration-150 hover:bg-hover active:scale-[0.98]"
              >
                <TerminalIcon className="size-4" aria-hidden="true" />
                <span>Terminal</span>
              </button>
            </div>
          </div>
        </div>
      );
    }

    return <div className="h-full w-full bg-background" aria-busy="true" />;
  }

  return (
    <ZCodeIntlProvider
      settingService={connection.services.settingService}
      broadcastService={connection.services.broadcastService}
      initialLocale={initialLocale}
      preferSettingServiceLocale={false}
    >
      <Root
        services={connection.services}
        platform={platform}
        initialWorkspaceAbsPath={resolvedWorkspace}
        initialWorkspaceLoadingFallback={<div className="h-full w-full bg-background" />}
        isDesktop={false}
        supportsSettings={true}
        allowOpenWorkspace={true}
        allowRemoteWorkspace={false}
        preferDirectoryBrowser={false}
        restoreSession={true}
        bypassCloudAuthAndOnboarding={true}
      />
      {extensionsOpen ? (
        <AndroidCodeExtensionsPanel
          channel={connection.extensionsChannel}
          boot={boot}
          open={extensionsOpen}
          onOpenChange={setExtensionsOpen}
          connectionState={status}
          showFloatingFab={false}
        />
      ) : null}
    </ZCodeIntlProvider>
  );
}

const bootConfig = resolveBootConfig();
const container = document.getElementById("root");
if (!container) {
  throw new Error("Missing #root mount container");
}

createRoot(container).render(
  <AppErrorBoundary>
    <AndroidShellApp boot={bootConfig} />
  </AppErrorBoundary>,
);
