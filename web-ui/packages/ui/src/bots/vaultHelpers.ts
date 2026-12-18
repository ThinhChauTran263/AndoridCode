/**
 * Pure utilities for AndroidCode Vault:
 * - Structured metadata codec (stored cleanly in `BotVaultItem.hint` JSON envelope)
 * - Domain normalization, registrable domain matching ("Fills on google.com and its subdomains"),
 *   and official brand icon resolution
 * - Payment card formatting, network detection & Luhn check
 * - On-device RFC-4180 CSV parser (1Password, Chrome, Edge, Safari, Apple Passwords, Firefox, Bitwarden, LastPass)
 * - Confirm purchases preference persistence
 * - Debounced OpenStreetMap Photon address autocomplete (with graceful offline fallback)
 * - Native In-App Browser mediated Keystore Auto-Fill launcher
 */
import { useEffect, useState } from "react";
import type { BotVaultItem } from "./botsRpc.js";

export type VaultCategoryFilter = "all" | "login" | "card" | "contact" | "env_secret";
export type VaultPurchaseConfirmMode = "always_ask" | "over_25" | "over_100";

export interface VaultLoginMeta {
  v: 1;
  websites: string[];
  username: string;
  notes: string;
  generatedByVault?: boolean;
}

export interface VaultCardMeta {
  v: 1;
  brand: "visa" | "mastercard" | "amex" | "discover" | "jcb" | "card";
  last4: string;
  expiry: string;
  cardholderName: string;
  nickname: string;
  billingAddressId: string;
  notes: string;
}

export interface VaultContactMeta {
  v: 1;
  fullName: string;
  address: string;
  address2: string;
  city: string;
  state: string;
  country: string;
  postalCode: string;
  phones: string[];
  emails: string[];
  notes: string;
}

export interface VaultEnvSecretMeta {
  v: 1;
  envVarName: string;
  displayLabel: string;
  notes: string;
}

export type DecodedVaultMeta =
  | { kind: "login"; data: VaultLoginMeta }
  | { kind: "card"; data: VaultCardMeta }
  | { kind: "contact"; data: VaultContactMeta }
  | { kind: "env_secret"; data: VaultEnvSecretMeta };

export function normalizeVaultKind(kind: BotVaultItem["kind"]): "login" | "card" | "contact" | "env_secret" {
  if (kind === "login") return "login";
  if (kind === "card") return "card";
  if (kind === "contact") return "contact";
  return "env_secret";
}

function tryParseJsonObj(raw: string): Record<string, unknown> | null {
  const trimmed = (raw || "").trim();
  if (!trimmed.startsWith("{") || !trimmed.endsWith("}")) return null;
  try {
    const parsed = JSON.parse(trimmed) as unknown;
    return parsed && typeof parsed === "object" && !Array.isArray(parsed)
      ? (parsed as Record<string, unknown>)
      : null;
  } catch {
    return null;
  }
}

export function decodeVaultItemMeta(item: BotVaultItem): DecodedVaultMeta {
  const obj = tryParseJsonObj(item.hint);
  const normKind = normalizeVaultKind(item.kind);
  const plainNotes = obj ? String(obj.notes ?? "").trim() : (item.hint || "").trim();

  if (normKind === "login") {
    const rawSites = Array.isArray(obj?.websites)
      ? (obj?.websites as unknown[]).map((s) => String(s ?? "").trim()).filter(Boolean)
      : [];
    if (rawSites.length === 0) {
      if (item.allowedOrigin) rawSites.push(item.allowedOrigin);
      else if (item.label) rawSites.push(normalizeWebsiteUrl(item.label));
    }
    return {
      kind: "login",
      data: {
        v: 1,
        websites: rawSites,
        username: String(obj?.username ?? "").trim(),
        notes: plainNotes,
        generatedByVault: Boolean(obj?.generatedByVault),
      },
    };
  }

  if (normKind === "card") {
    const brandRaw = String(obj?.brand ?? "card").toLowerCase();
    const brand =
      brandRaw === "visa" ||
      brandRaw === "mastercard" ||
      brandRaw === "amex" ||
      brandRaw === "discover" ||
      brandRaw === "jcb"
        ? brandRaw
        : "card";
    return {
      kind: "card",
      data: {
        v: 1,
        brand,
        last4: String(obj?.last4 ?? "••••").trim(),
        expiry: String(obj?.expiry ?? "").trim(),
        cardholderName: String(obj?.cardholderName ?? "").trim(),
        nickname: String(obj?.nickname ?? "").trim(),
        billingAddressId: String(obj?.billingAddressId ?? "").trim(),
        notes: plainNotes,
      },
    };
  }

  if (normKind === "contact") {
    const phones = Array.isArray(obj?.phones)
      ? (obj?.phones as unknown[]).map((s) => String(s ?? "").trim()).filter(Boolean)
      : obj?.phone
        ? [String(obj.phone).trim()]
        : [];
    const emails = Array.isArray(obj?.emails)
      ? (obj?.emails as unknown[]).map((s) => String(s ?? "").trim()).filter(Boolean)
      : obj?.email
        ? [String(obj.email).trim()]
        : [];
    return {
      kind: "contact",
      data: {
        v: 1,
        fullName: String(obj?.fullName ?? "").trim(),
        address: String(obj?.address ?? "").trim(),
        address2: String(obj?.address2 ?? "").trim(),
        city: String(obj?.city ?? "").trim(),
        state: String(obj?.state ?? "").trim(),
        country: String(obj?.country ?? "").trim(),
        postalCode: String(obj?.postalCode ?? "").trim(),
        phones,
        emails,
        notes: plainNotes,
      },
    };
  }

  return {
    kind: "env_secret",
    data: {
      v: 1,
      envVarName: String(obj?.envVarName ?? item.label ?? "").trim(),
      displayLabel: String(obj?.displayLabel ?? "").trim(),
      notes: plainNotes,
    },
  };
}

export function normalizeWebsiteUrl(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return `https://${trimmed}`;
}

export function extractDomainHost(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  try {
    const parsed = new URL(normalizeWebsiteUrl(trimmed));
    return parsed.hostname.replace(/\.$/, "").toLowerCase();
  } catch {
    const firstSeg = trimmed.replace(/^https?:\/\//i, "").split(/[/?#]/)[0] ?? "";
    const hostOnly = firstSeg.split(":")[0] ?? "";
    return hostOnly.replace(/\.$/, "").toLowerCase();
  }
}

const MULTI_PART_TLDS = new Set([
  "co.uk",
  "org.uk",
  "ac.uk",
  "com.vn",
  "net.vn",
  "org.vn",
  "edu.vn",
  "gov.vn",
  "com.au",
  "net.au",
  "co.jp",
  "ne.jp",
  "or.jp",
  "co.kr",
  "com.sg",
  "com.br",
  "com.mx",
  "com.tw",
  "com.hk",
  "co.in",
  "co.nz",
]);

export function registrableDomain(hostOrUrl: string): string {
  const host = extractDomainHost(hostOrUrl);
  if (!host) return "";
  const parts = host.split(".").filter(Boolean);
  if (parts.length <= 2) return parts.join(".");
  const last2 = `${parts[parts.length - 2]}.${parts[parts.length - 1]}`;
  if (MULTI_PART_TLDS.has(last2) && parts.length >= 3) {
    return `${parts[parts.length - 3]}.${last2}`;
  }
  return last2;
}

const DOMAIN_BRAND_MAP: Array<[RegExp, string]> = [
  [/google\.com|gmail\.com|youtube\.com/i, "google"],
  [/facebook\.com|fb\.com|messenger\.com/i, "facebook"],
  [/instagram\.com/i, "instagram"],
  [/github\.com/i, "github"],
  [/microsoft\.com|live\.com|outlook\.com|office\.com/i, "microsoft"],
  [/stripe\.com|link\.com/i, "stripe"],
  [/paypal\.com/i, "paypal"],
  [/linkedin\.com/i, "linkedin"],
  [/slack\.com/i, "slack"],
  [/notion\.so|notion\.site/i, "notion"],
  [/discord\.com|discord\.gg/i, "discord"],
  [/telegram\.org|t\.me/i, "telegram"],
  [/whatsapp\.com/i, "whatsapp"],
  [/zalo\.me|zalo\.vn/i, "zalo"],
  [/figma\.com/i, "figma"],
  [/cloudflare\.com/i, "cloudflare"],
  [/vercel\.com/i, "vercel"],
  [/supabase\.com/i, "supabase"],
  [/reddit\.com/i, "reddit"],
  [/spotify\.com/i, "spotify"],
  [/dropbox\.com/i, "dropbox"],
  [/canva\.com/i, "canva"],
  [/huggingface\.co/i, "huggingface"],
  [/atlassian\.com|jira\.com/i, "atlassian"],
  [/linear\.app/i, "linear"],
  [/hubspot\.com/i, "hubspot"],
  [/airtable\.com/i, "airtable"],
  [/asana\.com/i, "asana"],
  [/datadoghq\.com/i, "datadog"],
  [/sentry\.io/i, "sentry"],
  [/netlify\.com/i, "netlify"],
  [/zapier\.com/i, "zapier"],
];

export function resolveDomainBrandIconKey(siteOrHost: string): string | null {
  const host = extractDomainHost(siteOrHost);
  if (!host) return null;
  for (const [pattern, key] of DOMAIN_BRAND_MAP) {
    if (pattern.test(host)) return key;
  }
  return null;
}

export function isValidEnvVarName(raw: string): boolean {
  return /^[A-Z][A-Z0-9_]{1,63}$/.test(raw.trim());
}

export function detectCardBrand(
  rawNumber: string,
): "visa" | "mastercard" | "amex" | "discover" | "jcb" | "card" {
  const digits = rawNumber.replace(/\D/g, "");
  if (/^4/.test(digits)) return "visa";
  if (/^(5[1-5]|222[1-9]|22[3-9]\d|2[3-6]\d{2}|27[01]\d|2720)/.test(digits)) return "mastercard";
  if (/^3[47]/.test(digits)) return "amex";
  if (/^(6011|65|64[4-9])/.test(digits)) return "discover";
  if (/^35(2[89]|[3-8]\d)/.test(digits)) return "jcb";
  return "card";
}

export function formatCardBrandLabel(brand: VaultCardMeta["brand"]): string {
  switch (brand) {
    case "visa":
      return "Visa";
    case "mastercard":
      return "Mastercard";
    case "amex":
      return "Amex";
    case "discover":
      return "Discover";
    case "jcb":
      return "JCB";
    default:
      return "Card";
  }
}

export function formatCardNumber(raw: string): string {
  const digits = raw.replace(/\D/g, "").slice(0, 19);
  const brand = detectCardBrand(digits);
  if (brand === "amex") {
    const p1 = digits.slice(0, 4);
    const p2 = digits.slice(4, 10);
    const p3 = digits.slice(10, 15);
    return [p1, p2, p3].filter(Boolean).join(" ");
  }
  return digits.replace(/(\d{4})(?=\d)/g, "$1 ");
}

export function formatCardExpiry(raw: string): string {
  const digits = raw.replace(/\D/g, "").slice(0, 4);
  if (digits.length <= 2) return digits;
  return `${digits.slice(0, 2)} / ${digits.slice(2)}`;
}

export function luhnCheck(rawNumber: string): boolean {
  const digits = rawNumber.replace(/\D/g, "");
  if (digits.length < 13 || digits.length > 19) return false;
  let sum = 0;
  let doubleNext = false;
  for (let i = digits.length - 1; i >= 0; i -= 1) {
    let n = Number(digits[i]);
    if (doubleNext) {
      n *= 2;
      if (n > 9) n -= 9;
    }
    sum += n;
    doubleNext = !doubleNext;
  }
  return sum % 10 === 0;
}

/** Purchase confirmation setting stored cleanly in localStorage with live hook subscription. */
const PURCHASE_CONFIRM_KEY = "androidcode.vault.confirmPurchases";
const PURCHASE_CONFIRM_EVENT = "androidcode:vault-prefs-changed";

export function readVaultPurchaseConfirmPref(): VaultPurchaseConfirmMode {
  try {
    const raw = window.localStorage.getItem(PURCHASE_CONFIRM_KEY);
    if (raw === "over_25" || raw === "over_100") return raw;
  } catch {
    // Ignore storage read errors
  }
  return "always_ask";
}

export function saveVaultPurchaseConfirmPref(mode: VaultPurchaseConfirmMode): void {
  try {
    window.localStorage.setItem(PURCHASE_CONFIRM_KEY, mode);
    window.dispatchEvent(new Event(PURCHASE_CONFIRM_EVENT));
  } catch {
    // Ignore storage write errors
  }
}

export function useVaultPurchaseConfirmPref(): VaultPurchaseConfirmMode {
  const [mode, setMode] = useState<VaultPurchaseConfirmMode>(() => readVaultPurchaseConfirmPref());
  useEffect(() => {
    const sync = () => setMode(readVaultPurchaseConfirmPref());
    window.addEventListener(PURCHASE_CONFIRM_EVENT, sync);
    return () => window.removeEventListener(PURCHASE_CONFIRM_EVENT, sync);
  }, []);
  return mode;
}

/** Launches a Vault Login entry directly inside AndroidCode's In-App Browser with Keystore Auto-Fill armed. */
export function launchVaultLoginInBrowser(item: BotVaultItem): boolean {
  const decoded = decodeVaultItemMeta(item);
  if (decoded.kind !== "login") return false;
  const primarySite = decoded.data.websites[0] || item.allowedOrigin || item.label;
  const targetUrl = normalizeWebsiteUrl(primarySite);
  if (!targetUrl) return false;
  const allowedDomains = decoded.data.websites
    .map((s) => extractDomainHost(s))
    .filter(Boolean);
  if (allowedDomains.length === 0) {
    const fallbackHost = extractDomainHost(targetUrl);
    if (fallbackHost) allowedDomains.push(fallbackHost);
  }
  const payload = {
    vaultId: item.id,
    keystoreRef: `vault.${item.id}`,
    kind: "login",
    label: item.label,
    allowedDomains,
    username: decoded.data.username,
    requiresConfirmation: false,
  };
  const win = window as unknown as {
    AndroidCodeBridge?: {
      openNativePreviewWithVault?: (url?: string, vaultJson?: string) => void;
      openNativePreview?: (url?: string) => void;
    };
  };
  if (win.AndroidCodeBridge?.openNativePreviewWithVault) {
    win.AndroidCodeBridge.openNativePreviewWithVault(targetUrl, JSON.stringify(payload));
    return true;
  }
  if (win.AndroidCodeBridge?.openNativePreview) {
    win.AndroidCodeBridge.openNativePreview(targetUrl);
    return true;
  }
  window.open(targetUrl, "_blank", "noopener,noreferrer");
  return true;
}

/** RFC-4180 on-device CSV parser supporting 1Password, Chrome, Edge, Safari, Apple Passwords, Firefox, Bitwarden, LastPass. */
export interface ParsedCsvVaultRow {
  rowIndex: number;
  kind: "login" | "card";
  title: string;
  subtitle: string;
  status: "ready" | "duplicate" | "error";
  reason?: string;
  savePayload?: Record<string, unknown>;
}

function parseRfc4180Csv(text: string): string[][] {
  const clean = text.replace(/^\uFEFF/, "");
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let inQuotes = false;

  for (let i = 0; i < clean.length; i += 1) {
    const ch = clean[i];
    if (inQuotes) {
      if (ch === '"') {
        if (clean[i + 1] === '"') {
          field += '"';
          i += 1;
        } else {
          inQuotes = false;
        }
      } else {
        field += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === ",") {
      row.push(field);
      field = "";
    } else if (ch === "\r" || ch === "\n") {
      if (ch === "\r" && clean[i + 1] === "\n") i += 1;
      row.push(field);
      if (row.some((cell) => cell.trim() !== "")) {
        rows.push(row);
      }
      row = [];
      field = "";
    } else {
      field += ch;
    }
  }
  if (field.length > 0 || row.length > 0) {
    row.push(field);
    if (row.some((cell) => cell.trim() !== "")) {
      rows.push(row);
    }
  }
  return rows;
}

export function parsePasswordManagerCsv(
  csvText: string,
  existingItems: BotVaultItem[],
): ParsedCsvVaultRow[] {
  const table = parseRfc4180Csv(csvText);
  const headerRow = table[0];
  if (table.length < 2 || !headerRow) return [];

  const headers = headerRow.map((h) => h.trim().toLowerCase().replace(/[\s_-]+/g, ""));
  const colIdx = (aliases: string[]): number => {
    for (const a of aliases) {
      const idx = headers.indexOf(a);
      if (idx >= 0) return idx;
    }
    return -1;
  };

  const iUrl = colIdx(["url", "website", "loginuri", "origin", "hostname", "uri", "webaddress"]);
  const iUser = colIdx(["username", "loginusername", "email", "user", "login"]);
  const iPass = colIdx(["password", "loginpassword", "pass"]);
  const iTitle = colIdx(["name", "title", "label"]);
  const iNotes = colIdx(["notes", "extra", "note", "comments"]);
  // LastPass card columns
  const iCardNum = colIdx(["ccnum", "cardnumber", "number"]);
  const iCardExp = colIdx(["expdate", "expiry", "expiration"]);
  const iCardCvv = colIdx(["cvv", "securitycode", "csc"]);

  const existingLoginKeys = new Set<string>();
  const existingCardLast4s = new Set<string>();
  for (const item of existingItems) {
    const dec = decodeVaultItemMeta(item);
    if (dec.kind === "login") {
      const host = extractDomainHost(dec.data.websites[0] || item.allowedOrigin || item.label);
      existingLoginKeys.add(`${host}::${dec.data.username.toLowerCase()}`);
    } else if (dec.kind === "card") {
      existingCardLast4s.add(dec.data.last4);
    }
  }

  const out: ParsedCsvVaultRow[] = [];
  for (let r = 1; r < table.length; r += 1) {
    const cells = table[r] ?? [];
    const get = (idx: number) => (idx >= 0 && idx < cells.length ? (cells[idx] ?? "").trim() : "");

    const rawCardNum = get(iCardNum).replace(/\D/g, "");
    if (rawCardNum.length >= 13 && rawCardNum.length <= 19) {
      const last4 = rawCardNum.slice(-4);
      const brand = detectCardBrand(rawCardNum);
      const title = get(iTitle) || `${formatCardBrandLabel(brand)} •••• ${last4}`;
      const expiry = get(iCardExp);
      const cvv = get(iCardCvv);
      if (existingCardLast4s.has(last4)) {
        out.push({
          rowIndex: r,
          kind: "card",
          title,
          subtitle: `•••• ${last4}`,
          status: "duplicate",
          reason: "Already in Vault",
        });
        continue;
      }
      const meta: VaultCardMeta = {
        v: 1,
        brand,
        last4,
        expiry,
        cardholderName: "",
        nickname: get(iTitle),
        billingAddressId: "",
        notes: get(iNotes),
      };
      out.push({
        rowIndex: r,
        kind: "card",
        title,
        subtitle: `•••• ${last4}${expiry ? ` · ${expiry}` : ""}`,
        status: "ready",
        savePayload: {
          label: title,
          kind: "card",
          allowedOrigin: "",
          hint: JSON.stringify(meta),
          secretValue: JSON.stringify({ number: rawCardNum, cvv, expiry }),
        },
      });
      existingCardLast4s.add(last4);
      continue;
    }

    const rawUrl = get(iUrl);
    const username = get(iUser);
    const password = get(iPass);
    const title = get(iTitle);
    const notes = get(iNotes);

    const isHttpUrl =
      rawUrl.length > 0 &&
      (/^https?:\/\//i.test(rawUrl) || (!rawUrl.includes("://") && rawUrl.includes(".")));
    const host = isHttpUrl ? extractDomainHost(rawUrl) : "";

    if (!host) {
      out.push({
        rowIndex: r,
        kind: "login",
        title: title || rawUrl || `Row ${r}`,
        subtitle: username || "Invalid website",
        status: "error",
        reason: "Website must be a valid https:// domain",
      });
      continue;
    }
    if (!password) {
      out.push({
        rowIndex: r,
        kind: "login",
        title: host,
        subtitle: username || "Missing password",
        status: "error",
        reason: "Missing password",
      });
      continue;
    }
    const dedupKey = `${host}::${username.toLowerCase()}`;
    if (existingLoginKeys.has(dedupKey)) {
      out.push({
        rowIndex: r,
        kind: "login",
        title: host,
        subtitle: username || host,
        status: "duplicate",
        reason: "Already in Vault",
      });
      continue;
    }
    const fullUrl = normalizeWebsiteUrl(rawUrl);
    const meta: VaultLoginMeta = {
      v: 1,
      websites: [fullUrl],
      username,
      notes,
    };
    out.push({
      rowIndex: r,
      kind: "login",
      title: host,
      subtitle: username || host,
      status: "ready",
      savePayload: {
        label: host,
        kind: "login",
        allowedOrigin: `https://${host}`,
        hint: JSON.stringify(meta),
        secretValue: password,
      },
    });
    existingLoginKeys.add(dedupKey);
  }
  return out;
}

/** Real OpenStreetMap Photon address autocomplete matching Grok Bot's map-pin dropdown. */
export interface AddressSuggestion {
  id: string;
  primary: string;
  secondary: string;
  address: string;
  city: string;
  state: string;
  country: string;
  postalCode: string;
}

export async function searchAddressSuggestions(
  query: string,
  signal?: AbortSignal,
): Promise<AddressSuggestion[]> {
  const cleaned = query.trim();
  if (cleaned.length < 3) return [];
  try {
    const res = await fetch(
      `https://photon.komoot.io/api/?q=${encodeURIComponent(cleaned)}&limit=5`,
      { signal, headers: { Accept: "application/json" } },
    );
    if (!res.ok) return [];
    const data = (await res.json()) as {
      features?: Array<{
        properties?: {
          osm_id?: number;
          housenumber?: string;
          street?: string;
          name?: string;
          district?: string;
          locality?: string;
          city?: string;
          county?: string;
          state?: string;
          country?: string;
          postcode?: string;
        };
      }>;
    };
    const features = data.features ?? [];
    return features.slice(0, 5).map((f, idx) => {
      const p = f.properties ?? {};
      const streetLine = [p.housenumber, p.street].filter(Boolean).join(" ").trim();
      const primary = streetLine || p.name || cleaned;
      const city = p.city || p.county || p.state || "";
      const areaParts = [p.locality, p.district, city, p.state !== city ? p.state : "", p.country]
        .filter((s): s is string => Boolean(s && s.trim()))
        .filter((v, i, a) => a.indexOf(v) === i);
      return {
        id: `${p.osm_id ?? idx}-${idx}`,
        primary,
        secondary: areaParts.join(", "),
        address: [primary, p.district].filter(Boolean).join(", "),
        city,
        state: p.state || p.district || "",
        country: p.country || "",
        postalCode: p.postcode || "",
      };
    });
  } catch {
    return [];
  }
}

export const VAULT_COUNTRIES: string[] = [
  "Vietnam",
  "United States",
  "United Kingdom",
  "Singapore",
  "Japan",
  "South Korea",
  "Australia",
  "Canada",
  "Germany",
  "France",
  "Thailand",
  "Indonesia",
  "Malaysia",
  "Philippines",
  "India",
  "China",
  "Taiwan",
  "Netherlands",
  "Switzerland",
  "Brazil",
];
