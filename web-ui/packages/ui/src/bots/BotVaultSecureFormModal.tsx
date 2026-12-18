/**
 * In-Chat Encrypted Secure Form Modal & Inline Chat Card (docs.grok.com/grok-bot/vault parity)
 *
 * - Opened automatically when any Bot calls `bot_vault_request_secure_form` (and reopenable via
 *   `BotVaultSecureFormInlineCard` directly inside the chat message stream).
 * - Raw passwords, card numbers, CVVs, and env secrets go straight to Android Keystore Vault
 *   and are wiped from React state immediately (NEVER written to chat logs or LLM prompts).
 * - Explicit Confirm / Decline workflow:
 *     1. `Decline` -> immediately tells the Bot the user declined so it stops or asks how to proceed.
 *     2. `Save securely` -> encrypts to Keystore Vault -> Stage 2 shows safe non-secret summary
 *        with explicit `Decline` and `Confirm & Continue Bot` buttons so the user explicitly
 *        confirms before the Bot executes its next step!
 */
import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  CheckCircle2,
  CreditCard,
  Globe,
  KeyRound,
  Lock,
  ShieldCheck,
  User,
  X,
  XCircle,
} from "lucide-react";
import { botsApi, type BotToolCallLog, type PendingOtpHandoff } from "./botsRpc.js";
import {
  detectCardBrand,
  extractDomainHost,
  formatCardBrandLabel,
  formatCardExpiry,
  formatCardNumber,
  isValidEnvVarName,
  luhnCheck,
  normalizeWebsiteUrl,
  type VaultCardMeta,
  type VaultContactMeta,
  type VaultEnvSecretMeta,
  type VaultLoginMeta,
} from "./vaultHelpers.js";
import { botSprings } from "./motionTokens.js";

export interface VaultSecureFormRequestDetail {
  requestId?: string;
  formKind: "login" | "card" | "contact" | "env_secret" | "otp";
  title?: string;
  website?: string;
  envVarName?: string;
  reason?: string;
  botId?: string;
  groupId?: string;
  otpHandoff?: PendingOtpHandoff;
}

export interface VaultSecureFormResolution {
  requestId: string;
  botId?: string;
  groupId?: string;
  formKind: "login" | "card" | "contact" | "env_secret" | "otp";
  title: string;
  status: "confirmed" | "declined";
  vaultId?: string;
  label?: string;
  summary: string;
  botNotificationText: string;
}

const STATUS_STORAGE_KEY = "androidcode_vault_secure_form_status_v1";

function readStatusStore(): Record<string, { status: "confirmed" | "declined"; summary: string }> {
  if (typeof window === "undefined") return {};
  try {
    const raw = window.localStorage.getItem(STATUS_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

export function loadVaultSecureFormStatus(
  requestId: string,
): { status: "confirmed" | "declined"; summary: string } | null {
  if (!requestId) return null;
  const map = readStatusStore();
  return map[requestId] ?? null;
}

export function saveVaultSecureFormStatus(
  requestId: string,
  status: "confirmed" | "declined",
  summary: string,
): void {
  if (!requestId || typeof window === "undefined") return;
  try {
    const map = readStatusStore();
    map[requestId] = { status, summary };
    const keys = Object.keys(map);
    if (keys.length > 80) {
      for (const old of keys.slice(0, keys.length - 80)) {
        delete map[old];
      }
    }
    window.localStorage.setItem(STATUS_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // ignore storage quota errors
  }
}

export function dispatchVaultSecureFormResolution(resolution: VaultSecureFormResolution): void {
  // V21.3 H2: OTP handoffs are strictly ephemeral — never persisted in localStorage.
  if (resolution.formKind !== "otp") {
    saveVaultSecureFormStatus(resolution.requestId, resolution.status, resolution.summary);
  }
  window.dispatchEvent(
    new CustomEvent<VaultSecureFormResolution>("androidcode:vault-secure-form-resolved", {
      detail: resolution,
    }),
  );
}

export function parseVaultSecureFormFromToolCall(
  tc: BotToolCallLog,
  fallbackBotId?: string,
): VaultSecureFormRequestDetail | null {
  if (tc.toolName !== "bot_vault_request_secure_form") return null;
  try {
    const parsed = JSON.parse(tc.outputPreview || "{}") as Record<string, unknown>;
    const ca =
      parsed.clientAction && typeof parsed.clientAction === "object"
        ? (parsed.clientAction as Record<string, unknown>)
        : parsed;
    const rawKind = String(ca.formKind ?? parsed.formKind ?? "login");
    const formKind: VaultSecureFormRequestDetail["formKind"] =
      rawKind === "card" || rawKind === "contact" || rawKind === "env_secret" || rawKind === "otp"
        ? rawKind
        : "login";
    const requestId =
      String(ca.requestId ?? parsed.requestId ?? "").trim() || `vsf_tc_${tc.id}`;
    return {
      requestId,
      formKind,
      title: String(ca.title ?? "Provide details securely"),
      website: typeof ca.website === "string" ? ca.website : undefined,
      envVarName: typeof ca.envVarName === "string" ? ca.envVarName : undefined,
      reason: typeof ca.reason === "string" ? ca.reason : undefined,
      botId: typeof ca.botId === "string" && ca.botId ? ca.botId : fallbackBotId,
      otpHandoff:
        ca.otpHandoff && typeof ca.otpHandoff === "object"
          ? (ca.otpHandoff as PendingOtpHandoff)
          : undefined,
    };
  } catch {
    return {
      requestId: `vsf_tc_${tc.id}`,
      formKind: "login",
      title: "Provide details securely",
      botId: fallbackBotId,
    };
  }
}

/**
 * Inline Chat Card displayed directly on a Bot message whenever `bot_vault_request_secure_form`
 * was invoked, so the user always sees explicit Confirm / Open Form / Decline controls right in chat.
 */
export function BotVaultSecureFormInlineCard({
  request,
  externalResolution,
}: {
  request: VaultSecureFormRequestDetail;
  externalResolution?: { status: "confirmed" | "declined"; summary: string } | null;
}) {
  const reqId = request.requestId || `vsf_${request.formKind}_${request.title || "form"}`;
  const [stored, setStored] = useState<{ status: "confirmed" | "declined"; summary: string } | null>(
    () => externalResolution ?? loadVaultSecureFormStatus(reqId),
  );

  useEffect(() => {
    if (externalResolution) setStored(externalResolution);
  }, [externalResolution]);

  useEffect(() => {
    const onResolved = (ev: Event) => {
      const detail = (ev as CustomEvent<VaultSecureFormResolution>).detail;
      if (detail && detail.requestId === reqId) {
        setStored({ status: detail.status, summary: detail.summary });
      }
    };
    window.addEventListener("androidcode:vault-secure-form-resolved", onResolved);
    return () =>
      window.removeEventListener("androidcode:vault-secure-form-resolved", onResolved);
  }, [reqId]);

  const KindIcon =
    request.formKind === "card"
      ? CreditCard
      : request.formKind === "contact"
        ? User
        : request.formKind === "env_secret"
          ? KeyRound
          : Lock;

  const title = request.title || "Secure Vault Form";

  if (stored?.status === "confirmed") {
    return (
      <div
        data-testid={`vault-inline-card-${reqId}`}
        data-status="confirmed"
        className="w-full max-w-[96%] rounded-[20px] border border-emerald-500/30 bg-card px-4 py-3 text-xs flex items-center justify-between gap-2.5 shadow-[0_2px_10px_-4px_rgba(0,0,0,0.05)]"
      >
        <div className="flex min-w-0 items-center gap-2.5">
          <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-emerald-500/14 text-emerald-600 dark:text-emerald-400">
            <CheckCircle2 className="size-4" />
          </span>
          <div className="min-w-0">
            <div className="truncate font-semibold text-foreground">{stored.summary || title}</div>
            <div className="text-[11px] text-foreground-subtle">
              Saved privately in Vault · Bot notified to continue
            </div>
          </div>
        </div>
        <span className="shrink-0 rounded-full bg-emerald-500/14 px-2.5 py-0.5 text-[10.5px] font-semibold text-emerald-600 dark:text-emerald-400">
          Confirmed
        </span>
      </div>
    );
  }

  if (stored?.status === "declined") {
    return (
      <div
        data-testid={`vault-inline-card-${reqId}`}
        data-status="declined"
        className="w-full max-w-[96%] rounded-[20px] border border-border/75 bg-card px-4 py-3 text-xs flex items-center justify-between gap-2.5"
      >
        <div className="flex min-w-0 items-center gap-2.5">
          <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-rose-500/12 text-rose-600 dark:text-rose-400">
            <XCircle className="size-4" />
          </span>
          <div className="min-w-0">
            <div className="truncate font-medium text-foreground">{title}</div>
            <div className="text-[11px] text-foreground-subtle">
              {stored.summary || "Declined · Bot notified"}
            </div>
          </div>
        </div>
        <span className="shrink-0 rounded-full bg-surface px-2.5 py-0.5 text-[10.5px] font-semibold text-foreground-subtle">
          Declined
        </span>
      </div>
    );
  }

  return (
    <div
      data-testid={`vault-inline-card-${reqId}`}
      data-status="pending"
      className="bot-card-in w-full max-w-[96%] rounded-[22px] border border-[#2563EB]/30 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(37,99,235,0.12)] space-y-2.5"
    >
      <div className="flex items-start gap-2.5">
        <span className="flex size-8.5 shrink-0 items-center justify-center rounded-xl bg-[#2563EB]/12 text-[#2563EB] dark:text-[#60A5FA]">
          <KindIcon className="size-4" />
        </span>
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-semibold text-foreground">{title}</div>
          <div className="mt-0.5 text-[11.5px] leading-snug text-foreground-subtle">
            {request.reason ||
              "Fill securely in Android Keystore Vault. Raw secrets are never shown to your Bot."}
          </div>
        </div>
      </div>

      <div className="flex items-center justify-end gap-2 pt-0.5">
        <button
          type="button"
          data-testid={`vault-inline-decline-${reqId}`}
          onClick={() => {
            dispatchVaultSecureFormResolution({
              requestId: reqId,
              botId: request.botId,
              groupId: request.groupId,
              formKind: request.formKind,
              title,
              status: "declined",
              summary: "Declined by user · Bot notified",
              botNotificationText: `I declined the Vault secure form request for "${title}". Do not ask for raw credentials in plain chat — let me know how else you would like to proceed.`,
            });
          }}
          className="rounded-full bg-surface px-3.5 py-1.5 text-[12.5px] font-medium text-foreground hover:bg-surface/80 active:scale-95"
        >
          Decline
        </button>
        <button
          type="button"
          data-testid={`vault-inline-open-${reqId}`}
          onClick={() => {
            window.dispatchEvent(
              new CustomEvent("androidcode:open-vault-secure-form", {
                detail: { ...request, requestId: reqId },
              }),
            );
          }}
          className="inline-flex items-center gap-1.5 rounded-full bg-[#2563EB] px-4 py-1.5 text-[12.5px] font-semibold text-white hover:bg-[#1D4ED8] active:scale-95"
        >
          <Lock className="size-3.5" />
          <span>Fill Secure Form</span>
        </button>
      </div>
    </div>
  );
}

const INPUT_CLS =
  "w-full rounded-xl border border-border/80 bg-card px-3.5 py-2.5 text-[14px] text-foreground placeholder:text-foreground-subtle/75 focus:border-[#2563EB] focus:outline-none focus:ring-2 focus:ring-[#2563EB]/20";

interface SavedReceipt {
  savedId: string;
  label: string;
  summaryLine: string;
  kindLabel: string;
  browserOpenTarget: { url: string; autofill: Record<string, unknown> } | null;
}

export function BotVaultSecureFormModal() {
  const [req, setReq] = useState<VaultSecureFormRequestDetail | null>(null);
  const [saveToVault, setSaveToVault] = useState(true);
  const [saving, setSaving] = useState(false);
  const [savedReceipt, setSavedReceipt] = useState<SavedReceipt | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Dynamic fields
  const [website, setWebsite] = useState("");
  const [username, setUsername] = useState("");
  const [secretVal, setSecretVal] = useState("");
  const [envName, setEnvName] = useState("");
  const [cardNumber, setCardNumber] = useState("");
  const [expiry, setExpiry] = useState("");
  const [cvv, setCvv] = useState("");
  const [fullName, setFullName] = useState("");
  const [address, setAddress] = useState("");
  const [city, setCity] = useState("");
  const [phone, setPhone] = useState("");
  const [email, setEmail] = useState("");
  const [otpCode, setOtpCode] = useState("");

  useEffect(() => {
    const onOpen = (ev: Event) => {
      const detail = (ev as CustomEvent<VaultSecureFormRequestDetail>).detail;
      if (!detail) return;
      setReq({
        ...detail,
        requestId:
          detail.requestId ||
          `vsf_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
      });
      setSaveToVault(detail.formKind !== "otp");
      setSavedReceipt(null);
      setErrorMsg(null);
      setWebsite(detail.website ?? "");
      setEnvName((detail.envVarName ?? "").toUpperCase());
      setUsername("");
      setSecretVal("");
      setCardNumber("");
      setExpiry("");
      setCvv("");
      setFullName("");
      setAddress("");
      setCity("");
      setPhone("");
      setEmail("");
      setOtpCode("");
    };
    window.addEventListener("androidcode:open-vault-secure-form", onOpen);
    return () => window.removeEventListener("androidcode:open-vault-secure-form", onOpen);
  }, []);

  if (!req) return null;

  const activeRequestId =
    req.requestId || `vsf_${req.formKind}_${req.title || "form"}`;
  const activeTitle = req.title || "Secure Form";

  const resetAndClose = () => {
    setSecretVal("");
    setCardNumber("");
    setCvv("");
    setOtpCode("");
    setSavedReceipt(null);
    setReq(null);
  };

  const isOtp = req.formKind === "otp";
  const otpMeta = req.otpHandoff;

  const handleDecline = (afterSave = false) => {
    if (isOtp) {
      setOtpCode("");
      if (req.botId) {
        void botsApi.cancelOtpHandoff(req.botId, activeRequestId).catch(() => {});
      }
    }
    const notificationText = afterSave
      ? `I saved "${savedReceipt?.label || activeTitle}" privately to Vault, but I declined continuing this step for "${activeTitle}". Pause here and wait for my next instruction.`
      : `I declined the Vault secure form request for "${activeTitle}". Do not ask for raw passwords, cards, or secrets in plain chat — ask me how I want to proceed or suggest an alternative.`;
    dispatchVaultSecureFormResolution({
      requestId: activeRequestId,
      botId: req.botId,
      groupId: req.groupId,
      formKind: req.formKind,
      title: activeTitle,
      status: "declined",
      vaultId: savedReceipt?.savedId,
      label: savedReceipt?.label,
      summary: afterSave
        ? "Saved privately · Continuation declined"
        : "Declined by user · Bot notified",
      botNotificationText: notificationText,
    });
    resetAndClose();
  };

  const handleConfirmContinueBot = (openBrowserToo = false) => {
    if (!savedReceipt) return;
    if (openBrowserToo && savedReceipt.browserOpenTarget && savedReceipt.savedId) {
      const win = window as unknown as {
        AndroidCodeBridge?: {
          openNativePreviewWithVault?: (u?: string, vj?: string) => void;
        };
      };
      win.AndroidCodeBridge?.openNativePreviewWithVault?.(
        savedReceipt.browserOpenTarget.url,
        JSON.stringify({
          ...savedReceipt.browserOpenTarget.autofill,
          vaultId: savedReceipt.savedId,
          keystoreRef: `vault.${savedReceipt.savedId}`,
        }),
      );
    }
    const toolHint =
      req.formKind === "login"
        ? "use `bot_vault_browser_autofill` to sign in"
        : req.formKind === "card"
          ? "use `bot_vault_browser_autofill` with owner checkout approval"
          : req.formKind === "env_secret"
            ? `use \`$${savedReceipt.label}\` automatically in \`bot_run_terminal\` or \`bot_call_api_with_vault_secret\``
            : "use `bot_vault_get_contact` or `bot_vault_browser_autofill`";

    dispatchVaultSecureFormResolution({
      requestId: activeRequestId,
      botId: req.botId,
      groupId: req.groupId,
      formKind: req.formKind,
      title: activeTitle,
      status: "confirmed",
      vaultId: savedReceipt.savedId,
      label: savedReceipt.label,
      summary: savedReceipt.summaryLine,
      botNotificationText: `I saved and confirmed my ${savedReceipt.kindLabel} "${savedReceipt.label}" securely in AndroidCode Vault. Secret values remain private — please proceed with the next step (${toolHint}).`,
    });
    resetAndClose();
  };

  const handleSubmit = async () => {
    setErrorMsg(null);
    setSaving(true);
    try {
      let payload: Record<string, unknown> | null = null;
      let browserOpenTarget: { url: string; autofill: Record<string, unknown> } | null = null;
      let label = "";
      let summaryLine = "";
      let kindLabel = "entry";

      if (req.formKind === "otp") {
        const rawCode = otpCode.trim().replace(/[\s-]/g, "");
        // Wipe React state immediately before any async call
        setOtpCode("");
        if (!rawCode) {
          setErrorMsg("Enter the verification code.");
          setSaving(false);
          return;
        }
        const expectedOrigin = (otpMeta?.targetOrigin || "").trim();
        const expectedDocId = (otpMeta?.documentId || "").trim();
        const fieldLocator = (otpMeta?.fieldLocator || "input[autocomplete='one-time-code']").trim();
        const win = window as unknown as {
          AndroidCodeBridge?: {
            getCurrentPreviewDocument?: () => string;
            submitOtpHandoff?: (o: string, d: string, l: string, c: string) => string;
          };
        };
        let curOrigin = expectedOrigin;
        let curDocId = expectedDocId;
        const docRaw = win.AndroidCodeBridge?.getCurrentPreviewDocument?.();
        if (docRaw) {
          try {
            const parsedDoc = JSON.parse(docRaw) as { origin?: string; documentId?: string };
            if (parsedDoc.origin) curOrigin = parsedDoc.origin.trim();
            if (parsedDoc.documentId) curDocId = parsedDoc.documentId.trim();
          } catch {
            // ignore malformed bridge response
          }
        }
        const originMismatch =
          Boolean(expectedOrigin) &&
          Boolean(curOrigin) &&
          curOrigin.toLowerCase() !== expectedOrigin.toLowerCase();
        const docMismatch =
          Boolean(expectedDocId) && Boolean(curDocId) && curDocId !== expectedDocId;
        if (originMismatch || docMismatch) {
          if (req.botId) {
            void botsApi.cancelOtpHandoff(req.botId, activeRequestId).catch(() => {});
          }
          setErrorMsg("Page origin or document changed — code discarded for safety.");
          setSaving(false);
          return;
        }
        if (win.AndroidCodeBridge?.submitOtpHandoff) {
          const bridgeRaw = win.AndroidCodeBridge.submitOtpHandoff(
            expectedOrigin,
            expectedDocId,
            fieldLocator,
            rawCode,
          );
          try {
            const bridgeRes = JSON.parse(bridgeRaw || "{}") as { discarded?: boolean; error?: string };
            if (bridgeRes.discarded) {
              if (req.botId) {
                void botsApi.cancelOtpHandoff(req.botId, activeRequestId).catch(() => {});
              }
              setErrorMsg("Page origin or document changed — code discarded for safety.");
              setSaving(false);
              return;
            }
          } catch {
            // ignore parse error
          }
        }
        if (req.botId) {
          try {
            await botsApi.submitOtpHandoff({
              botId: req.botId,
              requestId: activeRequestId,
              currentOrigin: curOrigin || expectedOrigin,
              currentDocumentId: curDocId || expectedDocId,
              filled: true,
            });
          } catch {
            // daemon notified best-effort; never re-expose code
          }
        }
        dispatchVaultSecureFormResolution({
          requestId: activeRequestId,
          botId: req.botId,
          groupId: req.groupId,
          formKind: "otp",
          title: activeTitle,
          status: "confirmed",
          summary: "One-time code filled directly · Zeroized",
          botNotificationText: '{"status":"filled"}',
        });
        resetAndClose();
        return;
      }

      if (req.formKind === "login") {
        const host = extractDomainHost(website);
        if (!host || !secretVal) {
          setErrorMsg("Enter a valid website and password.");
          setSaving(false);
          return;
        }
        const fullUrl = normalizeWebsiteUrl(website);
        const meta: VaultLoginMeta = {
          v: 1,
          websites: [fullUrl],
          username: username.trim(),
          notes: req.reason || "",
        };
        label = host;
        kindLabel = "login";
        summaryLine = username.trim() ? `Login · ${host} · ${username.trim()}` : `Login · ${host}`;
        payload = {
          label: host,
          kind: "login",
          allowedOrigin: `https://${host}`,
          hint: JSON.stringify(meta),
          secretValue: secretVal,
        };
        browserOpenTarget = {
          url: fullUrl,
          autofill: {
            kind: "login",
            label: host,
            allowedDomains: [host],
            username: username.trim(),
            requiresConfirmation: false,
          },
        };
      } else if (req.formKind === "env_secret") {
        const cleaned = envName.trim().toUpperCase().replace(/[^A-Z0-9_]/g, "_");
        if (!isValidEnvVarName(cleaned) || !secretVal) {
          setErrorMsg("Enter a valid UPPER_SNAKE_CASE variable name and secret value.");
          setSaving(false);
          return;
        }
        const meta: VaultEnvSecretMeta = {
          v: 1,
          envVarName: cleaned,
          displayLabel: cleaned,
          notes: req.reason || "",
        };
        label = cleaned;
        kindLabel = "env secret";
        summaryLine = `Env secret · $${cleaned}`;
        payload = {
          label: cleaned,
          kind: "env_secret",
          allowedOrigin: "",
          hint: JSON.stringify(meta),
          secretValue: secretVal,
        };
      } else if (req.formKind === "card") {
        const digits = cardNumber.replace(/\D/g, "");
        if (!luhnCheck(digits) || expiry.replace(/\D/g, "").length !== 4 || cvv.length < 3) {
          setErrorMsg("Please enter a valid card number, expiry (MM / YY), and security code.");
          setSaving(false);
          return;
        }
        const brand = detectCardBrand(digits);
        const last4 = digits.slice(-4);
        const meta: VaultCardMeta = {
          v: 1,
          brand,
          last4,
          expiry: expiry.trim(),
          cardholderName: fullName.trim(),
          nickname: "",
          billingAddressId: "",
          notes: req.reason || "",
        };
        label = `${formatCardBrandLabel(brand)} •••• ${last4}`;
        kindLabel = "payment card";
        summaryLine = `${label} · Exp ${expiry.trim()}`;
        payload = {
          label,
          kind: "card",
          allowedOrigin: "",
          hint: JSON.stringify(meta),
          secretValue: JSON.stringify({ number: digits, cvv, expiry: expiry.trim() }),
        };
      } else {
        if (!fullName.trim()) {
          setErrorMsg("Full name is required.");
          setSaving(false);
          return;
        }
        const meta: VaultContactMeta = {
          v: 1,
          fullName: fullName.trim(),
          address: address.trim(),
          address2: "",
          city: city.trim(),
          state: "",
          country: "",
          postalCode: "",
          phones: phone.trim() ? [phone.trim()] : [],
          emails: email.trim() ? [email.trim()] : [],
          notes: req.reason || "",
        };
        label = fullName.trim();
        kindLabel = "contact info";
        summaryLine = city.trim() ? `Contact · ${label} · ${city.trim()}` : `Contact · ${label}`;
        payload = {
          label: fullName.trim(),
          kind: "contact",
          allowedOrigin: "",
          hint: JSON.stringify(meta),
        };
      }

      let savedId = "";
      if (payload && saveToVault) {
        const res = await botsApi.saveVaultItem(payload);
        savedId = res.savedId ?? "";
        window.dispatchEvent(new Event("androidcode:vault-updated"));
      }

      // Immediately clear raw sensitive strings from component memory
      setSecretVal("");
      setCardNumber("");
      setCvv("");

      setSavedReceipt({
        savedId,
        label,
        summaryLine,
        kindLabel,
        browserOpenTarget,
      });
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "The secret was not saved. Try again.");
    } finally {
      setSaving(false);
    }
  };

  const targetHost = extractDomainHost(website);

  return (
    <AnimatePresence>
      <motion.div
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        data-testid="vault-secure-form-modal"
        className="fixed inset-0 z-[165] flex items-end justify-center bg-black/50 p-0 backdrop-blur-[2px] sm:items-center sm:p-4"
        onClick={(e) => {
          if (e.target === e.currentTarget) resetAndClose();
        }}
      >
        <motion.div
          initial={{ opacity: 0, y: 24, scale: 0.98 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: 20, scale: 0.98 }}
          transition={botSprings.sheet}
          className="flex max-h-[88dvh] w-full max-w-md flex-col overflow-hidden rounded-t-[26px] border border-border/80 bg-background text-foreground shadow-[0_24px_70px_rgba(0,0,0,0.34)] sm:rounded-[24px]"
        >
          <div className="flex items-center justify-between gap-2.5 border-b border-border/55 px-5 py-3.5">
            <div className="flex min-w-0 items-center gap-2.5">
              <div className="flex size-8 shrink-0 items-center justify-center rounded-xl bg-[#2563EB]/12 text-[#2563EB] dark:text-[#60A5FA]">
                <Lock className="size-4" />
              </div>
              <div className="min-w-0">
                <div className="truncate text-[15.5px] font-semibold text-foreground">
                  {activeTitle}
                </div>
                <div className="truncate text-[11.5px] text-foreground-subtle">
                  {targetHost
                    ? `Never shown to your Bot · Filled directly to ${targetHost}`
                    : "Never shown to your Bot · Encrypted in Android Keystore"}
                </div>
              </div>
            </div>
            <button
              type="button"
              data-testid="vault-secure-form-close"
              onClick={resetAndClose}
              aria-label="Close Secure Form"
              className="flex size-8 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
            >
              <X className="size-4" />
            </button>
          </div>

          <div className="flex-1 space-y-3.5 overflow-y-auto px-5 py-4">
            {savedReceipt ? (
              <div className="space-y-3.5 py-2 text-center" data-testid="vault-secure-form-confirm-step">
                <div className="mx-auto flex size-12 items-center justify-center rounded-full bg-emerald-500/14 text-emerald-600 dark:text-emerald-400">
                  <CheckCircle2 className="size-6" />
                </div>
                <div className="space-y-1">
                  <div className="text-[16px] font-semibold text-foreground">
                    Saved securely &amp; kept private
                  </div>
                  <p className="text-[12.5px] leading-relaxed text-foreground-subtle">
                    Encrypted in Android Keystore. Secret values were never shown to your Bot.
                    Confirm below so your Bot knows to continue with the next step.
                  </p>
                </div>

                {/* Safe non-secret receipt pill */}
                <div className="mx-auto inline-flex max-w-full items-center gap-2 rounded-2xl border border-border/75 bg-card px-3.5 py-2 text-[12.5px] font-medium text-foreground">
                  <ShieldCheck className="size-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
                  <span className="truncate">{savedReceipt.summaryLine}</span>
                </div>

                {savedReceipt.browserOpenTarget && savedReceipt.savedId ? (
                  <div className="pt-1">
                    <button
                      type="button"
                      data-testid="vault-secure-form-open-browser"
                      onClick={() => handleConfirmContinueBot(true)}
                      className="inline-flex items-center gap-1.5 rounded-full border border-[#2563EB]/30 bg-[#2563EB]/10 px-3.5 py-1.5 text-[12.5px] font-semibold text-[#2563EB] hover:bg-[#2563EB]/16 dark:text-[#60A5FA]"
                    >
                      <Globe className="size-3.5" />
                      <span>Confirm &amp; Open in Browser</span>
                    </button>
                  </div>
                ) : null}
              </div>
            ) : (
              <>
                {req.reason ? (
                  <p className="text-[13px] leading-relaxed text-foreground-subtle">{req.reason}</p>
                ) : null}

                {req.formKind === "otp" ? (
                  <div className="space-y-3">
                    <div className="rounded-xl border border-border/75 bg-surface/75 px-3.5 py-2.5 text-[12px]">
                      <div className="text-[11px] uppercase tracking-wide text-foreground-subtle">
                        Destination origin
                      </div>
                      <div className="mt-0.5 break-all font-mono text-[12.5px] font-semibold text-foreground">
                        {otpMeta?.targetOrigin || website || "Unknown origin"}
                      </div>
                      {otpMeta?.etldPlusOne ? (
                        <div className="mt-1 inline-flex items-center gap-1 rounded-full bg-[#2563EB]/12 px-2 py-0.5 text-[11px] font-semibold text-[#2563EB] dark:text-[#60A5FA]">
                          <Globe className="size-3" />
                          <span>{otpMeta.etldPlusOne}</span>
                        </div>
                      ) : null}
                    </div>
                    {otpMeta?.isPunycode ? (
                      <div className="flex items-start gap-2 rounded-xl border border-amber-500/40 bg-amber-500/12 px-3 py-2 text-[12px] text-amber-800 dark:text-amber-300">
                        <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                        <span>
                          IDN / Punycode domain warning — inspect the exact origin above to confirm
                          this is not a look-alike site.
                        </span>
                      </div>
                    ) : null}
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        One-time verification code
                      </label>
                      <input
                        type="text"
                        inputMode="numeric"
                        autoComplete="one-time-code"
                        maxLength={12}
                        value={otpCode}
                        onChange={(e) => setOtpCode(e.target.value)}
                        placeholder="123456"
                        data-testid="otp-handoff-input"
                        className={`${INPUT_CLS} font-mono text-[18px] tracking-[0.2em]`}
                      />
                    </div>
                    <p className="text-[11.5px] text-foreground-subtle">
                      Fill-once only. Never saved to Vault, chat history, or shown to your Bot, and
                      cleared immediately if the page changes.
                    </p>
                  </div>
                ) : req.formKind === "login" ? (
                  <>
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        Website
                      </label>
                      <input
                        type="text"
                        value={website}
                        onChange={(e) => setWebsite(e.target.value)}
                        placeholder="example.com"
                        data-testid="vault-secure-form-website"
                        className={INPUT_CLS}
                      />
                    </div>
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        Username or email
                      </label>
                      <input
                        type="text"
                        value={username}
                        onChange={(e) => setUsername(e.target.value)}
                        placeholder="name@example.com"
                        data-testid="vault-secure-form-username"
                        className={INPUT_CLS}
                      />
                    </div>
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        Password
                      </label>
                      <input
                        type="password"
                        value={secretVal}
                        onChange={(e) => setSecretVal(e.target.value)}
                        placeholder="••••••••••••"
                        data-testid="vault-secure-form-password"
                        className={INPUT_CLS}
                      />
                    </div>
                  </>
                ) : req.formKind === "env_secret" ? (
                  <>
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        Environment variable name
                      </label>
                      <input
                        type="text"
                        value={envName}
                        onChange={(e) => setEnvName(e.target.value.toUpperCase())}
                        placeholder="OPENAI_API_KEY"
                        data-testid="vault-secure-form-env-name"
                        className={`${INPUT_CLS} font-mono`}
                      />
                    </div>
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        Secret value
                      </label>
                      <input
                        type="password"
                        value={secretVal}
                        onChange={(e) => setSecretVal(e.target.value)}
                        placeholder="Paste secret securely"
                        data-testid="vault-secure-form-secret-val"
                        className={`${INPUT_CLS} font-mono`}
                      />
                    </div>
                  </>
                ) : req.formKind === "card" ? (
                  <>
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        Card number
                      </label>
                      <input
                        type="text"
                        inputMode="numeric"
                        value={cardNumber}
                        onChange={(e) => setCardNumber(formatCardNumber(e.target.value))}
                        placeholder="4242 4242 4242 4242"
                        className={`${INPUT_CLS} font-mono`}
                      />
                    </div>
                    <div className="grid grid-cols-2 gap-3">
                      <div className="space-y-1">
                        <label className="text-[12.5px] font-medium text-foreground-subtle">
                          Expiry
                        </label>
                        <input
                          type="text"
                          inputMode="numeric"
                          value={expiry}
                          onChange={(e) => setExpiry(formatCardExpiry(e.target.value))}
                          placeholder="MM / YY"
                          className={INPUT_CLS}
                        />
                      </div>
                      <div className="space-y-1">
                        <label className="text-[12.5px] font-medium text-foreground-subtle">
                          Security code
                        </label>
                        <input
                          type="password"
                          inputMode="numeric"
                          maxLength={4}
                          value={cvv}
                          onChange={(e) => setCvv(e.target.value.replace(/\D/g, "").slice(0, 4))}
                          placeholder="•••"
                          className={INPUT_CLS}
                        />
                      </div>
                    </div>
                    <div className="space-y-1">
                      <label className="text-[12.5px] font-medium text-foreground-subtle">
                        Name on card
                      </label>
                      <input
                        type="text"
                        value={fullName}
                        onChange={(e) => setFullName(e.target.value)}
                        className={INPUT_CLS}
                      />
                    </div>
                  </>
                ) : (
                  <>
                    <input
                      type="text"
                      value={fullName}
                      onChange={(e) => setFullName(e.target.value)}
                      placeholder="Full name"
                      className={INPUT_CLS}
                    />
                    <input
                      type="text"
                      value={address}
                      onChange={(e) => setAddress(e.target.value)}
                      placeholder="Street address"
                      className={INPUT_CLS}
                    />
                    <div className="grid grid-cols-2 gap-2.5">
                      <input
                        type="text"
                        value={city}
                        onChange={(e) => setCity(e.target.value)}
                        placeholder="City"
                        className={INPUT_CLS}
                      />
                      <input
                        type="tel"
                        value={phone}
                        onChange={(e) => setPhone(e.target.value)}
                        placeholder="Phone"
                        className={INPUT_CLS}
                      />
                    </div>
                    <input
                      type="email"
                      value={email}
                      onChange={(e) => setEmail(e.target.value)}
                      placeholder="Email address"
                      className={INPUT_CLS}
                    />
                  </>
                )}

                {!isOtp ? (
                  <label className="flex cursor-pointer items-center gap-2.5 rounded-xl bg-surface/65 px-3.5 py-2.5 text-[13px] text-foreground">
                    <input
                      type="checkbox"
                      checked={saveToVault}
                      onChange={(e) => setSaveToVault(e.target.checked)}
                      className="size-4 accent-[#2563EB]"
                    />
                    <span>Securely save to AndroidCode Vault</span>
                  </label>
                ) : null}

                {errorMsg ? (
                  <p className="text-[12.5px] font-medium text-rose-600 dark:text-rose-400">
                    {errorMsg}
                  </p>
                ) : null}
              </>
            )}
          </div>

          <div className="flex items-center justify-between gap-2 border-t border-border/55 px-5 py-3.5">
            {savedReceipt ? (
              <>
                <button
                  type="button"
                  data-testid="vault-secure-form-decline-after-save"
                  onClick={() => handleDecline(true)}
                  className="rounded-full border border-border/80 bg-surface px-4 py-2 text-[13px] font-medium text-foreground hover:bg-surface/80 active:scale-95"
                >
                  Decline
                </button>
                <button
                  type="button"
                  data-testid="vault-secure-form-confirm-bot"
                  onClick={() => handleConfirmContinueBot(false)}
                  className="inline-flex items-center gap-1.5 rounded-full bg-[#2563EB] px-4.5 py-2 text-[13px] font-semibold text-white hover:bg-[#1D4ED8] active:scale-95"
                >
                  <CheckCircle2 className="size-3.5" />
                  <span>Confirm &amp; Continue Bot</span>
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  data-testid="vault-secure-form-decline"
                  onClick={() => handleDecline(false)}
                  className="rounded-full border border-border/80 bg-surface px-4 py-2 text-[13px] font-medium text-foreground hover:bg-surface/80 active:scale-95"
                >
                  Decline
                </button>
                <button
                  type="button"
                  disabled={saving}
                  data-testid={isOtp ? "otp-handoff-submit" : "vault-secure-form-submit"}
                  onClick={() => void handleSubmit()}
                  className="inline-flex items-center gap-1.5 rounded-full bg-[#2563EB] px-4.5 py-2 text-[13px] font-semibold text-white hover:bg-[#1D4ED8] disabled:opacity-45 active:scale-95"
                >
                  <ShieldCheck className="size-3.5" />
                  <span>
                    {saving
                      ? isOtp
                        ? "Filling…"
                        : "Saving…"
                      : isOtp
                        ? "Fill one-time code"
                        : "Save securely"}
                  </span>
                </button>
              </>
            )}
          </div>
        </motion.div>
      </motion.div>
    </AnimatePresence>
  );
}
