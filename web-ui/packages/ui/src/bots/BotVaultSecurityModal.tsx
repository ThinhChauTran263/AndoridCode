/**
 * Zero-Trust Vault Security & Tamper-evident Audit Log Modal (V21)
 *
 * Gives the owner full visibility and control over all 6 Zero-Trust layers protecting
 * Vault credentials from external cloud LLMs and prompt-injection exfiltration:
 * 1. Phantom Terminal Tokens & Local Mediated Proxy
 * 2. Multi-Encoding Leak Blocker (Raw + Base64 + Hex + Reverse + URL + Split + Slice)
 * 3. Vault Taint Guard (blocks Vault mutations after untrusted web/email reads)
 * 4. Zero-PII Contact Protection (withholds personal address/phone/email from external LLMs)
 * 5. Hardware Biometric / Device PIN Gate (Android BiometricPrompt)
 * 6. Browser Sensitive DOM & Vision Screenshot Masking
 */
import { useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import {
  CheckCircle2,
  EyeOff,
  Fingerprint,
  History,
  KeyRound,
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
    return { authenticated: false, method: "bridge_unavailable", reason: "Native biometric bridge unavailable" };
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

function formatAuditTime(tsMs: number): string {
  try {
    const d = new Date(tsMs);
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  } catch {
    return "";
  }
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

export interface BotVaultSecurityModalProps {
  open: boolean;
  policy: VaultSecurityPolicy;
  onPolicyChange: (next: VaultSecurityPolicy) => void;
  onClose: () => void;
}

export function BotVaultSecurityModal({
  open,
  policy,
  onPolicyChange,
  onClose,
}: BotVaultSecurityModalProps) {
  const [tab, setTab] = useState<"protection" | "audit">("protection");
  const [auditEntries, setAuditEntries] = useState<VaultAuditEntry[]>([]);
  const [auditIntegrity, setAuditIntegrity] = useState<"ok" | "broken">("ok");
  const [loadingAudit, setLoadingAudit] = useState(false);
  const [hwStatus, setHwStatus] = useState<HardwareSecurityInfo>(() => readHardwareSecurityInfo());
  const [statusNotice, setStatusNotice] = useState<string | null>(null);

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

  useEffect(() => {
    if (!open) return;
    setHwStatus(readHardwareSecurityInfo());
    setStatusNotice(null);
    void loadAudit();
  }, [open, loadAudit]);

  const handleToggleGuard = async (key: keyof VaultSecurityPolicy, nextVal: boolean) => {
    setStatusNotice(null);
    const patchObj: Record<string, unknown> = { [key]: nextVal };

    // WS2/WS8: Lowering ANY guard MUST obtain a native-signed authorization envelope
    // from Kotlin VaultPolicyStore (BiometricPrompt + CryptoObject) — JS booleans are NEVER trusted!
    if (!nextVal) {
      const reqFn = (
        window as unknown as {
          __androidCodeRequestVaultPolicyChange?: (
            patchJson: string,
            title: string,
            subtitle: string,
          ) => Promise<string>;
        }
      ).__androidCodeRequestVaultPolicyChange;
      if (!reqFn) {
        setStatusNotice("Native security authorization bridge unavailable — guard kept enabled.");
        return;
      }
      try {
        const raw = await reqFn(
          JSON.stringify(patchObj),
          "Confirm lowering Vault security",
          "Hardware biometric verification is required to sign a lower Vault policy",
        );
        const env = JSON.parse(String(raw || "{}"));
        if (!env.authorized || !env.nativeAuthNonce || !env.nativeAuthProofHex) {
          setStatusNotice(env.reason || "Verification cancelled — guard kept enabled.");
          return;
        }
        patchObj.nativeAuthNonce = env.nativeAuthNonce;
        patchObj.nativeAuthProofHex = env.nativeAuthProofHex;
        if (env.ecdsaSignatureB64) {
          patchObj.ecdsaSignatureB64 = env.ecdsaSignatureB64;
        }
      } catch (err) {
        setStatusNotice(
          err instanceof Error ? err.message : "Native policy signing failed — guard kept enabled.",
        );
        return;
      }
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

  const handleClearAudit = async () => {
    try {
      await botsApi.clearVaultAuditLogs();
      setAuditEntries([]);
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
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          data-testid="vault-security-modal"
          className="fixed inset-0 z-[185] flex items-end justify-center bg-black/50 p-0 backdrop-blur-[2px] sm:items-center sm:p-4"
          onClick={(e) => {
            if (e.target === e.currentTarget) onClose();
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: 24, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 18, scale: 0.98 }}
            transition={botSprings.sheet}
            className="flex max-h-[88dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-[26px] border border-border/80 bg-background text-foreground shadow-[0_24px_70px_rgba(0,0,0,0.34)] sm:rounded-[24px]"
          >
            {/* Header */}
            <div className="shrink-0 border-b border-border/55 px-5 pt-4 pb-3">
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
                      {activeCount}/6 protection layers active · External AI models never see raw
                      secrets
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  aria-label="Close Vault Security"
                  data-testid="vault-security-close"
                  onClick={onClose}
                  className="flex size-8 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                >
                  <X className="size-4.5" />
                </button>
              </div>

              {/* Sub-tabs: Protection | Audit log */}
              <div className="mt-3 grid grid-cols-2 gap-1 rounded-xl border border-border/70 bg-surface/65 p-1">
                <button
                  type="button"
                  data-testid="vault-security-tab-protection"
                  onClick={() => setTab("protection")}
                  className={`flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-[13px] font-semibold transition-all ${
                    tab === "protection"
                      ? "bg-card text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.08)]"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  <ShieldCheck className="size-3.5" />
                  <span>Protection</span>
                </button>
                <button
                  type="button"
                  data-testid="vault-security-tab-audit"
                  onClick={() => {
                    setTab("audit");
                    void loadAudit();
                  }}
                  className={`flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-[13px] font-semibold transition-all ${
                    tab === "audit"
                      ? "bg-card text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.08)]"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  <History className="size-3.5" />
                  <span>Audit log</span>
                  <span
                    data-testid="vault-audit-count"
                    className="rounded-full bg-surface px-1.5 py-0.5 text-[10.5px] font-semibold tabular-nums text-foreground-subtle"
                  >
                    {auditEntries.length}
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
                      hwStatus.deviceSecure
                        ? "border-emerald-500/30 bg-emerald-500/8 text-emerald-800 dark:text-emerald-200"
                        : "border-amber-500/30 bg-amber-500/8 text-amber-800 dark:text-amber-200"
                    }`}
                  >
                    <CheckCircle2 className="mt-0.5 size-4 shrink-0" />
                    <div className="min-w-0 leading-snug">{hwStatus.summary}</div>
                  </div>

                  {policy.integrityStatus === "vault_keys_changed" ? (
                    <div
                      data-testid="vault-keys-changed-banner"
                      className="rounded-xl border border-rose-500/40 bg-rose-500/12 px-3.5 py-2.5 text-[12.5px] font-semibold text-rose-700 dark:text-rose-200"
                    >
                      Vault keys changed, re-confirm items
                    </div>
                  ) : null}

                  {policy.integrityStatus === "integrity_key_unavailable" ? (
                    <div
                      data-testid="vault-integrity-key-unavailable"
                      className="rounded-xl border border-rose-500/35 bg-rose-500/12 px-3.5 py-2.5 text-[12.5px] font-semibold text-rose-700 dark:text-rose-200"
                    >
                      Vault integrity key unavailable — Vault is locked fail-closed with all protection guards ON.
                    </div>
                  ) : null}

                  {statusNotice ? (
                    <div className="rounded-xl bg-rose-500/12 px-3 py-2 text-[12.5px] font-medium text-rose-600 dark:text-rose-300">
                      {statusNotice}
                    </div>
                  ) : null}

                  {/* 6 Zero-Trust Guard Switches */}
                  <div className="divide-y divide-border/55 overflow-hidden rounded-2xl border border-border/75 bg-card">
                    <GuardRow
                      icon={<Terminal className="size-4" />}
                      title="Phantom terminal tokens & Proxy v2 (always enforced)"
                      description="Injects single-command AC_PHANTOM_* placeholders swapped only inside the authenticated local Rust proxy for locked HTTPS origins. Permanent Phantom OFF is disabled; use time-boxed Unsafe Raw Mode (10–60m, biometric, denied when tainted) only when strictly necessary."
                      checked={policy.phantomTerminalTokens}
                      testId="vault-guard-phantom"
                      onChange={(v) => void handleToggleGuard("phantomTerminalTokens", v)}
                    />
                    <GuardRow
                      icon={<ShieldAlert className="size-4" />}
                      title="Multi-encoding leak blocker (best-effort defense-in-depth)"
                      description="Best-effort output scanner for Base64, Base32, ROT13, gzip+Base64, Hex/spaced-hex, decimal bytes, Reverse, URL, ANSI/zero-width obfuscation, and cross-turn slice tracking."
                      checked={policy.multiEncodingLeakBlocker}
                      testId="vault-guard-multienc"
                      onChange={(v) => void handleToggleGuard("multiEncodingLeakBlocker", v)}
                    />
                    <GuardRow
                      icon={<KeyRound className="size-4" />}
                      title="Vault taint guard"
                      description="Blocks raw secrets, PII reads, and mutating Vault API calls after a Bot reads untrusted web or email content."
                      checked={policy.taintGuardVault}
                      testId="vault-guard-taint"
                      onChange={(v) => void handleToggleGuard("taintGuardVault", v)}
                    />
                    <GuardRow
                      icon={<UserCheck className="size-4" />}
                      title="Zero-PII contact protection"
                      description="Keeps personal name, street address, phone, and email off external AI servers; Bots fill forms locally on-device."
                      checked={policy.zeroPiiContacts}
                      testId="vault-guard-zeropii"
                      onChange={(v) => void handleToggleGuard("zeroPiiContacts", v)}
                    />
                    <GuardRow
                      icon={<Fingerprint className="size-4" />}
                      title="Biometric / PIN verification"
                      description="Requires Fingerprint, Face, or device PIN before decrypting payment cards or lowering security guards."
                      checked={policy.biometricRequiredSensitive}
                      testId="vault-guard-biometric"
                      onChange={(v) => void handleToggleGuard("biometricRequiredSensitive", v)}
                    />
                    <GuardRow
                      icon={<EyeOff className="size-4" />}
                      title="Browser post-fill vision embargo (always blocked)"
                      description="Unconditionally blocks Vision screenshots, DOM reads, and JS evaluation on Vault-filled pages until navigation away."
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
                className="rounded-full bg-[#2563EB] px-5 py-2 text-[13px] font-semibold text-white hover:bg-[#1D4ED8]"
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
