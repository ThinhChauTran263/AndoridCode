/**
 * AndroidCode Vault — Full Hardware-Encrypted Credential, Payment, Contact & Env Secret Manager
 *
 * Implements the full Grok Bot Vault experience (docs.grok.com/grok-bot/vault) backed by
 * real Android Keystore AES-256-GCM encryption + Rust daemon shell env injection + domain-locked
 * In-App Browser mediated auto-fill.
 *
 * Security guarantees:
 * - Write-only passwords, card numbers, CVVs, and env secrets (never returned by daemon or shown after save).
 * - Domain-locked In-App Browser auto-fill (decrypted ONLY inside native Kotlin memory, auto-zeroed).
 * - On-device CSV import (never uploaded; 5 MB limit; duplicates & invalid rows safely skipped).
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertCircle,
  ArrowUpRight,
  Camera,
  Check,
  ChevronDown,
  ChevronRight,
  CreditCard,
  Eye,
  EyeOff,
  FileSpreadsheet,
  Globe,
  Info,
  KeyRound,
  Lock,
  MapPin,
  Plus,
  Search,
  ShieldCheck,
  Terminal,
  Upload,
  User,
  X,
} from "lucide-react";
import { ConnectorBrandIcon } from "../settings/ConnectorBrandIcons.js";
import { BotInlineDropdown } from "./BotSettingsPrimitives.js";
import {
  BotVaultSecurityModal,
  countActiveZeroTrustGuards,
  DEFAULT_VAULT_SECURITY_POLICY,
  verifyVaultBiometric,
} from "./BotVaultSecurityModal.js";
import {
  botsApi,
  type BotVaultItem,
  type ConnectorCatalogMini,
  type VaultSecurityPolicy,
} from "./botsRpc.js";
import {
  VAULT_COUNTRIES,
  decodeVaultItemMeta,
  detectCardBrand,
  extractDomainHost,
  formatCardBrandLabel,
  formatCardExpiry,
  formatCardNumber,
  isValidEnvVarName,
  launchVaultLoginInBrowser,
  luhnCheck,
  normalizeVaultKind,
  normalizeWebsiteUrl,
  parsePasswordManagerCsv,
  registrableDomain,
  resolveDomainBrandIconKey,
  saveVaultPurchaseConfirmPref,
  searchAddressSuggestions,
  useVaultPurchaseConfirmPref,
  type AddressSuggestion,
  type ParsedCsvVaultRow,
  type VaultCardMeta,
  type VaultCategoryFilter,
  type VaultContactMeta,
  type VaultEnvSecretMeta,
  type VaultLoginMeta,
  type VaultPurchaseConfirmMode,
} from "./vaultHelpers.js";
import { botSprings } from "./motionTokens.js";

const PRIMARY_BLUE_BTN =
  "inline-flex items-center justify-center gap-1.5 rounded-full bg-[#2563EB] px-4 py-2 text-[13.5px] font-semibold text-white shadow-[0_2px_10px_rgba(37,99,235,0.28)] transition-all hover:bg-[#1D4ED8] active:scale-[0.97] disabled:pointer-events-none disabled:opacity-40";

const SECONDARY_PILL_BTN =
  "inline-flex items-center justify-center gap-1.5 rounded-full border border-border/75 bg-card px-4 py-2 text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface active:scale-[0.97]";

const INPUT_CLASS =
  "w-full rounded-xl border border-border/80 bg-card px-3.5 py-2.5 text-[14px] text-foreground placeholder:text-foreground-subtle/75 focus:border-[#2563EB] focus:outline-none focus:ring-2 focus:ring-[#2563EB]/20";

/** Crisp icon tile matching each Vault entry type or website brand. */
function VaultItemLeadingIcon({
  item,
  size = "sm",
}: {
  item: BotVaultItem;
  size?: "xs" | "sm";
}) {
  const decoded = decodeVaultItemMeta(item);
  const boxCls = size === "xs" ? "size-7 rounded-lg" : "size-9 rounded-xl";

  if (decoded.kind === "login") {
    const primary = decoded.data.websites[0] || item.allowedOrigin || item.label;
    const host = extractDomainHost(primary);
    const brandKey = resolveDomainBrandIconKey(host);
    if (brandKey) {
      return <ConnectorBrandIcon iconKey={brandKey} size={size} />;
    }
    if (host.includes("oracle.com")) {
      return (
        <div
          className={`flex shrink-0 items-center justify-center border border-border/65 bg-white dark:bg-[#1C1C20] ${boxCls}`}
        >
          <span className="h-3.5 w-5 rounded-full border-[2.5px] border-[#E11D2E]" />
        </div>
      );
    }
    return (
      <div
        className={`flex shrink-0 items-center justify-center border border-border/65 bg-surface/80 text-foreground-subtle ${boxCls}`}
      >
        <KeyRound className="size-4" />
      </div>
    );
  }

  if (decoded.kind === "env_secret") {
    return (
      <div
        className={`flex shrink-0 items-center justify-center border border-border/65 bg-surface/80 text-foreground-subtle ${boxCls}`}
      >
        <Terminal className="size-4" />
      </div>
    );
  }

  if (decoded.kind === "contact") {
    return (
      <div
        className={`flex shrink-0 items-center justify-center border border-border/65 bg-surface/80 text-foreground-subtle ${boxCls}`}
      >
        <User className="size-4" />
      </div>
    );
  }

  // Payment card network badge
  const badgeColor: Record<VaultCardMeta["brand"], string> = {
    visa: "bg-[#1A1F71] text-white",
    mastercard: "bg-[#EB001B] text-white",
    amex: "bg-[#016FD0] text-white",
    discover: "bg-[#F97316] text-white",
    jcb: "bg-[#0F766E] text-white",
    card: "bg-surface text-foreground-subtle border border-border/65",
  };
  const badgeText: Record<VaultCardMeta["brand"], string> = {
    visa: "VISA",
    mastercard: "MC",
    amex: "AMEX",
    discover: "DISC",
    jcb: "JCB",
    card: "",
  };
  const b = decoded.data.brand;
  return (
    <div
      className={`flex shrink-0 items-center justify-center text-[9.5px] font-bold tracking-tight ${badgeColor[b]} ${boxCls}`}
    >
      {badgeText[b] ? badgeText[b] : <CreditCard className="size-4" />}
    </div>
  );
}

/** Modal shell for all Vault create / detail / edit / import sheets. */
function VaultModalFrame({
  title,
  leading,
  testId,
  onClose,
  footer,
  children,
}: {
  title: string;
  leading?: React.ReactNode;
  testId: string;
  onClose: () => void;
  footer: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1, transition: { duration: 0.2, ease: [0.22, 1, 0.36, 1] } }}
      exit={{ opacity: 0, transition: { duration: 0.17, ease: [0.4, 0, 1, 1] } }}
      style={{ willChange: "opacity" }}
      data-testid={testId}
      className="fixed inset-0 z-[155] flex items-end justify-center bg-black/48 p-0 sm:items-center sm:p-4"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <motion.div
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
        className="flex max-h-[88dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-[26px] border border-border/75 bg-background text-foreground shadow-[0_18px_48px_rgba(0,0,0,0.28)] sm:rounded-[24px]"
      >
        <div className="flex shrink-0 justify-center pt-2.5 pb-0.5 sm:hidden">
          <span className="h-1 w-9 rounded-full bg-border/80" />
        </div>
        {/* Header */}
        <div className="flex shrink-0 items-center justify-between gap-3 px-5 pt-4 pb-3">
          <div className="flex min-w-0 items-center gap-2.5">
            {leading}
            <h3 className="truncate text-[17.5px] font-semibold tracking-tight text-foreground">
              {title}
            </h3>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close modal"
            data-testid={`${testId}-close`}
            className="flex size-8 shrink-0 items-center justify-center rounded-full text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground"
          >
            <X className="size-4.5" />
          </button>
        </div>

        {/* Scrollable body */}
        <div className="flex-1 overflow-y-auto px-5 pb-4">{children}</div>

        {/* Sticky footer */}
        <div className="flex shrink-0 items-center justify-between gap-2 border-t border-border/55 bg-background/95 px-5 py-3.5">
          {footer}
        </div>
      </motion.div>
    </motion.div>
  );
}

type ActiveModalState =
  | null
  | { type: "new_login" }
  | { type: "edit_login"; item: BotVaultItem }
  | { type: "detail_login"; item: BotVaultItem }
  | { type: "new_card" }
  | { type: "detail_card"; item: BotVaultItem }
  | { type: "new_contact" }
  | { type: "edit_contact"; item: BotVaultItem }
  | { type: "new_env_secret" }
  | { type: "edit_env_secret"; item: BotVaultItem }
  | { type: "import_csv" };

export interface BotVaultViewProps {
  onOpenConnectors?: () => void;
  onItemCountChange?: (count: number) => void;
  onCloseParentSheet?: () => void;
}

export function BotVaultView({
  onOpenConnectors,
  onItemCountChange,
  onCloseParentSheet,
}: BotVaultViewProps) {
  const [items, setItems] = useState<BotVaultItem[]>([]);
  const [connectors, setConnectors] = useState<ConnectorCatalogMini[]>([]);
  const [loading, setLoading] = useState(true);
  const [category, setCategory] = useState<VaultCategoryFilter>("all");
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [addMenuOpen, setAddMenuOpen] = useState(false);
  const [modal, setModal] = useState<ActiveModalState>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [securityOpen, setSecurityOpen] = useState(false);
  const [securityPolicy, setSecurityPolicy] = useState<VaultSecurityPolicy>(
    DEFAULT_VAULT_SECURITY_POLICY,
  );
  const [auditBlockedCount, setAuditBlockedCount] = useState(0);

  const confirmPurchases = useVaultPurchaseConfirmPref();
  const addMenuRef = useRef<HTMLDivElement | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => {
      setToast((prev) => (prev === msg ? null : prev));
    }, 2800);
  }, []);

  const refreshVault = useCallback(async () => {
    try {
      const [vaultRes, connRes, auditRes] = await Promise.all([
        botsApi.listVaultItems(),
        botsApi.listConnectorsCatalog().catch(() => [] as ConnectorCatalogMini[]),
        botsApi.listVaultAuditLogs(20).catch(() => null),
      ]);
      const next = vaultRes.items ?? [];
      setItems(next);
      onItemCountChange?.(next.length);
      setConnectors(Array.isArray(connRes) ? connRes : []);
      if (auditRes?.policy) setSecurityPolicy(auditRes.policy);
      if (typeof auditRes?.blockedCount === "number") {
        setAuditBlockedCount(auditRes.blockedCount);
      }
    } catch {
      // Keep previous list on transient IPC error
    } finally {
      setLoading(false);
    }
  }, [onItemCountChange]);

  useEffect(() => {
    void refreshVault();
    const onVaultUpdated = () => void refreshVault();
    window.addEventListener("androidcode:vault-updated", onVaultUpdated);
    return () => window.removeEventListener("androidcode:vault-updated", onVaultUpdated);
  }, [refreshVault]);

  useEffect(() => {
    if (!addMenuOpen) return;
    const onDocDown = (e: MouseEvent | TouchEvent) => {
      if (addMenuRef.current && !addMenuRef.current.contains(e.target as Node)) {
        setAddMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onDocDown);
    document.addEventListener("touchstart", onDocDown);
    return () => {
      document.removeEventListener("mousedown", onDocDown);
      document.removeEventListener("touchstart", onDocDown);
    };
  }, [addMenuOpen]);

  useEffect(() => {
    if (searchOpen) {
      window.setTimeout(() => searchInputRef.current?.focus(), 60);
    }
  }, [searchOpen]);

  const counts = useMemo(() => {
    let logins = 0;
    let cards = 0;
    let contacts = 0;
    let envSecrets = 0;
    for (const item of items) {
      const k = normalizeVaultKind(item.kind);
      if (k === "login") logins += 1;
      else if (k === "card") cards += 1;
      else if (k === "contact") contacts += 1;
      else envSecrets += 1;
    }
    return {
      all: items.length,
      login: logins,
      card: cards,
      contact: contacts,
      env_secret: envSecrets,
    };
  }, [items]);

  const contactsList = useMemo(
    () => items.filter((it) => normalizeVaultKind(it.kind) === "contact"),
    [items],
  );

  const filteredItems = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return items.filter((item) => {
      const k = normalizeVaultKind(item.kind);
      if (!q && category !== "all" && k !== category) return false;
      if (!q) return true;
      const decoded = decodeVaultItemMeta(item);
      const haystack = [
        item.label,
        item.allowedOrigin,
        decoded.data.notes,
        decoded.kind === "login" ? `${decoded.data.username} ${decoded.data.websites.join(" ")}` : "",
        decoded.kind === "card" ? `${decoded.data.brand} ${decoded.data.last4} ${decoded.data.nickname}` : "",
        decoded.kind === "contact"
          ? `${decoded.data.fullName} ${decoded.data.address} ${decoded.data.city} ${decoded.data.emails.join(" ")} ${decoded.data.phones.join(" ")}`
          : "",
        decoded.kind === "env_secret" ? `${decoded.data.envVarName} ${decoded.data.displayLabel}` : "",
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
  }, [items, category, searchOpen, searchQuery]);

  const paymentConnectors = useMemo(() => {
    const targets = [
      {
        id: "mcp.stripe",
        iconKey: "stripe",
        title: "Stripe / Link",
        subtitle: "Pay and manage invoices with your Stripe account",
      },
      {
        id: "mcp.paypal",
        iconKey: "paypal",
        title: "PayPal",
        subtitle: "Pay and check orders with your PayPal account",
      },
      {
        id: "google.gmail",
        iconKey: "gmail",
        title: "Gmail OTP & Receipts",
        subtitle: "Let Bots read verification codes and order confirmations",
      },
      {
        id: "social.facebook",
        iconKey: "facebook",
        title: "Facebook",
        subtitle: "Manage Pages & posts alongside your saved Facebook login",
      },
    ];
    return targets.map((t) => {
      const found = connectors.find(
        (c) => c.id === t.id || c.id.toLowerCase().includes(t.iconKey),
      );
      return {
        ...t,
        connected: Boolean(found?.connected),
      };
    });
  }, [connectors]);

  const handleSaveItem = async (payload: Record<string, unknown>, successMsg: string) => {
    setSaving(true);
    try {
      const res = await botsApi.saveVaultItem(payload);
      const next = res.items ?? [];
      setItems(next);
      onItemCountChange?.(next.length);
      setModal(null);
      showToast(successMsg);
      window.dispatchEvent(new Event("androidcode:vault-updated"));
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to save Vault entry");
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteItem = async (id: string) => {
    setSaving(true);
    try {
      const res = await botsApi.deleteVaultItem(id);
      const next = res.items ?? [];
      setItems(next);
      onItemCountChange?.(next.length);
      setModal(null);
      showToast("Removed from Vault");
      window.dispatchEvent(new Event("androidcode:vault-updated"));
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Unable to remove Vault entry");
    } finally {
      setSaving(false);
    }
  };

  const openItemModal = (item: BotVaultItem) => {
    const k = normalizeVaultKind(item.kind);
    if (k === "login") setModal({ type: "detail_login", item });
    else if (k === "card") {
      if (securityPolicy.biometricRequiredSensitive) {
        void verifyVaultBiometric(
          `Unlock ${item.label}`,
          "Verify with biometrics or device PIN to view payment card details",
        ).then((auth) => {
          if (auth.authenticated) {
            setModal({ type: "detail_card", item });
          } else {
            showToast(auth.reason || "Verification cancelled");
          }
        });
      } else {
        setModal({ type: "detail_card", item });
      }
    } else if (k === "contact") setModal({ type: "edit_contact", item });
    else setModal({ type: "edit_env_secret", item });
  };

  const tabs: Array<{ id: VaultCategoryFilter; label: string; count: number }> = [
    { id: "all", label: "All", count: counts.all },
    { id: "login", label: "Logins", count: counts.login },
    { id: "card", label: "Payments", count: counts.card },
    { id: "contact", label: "Contact info", count: counts.contact },
    { id: "env_secret", label: "Env secrets", count: counts.env_secret },
  ];

  const getRowDisplay = (item: BotVaultItem): { title: string; subtitle: string } => {
    const decoded = decodeVaultItemMeta(item);
    if (decoded.kind === "login") {
      const host = extractDomainHost(decoded.data.websites[0] || item.allowedOrigin || item.label);
      return {
        title: host || item.label,
        subtitle: decoded.data.username || item.allowedOrigin || "Saved login",
      };
    }
    if (decoded.kind === "card") {
      const brandLabel = formatCardBrandLabel(decoded.data.brand);
      const title = decoded.data.nickname
        ? `${decoded.data.nickname} · ${brandLabel}`
        : `${brandLabel} •••• ${decoded.data.last4}`;
      const subParts = [
        `•••• ${decoded.data.last4}`,
        decoded.data.expiry,
        decoded.data.cardholderName,
      ].filter(Boolean);
      return { title, subtitle: subParts.join(" · ") };
    }
    if (decoded.kind === "contact") {
      return {
        title: item.label || decoded.data.fullName || "Contact",
        subtitle:
          decoded.data.fullName ||
          decoded.data.address ||
          decoded.data.emails[0] ||
          "Contact info",
      };
    }
    return {
      title: decoded.data.envVarName || item.label,
      subtitle:
        decoded.data.displayLabel && decoded.data.displayLabel !== decoded.data.envVarName
          ? decoded.data.displayLabel
          : decoded.data.notes || (item.allowedOrigin ? item.allowedOrigin : ""),
    };
  };

  return (
    <div data-testid="bots-vault-view" className="mx-auto max-w-xl space-y-4">
      {/* Top Row: Search Vault Input + Add item dropdown (zero clipping on mobile!) */}
      <div className="space-y-2.5">
        <div className="flex items-center gap-2">
          <div className="relative flex flex-1 items-center">
            <Search className="pointer-events-none absolute left-3.5 size-4 text-foreground-subtle" />
            <input
              ref={searchInputRef}
              type="text"
              value={searchQuery}
              onFocus={() => setSearchOpen(true)}
              onChange={(e) => {
                setSearchQuery(e.target.value);
                setSearchOpen(e.target.value.trim().length > 0);
              }}
              placeholder="Search Vault"
              data-testid="vault-search-input"
              className="w-full rounded-full border border-border/80 bg-card py-2 pr-9 pl-9.5 text-[13.5px] text-foreground placeholder:text-foreground-subtle focus:border-[#2563EB] focus:outline-none focus:ring-2 focus:ring-[#2563EB]/20"
            />
            {searchQuery ? (
              <button
                type="button"
                aria-label="Clear Vault search"
                data-testid="vault-search-clear"
                onClick={() => {
                  setSearchQuery("");
                  setSearchOpen(false);
                }}
                className="absolute right-2.5 flex size-6 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
              >
                <X className="size-3.5" />
              </button>
            ) : null}
          </div>

          {/* Add item v dropdown */}
          <div ref={addMenuRef} className="relative shrink-0">
            <button
              type="button"
              data-testid="vault-add-item-btn"
              onClick={() => setAddMenuOpen((v) => !v)}
              className="inline-flex h-9.5 items-center gap-1.5 rounded-full bg-[#2563EB] px-3.5 text-[13px] font-semibold text-white shadow-[0_2px_8px_rgba(37,99,235,0.28)] transition-all hover:bg-[#1D4ED8] active:scale-95"
            >
              <span>Add item</span>
              <ChevronDown
                className={`size-3.5 transition-transform duration-150 ${addMenuOpen ? "rotate-180" : ""}`}
              />
            </button>

            <AnimatePresence>
              {addMenuOpen ? (
                <motion.div
                  initial={{ opacity: 0, y: -4, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: -4, scale: 0.96 }}
                  transition={{ duration: 0.14 }}
                  data-testid="vault-add-item-menu"
                  className="absolute right-0 z-[148] mt-1.5 w-52 overflow-hidden rounded-2xl border border-border/80 bg-card p-1.5 shadow-[0_14px_38px_rgba(0,0,0,0.2)]"
                >
                  <button
                    type="button"
                    data-testid="vault-add-login"
                    onClick={() => {
                      setAddMenuOpen(false);
                      setModal({ type: "new_login" });
                    }}
                    className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface"
                  >
                    <KeyRound className="size-4 text-foreground-subtle" />
                    <span>Login</span>
                  </button>
                  <button
                    type="button"
                    data-testid="vault-add-card"
                    onClick={() => {
                      setAddMenuOpen(false);
                      setModal({ type: "new_card" });
                    }}
                    className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface"
                  >
                    <CreditCard className="size-4 text-foreground-subtle" />
                    <span>Card</span>
                  </button>
                  <button
                    type="button"
                    data-testid="vault-add-contact"
                    onClick={() => {
                      setAddMenuOpen(false);
                      setModal({ type: "new_contact" });
                    }}
                    className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface"
                  >
                    <User className="size-4 text-foreground-subtle" />
                    <span>Contact info</span>
                  </button>
                  <button
                    type="button"
                    data-testid="vault-add-env-secret"
                    onClick={() => {
                      setAddMenuOpen(false);
                      setModal({ type: "new_env_secret" });
                    }}
                    className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface"
                  >
                    <Terminal className="size-4 text-foreground-subtle" />
                    <span>Environment secret</span>
                  </button>
                  <div className="my-1 border-t border-border/60" />
                  <button
                    type="button"
                    data-testid="vault-add-import"
                    onClick={() => {
                      setAddMenuOpen(false);
                      setModal({ type: "import_csv" });
                    }}
                    className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface"
                  >
                    <FileSpreadsheet className="size-4 text-foreground-subtle" />
                    <span>Import</span>
                  </button>
                </motion.div>
              ) : null}
            </AnimatePresence>
          </div>
        </div>

        {/* Full-Width Unclipped Category Pills */}
        {!searchQuery.trim() ? (
          <div className="flex items-center gap-1 overflow-x-auto pb-0.5 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
            {tabs.map((tab) => {
              const active = category === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  data-testid={`vault-tab-${tab.id}`}
                  onClick={() => setCategory(tab.id)}
                  className={`inline-flex shrink-0 items-center gap-1.5 rounded-full px-3 py-1.5 text-[12.5px] font-medium transition-colors ${
                    active
                      ? "bg-[#2563EB]/12 text-[#2563EB] dark:bg-[#2563EB]/24 dark:text-[#93C5FD]"
                      : "text-foreground-subtle hover:bg-surface hover:text-foreground"
                  }`}
                >
                  <span>{tab.label}</span>
                  <span
                    className={`text-[11.5px] tabular-nums ${
                      active
                        ? "text-[#2563EB]/85 dark:text-[#93C5FD]/85"
                        : "text-foreground-subtle/75"
                    }`}
                  >
                    {tab.count}
                  </span>
                </button>
              );
            })}
          </div>
        ) : null}
      </div>

      {/* Zero-Trust Vault Security Status Bar */}
      <button
        type="button"
        data-testid="vault-zero-trust-bar"
        onClick={() => setSecurityOpen(true)}
        className="flex w-full items-center justify-between gap-2.5 rounded-2xl border border-emerald-500/25 bg-card px-3.5 py-2.5 text-left shadow-[0_1px_2px_rgba(0,0,0,0.03)] transition-colors hover:bg-surface/65 active:scale-[0.99]"
      >
        <div className="flex min-w-0 flex-1 items-center gap-2.5">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-xl bg-emerald-500/14 text-emerald-600 dark:text-emerald-400">
            <ShieldCheck className="size-4.5" />
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex items-center justify-between gap-2">
              <span className="truncate whitespace-nowrap text-[13.5px] font-semibold text-foreground">
                Zero-Trust Protection
              </span>
              <span
                data-testid="vault-zero-trust-count"
                className="shrink-0 whitespace-nowrap rounded-full bg-emerald-500/14 px-2 py-0.5 text-[10.5px] font-semibold tabular-nums text-emerald-700 dark:text-emerald-300"
              >
                {countActiveZeroTrustGuards(securityPolicy)}/6 enforced
              </span>
            </div>
            <div className="mt-0.5 flex min-w-0 items-center gap-1.5">
              {securityPolicy.unsafeRawModeUntilMs &&
              securityPolicy.unsafeRawModeUntilMs > Date.now() ? (
                <span
                  data-testid="vault-zero-trust-raw-badge"
                  className="shrink-0 whitespace-nowrap rounded-full bg-amber-500/16 px-1.5 py-[1px] text-[10px] font-semibold tabular-nums text-amber-700 dark:text-amber-300"
                >
                  Temp raw
                </span>
              ) : null}
              {securityPolicy.integrityStatus === "tampered_fail_closed" ? (
                <span
                  data-testid="vault-zero-trust-integrity-badge"
                  className="shrink-0 whitespace-nowrap rounded-full bg-rose-500/14 px-1.5 py-[1px] text-[10px] font-semibold text-rose-600 dark:text-rose-300"
                >
                  Integrity reset
                </span>
              ) : null}
              {auditBlockedCount > 0 ? (
                <span
                  data-testid="vault-zero-trust-blocked-badge"
                  className="shrink-0 whitespace-nowrap rounded-full bg-rose-500/12 px-1.5 py-[1px] text-[10px] font-semibold tabular-nums text-rose-600 dark:text-rose-300"
                >
                  {auditBlockedCount} blocked
                </span>
              ) : null}
              <span className="min-w-0 flex-1 truncate whitespace-nowrap text-[11.5px] text-foreground-subtle">
                Phantom proxy · Zero-PII · Biometric lock
              </span>
            </div>
          </div>
        </div>
        <ChevronRight className="size-4 shrink-0 text-foreground-subtle" />
      </button>

      {/* Inline Toast */}
      <AnimatePresence>
        {toast ? (
          <motion.div
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            data-testid="vault-toast"
            className="flex items-center gap-2 rounded-2xl border border-[#2563EB]/30 bg-[#2563EB]/10 px-3.5 py-2.5 text-[13px] font-medium text-[#1D4ED8] dark:text-[#93C5FD]"
          >
            <ShieldCheck className="size-4 shrink-0" />
            <span>{toast}</span>
          </motion.div>
        ) : null}
      </AnimatePresence>

      {/* Payments Tab: Confirm Purchases + Saved Cards + Connected Payment & Commerce Accounts */}
      {!searchQuery.trim() && category === "card" ? (
        <div className="space-y-4">
          {/* Confirm purchases card */}
          <div
            data-testid="vault-confirm-purchases-card"
            className="flex items-center justify-between gap-3 rounded-2xl border border-border/75 bg-card px-4 py-3.5 shadow-[0_1px_2px_rgba(0,0,0,0.03)]"
          >
            <div className="min-w-0">
              <div className="text-[14.5px] font-medium text-foreground">Confirm purchases</div>
              <p className="mt-0.5 text-[12px] leading-snug text-foreground-subtle">
                AndroidCode Bots ask you to approve before filling payment cards
              </p>
            </div>
            <BotInlineDropdown
              ariaLabel="Confirm purchases"
              testId="vault-confirm-purchases-select"
              value={confirmPurchases}
              onChange={(v) => saveVaultPurchaseConfirmPref(v as VaultPurchaseConfirmMode)}
              options={[
                { value: "always_ask", label: "Always ask" },
                { value: "over_25", label: "Over $25" },
                { value: "over_100", label: "Over $100" },
              ]}
            />
          </div>

          {/* Saved Cards (if any) */}
          {filteredItems.length > 0 ? (
            <div className="overflow-hidden rounded-2xl border border-border/75 bg-card shadow-[0_1px_2px_rgba(0,0,0,0.03)]">
              <div className="px-4 pt-3 pb-1.5 text-[12px] font-medium text-foreground-subtle">
                Saved cards
              </div>
              <div className="divide-y divide-border/55">
                {filteredItems.map((item) => {
                  const { title, subtitle } = getRowDisplay(item);
                  return (
                    <button
                      key={item.id}
                      type="button"
                      data-testid={`vault-row-${item.id}`}
                      onClick={() => openItemModal(item)}
                      className="flex w-full items-center justify-between gap-3 px-4 py-3 text-left transition-colors hover:bg-surface/65 active:bg-surface"
                    >
                      <div className="flex min-w-0 items-center gap-3">
                        <VaultItemLeadingIcon item={item} />
                        <div className="min-w-0">
                          <div className="truncate text-[14.5px] font-medium text-foreground">
                            {title}
                          </div>
                          {subtitle ? (
                            <div className="truncate text-[12.5px] text-foreground-subtle">
                              {subtitle}
                            </div>
                          ) : null}
                        </div>
                      </div>
                      <ChevronRight className="size-4 shrink-0 text-foreground-subtle/75" />
                    </button>
                  );
                })}
              </div>
            </div>
          ) : null}

          {/* Payment & Commerce Accounts */}
          <div
            data-testid="vault-payment-accounts-card"
            className="overflow-hidden rounded-2xl border border-border/75 bg-card shadow-[0_1px_2px_rgba(0,0,0,0.03)]"
          >
            <div className="px-4 pt-3.5 pb-1 text-[12.5px] font-medium text-foreground-subtle">
              Payment &amp; commerce accounts
            </div>
            <div className="divide-y divide-border/50">
              {paymentConnectors.map((acct) => (
                <div
                  key={acct.id}
                  className="flex items-center justify-between gap-3 px-4 py-3"
                >
                  <div className="flex min-w-0 items-center gap-3">
                    <ConnectorBrandIcon iconKey={acct.iconKey} size="sm" />
                    <div className="min-w-0">
                      <div className="truncate text-[14px] font-medium text-foreground">
                        {acct.title}
                      </div>
                      <div className="truncate text-[12px] text-foreground-subtle">
                        {acct.subtitle}
                      </div>
                    </div>
                  </div>
                  <button
                    type="button"
                    data-testid={`vault-connector-${acct.iconKey}`}
                    onClick={() => onOpenConnectors?.()}
                    className={`shrink-0 text-[13px] font-semibold transition-opacity hover:opacity-80 ${
                      acct.connected
                        ? "text-emerald-600 dark:text-emerald-400"
                        : "text-[#2563EB] dark:text-[#60A5FA]"
                    }`}
                  >
                    {acct.connected ? "Connected" : "Connect"}
                  </button>
                </div>
              ))}
            </div>
          </div>
        </div>
      ) : (
        /* Main Vault Items Card (All / Logins / Contact info / Env secrets / Search Results) */
        <>
          {loading ? (
            <div className="rounded-2xl border border-border/75 bg-card px-4 py-8 text-center text-[13.5px] text-foreground-subtle">
              Loading encrypted Vault…
            </div>
          ) : filteredItems.length === 0 ? (
            <div
              data-testid="vault-empty-state"
              className="rounded-2xl border border-border/75 bg-card px-5 py-8 text-center shadow-[0_1px_2px_rgba(0,0,0,0.03)]"
            >
              <div className="mx-auto flex size-11 items-center justify-center rounded-2xl bg-[#2563EB]/10 text-[#2563EB] dark:bg-[#2563EB]/20 dark:text-[#93C5FD]">
                <Lock className="size-5" />
              </div>
              <div className="mt-3 text-[15px] font-semibold text-foreground">
                {searchQuery.trim()
                  ? "No matching Vault items"
                  : category === "login"
                    ? "No logins saved yet"
                    : category === "contact"
                      ? "No contact info saved yet"
                      : category === "env_secret"
                        ? "No environment secrets yet"
                        : "Your hardware-encrypted Vault is empty"}
              </div>
              <p className="mx-auto mt-1.5 max-w-sm text-[12.5px] leading-relaxed text-foreground-subtle">
                Save logins, payment cards, shipping addresses, and environment secrets so your
                Bots can sign in, fill forms, and run commands — without ever seeing raw passwords
                or secret values.
              </p>
              <div className="mt-4 flex flex-wrap items-center justify-center gap-2">
                <button
                  type="button"
                  onClick={() =>
                    setModal(
                      category === "contact"
                        ? { type: "new_contact" }
                        : category === "env_secret"
                          ? { type: "new_env_secret" }
                          : { type: "new_login" },
                    )
                  }
                  className={PRIMARY_BLUE_BTN}
                >
                  <Plus className="size-4" />
                  <span>
                    {category === "contact"
                      ? "Add contact info"
                      : category === "env_secret"
                        ? "Add env secret"
                        : "Add login"}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => setModal({ type: "import_csv" })}
                  className={SECONDARY_PILL_BTN}
                >
                  <FileSpreadsheet className="size-4 text-foreground-subtle" />
                  <span>Import CSV</span>
                </button>
              </div>
            </div>
          ) : (
            <div
              data-testid="vault-items-list"
              className="divide-y divide-border/55 overflow-hidden rounded-2xl border border-border/75 bg-card shadow-[0_1px_2px_rgba(0,0,0,0.03)]"
            >
              {filteredItems.map((item) => {
                const { title, subtitle } = getRowDisplay(item);
                return (
                  <button
                    key={item.id}
                    type="button"
                    data-testid={`vault-row-${item.id}`}
                    onClick={() => openItemModal(item)}
                    className="flex w-full items-center justify-between gap-3 px-4 py-3 text-left transition-colors hover:bg-surface/65 active:bg-surface"
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <VaultItemLeadingIcon item={item} />
                      <div className="min-w-0">
                        <div className="truncate text-[14.5px] font-medium text-foreground">
                          {title}
                        </div>
                        {subtitle ? (
                          <div className="truncate text-[12.5px] text-foreground-subtle">
                            {subtitle}
                          </div>
                        ) : null}
                      </div>
                    </div>
                    <ChevronRight className="size-4 shrink-0 text-foreground-subtle/75" />
                  </button>
                );
              })}
            </div>
          )}

          {/* Subtle Hardware Keystore Security Callout */}
          <div className="flex items-start gap-2.5 rounded-2xl border border-border/60 bg-surface/55 px-3.5 py-2.5 text-[12px] leading-relaxed text-foreground-subtle">
            <ShieldCheck className="mt-0.5 size-4 shrink-0 text-[#2563EB] dark:text-[#60A5FA]" />
            <span>
              Encrypted on-device with Android Keystore AES-256-GCM. Saved passwords, cards, and
              secrets are write-only and never exposed to Bots or chat logs.
            </span>
          </div>
        </>
      )}

      {/* ── Modals ─────────────────────────────────────────────────────────── */}
      <AnimatePresence>
        {modal?.type === "detail_login" ? (
          <LoginDetailModal
            item={modal.item}
            saving={saving}
            onClose={() => setModal(null)}
            onEdit={() => setModal({ type: "edit_login", item: modal.item })}
            onDelete={() => void handleDeleteItem(modal.item.id)}
            onOpenInBrowser={() => {
              launchVaultLoginInBrowser(modal.item);
              setModal(null);
              onCloseParentSheet?.();
            }}
          />
        ) : null}

        {modal?.type === "new_login" || modal?.type === "edit_login" ? (
          <LoginFormModal
            existing={modal.type === "edit_login" ? modal.item : undefined}
            saving={saving}
            onClose={() => setModal(null)}
            onSave={(payload) =>
              void handleSaveItem(
                payload,
                modal.type === "edit_login" ? "Login updated in Vault" : "Login saved to Vault",
              )
            }
            onDelete={
              modal.type === "edit_login"
                ? () => void handleDeleteItem(modal.item.id)
                : undefined
            }
          />
        ) : null}

        {modal?.type === "new_card" ? (
          <NewCardModal
            contacts={contactsList}
            saving={saving}
            onClose={() => setModal(null)}
            onSave={(payload) => void handleSaveItem(payload, "Card encrypted & saved to Vault")}
          />
        ) : null}

        {modal?.type === "detail_card" ? (
          <CardDetailModal
            item={modal.item}
            contacts={contactsList}
            saving={saving}
            onClose={() => setModal(null)}
            onSaveMeta={(payload) => void handleSaveItem(payload, "Card details updated")}
            onDelete={() => void handleDeleteItem(modal.item.id)}
          />
        ) : null}

        {modal?.type === "new_contact" || modal?.type === "edit_contact" ? (
          <ContactFormModal
            existing={modal.type === "edit_contact" ? modal.item : undefined}
            saving={saving}
            onClose={() => setModal(null)}
            onSave={(payload) =>
              void handleSaveItem(
                payload,
                modal.type === "edit_contact"
                  ? "Contact info updated"
                  : "Contact info saved to Vault",
              )
            }
            onDelete={
              modal.type === "edit_contact"
                ? () => void handleDeleteItem(modal.item.id)
                : undefined
            }
          />
        ) : null}

        {modal?.type === "new_env_secret" || modal?.type === "edit_env_secret" ? (
          <EnvSecretFormModal
            existing={modal.type === "edit_env_secret" ? modal.item : undefined}
            saving={saving}
            onClose={() => setModal(null)}
            onSave={(payload) =>
              void handleSaveItem(
                payload,
                modal.type === "edit_env_secret"
                  ? "Environment secret updated"
                  : "Environment secret saved to Vault",
              )
            }
            onDelete={
              modal.type === "edit_env_secret"
                ? () => void handleDeleteItem(modal.item.id)
                : undefined
            }
          />
        ) : null}

        {modal?.type === "import_csv" ? (
          <ImportCsvModal
            existingItems={items}
            onClose={() => setModal(null)}
            onImported={async (count) => {
              await refreshVault();
              setModal(null);
              showToast(`Imported ${count} item${count === 1 ? "" : "s"} securely into Vault`);
              window.dispatchEvent(new Event("androidcode:vault-updated"));
            }}
          />
        ) : null}
      </AnimatePresence>

      <BotVaultSecurityModal
        open={securityOpen}
        policy={securityPolicy}
        secretItems={items
          .filter((it) => it.kind === "env_secret" || it.kind === "api_key")
          .map((it) => ({ id: it.id, label: it.label }))}
        onPolicyChange={setSecurityPolicy}
        onClose={() => {
          setSecurityOpen(false);
          window.setTimeout(() => {
            void refreshVault();
          }, 240);
        }}
      />
    </div>
  );
}

/* ============================================================================
 * 1. Login Detail Modal (Matches Grok Bot Screenshot: Website ↗, Username, Password ••••)
 * ============================================================================ */
function LoginDetailModal({
  item,
  saving,
  onClose,
  onEdit,
  onDelete,
  onOpenInBrowser,
}: {
  item: BotVaultItem;
  saving: boolean;
  onClose: () => void;
  onEdit: () => void;
  onDelete: () => void;
  onOpenInBrowser: () => void;
}) {
  const decoded = decodeVaultItemMeta(item);
  const data = decoded.kind === "login" ? decoded.data : { v: 1 as const, websites: [item.label], username: "", notes: "" };
  const primarySite = extractDomainHost(data.websites[0] || item.allowedOrigin || item.label) || item.label;

  return (
    <VaultModalFrame
      title={primarySite}
      leading={<VaultItemLeadingIcon item={item} size="xs" />}
      testId="vault-login-detail-modal"
      onClose={onClose}
      footer={
        <>
          <button
            type="button"
            disabled={saving}
            data-testid="vault-detail-remove"
            onClick={onDelete}
            className="rounded-full px-3 py-1.5 text-[13.5px] font-medium text-rose-600 transition-colors hover:bg-rose-500/10 dark:text-rose-400"
          >
            Remove
          </button>
          <div className="flex items-center gap-2">
            <button
              type="button"
              data-testid="vault-detail-edit"
              onClick={onEdit}
              className={SECONDARY_PILL_BTN}
            >
              Edit
            </button>
            <button
              type="button"
              data-testid="vault-detail-done"
              onClick={onClose}
              className={PRIMARY_BLUE_BTN}
            >
              Done
            </button>
          </div>
        </>
      }
    >
      <div className="space-y-3.5">
        <div className="divide-y divide-border/60 overflow-hidden rounded-2xl border border-border/75 bg-card">
          <div className="flex items-center justify-between gap-3 px-4 py-3">
            <span className="w-24 shrink-0 text-[13px] text-foreground-subtle">Website</span>
            <div className="flex min-w-0 flex-1 items-center justify-between gap-2">
              <span className="truncate text-[14px] font-medium text-foreground">
                {data.websites.map((w) => extractDomainHost(w) || w).join(", ")}
              </span>
              <button
                type="button"
                aria-label="Open website with Vault Auto-Fill"
                data-testid="vault-detail-open-external"
                onClick={onOpenInBrowser}
                className="flex size-7 shrink-0 items-center justify-center rounded-lg text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground"
              >
                <ArrowUpRight className="size-4" />
              </button>
            </div>
          </div>

          <div className="flex items-center gap-3 px-4 py-3">
            <span className="w-24 shrink-0 text-[13px] text-foreground-subtle">Username</span>
            <span className="min-w-0 flex-1 truncate text-[14px] text-foreground">
              {data.username || "—"}
            </span>
          </div>

          <div className="flex items-center gap-3 px-4 py-3">
            <span className="w-24 shrink-0 text-[13px] text-foreground-subtle">Password</span>
            <span
              data-testid="vault-detail-password-mask"
              className="min-w-0 flex-1 font-mono text-[14px] tracking-widest text-foreground"
            >
              {item.hasSecret ? "••••••••••••••" : "Not set"}
            </span>
          </div>

          {data.notes ? (
            <div className="flex items-start gap-3 px-4 py-3">
              <span className="w-24 shrink-0 text-[13px] text-foreground-subtle">Hints</span>
              <span className="min-w-0 flex-1 text-[13.5px] text-foreground">{data.notes}</span>
            </div>
          ) : null}
        </div>

        {/* Direct 1-Tap Mediated Browser Auto-Fill Action */}
        <button
          type="button"
          data-testid="vault-open-autofill-browser-btn"
          onClick={onOpenInBrowser}
          className="flex w-full items-center justify-center gap-2 rounded-2xl border border-[#2563EB]/30 bg-[#2563EB]/10 px-4 py-3 text-[13.5px] font-semibold text-[#1D4ED8] transition-colors hover:bg-[#2563EB]/16 active:scale-[0.99] dark:text-[#93C5FD]"
        >
          <Globe className="size-4" />
          <span>Open &amp; Auto-Fill in In-App Browser</span>
        </button>
      </div>
    </VaultModalFrame>
  );
}

/* ============================================================================
 * 2. New / Edit Login Modal (Multi-website + Subdomain Scope + Write-only Password)
 * ============================================================================ */
function LoginFormModal({
  existing,
  saving,
  onClose,
  onSave,
  onDelete,
}: {
  existing?: BotVaultItem;
  saving: boolean;
  onClose: () => void;
  onSave: (payload: Record<string, unknown>) => void;
  onDelete?: () => void;
}) {
  const existingDecoded = existing ? decodeVaultItemMeta(existing) : null;
  const existingLogin = existingDecoded?.kind === "login" ? existingDecoded.data : null;

  const [websites, setWebsites] = useState<string[]>(
    existingLogin?.websites.length ? existingLogin.websites : [""],
  );
  const [username, setUsername] = useState(existingLogin?.username ?? "");
  const [password, setPassword] = useState("");
  const [notes, setNotes] = useState(existingLogin?.notes ?? "");

  const primaryHost = extractDomainHost(websites[0] ?? "");
  const primaryReg = registrableDomain(primaryHost);
  const canSubmit = Boolean(primaryHost) && (Boolean(existing) || password.length > 0);

  const handleSubmit = () => {
    const cleanedSites = websites
      .map((s) => s.trim())
      .filter(Boolean)
      .map((s) => normalizeWebsiteUrl(s));
    const firstSite = cleanedSites[0];
    if (!firstSite) return;
    const host = extractDomainHost(firstSite);
    const meta: VaultLoginMeta = {
      v: 1,
      websites: cleanedSites,
      username: username.trim(),
      notes: notes.trim(),
    };
    const payload: Record<string, unknown> = {
      label: host || firstSite,
      kind: "login",
      allowedOrigin: host ? `https://${host}` : "",
      hint: JSON.stringify(meta),
    };
    if (existing) payload.id = existing.id;
    if (password.length > 0) payload.secretValue = password;
    onSave(payload);
  };

  return (
    <VaultModalFrame
      title={existing ? `Edit login for ${existing.label}` : "New login"}
      testId="vault-login-form-modal"
      onClose={onClose}
      footer={
        <>
          {existing && onDelete ? (
            <button
              type="button"
              disabled={saving}
              onClick={onDelete}
              className="rounded-full px-3 py-1.5 text-[13.5px] font-medium text-rose-600 transition-colors hover:bg-rose-500/10 dark:text-rose-400"
            >
              Remove
            </button>
          ) : (
            <span />
          )}
          <div className="flex items-center gap-2">
            <button type="button" onClick={onClose} className={SECONDARY_PILL_BTN}>
              Cancel
            </button>
            <button
              type="button"
              disabled={!canSubmit || saving}
              data-testid="vault-save-login-btn"
              onClick={handleSubmit}
              className={PRIMARY_BLUE_BTN}
            >
              {saving ? "Saving…" : "Save login"}
            </button>
          </div>
        </>
      }
    >
      <div className="space-y-4">
        <div className="space-y-2.5">
          {websites.map((site, idx) => {
            const host = extractDomainHost(site);
            const brandKey = resolveDomainBrandIconKey(host);
            return (
              <div key={idx} className="space-y-1.5">
                <label className="block text-[13px] font-medium text-foreground-subtle">
                  Website
                </label>
                <div className="relative flex items-center">
                  <div className="pointer-events-none absolute left-3 flex items-center">
                    {brandKey ? (
                      <ConnectorBrandIcon iconKey={brandKey} size="xs" className="!size-5 !rounded-md" />
                    ) : (
                      <KeyRound className="size-4 text-foreground-subtle" />
                    )}
                  </div>
                  <input
                    type="text"
                    value={site}
                    onChange={(e) =>
                      setWebsites((prev) => prev.map((v, i) => (i === idx ? e.target.value : v)))
                    }
                    placeholder="example.com"
                    data-testid={`vault-login-website-${idx}`}
                    className={`${INPUT_CLASS} pl-10 ${websites.length > 1 ? "pr-9" : ""}`}
                  />
                  {websites.length > 1 ? (
                    <button
                      type="button"
                      aria-label="Remove website"
                      onClick={() => setWebsites((prev) => prev.filter((_, i) => i !== idx))}
                      className="absolute right-2.5 flex size-6 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
                    >
                      <X className="size-3.5" />
                    </button>
                  ) : null}
                </div>
                {idx === 0 && primaryReg ? (
                  <p className="text-[12px] text-foreground-subtle">
                    Fills on {primaryReg} and its subdomains
                  </p>
                ) : null}
              </div>
            );
          })}

          <button
            type="button"
            data-testid="vault-login-add-website"
            onClick={() => setWebsites((prev) => [...prev, ""])}
            className="inline-flex items-center gap-1.5 rounded-full bg-surface px-3 py-1.5 text-[12.5px] font-medium text-foreground transition-colors hover:bg-surface-strong active:scale-95"
          >
            <Plus className="size-3.5" />
            <span>Add website</span>
          </button>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Username or email <span className="opacity-65">(Optional)</span>
          </label>
          <input
            type="text"
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            placeholder="name@example.com"
            data-testid="vault-login-username"
            className={INPUT_CLASS}
          />
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">Password</label>
          <input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder={existing ? "••••••••••••••" : ""}
            data-testid="vault-login-password"
            className={INPUT_CLASS}
          />
          <p className="text-[12px] text-foreground-subtle">
            {existing
              ? "Leave blank to keep the saved password"
              : "You can't view this password after you save it"}
          </p>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Hints <span className="opacity-65">(Optional)</span>
          </label>
          <input
            type="text"
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder="e.g. Use for personal Facebook page"
            data-testid="vault-login-hints"
            className={INPUT_CLASS}
          />
          <p className="text-[12px] text-foreground-subtle">Tell Bot when to use this entry</p>
        </div>

        {!existing ? (
          <div className="flex items-center gap-2.5 rounded-xl bg-surface/70 px-3.5 py-2.5 text-[12.5px] text-foreground-subtle">
            <Info className="size-4 shrink-0 text-foreground-subtle" />
            <span>AndroidCode Bots can use this login to sign in for you</span>
          </div>
        ) : null}
      </div>
    </VaultModalFrame>
  );
}

/* ============================================================================
 * 3. New Card Modal + Card Detail Modal (Camera/Photo + Luhn + Billing Address)
 * ============================================================================ */
function NewCardModal({
  contacts,
  saving,
  onClose,
  onSave,
}: {
  contacts: BotVaultItem[];
  saving: boolean;
  onClose: () => void;
  onSave: (payload: Record<string, unknown>) => void;
}) {
  const [cardNumber, setCardNumber] = useState("");
  const [expiry, setExpiry] = useState("");
  const [cvv, setCvv] = useState("");
  const [showCvv, setShowCvv] = useState(false);
  const [cardholderName, setCardholderName] = useState("");
  const [nickname, setNickname] = useState("");
  const [billingAddressId, setBillingAddressId] = useState("");
  const [notes, setNotes] = useState("");
  const [scanNote, setScanNote] = useState<string | null>(null);

  const cameraInputRef = useRef<HTMLInputElement | null>(null);
  const photoInputRef = useRef<HTMLInputElement | null>(null);

  const digits = cardNumber.replace(/\D/g, "");
  const brand = detectCardBrand(digits);
  const validLuhn = digits.length >= 13 && luhnCheck(digits);
  const expiryDigits = expiry.replace(/\D/g, "");
  const validExpiry =
    expiryDigits.length === 4 &&
    Number(expiryDigits.slice(0, 2)) >= 1 &&
    Number(expiryDigits.slice(0, 2)) <= 12;
  const validCvv = cvv.replace(/\D/g, "").length >= 3;
  const canSubmit = validLuhn && validExpiry && validCvv;

  const handleCardImagePicked = (file: File | undefined) => {
    if (!file) return;
    setScanNote(
      `Captured "${file.name}" on-device. Please confirm the digits below so we can verify via Luhn before encrypting.`,
    );
  };

  const handleSubmit = () => {
    if (!canSubmit) return;
    const last4 = digits.slice(-4);
    const label = nickname.trim()
      ? `${nickname.trim()} · ${formatCardBrandLabel(brand)} •••• ${last4}`
      : `${formatCardBrandLabel(brand)} •••• ${last4}`;
    const meta: VaultCardMeta = {
      v: 1,
      brand,
      last4,
      expiry: expiry.trim(),
      cardholderName: cardholderName.trim(),
      nickname: nickname.trim(),
      billingAddressId,
      notes: notes.trim(),
    };
    onSave({
      label,
      kind: "card",
      allowedOrigin: "",
      hint: JSON.stringify(meta),
      secretValue: JSON.stringify({
        number: digits,
        cvv: cvv.replace(/\D/g, ""),
        expiry: expiry.trim(),
        cardholderName: cardholderName.trim(),
      }),
    });
  };

  return (
    <VaultModalFrame
      title="New card"
      testId="vault-card-form-modal"
      onClose={onClose}
      footer={
        <>
          <span />
          <div className="flex items-center gap-2">
            <button type="button" onClick={onClose} className={SECONDARY_PILL_BTN}>
              Cancel
            </button>
            <button
              type="button"
              disabled={!canSubmit || saving}
              data-testid="vault-save-card-btn"
              onClick={handleSubmit}
              className={PRIMARY_BLUE_BTN}
            >
              {saving ? "Saving…" : "Save card"}
            </button>
          </div>
        </>
      }
    >
      <div className="space-y-4">
        {/* Scan with camera / Upload a photo */}
        <input
          ref={cameraInputRef}
          type="file"
          accept="image/*"
          capture="environment"
          className="hidden"
          onChange={(e) => {
            handleCardImagePicked(e.target.files?.[0]);
            e.target.value = "";
          }}
        />
        <input
          ref={photoInputRef}
          type="file"
          accept="image/*"
          className="hidden"
          onChange={(e) => {
            handleCardImagePicked(e.target.files?.[0]);
            e.target.value = "";
          }}
        />
        <div className="grid grid-cols-2 gap-2.5">
          <button
            type="button"
            data-testid="vault-card-scan-camera"
            onClick={() => cameraInputRef.current?.click()}
            className="inline-flex items-center justify-center gap-2 rounded-full bg-surface px-3.5 py-2.5 text-[13px] font-medium text-foreground transition-colors hover:bg-surface-strong active:scale-[0.98]"
          >
            <Camera className="size-4 text-foreground-subtle" />
            <span>Scan with camera</span>
          </button>
          <button
            type="button"
            data-testid="vault-card-upload-photo"
            onClick={() => photoInputRef.current?.click()}
            className="inline-flex items-center justify-center gap-2 rounded-full bg-surface px-3.5 py-2.5 text-[13px] font-medium text-foreground transition-colors hover:bg-surface-strong active:scale-[0.98]"
          >
            <Upload className="size-4 text-foreground-subtle" />
            <span>Upload a photo</span>
          </button>
        </div>

        {scanNote ? (
          <div className="rounded-xl border border-[#2563EB]/25 bg-[#2563EB]/8 px-3 py-2 text-[12px] text-[#1D4ED8] dark:text-[#93C5FD]">
            {scanNote}
          </div>
        ) : null}

        <div className="flex items-center gap-3 text-[12px] text-foreground-subtle">
          <div className="h-px flex-1 bg-border/70" />
          <span>or type it in</span>
          <div className="h-px flex-1 bg-border/70" />
        </div>

        <div className="space-y-1.5">
          <div className="flex items-center justify-between">
            <label className="text-[13px] font-medium text-foreground-subtle">Card number</label>
            {digits.length >= 4 ? (
              <span
                className={`text-[11.5px] font-medium ${
                  validLuhn
                    ? "text-emerald-600 dark:text-emerald-400"
                    : digits.length >= 13
                      ? "text-rose-500"
                      : "text-foreground-subtle"
                }`}
              >
                {formatCardBrandLabel(brand)}
                {validLuhn ? " · Valid" : digits.length >= 13 ? " · Check number" : ""}
              </span>
            ) : null}
          </div>
          <input
            type="text"
            inputMode="numeric"
            value={cardNumber}
            onChange={(e) => setCardNumber(formatCardNumber(e.target.value))}
            placeholder="4242 4242 4242 4242"
            data-testid="vault-card-number"
            className={`${INPUT_CLASS} font-mono tracking-wide`}
          />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">Expiry</label>
            <input
              type="text"
              inputMode="numeric"
              value={expiry}
              onChange={(e) => setExpiry(formatCardExpiry(e.target.value))}
              placeholder="MM / YY"
              data-testid="vault-card-expiry"
              className={INPUT_CLASS}
            />
          </div>
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">
              Security code
            </label>
            <div className="relative flex items-center">
              <input
                type={showCvv ? "text" : "password"}
                inputMode="numeric"
                maxLength={4}
                value={cvv}
                onChange={(e) => setCvv(e.target.value.replace(/\D/g, "").slice(0, 4))}
                placeholder="•••"
                data-testid="vault-card-cvv"
                className={`${INPUT_CLASS} pr-9`}
              />
              <button
                type="button"
                aria-label={showCvv ? "Hide security code" : "Show security code"}
                onClick={() => setShowCvv((v) => !v)}
                className="absolute right-2.5 flex size-6 items-center justify-center rounded-full text-foreground-subtle hover:text-foreground"
              >
                {showCvv ? <EyeOff className="size-4" /> : <Eye className="size-4" />}
              </button>
            </div>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">
              Name on card <span className="opacity-65">(Optional)</span>
            </label>
            <input
              type="text"
              value={cardholderName}
              onChange={(e) => setCardholderName(e.target.value)}
              data-testid="vault-card-name"
              className={INPUT_CLASS}
            />
          </div>
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">
              Nickname <span className="opacity-65">(Optional)</span>
            </label>
            <input
              type="text"
              value={nickname}
              onChange={(e) => setNickname(e.target.value)}
              placeholder="e.g. Travel"
              data-testid="vault-card-nickname"
              className={INPUT_CLASS}
            />
          </div>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Billing address <span className="opacity-65">(Optional)</span>
          </label>
          <select
            value={billingAddressId}
            onChange={(e) => setBillingAddressId(e.target.value)}
            data-testid="vault-card-billing-select"
            className={INPUT_CLASS}
          >
            <option value="">Choose an address</option>
            {contacts.map((c) => {
              const dec = decodeVaultItemMeta(c);
              const sub =
                dec.kind === "contact"
                  ? [dec.data.fullName, dec.data.address, dec.data.city].filter(Boolean).join(" — ")
                  : c.label;
              return (
                <option key={c.id} value={c.id}>
                  {c.label}: {sub}
                </option>
              );
            })}
          </select>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Hints <span className="opacity-65">(Optional)</span>
          </label>
          <input
            type="text"
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder="e.g. Use for work purchases"
            data-testid="vault-card-hints"
            className={INPUT_CLASS}
          />
          <p className="text-[12px] text-foreground-subtle">Tell Bot when to use this entry</p>
        </div>

        <div className="flex items-start gap-2.5 rounded-xl bg-surface/70 px-3.5 py-2.5 text-[12.5px] leading-snug text-foreground-subtle">
          <Info className="mt-0.5 size-4 shrink-0 text-foreground-subtle" />
          <span>
            Upon input, we verify your card format locally and encrypt the card number &amp;
            security code in Android Keystore. Bots never see raw card numbers.
          </span>
        </div>
      </div>
    </VaultModalFrame>
  );
}

function CardDetailModal({
  item,
  contacts,
  saving,
  onClose,
  onSaveMeta,
  onDelete,
}: {
  item: BotVaultItem;
  contacts: BotVaultItem[];
  saving: boolean;
  onClose: () => void;
  onSaveMeta: (payload: Record<string, unknown>) => void;
  onDelete: () => void;
}) {
  const decoded = decodeVaultItemMeta(item);
  const card = decoded.kind === "card" ? decoded.data : null;
  const [nickname, setNickname] = useState(card?.nickname ?? "");
  const [notes, setNotes] = useState(card?.notes ?? "");
  const [billingAddressId, setBillingAddressId] = useState(card?.billingAddressId ?? "");

  const handleSave = () => {
    if (!card) return;
    const nextMeta: VaultCardMeta = {
      ...card,
      nickname: nickname.trim(),
      notes: notes.trim(),
      billingAddressId,
    };
    const label = nickname.trim()
      ? `${nickname.trim()} · ${formatCardBrandLabel(card.brand)} •••• ${card.last4}`
      : `${formatCardBrandLabel(card.brand)} •••• ${card.last4}`;
    onSaveMeta({
      id: item.id,
      label,
      kind: "card",
      allowedOrigin: "",
      hint: JSON.stringify(nextMeta),
    });
  };

  return (
    <VaultModalFrame
      title={item.label}
      leading={<VaultItemLeadingIcon item={item} size="xs" />}
      testId="vault-card-detail-modal"
      onClose={onClose}
      footer={
        <>
          <button
            type="button"
            disabled={saving}
            onClick={onDelete}
            className="rounded-full px-3 py-1.5 text-[13.5px] font-medium text-rose-600 transition-colors hover:bg-rose-500/10 dark:text-rose-400"
          >
            Remove
          </button>
          <div className="flex items-center gap-2">
            <button type="button" onClick={onClose} className={SECONDARY_PILL_BTN}>
              Cancel
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={handleSave}
              className={PRIMARY_BLUE_BTN}
            >
              Save
            </button>
          </div>
        </>
      }
    >
      <div className="space-y-4">
        <div className="divide-y divide-border/60 overflow-hidden rounded-2xl border border-border/75 bg-card">
          <div className="flex items-center gap-3 px-4 py-3">
            <span className="w-28 shrink-0 text-[13px] text-foreground-subtle">Card number</span>
            <span className="font-mono text-[14px] text-foreground">
              •••• •••• •••• {card?.last4 || "••••"}
            </span>
          </div>
          <div className="flex items-center gap-3 px-4 py-3">
            <span className="w-28 shrink-0 text-[13px] text-foreground-subtle">Expiry</span>
            <span className="text-[14px] text-foreground">{card?.expiry || "—"}</span>
          </div>
          <div className="flex items-center gap-3 px-4 py-3">
            <span className="w-28 shrink-0 text-[13px] text-foreground-subtle">Security code</span>
            <span className="font-mono text-[14px] text-foreground">•••</span>
          </div>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">Nickname</label>
          <input
            type="text"
            value={nickname}
            onChange={(e) => setNickname(e.target.value)}
            placeholder="e.g. Travel"
            className={INPUT_CLASS}
          />
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Billing address
          </label>
          <select
            value={billingAddressId}
            onChange={(e) => setBillingAddressId(e.target.value)}
            className={INPUT_CLASS}
          >
            <option value="">Choose an address</option>
            {contacts.map((c) => (
              <option key={c.id} value={c.id}>
                {c.label}
              </option>
            ))}
          </select>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">Hints</label>
          <input
            type="text"
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder="Tell Bot when to use this card"
            className={INPUT_CLASS}
          />
        </div>
      </div>
    </VaultModalFrame>
  );
}

/* ============================================================================
 * 4. New / Edit Contact Info Modal (With Live Address Autocomplete Dropdown!)
 * ============================================================================ */
function ContactFormModal({
  existing,
  saving,
  onClose,
  onSave,
  onDelete,
}: {
  existing?: BotVaultItem;
  saving: boolean;
  onClose: () => void;
  onSave: (payload: Record<string, unknown>) => void;
  onDelete?: () => void;
}) {
  const existingDecoded = existing ? decodeVaultItemMeta(existing) : null;
  const existingContact = existingDecoded?.kind === "contact" ? existingDecoded.data : null;

  const [fullName, setFullName] = useState(existingContact?.fullName ?? "");
  const [address, setAddress] = useState(existingContact?.address ?? "");
  const [address2, setAddress2] = useState(existingContact?.address2 ?? "");
  const [city, setCity] = useState(existingContact?.city ?? "");
  const [stateRegion, setStateRegion] = useState(existingContact?.state ?? "");
  const [country, setCountry] = useState(existingContact?.country ?? "");
  const [postalCode, setPostalCode] = useState(existingContact?.postalCode ?? "");
  const [phones, setPhones] = useState<string[]>(
    existingContact?.phones.length ? existingContact.phones : [""],
  );
  const [emails, setEmails] = useState<string[]>(
    existingContact?.emails.length ? existingContact.emails : [""],
  );
  const [label, setLabel] = useState(existing?.label ?? "");
  const [notes, setNotes] = useState(existingContact?.notes ?? "");

  const [suggestions, setSuggestions] = useState<AddressSuggestion[]>([]);
  const [addressFocused, setAddressFocused] = useState(false);

  // Debounced live address autocomplete (matches Grok Bot map-pin suggestions!)
  useEffect(() => {
    if (!addressFocused || address.trim().length < 3) {
      setSuggestions([]);
      return;
    }
    const ctrl = new AbortController();
    const timer = window.setTimeout(() => {
      void searchAddressSuggestions(address, ctrl.signal).then((list) => {
        if (!ctrl.signal.aborted) setSuggestions(list);
      });
    }, 320);
    return () => {
      window.clearTimeout(timer);
      ctrl.abort();
    };
  }, [address, addressFocused]);

  const canSubmit = Boolean(fullName.trim() || label.trim() || address.trim());

  const handleSubmit = () => {
    if (!canSubmit) return;
    const meta: VaultContactMeta = {
      v: 1,
      fullName: fullName.trim(),
      address: address.trim(),
      address2: address2.trim(),
      city: city.trim(),
      state: stateRegion.trim(),
      country: country.trim(),
      postalCode: postalCode.trim(),
      phones: phones.map((p) => p.trim()).filter(Boolean),
      emails: emails.map((em) => em.trim()).filter(Boolean),
      notes: notes.trim(),
    };
    const resolvedLabel = label.trim() || fullName.trim() || "Me";
    const payload: Record<string, unknown> = {
      label: resolvedLabel,
      kind: "contact",
      allowedOrigin: "",
      hint: JSON.stringify(meta),
    };
    if (existing) payload.id = existing.id;
    onSave(payload);
  };

  return (
    <VaultModalFrame
      title={existing ? "Edit contact info" : "New contact info"}
      testId="vault-contact-form-modal"
      onClose={onClose}
      footer={
        <>
          {existing && onDelete ? (
            <button
              type="button"
              disabled={saving}
              onClick={onDelete}
              className="rounded-full bg-rose-500/10 px-3.5 py-1.5 text-[13.5px] font-medium text-rose-600 transition-colors hover:bg-rose-500/18 dark:text-rose-400"
            >
              Remove
            </button>
          ) : (
            <span />
          )}
          <div className="flex items-center gap-2">
            <button type="button" onClick={onClose} className={SECONDARY_PILL_BTN}>
              Cancel
            </button>
            <button
              type="button"
              disabled={!canSubmit || saving}
              data-testid="vault-save-contact-btn"
              onClick={handleSubmit}
              className={PRIMARY_BLUE_BTN}
            >
              {saving ? "Saving…" : "Save contact info"}
            </button>
          </div>
        </>
      }
    >
      <div className="space-y-3.5">
        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">Full name</label>
          <input
            type="text"
            value={fullName}
            onChange={(e) => setFullName(e.target.value)}
            placeholder="Tran Chau Thinh"
            data-testid="vault-contact-fullname"
            className={INPUT_CLASS}
          />
        </div>

        {/* Address with live Map-Pin Autocomplete Dropdown */}
        <div className="relative space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">Address</label>
          <input
            type="text"
            value={address}
            onFocus={() => setAddressFocused(true)}
            onBlur={() => window.setTimeout(() => setAddressFocused(false), 180)}
            onChange={(e) => setAddress(e.target.value)}
            placeholder="Street address"
            data-testid="vault-contact-address"
            className={INPUT_CLASS}
          />
          {addressFocused && suggestions.length > 0 ? (
            <div
              data-testid="vault-address-suggestions"
              className="absolute right-0 left-0 z-30 mt-1 overflow-hidden rounded-2xl border border-border/80 bg-card shadow-[0_12px_32px_rgba(0,0,0,0.2)]"
            >
              {suggestions.map((s) => (
                <button
                  key={s.id}
                  type="button"
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    setAddress(s.address || s.primary);
                    if (s.city) setCity(s.city);
                    if (s.state) setStateRegion(s.state);
                    if (s.country) setCountry(s.country);
                    if (s.postalCode) setPostalCode(s.postalCode);
                    setSuggestions([]);
                    setAddressFocused(false);
                  }}
                  className="flex w-full items-start gap-2.5 px-3.5 py-2.5 text-left transition-colors hover:bg-surface"
                >
                  <MapPin className="mt-0.5 size-4 shrink-0 text-foreground-subtle" />
                  <div className="min-w-0">
                    <div className="truncate text-[13.5px] font-medium text-foreground">
                      {s.primary}
                    </div>
                    {s.secondary ? (
                      <div className="truncate text-[11.5px] text-foreground-subtle">
                        {s.secondary}
                      </div>
                    ) : null}
                  </div>
                </button>
              ))}
            </div>
          ) : null}
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Address line 2
          </label>
          <input
            type="text"
            value={address2}
            onChange={(e) => setAddress2(e.target.value)}
            placeholder="Apt, suite, floor (Optional)"
            className={INPUT_CLASS}
          />
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">City</label>
            <input
              type="text"
              value={city}
              onChange={(e) => setCity(e.target.value)}
              data-testid="vault-contact-city"
              className={INPUT_CLASS}
            />
          </div>
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">
              State or region
            </label>
            <input
              type="text"
              value={stateRegion}
              onChange={(e) => setStateRegion(e.target.value)}
              className={INPUT_CLASS}
            />
          </div>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">Country</label>
            <select
              value={country}
              onChange={(e) => setCountry(e.target.value)}
              data-testid="vault-contact-country"
              className={INPUT_CLASS}
            >
              <option value="">Select country</option>
              {country && !VAULT_COUNTRIES.includes(country) ? (
                <option value={country}>{country}</option>
              ) : null}
              {VAULT_COUNTRIES.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
          </div>
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">
              ZIP or postal code
            </label>
            <input
              type="text"
              value={postalCode}
              onChange={(e) => setPostalCode(e.target.value)}
              className={INPUT_CLASS}
            />
          </div>
        </div>

        {/* Multi-Phone */}
        <div className="space-y-2">
          <label className="block text-[13px] font-medium text-foreground-subtle">Phone</label>
          {phones.map((ph, idx) => (
            <div key={idx} className="relative flex items-center">
              <input
                type="tel"
                value={ph}
                onChange={(e) =>
                  setPhones((prev) => prev.map((v, i) => (i === idx ? e.target.value : v)))
                }
                placeholder="+84..."
                data-testid={`vault-contact-phone-${idx}`}
                className={`${INPUT_CLASS} ${phones.length > 1 ? "pr-9" : ""}`}
              />
              {phones.length > 1 ? (
                <button
                  type="button"
                  aria-label="Remove phone"
                  onClick={() => setPhones((prev) => prev.filter((_, i) => i !== idx))}
                  className="absolute right-2.5 flex size-6 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface"
                >
                  <X className="size-3.5" />
                </button>
              ) : null}
            </div>
          ))}
          <button
            type="button"
            onClick={() => setPhones((prev) => [...prev, ""])}
            className="text-[12.5px] font-medium text-foreground hover:text-[#2563EB]"
          >
            Add phone
          </button>
        </div>

        {/* Multi-Email */}
        <div className="space-y-2">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Email address
          </label>
          {emails.map((em, idx) => (
            <div key={idx} className="relative flex items-center">
              <input
                type="email"
                value={em}
                onChange={(e) =>
                  setEmails((prev) => prev.map((v, i) => (i === idx ? e.target.value : v)))
                }
                placeholder="name@example.com"
                data-testid={`vault-contact-email-${idx}`}
                className={`${INPUT_CLASS} ${emails.length > 1 ? "pr-9" : ""}`}
              />
              {emails.length > 1 ? (
                <button
                  type="button"
                  aria-label="Remove email"
                  onClick={() => setEmails((prev) => prev.filter((_, i) => i !== idx))}
                  className="absolute right-2.5 flex size-6 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface"
                >
                  <X className="size-3.5" />
                </button>
              ) : null}
            </div>
          ))}
          <button
            type="button"
            onClick={() => setEmails((prev) => [...prev, ""])}
            className="text-[12.5px] font-medium text-foreground hover:text-[#2563EB]"
          >
            Add email
          </button>
        </div>

        <div className="grid grid-cols-2 gap-3">
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">Label</label>
            <input
              type="text"
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              placeholder="e.g. Me, Home"
              data-testid="vault-contact-label"
              className={INPUT_CLASS}
            />
          </div>
          <div className="space-y-1.5">
            <label className="block text-[13px] font-medium text-foreground-subtle">Hints</label>
            <input
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="When to use"
              className={INPUT_CLASS}
            />
            <p className="text-[11.5px] text-foreground-subtle">Tell Bot when to use this entry</p>
          </div>
        </div>
      </div>
    </VaultModalFrame>
  );
}

/* ============================================================================
 * 5. New / Edit Environment Secret Modal (Auto-Injected in Shell + Origin-Locked API)
 * ============================================================================ */
function EnvSecretFormModal({
  existing,
  saving,
  onClose,
  onSave,
  onDelete,
}: {
  existing?: BotVaultItem;
  saving: boolean;
  onClose: () => void;
  onSave: (payload: Record<string, unknown>) => void;
  onDelete?: () => void;
}) {
  const existingDecoded = existing ? decodeVaultItemMeta(existing) : null;
  const existingEnv = existingDecoded?.kind === "env_secret" ? existingDecoded.data : null;

  const [varName, setVarName] = useState(existingEnv?.envVarName ?? existing?.label ?? "");
  const [displayLabel, setDisplayLabel] = useState(existingEnv?.displayLabel ?? "");
  const [secretValue, setSecretValue] = useState("");
  const [allowedOrigin, setAllowedOrigin] = useState(existing?.allowedOrigin ?? "");
  const [notes, setNotes] = useState(existingEnv?.notes ?? "");

  const normalizedVar = varName.trim().toUpperCase().replace(/[^A-Z0-9_]/g, "_");
  const varValid = isValidEnvVarName(normalizedVar);
  const canSubmit = varValid && (Boolean(existing) || secretValue.length > 0);

  const handleSubmit = () => {
    if (!canSubmit) return;
    const meta: VaultEnvSecretMeta = {
      v: 1,
      envVarName: normalizedVar,
      displayLabel: displayLabel.trim(),
      notes: notes.trim(),
    };
    const payload: Record<string, unknown> = {
      label: normalizedVar,
      kind: "env_secret",
      allowedOrigin: allowedOrigin.trim(),
      hint: JSON.stringify(meta),
    };
    if (existing) payload.id = existing.id;
    if (secretValue.length > 0) payload.secretValue = secretValue;
    onSave(payload);
  };

  return (
    <VaultModalFrame
      title={existing ? `Edit ${existing.label}` : "New environment secret"}
      testId="vault-env-form-modal"
      onClose={onClose}
      footer={
        <>
          {existing && onDelete ? (
            <button
              type="button"
              disabled={saving}
              onClick={onDelete}
              className="rounded-full px-3 py-1.5 text-[13.5px] font-medium text-rose-600 transition-colors hover:bg-rose-500/10 dark:text-rose-400"
            >
              Remove
            </button>
          ) : (
            <span />
          )}
          <div className="flex items-center gap-2">
            <button type="button" onClick={onClose} className={SECONDARY_PILL_BTN}>
              Cancel
            </button>
            <button
              type="button"
              disabled={!canSubmit || saving}
              data-testid="vault-save-env-btn"
              onClick={handleSubmit}
              className={PRIMARY_BLUE_BTN}
            >
              {saving ? "Saving…" : "Save secret"}
            </button>
          </div>
        </>
      }
    >
      <div className="space-y-4">
        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Environment variable name
          </label>
          <input
            type="text"
            value={varName}
            onChange={(e) => setVarName(e.target.value.toUpperCase().replace(/\s+/g, "_"))}
            placeholder="OPENAI_API_KEY"
            data-testid="vault-env-name"
            className={`${INPUT_CLASS} font-mono`}
          />
          <p className="text-[12px] text-foreground-subtle">
            Uppercase letters, numbers, and underscores
          </p>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Label <span className="opacity-65">(Optional)</span>
          </label>
          <input
            type="text"
            value={displayLabel}
            onChange={(e) => setDisplayLabel(e.target.value)}
            placeholder="My API key"
            data-testid="vault-env-label"
            className={INPUT_CLASS}
          />
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Secret value
          </label>
          <input
            type="password"
            value={secretValue}
            onChange={(e) => setSecretValue(e.target.value)}
            placeholder={existing ? "••••••••••••••" : ""}
            data-testid="vault-env-secret"
            className={`${INPUT_CLASS} font-mono`}
          />
          <p className="text-[12px] text-foreground-subtle">
            {existing
              ? "Leave blank to keep the saved value"
              : "You can't view this secret after you save it"}
          </p>
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Allowed HTTPS origin <span className="opacity-65">(Optional, for API calls)</span>
          </label>
          <input
            type="text"
            value={allowedOrigin}
            onChange={(e) => setAllowedOrigin(e.target.value)}
            placeholder="https://api.openai.com"
            data-testid="vault-env-origin"
            className={INPUT_CLASS}
          />
        </div>

        <div className="space-y-1.5">
          <label className="block text-[13px] font-medium text-foreground-subtle">
            Hints <span className="opacity-65">(Optional)</span>
          </label>
          <input
            type="text"
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder="Tell Bot when to use this entry"
            data-testid="vault-env-hints"
            className={INPUT_CLASS}
          />
        </div>

        {!existing ? (
          <div className="flex items-start gap-2.5 rounded-xl bg-surface/70 px-3.5 py-2.5 text-[12.5px] leading-snug text-foreground-subtle">
            <Info className="mt-0.5 size-4 shrink-0 text-foreground-subtle" />
            <span>
              AndroidCode Bots can use this secret as an environment variable (
              <code className="font-mono">${normalizedVar || "VAR"}</code>) in shell commands —
              automatically redacted from output.
            </span>
          </div>
        ) : null}
      </div>
    </VaultModalFrame>
  );
}

/* ============================================================================
 * 6. Import from CSV Modal (1Password, Chrome, Edge, Safari, Firefox, Bitwarden, LastPass)
 * ============================================================================ */
function ImportCsvModal({
  existingItems,
  onClose,
  onImported,
}: {
  existingItems: BotVaultItem[];
  onClose: () => void;
  onImported: (importedCount: number) => Promise<void>;
}) {
  const [rows, setRows] = useState<ParsedCsvVaultRow[] | null>(null);
  const [fileName, setFileName] = useState("");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const readyRows = useMemo(() => (rows ?? []).filter((r) => r.status === "ready"), [rows]);
  const dupCount = useMemo(() => (rows ?? []).filter((r) => r.status === "duplicate").length, [rows]);
  const errCount = useMemo(() => (rows ?? []).filter((r) => r.status === "error").length, [rows]);

  const handleFileSelected = async (file: File | undefined) => {
    if (!file) return;
    setErrorMsg(null);
    if (file.size > 5 * 1024 * 1024) {
      setErrorMsg("CSV file must be under 5 MB.");
      return;
    }
    try {
      const text = await file.text();
      const parsed = parsePasswordManagerCsv(text, existingItems);
      if (parsed.length === 0) {
        setErrorMsg("No recognizable login or card rows were found in this CSV.");
        return;
      }
      setFileName(file.name);
      setRows(parsed);
    } catch {
      setErrorMsg("Could not read CSV file on-device.");
    }
  };

  const handleConfirmImport = async () => {
    if (readyRows.length === 0) return;
    setImporting(true);
    let count = 0;
    try {
      for (const row of readyRows) {
        if (!row.savePayload) continue;
        await botsApi.saveVaultItem(row.savePayload);
        count += 1;
      }
      await onImported(count);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Failed to import some entries");
    } finally {
      setImporting(false);
    }
  };

  return (
    <VaultModalFrame
      title="Import from CSV"
      testId="vault-import-csv-modal"
      onClose={onClose}
      footer={
        <>
          <span />
          <div className="flex items-center gap-2">
            <button type="button" onClick={onClose} className={SECONDARY_PILL_BTN}>
              Cancel
            </button>
            {rows === null ? (
              <button
                type="button"
                data-testid="vault-choose-csv-btn"
                onClick={() => fileRef.current?.click()}
                className={PRIMARY_BLUE_BTN}
              >
                Choose CSV file
              </button>
            ) : (
              <button
                type="button"
                disabled={readyRows.length === 0 || importing}
                data-testid="vault-confirm-import-btn"
                onClick={() => void handleConfirmImport()}
                className={PRIMARY_BLUE_BTN}
              >
                {importing
                  ? "Importing…"
                  : `Import ${readyRows.length} item${readyRows.length === 1 ? "" : "s"}`}
              </button>
            )}
          </div>
        </>
      }
    >
      <input
        ref={fileRef}
        type="file"
        accept=".csv,text/csv,text/plain"
        data-testid="vault-csv-file-input"
        className="hidden"
        onChange={(e) => {
          void handleFileSelected(e.target.files?.[0]);
          e.target.value = "";
        }}
      />

      {rows === null ? (
        <div className="space-y-3 text-[13.5px] leading-relaxed text-foreground-subtle">
          <p>
            Import logins from a CSV file exported by 1Password, Chrome, Edge, Safari, Apple
            Passwords, Firefox, Bitwarden, or LastPass
          </p>
          <p>Cards come along from LastPass exports</p>
          <p>The file is read on this device and never uploaded (max 5 MB)</p>
          <p>You can&apos;t view passwords after you import them</p>
          {errorMsg ? (
            <div className="flex items-center gap-2 rounded-xl border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-[12.5px] text-rose-600 dark:text-rose-400">
              <AlertCircle className="size-4 shrink-0" />
              <span>{errorMsg}</span>
            </div>
          ) : null}
        </div>
      ) : (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-surface/75 px-3.5 py-2.5 text-[12.5px]">
            <span className="truncate font-medium text-foreground">{fileName}</span>
            <div className="flex items-center gap-2">
              <span className="rounded-full bg-emerald-500/12 px-2 py-0.5 font-medium text-emerald-600 dark:text-emerald-400">
                {readyRows.length} ready
              </span>
              {dupCount > 0 ? (
                <span className="rounded-full bg-surface px-2 py-0.5 text-foreground-subtle">
                  {dupCount} skipped
                </span>
              ) : null}
              {errCount > 0 ? (
                <span className="rounded-full bg-rose-500/12 px-2 py-0.5 text-rose-600 dark:text-rose-400">
                  {errCount} invalid
                </span>
              ) : null}
            </div>
          </div>

          <div className="max-h-56 divide-y divide-border/55 overflow-y-auto rounded-2xl border border-border/75 bg-card">
            {rows.slice(0, 60).map((r) => (
              <div
                key={r.rowIndex}
                className="flex items-center justify-between gap-3 px-3.5 py-2.5 text-[13px]"
              >
                <div className="min-w-0">
                  <div className="truncate font-medium text-foreground">{r.title}</div>
                  <div className="truncate text-[11.5px] text-foreground-subtle">
                    {r.reason || r.subtitle}
                  </div>
                </div>
                {r.status === "ready" ? (
                  <Check className="size-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
                ) : (
                  <span className="shrink-0 text-[11px] font-medium text-foreground-subtle">
                    {r.status === "duplicate" ? "Exists" : "Skipped"}
                  </span>
                )}
              </div>
            ))}
          </div>

          <p className="text-[11.5px] text-foreground-subtle">
            Remember to delete your unencrypted CSV export after importing.
          </p>
        </div>
      )}
    </VaultModalFrame>
  );
}
