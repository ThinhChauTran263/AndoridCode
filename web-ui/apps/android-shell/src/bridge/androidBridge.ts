/**
 * Contract between Android Kotlin WebView host and the embedded AndroidCode web shell.
 *
 * Host injects `window.__ANDROIDCODE_BOOT__` before page script execution (e.g. via
 * `WebView.evaluateJavascript` on `onPageStarted` or inline script injection), and
 * exposes `window.AndroidCodeBridge` via `@JavascriptInterface`.
 *
 * For desktop browser dev/testing, query parameters `?wsPort=3030&wsToken=...&workspace=...`
 * are also accepted when `window.__ANDROIDCODE_BOOT__` is absent.
 */

export interface AndroidCodeBootConfig {
  /** Ephemeral loopback WebSocket port bound by Rust `ac-zcode-bridge` on 127.0.0.1. */
  wsPort: number;
  /** Per-launch random bearer token checked on WS HTTP Upgrade (`?token=...`). */
  wsToken: string;
  /** Optional loopback host override; defaults to `"127.0.0.1"`. */
  wsHost?: string;
  /** Initial local workspace absolute path (e.g. `/data/user/0/.../workspace`). */
  workspace?: string;
  /** Initial UI theme preference. */
  theme?: "dark" | "light" | "system" | "zai-dark" | "zai-light";
  /** Initial locale tag (e.g. `"en-US"`, `"vi-VN"`, `"zh-CN"`). */
  locale?: string;
  /** Optional safe-area top inset in CSS pixels (supplements `env(safe-area-inset-top)`). */
  safeAreaTopPx?: number;
  /** Optional safe-area bottom inset in CSS pixels (supplements `env(safe-area-inset-bottom)`). */
  safeAreaBottomPx?: number;
  /** Android app version string for diagnostics. */
  appVersion?: string;
  /** Stable per-installation device ID. */
  deviceId?: string;
}

export interface AndroidCodeNativeBridge {
  /** Synchronous directory picker (returns path string or null) — optional legacy form. */
  selectDirectory?(): string | null;
  /** Asynchronous SAF directory picker; Kotlin calls `window.__androidCodeResolveCallback(callbackId, pathOrNull)`. */
  selectDirectoryAsync?(callbackId: string): void;
  /** Synchronous file picker (returns path string or null). */
  selectFile?(accept?: string): string | null;
  /** Asynchronous file picker; Kotlin calls `window.__androidCodeResolveCallback(callbackId, pathOrNull)`. */
  selectFileAsync?(callbackId: string, accept?: string): void;
  /** Open external HTTP(S) URL in Android Chrome Custom Tabs / default browser. */
  openExternal?(url: string): void;
  /** Switch to native Pro PTY Terminal screen (optionally targeting workspace / command). */
  openNativeTerminal?(workspacePath?: string, initialCommand?: string): void;
  /** Switch to native Android WebView Preview screen (optionally loading URL). */
  openNativePreview?(url?: string): void;
  /** Switch to native Android WebView Preview screen armed with mediated Keystore Vault auto-fill. */
  openNativePreviewWithVault?(url?: string, vaultJson?: string): void;
  /** Returns hardware Keystore + Biometric/Device-Lock posture JSON. */
  getVaultHardwareSecurity?(): string;
  /** Launches Android BiometricPrompt / PIN verification and resolves via `__androidCodeResolveCallback`. */
  authenticateVaultBiometric?(title: string, subtitle: string, callbackId: string): void;
  /** P2-09: open native Settings -> Runtime Environments (state comes from the daemon, hidden kinds per flavor). */
  openRuntimeEnvironments?(): void;
  /** P2-09: open native Settings -> Storage (real folder sizes + cache clear with confirmation). */
  openStorageSettings?(): void;
  /** Open a local workspace HTML/SVG/web file directly in Android's system browser via loopback preview. */
  openFileInBrowser?(filePath: string): boolean;
  /** Open a local workspace file in Android's default viewer app via ACTION_VIEW (never Share Sheet). */
  openLocalFile?(filePath: string, mimeType?: string): boolean;
  /** Sync SAF phone folder and open Android's system File Manager at the target folder. */
  openInFileManager?(path: string): void;
  /** Async variant of openInFileManager resolving via `__androidCodeResolveCallback`. */
  openInFileManagerAsync?(callbackId: string, path: string): void;
  /** Trigger immediate SAF sync from local workspace mirror to the user's linked phone folder. */
  syncWorkspaceSaf?(path?: string): void;
  /** Open Android Share Sheet for a workspace file. */
  shareFile?(filePath: string, mimeType?: string): void;
  /** Launch native SAF Import Workspace flow. */
  importWorkspaceSaf?(): void;
  /** Launch native SAF Export Workspace flow. */
  exportWorkspaceSaf?(workspacePath?: string): void;
  /** Trigger Android `RecognizerIntent.ACTION_RECOGNIZE_SPEECH`; resolves via `__androidCodeResolveCallback`. */
  voiceInput?(callbackId: string, locale?: string): void;
  /** Speak text aloud via Android TextToSpeech with optional BCP-47 locale and speech rate (0.5..2.0). */
  speakText?(text: string, locale?: string, speechRate?: number): void;
  /** Stop active Android TextToSpeech playback. */
  stopSpeaking?(): void;
  /** Copy text via Android `ClipboardManager`. Returns true if handled natively. */
  copyClipboard?(text: string): boolean;
  /** Read text from Android `ClipboardManager`. */
  readClipboard?(): string | null;
  /** Notify Kotlin splash/WebView container that the React UI mounted and is interactive. */
  notifyReady?(): void;
  /** Sync Android status/navigation bar icon contrast with current UI theme. */
  setTheme?(theme: "dark" | "light"): void;
  /** Stable local device ID. */
  getDeviceId?(): string;
  /** Show lightweight native Toast message. */
  showToast?(message: string): void;
  /** Persist a BYOK API key secret in Android hardware-backed Keystore and sync to Rust daemon. */
  putCredentialSecret?(credentialRef: string, secret: string): boolean;
  /** Delete a BYOK API key secret from Android hardware-backed Keystore and sync to Rust daemon. */
  deleteCredentialSecret?(credentialRef: string): boolean;
  /** Read Android floating mini popup & overlay permission status as JSON. */
  getFloatingPopupConfig?(): string;
  /** Toggle Android floating mini popup; opens overlay settings if permission is missing. */
  setFloatingPopupEnabled?(enabled: boolean): string;
  /** Toggle whether floating icon appears only when an Agent task is active. */
  setFloatingPopupOnlyWhenActive?(onlyWhenActive: boolean): string;
  /** Open Android system "Display over other apps" permission screen. */
  requestOverlayPermission?(): boolean;
  /** Sync ZCode task notification toggles into `:core` CoreForegroundService. */
  syncTaskNotificationPrefs?(enabled: boolean, soundEnabled: boolean): void;
  /** Play synthesized KiroCrew PCM16 tone steps natively via Android AudioTrack (works without WebView gesture). */
  playToneSteps?(stepsJson: string, outputGain: number, volume: number): boolean;
  /** Open an OAuth 2.1 URL in Android Chrome Custom Tabs. */
  openOAuthCustomTab?(url: string): boolean;
  /** Request Android runtime permissions or open special system settings; resolves via callback. */
  requestAndroidPermissions?(permissionsCsv: string, callbackId: string): void;
  /** Open Android system settings screen (`notification_listener` | `accessibility` | `overlay` | `app_details`). */
  openSystemSettings?(kind: string): boolean;
}

declare global {
  interface Window {
    __ANDROIDCODE_BOOT__?: Partial<AndroidCodeBootConfig>;
    AndroidCodeBridge?: AndroidCodeNativeBridge;
    /** Called by Kotlin WebView `OnBackPressedCallback`. Returns `true` if Web UI consumed Back. */
    __androidCodeHandleBack?: () => boolean;
    /** Called by Kotlin on Activity `ON_RESUME` (screen unlock) to verify JS liveness and recover locks/WS. */
    __androidCodeOnHostResume?: () => string;
    /** Called by Kotlin to resolve async `@JavascriptInterface` requests. */
    __androidCodeResolveCallback?: (callbackId: string, value: unknown, error?: string) => void;
    /** Called by Kotlin at IME animation start with exact target overlap & OEM duration. */
    __androidCodeImeAnimate?: (targetImeBottomPx: number, durationMs?: number) => void;
    /** Called by Kotlin at IME animation end to atomically commit settled layout inset. */
    __androidCodeImeCommit?: (finalImeBottomPx: number) => void;
    /** Called by Kotlin on each WindowInsetsAnimation frame with exact IME overlap in CSS px. */
    __androidCodeSetIme?: (imeBottomPx: number) => void;
    /** Called by Kotlin when host safe-area insets change dynamically (rotation / fold / IME). */
    __androidCodeUpdateInsets?: (insets: {
      topPx?: number;
      bottomPx?: number;
      imeBottomPx?: number;
    }) => void;
    /** Called by Kotlin (notification tap / mini popup) to focus a specific session ID. */
    __androidCodeOpenSession?: (sessionId: string) => void;
    /** Called by Kotlin (deep link `androidcode://bot/*`, Share Sheet, or Floating Popup Point & Chat) to open a Bot composer with pre-filled text (never auto-sends). */
    __androidCodeOpenBotPrompt?: (payload: { botId?: string; text: string; source?: string }) => void;
    /** Queued prompt payload if Kotlin dispatched before React BotsWorkspace mounted. */
    __androidCodePendingBotPrompt?: { botId?: string; text: string; source?: string } | null;
    /** Calls a method on Rust `:core`'s `androidcode-extensions` RPC channel (App Connectors, Audit Log, etc.). */
    __androidCodeExtensionsCall?: <T = unknown>(method: string, payload?: unknown) => Promise<T>;
  }
}

interface PendingCallback {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
  timer: number;
}

const pendingCallbacks = new Map<string, PendingCallback>();
let callbackSeq = 0;

export function installAndroidClipboardShim(): void {
  if (typeof window === "undefined" || typeof navigator === "undefined") return;

  const execCommandCopyFallback = (text: string): boolean => {
    try {
      const textarea = document.createElement("textarea");
      textarea.value = text;
      textarea.setAttribute("readonly", "true");
      textarea.style.position = "fixed";
      textarea.style.top = "-9999px";
      textarea.style.left = "-9999px";
      textarea.style.opacity = "0";
      document.body.appendChild(textarea);
      textarea.focus({ preventScroll: true });
      textarea.select();
      textarea.setSelectionRange(0, text.length);
      const ok = typeof document.execCommand === "function" && document.execCommand("copy");
      document.body.removeChild(textarea);
      return ok;
    } catch {
      return false;
    }
  };

  const nativeClipboard = navigator.clipboard;
  const origWriteText = nativeClipboard?.writeText?.bind(nativeClipboard);
  const origReadText = nativeClipboard?.readText?.bind(nativeClipboard);

  const writeText = async (data: string): Promise<void> => {
    const text = String(data ?? "");
    const bridge = window.AndroidCodeBridge;
    if (bridge?.copyClipboard) {
      try {
        if (bridge.copyClipboard(text)) {
          return;
        }
      } catch {
        // Fall through to browser clipboard fallbacks
      }
    }
    if (origWriteText) {
      try {
        await origWriteText(text);
        return;
      } catch {
        // WebView asset origin rejects async clipboard API; fall back to execCommand
      }
    }
    if (execCommandCopyFallback(text)) {
      return;
    }
    throw new Error("Clipboard write failed");
  };

  const readText = async (): Promise<string> => {
    const bridge = window.AndroidCodeBridge;
    if (bridge?.readClipboard) {
      try {
        const value = bridge.readClipboard();
        if (typeof value === "string") {
          return value;
        }
      } catch {
        // Fall through to original readText
      }
    }
    if (origReadText) {
      return origReadText();
    }
    return "";
  };

  try {
    if (nativeClipboard) {
      try {
        Object.defineProperty(nativeClipboard, "writeText", {
          configurable: true,
          writable: true,
          value: writeText,
        });
        Object.defineProperty(nativeClipboard, "readText", {
          configurable: true,
          writable: true,
          value: readText,
        });
        return;
      } catch {
        // Fall back to defining `clipboard` directly on navigator instance
      }
    }
    const shimmedClipboard = Object.assign(
      nativeClipboard ? Object.create(nativeClipboard) : {},
      {
        writeText,
        readText,
      },
    );
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      get: () => shimmedClipboard,
    });
  } catch {
    // Best effort if host locked navigator.clipboard
  }
}

export function installAndroidCallbackRegistry(): void {
  installAndroidClipboardShim();

  window.__androidCodeResolveCallback = (callbackId: string, value: unknown, error?: string) => {
    const entry = pendingCallbacks.get(callbackId);
    if (!entry) return;
    pendingCallbacks.delete(callbackId);
    window.clearTimeout(entry.timer);
    if (error) {
      entry.reject(new Error(error));
    } else {
      entry.resolve(value);
    }
  };

  (
    window as unknown as {
      __androidCodeAuthenticateVaultBiometric?: (
        title: string,
        subtitle: string,
      ) => Promise<string>;
      __androidCodeRequestVaultPolicyChange?: (
        patchJson: string,
        title: string,
        subtitle: string,
      ) => Promise<string>;
    }
  ).__androidCodeAuthenticateVaultBiometric = (title: string, subtitle: string) => {
    const bridge = getNativeBridge();
    if (!bridge?.authenticateVaultBiometric) {
      return Promise.resolve(JSON.stringify({ authenticated: false, reason: "bridge_unavailable" }));
    }
    return invokeAsyncBridge<string>(
      (cbId) => bridge.authenticateVaultBiometric?.(title, subtitle, cbId),
      45_000,
    );
  };

  (
    window as unknown as {
      __androidCodeRequestVaultPolicyChange?: (
        patchJson: string,
        title: string,
        subtitle: string,
      ) => Promise<string>;
    }
  ).__androidCodeRequestVaultPolicyChange = (patchJson: string, title: string, subtitle: string) => {
    const bridge = getNativeBridge() as (ReturnType<typeof getNativeBridge> & {
      requestVaultPolicyChange?: (
        patchJson: string,
        title: string,
        subtitle: string,
        cbId: string,
      ) => void;
    }) | null;
    if (!bridge?.requestVaultPolicyChange) {
      return Promise.resolve(JSON.stringify({ authorized: false, reason: "native_policy_bridge_unavailable" }));
    }
    return invokeAsyncBridge<string>(
      (cbId) => bridge.requestVaultPolicyChange?.(patchJson, title, subtitle, cbId),
      45_000,
    );
  };

  // GPU-composited WAAPI FLIP IME controller:
  // Keeps #root & fixed full-screen overlays layout height 100% static throughout the 60/120Hz
  // keyboard transition (zero Blink layout reflows, zero ResizeObserver storms) and animates
  // pure `transform: translate3d(...)` on Chromium's Viz GPU compositor thread matched to
  // Android 14/15's emphasized decelerate IME curve, committing layout ONCE atomically.
  const IME_EASING = "cubic-bezier(0.05, 0.7, 0.1, 1.0)";
  let settledImePx = 0;
  let activeImeAnims: Array<{ el: HTMLElement; anim: Animation }> = [];
  let primaryAnimatedEl: HTMLElement | null = null;
  let activeAnimTargetPx: number | null = null;
  let activeAnimEndTimeMs = 0;
  let pendingCommitTimer: number | null = null;
  let pendingScrollAdjust: { scrollEl: HTMLElement; delta: number } | null = null;

  const captureLiveTranslateY = (el: HTMLElement | null): number => {
    if (!el || !el.isConnected) return 0;
    try {
      const transform = window.getComputedStyle(el).transform;
      if (!transform || transform === "none") return 0;
      if (typeof DOMMatrix !== "undefined") {
        const y = new DOMMatrix(transform).m42;
        return Number.isFinite(y) ? y : 0;
      }
      const match = transform.match(/matrix\([^,]+,[^,]+,[^,]+,[^,]+,[^,]+,\s*([^)]+)\)/);
      if (match?.[1]) {
        const y = Number.parseFloat(match[1]);
        return Number.isFinite(y) ? y : 0;
      }
    } catch {
      // ignore transform read failure
    }
    return 0;
  };

  const clearActiveImeAnimations = () => {
    if (pendingCommitTimer !== null) {
      window.clearTimeout(pendingCommitTimer);
      pendingCommitTimer = null;
    }
    for (const item of activeImeAnims) {
      try {
        item.anim.cancel();
      } catch {
        // ignore
      }
    }
    activeImeAnims = [];
    primaryAnimatedEl = null;
    activeAnimTargetPx = null;
    activeAnimEndTimeMs = 0;
    document.documentElement.removeAttribute("data-ime-animating");
  };

  const applySettledCss = (imePx: number) => {
    const el = document.documentElement;
    el.style.setProperty("--ac-ime-bottom-native", `${imePx}px`);
    el.style.setProperty("--ac-keyboard-inset", `${imePx}px`);
    el.style.setProperty("--ac-ime-visual", `${imePx}px`);
    const open = imePx > 40 ? "true" : "false";
    if (el.getAttribute("data-keyboard-open") !== open) {
      el.setAttribute("data-keyboard-open", open);
    }
  };

  const commitImeLayout = (rawImePx: number, forceImmediate = false) => {
    const finalPx = Number.isFinite(rawImePx) ? Math.max(0, Math.round(rawImePx)) : 0;
    if (
      !forceImmediate &&
      activeImeAnims.length > 0 &&
      activeAnimTargetPx === finalPx &&
      performance.now() < activeAnimEndTimeMs - 16
    ) {
      // Allow the in-flight GPU WAAPI deceleration tail heading to this exact target height
      // to complete naturally (onfinish commits atomically) without a premature snap.
      return;
    }

    const scrollAdj = pendingScrollAdjust;
    pendingScrollAdjust = null;

    if (finalPx === settledImePx && activeImeAnims.length === 0) {
      applySettledCss(finalPx);
      return;
    }

    const prevSettled = settledImePx;
    settledImePx = finalPx;
    applySettledCss(finalPx);
    clearActiveImeAnimations();

    if (scrollAdj && scrollAdj.scrollEl.isConnected && finalPx > prevSettled) {
      const actualDelta = Math.min(scrollAdj.delta, finalPx - prevSettled);
      if (actualDelta > 0) {
        scrollAdj.scrollEl.scrollTop = Math.max(0, scrollAdj.scrollEl.scrollTop + actualDelta);
      }
    }
  };

  const findVisibleImeStage = (): HTMLElement | null => {
    const stages = document.querySelectorAll<HTMLElement>('[data-android-ime-stage="true"]');
    // Walk in reverse DOM order so topmost overlays (e.g., BotChatView / BotGroupChatView)
    // take priority over the main workspace stage sitting behind them.
    for (let i = stages.length - 1; i >= 0; i -= 1) {
      const stage = stages[i];
      if (!stage || stage.offsetHeight <= 0 || stage.offsetWidth <= 0) continue;
      const style = window.getComputedStyle(stage);
      if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") {
        continue;
      }
      // If this is the underlying workspace stage while Settings is open, skip it.
      if (!stage.closest('[data-testid="bots-workspace"]')) {
        const settings = document.querySelector<HTMLElement>('[data-testid="settings-page"]');
        if (settings && settings.offsetHeight > 0) continue;
      }
      return stage;
    }
    return null;
  };

  const isShortNonScrollableConversation = (
    stage: HTMLElement,
    scrollEl: HTMLElement | null,
    dockEl: HTMLElement | null,
    targetImePx: number,
    baseSettledPx: number,
  ): boolean => {
    if (!scrollEl || !dockEl) return false;
    const virtualHistory = scrollEl.querySelector<HTMLElement>('[data-v4-timeline-virtual-history="true"]');
    const liveTail = scrollEl.querySelector<HTMLElement>('[data-v4-live-tail="true"]');
    const headerSlot = scrollEl.querySelector<HTMLElement>('[data-v4-timeline-header-slot="true"]');
    const contentHeight =
      (headerSlot?.offsetHeight ?? 0) +
      (virtualHistory?.offsetHeight ?? 0) +
      (liveTail?.offsetHeight ?? 0) +
      dockEl.offsetHeight +
      24;
    const fullScrollHeight = scrollEl.clientHeight + baseSettledPx;
    return contentHeight <= Math.max(0, fullScrollHeight - targetImePx);
  };

  const animateImeTo = (rawTargetPx: number, rawDurationMs = 250) => {
    const targetPx = Number.isFinite(rawTargetPx) ? Math.max(0, Math.round(rawTargetPx)) : 0;
    const durationMs = Number.isFinite(rawDurationMs)
      ? Math.min(450, Math.max(100, Math.round(rawDurationMs)))
      : 250;

    const rootEl = document.documentElement;
    rootEl.style.setProperty("--ac-ime-duration", `${durationMs}ms`);
    rootEl.style.setProperty("--ac-ime-visual", `${targetPx}px`);

    const stage = findVisibleImeStage();
    if (!stage || typeof stage.animate !== "function") {
      commitImeLayout(targetPx);
      return;
    }

    // Capture live mid-flight visual keyboard offset before cancelling any in-flight animation
    // so rapid open -> close -> open interruptions reverse smoothly with 0px jump.
    const liveTranslateY = captureLiveTranslateY(primaryAnimatedEl);
    const currentVisualIme = Math.max(0, Math.round(settledImePx - liveTranslateY));

    clearActiveImeAnimations();
    pendingScrollAdjust = null;

    if (Math.abs(targetPx - currentVisualIme) < 2 && targetPx === settledImePx) {
      commitImeLayout(targetPx);
      return;
    }

    const terminalOpen = Boolean(
      stage.querySelector('[data-mobile-bottom-terminal="true"][data-terminal-open="true"]'),
    );
    const emptyEl = stage.querySelector<HTMLElement>('[data-testid="chat-empty"]');
    const isEmptyWelcome = Boolean(emptyEl && emptyEl.offsetHeight > 0);
    const scrollEl = stage.querySelector<HTMLElement>('[data-v4-timeline-scroll="true"]');
    const dockEl = stage.querySelector<HTMLElement>('[data-v4-composer-dock="true"]');
    const shortChat =
      !terminalOpen &&
      !isEmptyWelcome &&
      isShortNonScrollableConversation(stage, scrollEl, dockEl, targetPx, settledImePx);

    const customGlideEls = Array.from(
      stage.querySelectorAll<HTMLElement>('[data-ac-ime-glide="true"]'),
    ).filter((el) => el.offsetHeight > 0 && el.offsetWidth > 0);
    const hasCustomGlide = customGlideEls.length > 0;

    const startGroupAnimation = (
      fromOffsetPx: number,
      toOffsetPx: number,
      fillMode: FillMode,
      onDone: () => void,
      scrollTargetRatio = 1,
    ) => {
      const targets: Array<{ el: HTMLElement; factor: number }> = [];
      if (hasCustomGlide) {
        // Animate ONLY bottom-anchored gliding targets (composer dock + scroll pill + timeline
        // weighted by exact scrollShift ratio) so floating top headers stay 100% pinned.
        for (const el of customGlideEls) {
          const isScrollTarget = el === scrollEl;
          const factor = isScrollTarget ? scrollTargetRatio : 1;
          if (factor > 0.001) {
            targets.push({ el, factor });
          }
        }
        // Keep primaryAnimatedEl as a factor=1 dock element so captureLiveTranslateY stays exact.
        targets.sort((a, b) => b.factor - a.factor);
      } else if (!terminalOpen && isEmptyWelcome && dockEl) {
        targets.push({ el: dockEl, factor: 1 });
        if (emptyEl) {
          targets.push({ el: emptyEl, factor: 0.5 });
        }
      } else if (shortChat && dockEl) {
        targets.push({ el: dockEl, factor: 1 });
      } else {
        targets.push({ el: stage, factor: 1 });
      }

      rootEl.setAttribute("data-ime-animating", "true");
      primaryAnimatedEl = targets[0]?.el ?? null;
      activeAnimTargetPx = targetPx;
      activeAnimEndTimeMs = performance.now() + durationMs;

      let primaryAnim: Animation | null = null;
      for (const t of targets) {
        const fromY = Math.round(fromOffsetPx * t.factor * 10) / 10;
        const toY = Math.round(toOffsetPx * t.factor * 10) / 10;
        const anim = t.el.animate(
          [
            { transform: `translate3d(0, ${fromY}px, 0)` },
            { transform: `translate3d(0, ${toY}px, 0)` },
          ],
          {
            duration: durationMs,
            easing: IME_EASING,
            fill: fillMode,
          },
        );
        activeImeAnims.push({ el: t.el, anim });
        if (!primaryAnim) {
          primaryAnim = anim;
        }
      }

      const finishOnce = () => {
        if (pendingCommitTimer !== null) {
          window.clearTimeout(pendingCommitTimer);
          pendingCommitTimer = null;
        }
        onDone();
      };
      if (primaryAnim) {
        primaryAnim.onfinish = finishOnce;
      }
      pendingCommitTimer = window.setTimeout(finishOnce, durationMs + 40);
    };

    if (targetPx > settledImePx) {
      // OPENING / GROWING: keep layout height static during the entire GPU glide,
      // then atomically shrink container + advance scrollTop ONCE at animation end.
      const openFlag = targetPx > 40 ? "true" : "false";
      if (rootEl.getAttribute("data-keyboard-open") !== openFlag) {
        rootEl.setAttribute("data-keyboard-open", openFlag);
      }
      const delta = targetPx - settledImePx;
      const fromOffset = settledImePx - currentVisualIme;
      const toOffset = settledImePx - targetPx;
      let scrollRatio = 1;
      if (hasCustomGlide && scrollEl) {
        const nextClientH = Math.max(0, scrollEl.clientHeight - delta);
        const maxScrollAfter = Math.max(0, scrollEl.scrollHeight - nextClientH);
        const exactScrollShift = Math.max(0, Math.min(delta, maxScrollAfter - scrollEl.scrollTop));
        scrollRatio = delta > 0 ? exactScrollShift / delta : 0;
        if (exactScrollShift > 0) {
          pendingScrollAdjust = { scrollEl, delta: exactScrollShift };
        }
      } else if (!isEmptyWelcome && !shortChat && scrollEl) {
        pendingScrollAdjust = { scrollEl, delta };
      }
      startGroupAnimation(
        fromOffset,
        toOffset,
        "forwards",
        () => {
          commitImeLayout(targetPx, true);
        },
        scrollRatio,
      );
    } else {
      // CLOSING / SHRINKING: expand layout ONCE immediately at t=0ms and play an inverted
      // GPU FLIP glide from -currentVisualIme -> 0px with mathematically 0px jump.
      const shrinkDelta = settledImePx - targetPx;
      const prevScrollTop = scrollEl ? scrollEl.scrollTop : 0;
      settledImePx = targetPx;
      applySettledCss(targetPx);
      let scrollRatio = 1;
      if (hasCustomGlide && scrollEl && shrinkDelta > 0) {
        scrollEl.scrollTop = Math.max(0, prevScrollTop - shrinkDelta);
        const actualDrop = Math.max(0, prevScrollTop - scrollEl.scrollTop);
        const visualDelta = Math.max(1, currentVisualIme - targetPx);
        scrollRatio = Math.min(1, actualDrop / visualDelta);
      } else if (!isEmptyWelcome && !shortChat && scrollEl && shrinkDelta > 0) {
        scrollEl.scrollTop = Math.max(0, scrollEl.scrollTop - shrinkDelta);
      }
      const fromOffset = targetPx - currentVisualIme;
      startGroupAnimation(
        fromOffset,
        0,
        "none",
        () => {
          clearActiveImeAnimations();
        },
        scrollRatio,
      );
    }
  };

  window.__androidCodeImeAnimate = animateImeTo;
  window.__androidCodeImeCommit = (imePx: number) => commitImeLayout(imePx, false);
  window.__androidCodeSetIme = (imePx: number) => commitImeLayout(imePx, true);

  window.__androidCodeUpdateInsets = ({ topPx, bottomPx, imeBottomPx }) => {
    const root = document.documentElement.style;
    if (typeof topPx === "number" && Number.isFinite(topPx)) {
      root.setProperty("--ac-safe-top-boot", `${Math.max(0, topPx)}px`);
    }
    if (typeof bottomPx === "number" && Number.isFinite(bottomPx)) {
      root.setProperty("--ac-safe-bottom-boot", `${Math.max(0, bottomPx)}px`);
    }
    if (typeof imeBottomPx === "number" && Number.isFinite(imeBottomPx)) {
      commitImeLayout(imeBottomPx);
    }
  };
}

export function invokeAsyncBridge<T>(
  invoker: (callbackId: string) => void,
  timeoutMs = 120_000,
): Promise<T> {
  const id = `ac_cb_${Date.now()}_${++callbackSeq}`;
  return new Promise<T>((resolve, reject) => {
    const timer = window.setTimeout(() => {
      pendingCallbacks.delete(id);
      reject(new Error(`Android bridge callback timed out: ${id}`));
    }, timeoutMs);

    pendingCallbacks.set(id, {
      resolve: (value) => resolve(value as T),
      reject,
      timer,
    });

    try {
      invoker(id);
    } catch (error) {
      pendingCallbacks.delete(id);
      window.clearTimeout(timer);
      reject(error instanceof Error ? error : new Error(String(error)));
    }
  });
}

export function getNativeBridge(): AndroidCodeNativeBridge | undefined {
  return typeof window !== "undefined" ? window.AndroidCodeBridge : undefined;
}

export function resolveBootConfig(): AndroidCodeBootConfig {
  const injected = typeof window !== "undefined" ? window.__ANDROIDCODE_BOOT__ : undefined;
  const params =
    typeof window !== "undefined" ? new URLSearchParams(window.location.search) : new URLSearchParams();

  const rawPort = injected?.wsPort ?? Number(params.get("wsPort") ?? 0);
  const wsPort = Number.isFinite(rawPort) && rawPort > 0 && rawPort <= 65535 ? rawPort : 3030;
  const wsHost = (injected?.wsHost || params.get("wsHost") || "127.0.0.1").trim() || "127.0.0.1";
  const wsToken = (injected?.wsToken ?? params.get("wsToken") ?? "").trim();
  const workspace = (injected?.workspace ?? params.get("workspace") ?? "").trim() || undefined;
  const theme = (injected?.theme ?? (params.get("theme") as AndroidCodeBootConfig["theme"])) || undefined;
  const locale = (injected?.locale ?? params.get("locale") ?? "").trim() || undefined;

  return {
    wsPort,
    wsToken,
    wsHost,
    workspace,
    theme,
    locale,
    safeAreaTopPx: injected?.safeAreaTopPx,
    safeAreaBottomPx: injected?.safeAreaBottomPx,
    appVersion: injected?.appVersion,
    deviceId: injected?.deviceId,
  };
}

export function buildLoopbackWsUrl(boot: AndroidCodeBootConfig): string {
  const host = boot.wsHost || "127.0.0.1";
  const base = `ws://${host}:${boot.wsPort}`;
  return boot.wsToken ? `${base}?token=${encodeURIComponent(boot.wsToken)}` : base;
}

export function buildLoopbackLocalPreviewUrl(
  boot: Pick<AndroidCodeBootConfig, "wsHost" | "wsPort" | "wsToken">,
  absFilePath: string,
): string | null {
  if (!boot.wsPort || !boot.wsToken || !absFilePath.trim()) return null;
  const host = boot.wsHost || "127.0.0.1";
  const normalized = absFilePath.trim().replace(/\\/g, "/").replace(/^\/+/, "");
  if (!normalized) return null;
  const encodedPath = normalized
    .split("/")
    .filter(Boolean)
    .map((segment) => encodeURIComponent(segment))
    .join("/");
  return `http://${host}:${boot.wsPort}/local-preview/${encodeURIComponent(boot.wsToken)}/fs/${encodedPath}`;
}
