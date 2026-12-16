/**
 * Zero-Trust Vault Security & Tamper-evident Audit Log Modal (V21)
 *
 * Clean, GPU-composited bottom sheet giving the owner full control over all 6 Zero-Trust layers:
 * 1. Phantom Terminal Tokens & Proxy v2 (always enforced + optional biometric time-boxed Temp Raw Access)
 * 2. Multi-Encoding Leak Blocker (best-effort defense-in-depth)
 * 3. Sticky Vault Taint Guard v2
 * 4. Zero-PII Contact & Origin-Bound Autofill Protection
 * 5. Hardware Biometric / Device PIN Gate (`BiometricPrompt.CryptoObject`)
 * 6. Browser Post-Fill Embargo & Fail-Closed Privacy Veil
 */
import { useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  CheckCircle2,
  Clock,
  EyeOff,
  Fingerprint,
  History,
  KeyRound,
  Lock,
  ShieldAlert,
  ShieldCheck,
  Terminal,
  Trash2,
  UserCheck,
  X,
} from "lucide-react";
import { BotBlueSwitch } from "./BotSettingsPrimitives.js";
import {
  botsApi,
  type VaultAuditEntry,
  type VaultSecurityPolicy,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

export const DEFAULT_VAULT_SECURITY_POLICY: VaultSecurityPolicy = {
  phantomTerminalTokens: true,
  multiEncodingLeakBlocker: true,
  taintGuardVault: true,
  zeroPiiContacts: true,
  biometricRequiredSensitive: true,
  maskSensitiveBrowserDom: true,
};

export function countActiveZeroTrustGuards(policy: VaultSecurityPolicy): number {
  let n = 0;
  if (policy.phantomTerminalTokens) n += 1;
  if (policy.multiEncodingLeakBlocker) n += 1;
  if (policy.taintGuardVault) n += 1;
  if (policy.zeroPiiContacts) n += 1;
  if (policy.biometricRequiredSensitive) n += 1;
  if (policy.maskSensitiveBrowserDom) n += 1;
  return n;
}

interface HardwareSecurityInfo {
  deviceSecure: boolean;
  biometricHardwareReady: boolean;
  securityLevel?: string;
  isHardwareBacked?: boolean;
  summary: string;
}

function readHardwareSecurityInfo(): HardwareSecurityInfo {
  if (typeof window === "undefined") {
    return {
      deviceSecure: false,
      biometricHardwareReady: false,
      securityLevel: "Software",
      isHardwareBacked: false,
      summary: "Software-backed Keystore (AES-256-GCM)",
    };
  }
  try {
    const bridge = (
      window as unknown as {
        AndroidCodeBridge?: { getVaultHardwareSecurity?: () => string };
      }
    ).AndroidCodeBridge;
    const raw = bridge?.getVaultHardwareSecurity?.();
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<HardwareSecurityInfo>;
      return {
        deviceSecure: Boolean(parsed.deviceSecure),
        biometricHardwareReady: Boolean(parsed.biometricHardwareReady),
        securityLevel: parsed.securityLevel || "Software",
        isHardwareBacked: Boolean(parsed.isHardwareBacked),
        summary: parsed.summary || "Software-backed Keystore (AES-256-GCM)",
      };
    }
  } catch {
    // ignore
  }
  return {
    deviceSecure: false,
    biometricHardwareReady: false,
    securityLevel: "Software",
    isHardwareBacked: false,
    summary: "Software-backed Keystore (AES-256-GCM)",
  };
}

/** Triggers native Android BiometricPrompt / PIN verification via AndroidCodeBridge. */
export async function verifyVaultBiometric(
  title: string,
  subtitle: string,
): Promise<{ authenticated: boolean; method?: string; deviceSecure?: boolean; reason?: string }> {
  if (typeof window === "undefined") return { authenticated: true, method: "web" };
  const win = window as unknown as {
    __androidCodeAuthenticateVaultBiometric?: (
      t: string,
      s: string,
    ) => Promise<string>;
  };

  if (typeof win.__androidCodeAuthenticateVaultBiometric !== "function") {
    return {
      authenticated: false,
      method: "bridge_unavailable",
      reason: "Native biometric bridge unavailable",
    };
  }

  try {
    const raw = await win.__androidCodeAuthenticateVaultBiometric(title, subtitle);
    const parsed = JSON.parse(String(raw || "{}")) as {
      authenticated?: boolean;
      method?: string;
      deviceSecure?: boolean;
      reason?: string;
    };
    return {
      authenticated: Boolean(parsed.authenticated),
      method: parsed.method,
      deviceSecure: parsed.deviceSecure,
      reason: parsed.reason,
    };
  } catch (err) {
    return {
      authenticated: false,
      reason: err instanceof Error ? err.message : "Verification failed",
    };
  }
}

async function requestNativeSignedPolicyEnvelope(
  patchObj: Record<string, unknown>,
  title: string,
  subtitle: string,
): Promise<
  | {
      ok: true;
      nativeAuthNonce: string;
      nativeAuthProofHex: string;
      ecdsaSignatureB64?: string;
    }
  | { ok: false; reason: string }
> {
  const reqFn = (
    window as unknown as {
      __androidCodeRequestVaultPolicyChange?: (
        patchJson: string,
        t: string,
        s: string,
      ) => Promise<string>;
    }
  ).__androidCodeRequestVaultPolicyChange;
  if (!reqFn) {
    return {
      ok: false,
      reason: "Native security authorization bridge unavailable — guard kept enabled.",
    };
  }
  try {
    const raw = await reqFn(JSON.stringify(patchObj), title, subtitle);
    const env = JSON.parse(String(raw || "{}")) as {
      authorized?: boolean;
      nativeAuthNonce?: string;
      nativeAuthProofHex?: string;
      ecdsaSignatureB64?: string;
      reason?: string;
    };
    if (!env.authorized || !env.nativeAuthNonce || !env.nativeAuthProofHex) {
      return { ok: false, reason: env.reason || "Verification cancelled — guard kept enabled." };
    }
    return {
      ok: true,
      nativeAuthNonce: env.nativeAuthNonce,
      nativeAuthProofHex: env.nativeAuthProofHex,
      ecdsaSignatureB64: env.ecdsaSignatureB64,
    };
  } catch (err) {
    return {
      ok: false,
      reason:
        err instanceof Error ? err.message : "Native policy signing failed — guard kept enabled.",
    };
  }
}

function formatAuditTime(tsMs: number): string {
  try {
    const d = new Date(tsMs);
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  } catch {
    return "";
  }
}

function formatCountdown(remainingMs: number): string {
  const totalSecs = Math.max(0, Math.ceil(remainingMs / 1000));
  const m = Math.floor(totalSecs / 60);
  const s = totalSecs % 60;
  return `${m}:${s < 10 ? "0" : ""}${s}`;
}

function formatAuditOutcomeBadge(outcome: string): { label: string; cls: string } {
  switch (outcome) {
    case "blocked":
      return {
        label: "Blocked",
        cls: "bg-rose-500/12 text-rose-600 dark:bg-rose-500/20 dark:text-rose-300",
      };
    case "phantom":
      return {
        label: "Phantom",
        cls: "bg-[#2563EB]/12 text-[#2563EB] dark:bg-[#2563EB]/24 dark:text-[#93C5FD]",
      };
    case "redacted":
      return {
        label: "Redacted",
        cls: "bg-amber-500/14 text-amber-700 dark:bg-amber-500/20 dark:text-amber-300",
      };
    default:
      return {
        label: "Allowed",
        cls: "bg-emerald-500/12 text-emerald-700 dark:bg-emerald-500/20 dark:text-emerald-300",
      };
  }
}

export interface VaultSecretOption {
  id: string;
  label: string;
}

export interface BotVaultSecurityModalProps {
  open: boolean;
  policy: VaultSecurityPolicy;
  secretItems?: VaultSecretOption[];
  onPolicyChange: (next: VaultSecurityPolicy) => void;
  onClose: () => void;
}

export function BotVaultSecurityModal({
  open,
  policy,
  secretItems = [],
  onPolicyChange,
  onClose,
}: BotVaultSecurityModalProps) {
  const [tab, setTab] = useState<"protection" | "audit">("protection");
  const [auditEntries, setAuditEntries] = useState<VaultAuditEntry[]>([]);
  const [auditIntegrity, setAuditIntegrity] = useState<"ok" | "broken">("ok");
  const [loadingAudit, setLoadingAudit] = useState(false);
  const [hwStatus, setHwStatus] = useState<HardwareSecurityInfo>(() => readHardwareSecurityInfo());
  const [statusNotice, setStatusNotice] = useState<string | null>(null);

  // Temp Raw Access (Cách 2): clean opt-in drawer for legacy CLIs (10m / 30m / 60m)
  const [rawDrawerOpen, setRawDrawerOpen] = useState(false);
  const [rawSelectedId, setRawSelectedId] = useState<string>("");
  const [rawMinutes, setRawMinutes] = useState<10 | 30 | 60>(10);
  const [rawBusy, setRawBusy] = useState(false);
  const [nowMs, setNowMs] = useState<number>(() => Date.now());

  const loadAudit = useCallback(async () => {
    setLoadingAudit(true);
    try {
      const res = await botsApi.listVaultAuditLogs(60);
      setAuditEntries(res?.entries ?? []);
      setAuditIntegrity(res?.auditIntegrity === "broken" ? "broken" : "ok");
      if (res?.policy) onPolicyChange(res.policy);
    } catch {
      // ignore transient error
    } finally {
      setLoadingAudit(false);
    }
  }, [onPolicyChange]);

  // Defer RPC refresh until after the 280ms slide-up finishes so entrance runs at a locked 120Hz!
  useEffect(() => {
    if (!open) return;
    setHwStatus(readHardwareSecurityInfo());
    setStatusNotice(null);
    setRawDrawerOpen(false);
    setNowMs(Date.now());
    const timer = window.setTimeout(() => {
      void loadAudit();
    }, 260);
    return () => window.clearTimeout(timer);
  }, [open, loadAudit]);

  // Default selected secret when user opens Temp Raw Access drawer
  useEffect(() => {
    if (!rawSelectedId && secretItems.length > 0) {
      setRawSelectedId(secretItems[0].id);
    }
  }, [rawSelectedId, secretItems]);

  const rawRemainingMs =
    policy.unsafeRawModeUntilMs && policy.unsafeRawModeUntilMs > nowMs
      ? policy.unsafeRawModeUntilMs - nowMs
      : 0;
  const rawModeActive = rawRemainingMs > 0;

  useEffect(() => {
    if (!open || !rawModeActive) return;
    const id = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [open, rawModeActive]);

  const activeRawLabel =
    secretItems.find((s) => s.id === policy.unsafeRawModeItemId)?.label ||
    policy.unsafeRawModeItemId ||
    "Secret";

  const handleToggleGuard = async (key: keyof VaultSecurityPolicy, nextVal: boolean) => {
    setStatusNotice(null);
    const patchObj: Record<string, unknown> = { [key]: nextVal };

    if (!nextVal) {
      const auth = await requestNativeSignedPolicyEnvelope(
        patchObj,
        "Confirm lowering Vault security",
        "Biometric or device PIN verification is required to sign a lower Vault policy",
      );
      if (!auth.ok) {
        setStatusNotice(auth.reason);
        return;
      }
      patchObj.nativeAuthNonce = auth.nativeAuthNonce;
      patchObj.nativeAuthProofHex = auth.nativeAuthProofHex;
      if (auth.ecdsaSignatureB64) patchObj.ecdsaSignatureB64 = auth.ecdsaSignatureB64;
    }

    const optimistic: VaultSecurityPolicy = { ...policy, [key]: nextVal };
    onPolicyChange(optimistic);
    try {
      const res = await botsApi.setVaultSecurityPolicy(patchObj);
      if (res?.policy) onPolicyChange(res.policy);
      void loadAudit();
    } catch (err) {
      onPolicyChange(policy);
      setStatusNotice(
        err instanceof Error ? err.message : "Policy change rejected by Zero-Trust daemon.",
      );
    }
  };

  const handleEnableTempRawMode = async () => {
    if (!rawSelectedId) {
      setStatusNotice("Save an Env secret or API key in Vault first.");
      return;
    }
    setStatusNotice(null);
    setRawBusy(true);
    try {
      const targetLabel =
        secretItems.find((s) => s.id === rawSelectedId)?.label || rawSelectedId;
      const patchObj: Record<string, unknown> = {
        unsafeRawModeMinutes: rawMinutes,
        unsafeRawModeItemId: rawSelectedId,
      };
      const auth = await requestNativeSignedPolicyEnvelope(
        patchObj,
        `Unlock ${targetLabel} (${rawMinutes}m)`,
        "Temporary raw terminal access for legacy CLIs. Auto-locks when timer expires.",
      );
      if (!auth.ok) {
        setStatusNotice(auth.reason);
        return;
      }
      patchObj.nativeAuthNonce = auth.nativeAuthNonce;
      patchObj.nativeAuthProofHex = auth.nativeAuthProofHex;
      if (auth.ecdsaSignatureB64) patchObj.ecdsaSignatureB64 = auth.ecdsaSignatureB64;

      const res = await botsApi.setVaultSecurityPolicy(patchObj);
      if (res?.policy) onPolicyChange(res.policy);
      setNowMs(Date.now());
      setRawDrawerOpen(false);
      void loadAudit();
    } catch (err) {
      setStatusNotice(
        err instanceof Error ? err.message : "Could not enable temporary raw access.",
      );
    } finally {
      setRawBusy(false);
    }
  };

  const handleRevokeTempRawMode = async () => {
    setStatusNotice(null);
    setRawBusy(true);
    try {
      const res = await botsApi.setVaultSecurityPolicy({
        unsafeRawModeUntilMs: 0,
        unsafeRawModeItemId: "",
      });
      if (res?.policy) onPolicyChange(res.policy);
      setNowMs(Date.now());
      void loadAudit();
    } catch (err) {
      setStatusNotice(
        err instanceof Error ? err.message : "Could not revoke temporary raw access.",
      );
    } finally {
      setRawBusy(false);
    }
  };

  const handleClearAudit = async () => {
    try {
      const res = await botsApi.clearVaultAuditLogs();
      setAuditEntries(res?.entries ?? []);
    } catch {
      // ignore
    }
  };

  const activeCount = countActiveZeroTrustGuards(policy);

  if (typeof document === "undefined") return null;

  return createPortal(
    <AnimatePresence>
      {open ? (
        <motion.div
          key="vault-security-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1, transition: { duration: 0.2, ease: [0.22, 1, 0.36, 1] } }}
          exit={{ opacity: 0, transition: { duration: 0.17, ease: [0.4, 0, 1, 1] } }}
          style={{ willChange: "opacity" }}
          data-testid="vault-security-modal"
          className="fixed inset-0 z-[185] flex items-end justify-center bg-black/48 p-0 sm:items-center sm:p-4"
          onClick={(e) => {
            if (e.target === e.currentTarget) onClose();
          }}
        >
          <motion.div
            key="vault-security-sheet"
            initial={{ y: "100%", opacity: 0.96 }}
            animate={{
              y: 0,
              opacity: 1,
              transition: { duration: 0.3, ease: [0.22, 1, 0.36, 1] },
            }}
            exit={{
              y: "100%",
              opacity: 0.92,
              transition: { duration: 0.21, ease: [0.32, 0.72, 0, 1] },
            }}
            style={{ willChange: "transform, opacity" }}
            className="flex max-h-[88dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-[26px] border border-border/80 bg-background text-foreground shadow-[0_18px_48px_rgba(0,0,0,0.3)] sm:rounded-[24px]"
          >
            {/* Mobile grab handle */}
            <div className="flex shrink-0 justify-center pt-2.5 pb-0.5 sm:hidden">
              <span className="h-1 w-9 rounded-full bg-border/80" />
            </div>

            {/* Header */}
            <div className="shrink-0 border-b border-border/55 px-5 pt-2.5 pb-3 sm:pt-4">
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-2.5">
                  <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-emerald-500/14 text-emerald-600 dark:text-emerald-400">
                    <ShieldCheck className="size-5" />
                  </span>
                  <div>
                    <h3 className="text-[16.5px] font-semibold tracking-tight text-foreground">
                      Zero-Trust Vault Security
                    </h3>
                    <p className="text-[12px] text-foreground-subtle">
                      {activeCount}/6 guards enforced · External AI models never see raw secrets
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  aria-label="Close Vault Security"
                  data-testid="vault-security-close"
                  onClick={onClose}
                  className="flex size-8 items-center justify-center rounded-full text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground active:scale-95"
                >
                  <X className="size-4.5" />
                </button>
              </div>

              {/* Sub-tabs with smooth sliding pill */}
              <div className="mt-3 grid grid-cols-2 gap-1 rounded-xl border border-border/70 bg-surface/65 p-1">
                <button
                  type="button"
                  data-testid="vault-security-tab-protection"
                  onClick={() => setTab("protection")}
                  className={`relative flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-[13px] font-semibold transition-colors ${
                    tab === "protection"
                      ? "text-foreground"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  {tab === "protection" ? (
                    <motion.span
                      layoutId="vault-sec-tab-pill"
                      transition={botSprings.snappy}
                      className="absolute inset-0 rounded-lg bg-card shadow-[0_1px_2px_rgba(0,0,0,0.08)]"
                    />
                  ) : null}
                  <span className="relative z-10 flex items-center gap-1.5">
                    <ShieldCheck className="size-3.5" />
                    <span>Protection</span>
                  </span>
                </button>
                <button
                  type="button"
                  data-testid="vault-security-tab-audit"
                  onClick={() => {
                    setTab("audit");
                    void loadAudit();
                  }}
                  className={`relative flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-[13px] font-semibold transition-colors ${
                    tab === "audit"
                      ? "text-foreground"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  {tab === "audit" ? (
                    <motion.span
                      layoutId="vault-sec-tab-pill"
                      transition={botSprings.snappy}
                      className="absolute inset-0 rounded-lg bg-card shadow-[0_1px_2px_rgba(0,0,0,0.08)]"
                    />
                  ) : null}
                  <span className="relative z-10 flex items-center gap-1.5">
                    <History className="size-3.5" />
                    <span>Audit log</span>
                    <span
                      data-testid="vault-audit-count"
                      className="rounded-full bg-surface px-1.5 py-0.5 text-[10.5px] font-semibold tabular-nums text-foreground-subtle"
                    >
                      {auditEntries.length}
                    </span>
                  </span>
                </button>
              </div>
            </div>

            {/* Body */}
            <div className="flex-1 overflow-y-auto px-5 py-4 space-y-3.5">
              {tab === "protection" ? (
                <>
                  {/* Hardware Keystore Posture */}
                  <div
                    data-testid="vault-hardware-posture"
                    className={`flex items-start gap-2.5 rounded-2xl border px-3.5 py-3 text-[12.5px] ${
                      hwStatus.isHardwareBacked
                        ? "border-emerald-500/30 bg-emerald-500/8 text-emerald-800 dark:text-emerald-200"
                        : "border-amber-500/30 bg-amber-500/8 text-amber-800 dark:text-amber-200"
                    }`}
                  >
                    <CheckCircle2 className="mt-0.5 size-4 shrink-0" />
                    <div className="min-w-0 leading-snug">{hwStatus.summary}</div>
                  </div>

                  {statusNotice ? (
                    <div className="rounded-xl bg-rose-500/12 px-3 py-2 text-[12.5px] font-medium text-rose-600 dark:text-rose-300">
                      {statusNotice}
                    </div>
                  ) : null}

                  {/* Active Temporary Raw Mode red alert bar (only visible when unlocked) */}
                  <AnimatePresence initial={false}>
                    {rawModeActive ? (
                      <motion.div
                        key="raw-active-banner"
                        initial={{ opacity: 0, height: 0 }}
                        animate={{ opacity: 1, height: "auto" }}
                        exit={{ opacity: 0, height: 0 }}
                        transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
                        className="overflow-hidden"
                      >
                        <div
                          data-testid="vault-temp-raw-active"
                          className="flex items-center justify-between gap-2.5 rounded-2xl border border-rose-500/35 bg-rose-500/10 px-3.5 py-2.5"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-1.5 text-[12.5px] font-semibold text-rose-700 dark:text-rose-300">
                              <Clock className="size-3.5 shrink-0" />
                              <span className="truncate">
                                Temp raw access: {activeRawLabel} ({formatCountdown(rawRemainingMs)})
                              </span>
                            </div>
                            <p className="mt-0.5 text-[11px] text-rose-600/90 dark:text-rose-300/80">
                              Direct terminal env active for this secret only. Auto-locks on expiry.
                            </p>
                          </div>
                          <button
                            type="button"
                            disabled={rawBusy}
                            data-testid="vault-temp-raw-revoke"
                            onClick={() => void handleRevokeTempRawMode()}
                            className="shrink-0 whitespace-nowrap rounded-full bg-rose-600 px-3 py-1 text-[11.5px] font-semibold text-white transition-transform hover:bg-rose-700 active:scale-95 disabled:opacity-50"
                          >
                            Turn off
                          </button>
                        </div>
                      </motion.div>
                    ) : null}
                  </AnimatePresence>

                  {/* 6 Zero-Trust Guard Rows */}
                  <div className="divide-y divide-border/55 overflow-hidden rounded-2xl border border-border/75 bg-card">
                    {/* Layer 1: Always On + optional Temp Raw Access drawer (Cách 2) */}
                    <div className="px-4 py-3">
                      <div className="flex items-start justify-between gap-3">
                        <div className="flex min-w-0 items-start gap-2.5">
                          <span className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg bg-[#2563EB]/10 text-[#2563EB] dark:bg-[#2563EB]/20 dark:text-[#60A5FA]">
                            <Terminal className="size-4" />
                          </span>
                          <div className="min-w-0">
                            <div className="text-[13.5px] font-medium text-foreground">
                              Phantom terminal tokens & Proxy v2
                            </div>
                            <p className="mt-0.5 text-[11.5px] leading-snug text-foreground-subtle">
                              Shell commands only receive temporary placeholders swapped inside the
                              local Rust proxy for locked HTTPS origins.
                            </p>
                            <div className="mt-2 flex flex-wrap items-center gap-2">
                              <button
                                type="button"
                                data-testid="vault-temp-raw-toggle"
                                onClick={() => setRawDrawerOpen((v) => !v)}
                                className="inline-flex items-center gap-1 rounded-full border border-border/80 bg-surface/75 px-2.5 py-1 text-[11px] font-medium text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground active:scale-95"
                              >
                                <Clock className="size-3" />
                                <span>{rawDrawerOpen ? "Hide temp raw access" : "Temp raw access"}</span>
                              </button>
                            </div>
                          </div>
                        </div>
                        <span
                          data-testid="vault-guard-phantom-always-on"
                          className="mt-0.5 inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded-full bg-emerald-500/14 px-2.5 py-1 text-[11px] font-semibold text-emerald-700 dark:text-emerald-300"
                        >
                          <Lock className="size-3" />
                          Always on
                        </span>
                      </div>

                      <AnimatePresence initial={false}>
                        {rawDrawerOpen ? (
                          <motion.div
                            key="temp-raw-drawer"
                            initial={{ opacity: 0, height: 0 }}
                            animate={{ opacity: 1, height: "auto" }}
                            exit={{ opacity: 0, height: 0 }}
                            transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
                            className="overflow-hidden"
                          >
                            <div
                              data-testid="vault-temp-raw-drawer"
                              className="mt-3 space-y-2.5 rounded-xl border border-amber-500/30 bg-amber-500/6 p-3"
                            >
                              <div className="text-[11.5px] leading-snug text-foreground-subtle">
                                For legacy CLIs (like <code className="font-mono">gh</code> or{" "}
                                <code className="font-mono">vercel</code>) that cannot route through
                                the local proxy. Unlocks 1 secret temporarily with biometric check
                                and auto-locks on expiry.
                              </div>
                              {secretItems.length === 0 ? (
                                <div className="text-[11.5px] font-medium text-amber-700 dark:text-amber-300">
                                  No Env secrets or API keys saved in Vault yet.
                                </div>
                              ) : (
                                <>
                                  <div className="flex flex-col gap-1.5">
                                    <label className="text-[11px] font-medium text-foreground-subtle">
                                      Secret to unlock
                                    </label>
                                    <select
                                      value={rawSelectedId}
                                      onChange={(e) => setRawSelectedId(e.target.value)}
                                      className="h-9 w-full rounded-lg border border-border/80 bg-background px-2.5 text-[12.5px] text-foreground outline-none focus:border-[#2563EB]"
                                    >
                                      {secretItems.map((it) => (
                                        <option key={it.id} value={it.id}>
                                          {it.label}
                                        </option>
                                      ))}
                                    </select>
                                  </div>
                                  <div className="flex items-center justify-between gap-2">
                                    <div className="flex items-center gap-1.5">
                                      {([10, 30, 60] as const).map((mins) => (
                                        <button
                                          key={mins}
                                          type="button"
                                          onClick={() => setRawMinutes(mins)}
                                          className={`rounded-full px-2.5 py-1 text-[11.5px] font-semibold transition-colors ${
                                            rawMinutes === mins
                                              ? "bg-[#2563EB] text-white"
                                              : "bg-surface text-foreground-subtle hover:text-foreground"
                                          }`}
                                        >
                                          {mins}m
                                        </button>
                                      ))}
                                    </div>
                                    <button
                                      type="button"
                                      disabled={rawBusy}
                                      data-testid="vault-temp-raw-confirm"
                                      onClick={() => void handleEnableTempRawMode()}
                                      className="rounded-full bg-amber-600 px-3.5 py-1.5 text-[12px] font-semibold text-white transition-transform hover:bg-amber-700 active:scale-95 disabled:opacity-50"
                                    >
                                      {rawBusy ? "Verifying…" : `Unlock (${rawMinutes}m)`}
                                    </button>
                                  </div>
                                </>
                              )}
                            </div>
                          </motion.div>
                        ) : null}
                      </AnimatePresence>
                    </div>

                    <GuardRow
                      icon={<ShieldAlert className="size-4" />}
                      title="Multi-encoding leak blocker"
                      description="Best-effort defense-in-depth scanner for Base64, Base32, ROT13, gzip, Hex, decimal bytes, ANSI/zero-width tricks, and cross-turn slicing."
                      checked={policy.multiEncodingLeakBlocker}
                      testId="vault-guard-multienc"
                      onChange={(v) => void handleToggleGuard("multiEncodingLeakBlocker", v)}
                    />
                    <GuardRow
                      icon={<KeyRound className="size-4" />}
                      title="Vault taint guard"
                      description="Blocks secret reads, raw mode, and unapproved autofill after a Bot reads untrusted web, email, or external network data."
                      checked={policy.taintGuardVault}
                      testId="vault-guard-taint"
                      onChange={(v) => void handleToggleGuard("taintGuardVault", v)}
                    />
                    <GuardRow
                      icon={<UserCheck className="size-4" />}
                      title="Zero-PII contact & origin lock"
                      description="Keeps personal name, address, phone, and email off cloud AI servers; fills visible fields locally only on approved origins."
                      checked={policy.zeroPiiContacts}
                      testId="vault-guard-zeropii"
                      onChange={(v) => void handleToggleGuard("zeroPiiContacts", v)}
                    />
                    <GuardRow
                      icon={<Fingerprint className="size-4" />}
                      title="Biometric / PIN verification"
                      description="Requires Fingerprint, Face, or device PIN via CryptoObject before card autofill or lowering security guards."
                      checked={policy.biometricRequiredSensitive}
                      testId="vault-guard-biometric"
                      onChange={(v) => void handleToggleGuard("biometricRequiredSensitive", v)}
                    />
                    <GuardRow
                      icon={<EyeOff className="size-4" />}
                      title="Browser post-fill embargo & veil"
                      description="Blocks Vision screenshots on Vault-filled pages by default and verifies CSS veil integrity before any opt-in capture."
                      checked={policy.maskSensitiveBrowserDom}
                      testId="vault-guard-dommask"
                      onChange={(v) => void handleToggleGuard("maskSensitiveBrowserDom", v)}
                    />
                  </div>
                </>
              ) : (
                <div className="space-y-3" data-testid="vault-audit-log-list">
                  <div className="flex items-center justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-2">
                      <span className="min-w-0 text-[12px] leading-snug text-foreground-subtle">
                        Tamper-evident Vault Audit Log (HMAC-chained Security tier; zero raw secrets)
                      </span>
                      <span
                        data-testid="vault-audit-integrity"
                        className={`shrink-0 whitespace-nowrap rounded-full px-2 py-0.5 text-[10.5px] font-semibold ${
                          auditIntegrity === "ok"
                            ? "bg-emerald-500/14 text-emerald-700 dark:text-emerald-300"
                            : "bg-rose-500/14 text-rose-600 dark:text-rose-300"
                        }`}
                      >
                        Integrity: {auditIntegrity === "ok" ? "OK" : "broken"}
                      </span>
                    </div>
                    {auditEntries.length > 0 ? (
                      <button
                        type="button"
                        data-testid="vault-audit-clear"
                        onClick={() => void handleClearAudit()}
                        className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap text-[12px] font-medium text-rose-600 hover:underline dark:text-rose-400"
                      >
                        <Trash2 className="size-3.5" />
                        Clear activity
                      </button>
                    ) : null}
                  </div>

                  {loadingAudit && auditEntries.length === 0 ? (
                    <div className="py-8 text-center text-[13px] text-foreground-subtle">
                      Loading Vault audit log…
                    </div>
                  ) : auditEntries.length === 0 ? (
                    <div className="rounded-2xl border border-dashed border-border/80 bg-card/60 px-4 py-8 text-center text-[13px] text-foreground-subtle">
                      No Vault access or blocked exfiltration events recorded yet.
                    </div>
                  ) : (
                    <div className="divide-y divide-border/55 overflow-hidden rounded-2xl border border-border/75 bg-card">
                      {auditEntries.map((ev) => {
                        const badge = formatAuditOutcomeBadge(ev.outcome);
                        return (
                          <div
                            key={ev.id}
                            data-testid={`vault-audit-entry-${ev.action}`}
                            className="space-y-1 px-3.5 py-2.5"
                          >
                            <div className="flex items-center justify-between gap-2">
                              <div className="flex min-w-0 items-center gap-1.5">
                                <span
                                  className={`shrink-0 rounded-full px-2 py-0.5 text-[10.5px] font-semibold ${badge.cls}`}
                                >
                                  {badge.label}
                                </span>
                                <span className="truncate text-[13px] font-medium text-foreground">
                                  {ev.vaultLabel || ev.action}
                                </span>
                              </div>
                              <span className="shrink-0 font-mono text-[11px] text-foreground-subtle">
                                {formatAuditTime(ev.tsMs)}
                              </span>
                            </div>
                            <p className="text-[12px] leading-snug text-foreground-subtle">
                              {ev.botName ? `${ev.botName} · ` : ""}
                              {ev.detail}
                            </p>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </div>

            {/* Footer */}
            <div className="flex items-center justify-end border-t border-border/55 px-5 py-3">
              <button
                type="button"
                onClick={onClose}
                className="rounded-full bg-[#2563EB] px-5 py-2 text-[13px] font-semibold text-white transition-transform hover:bg-[#1D4ED8] active:scale-95"
              >
                Done
              </button>
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>,
    document.body,
  );
}

function GuardRow({
  icon,
  title,
  description,
  checked,
  testId,
  onChange,
}: {
  icon: React.ReactNode;
  title: string;
  description: string;
  checked: boolean;
  testId: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <div className="flex items-start justify-between gap-3 px-4 py-3">
      <div className="flex min-w-0 items-start gap-2.5">
        <span className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg bg-[#2563EB]/10 text-[#2563EB] dark:bg-[#2563EB]/20 dark:text-[#60A5FA]">
          {icon}
        </span>
        <div className="min-w-0">
          <div className="text-[13.5px] font-medium text-foreground">{title}</div>
          <p className="mt-0.5 text-[11.5px] leading-snug text-foreground-subtle">{description}</p>
        </div>
      </div>
      <div className="pt-0.5">
        <BotBlueSwitch
          ariaLabel={title}
          testId={testId}
          checked={checked}
          onCheckedChange={onChange}
        />
      </div>
    </div>
  );
}
