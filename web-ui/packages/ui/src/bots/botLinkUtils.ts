import type { CSSProperties } from "react";
import { resolveSafeBlueOrBotAccent, type BotAccentMode } from "./BotSettingsPrimitives.js";

export type BotUrlToken =
  | { kind: "text"; text: string }
  | { kind: "url"; text: string };

const HTTP_URL_REGEX = /https?:\/\/[^\s<>"'`]+/gi;

/**
 * Strips trailing sentence punctuation (`. , ; : ! ?`) and unmatched closing
 * brackets/quotes from a detected URL while keeping valid balanced pairs such as
 * `https://en.wikipedia.org/wiki/Rust_(programming_language)` and `.git` suffixes intact.
 */
export function splitTrailingUrlPunctuation(raw: string): { url: string; trailing: string } {
  let end = raw.length;
  while (end > 0) {
    const ch = raw[end - 1];
    if (ch === "." || ch === "," || ch === ";" || ch === ":" || ch === "!" || ch === "?" || ch === "…" || ch === '"' || ch === "'") {
      end -= 1;
      continue;
    }
    if (ch === ")" || ch === "]" || ch === "}") {
      const open = ch === ")" ? "(" : ch === "]" ? "[" : "{";
      const slice = raw.slice(0, end);
      let opens = 0;
      let closes = 0;
      for (let i = 0; i < slice.length; i += 1) {
        if (slice[i] === open) opens += 1;
        else if (slice[i] === ch) closes += 1;
      }
      if (closes > opens) {
        end -= 1;
        continue;
      }
    }
    break;
  }
  return {
    url: raw.slice(0, end),
    trailing: raw.slice(end),
  };
}

export function isSafeHttpUrl(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function tokenizeTextWithUrls(text: string): BotUrlToken[] {
  if (!text || (!text.includes("http://") && !text.includes("https://") && !text.includes("HTTP://") && !text.includes("HTTPS://"))) {
    return text ? [{ kind: "text", text }] : [];
  }
  const tokens: BotUrlToken[] = [];
  const pushText = (value: string) => {
    if (!value) return;
    const prev = tokens[tokens.length - 1];
    if (prev && prev.kind === "text") {
      prev.text += value;
    } else {
      tokens.push({ kind: "text", text: value });
    }
  };
  HTTP_URL_REGEX.lastIndex = 0;
  let lastIdx = 0;
  let match: RegExpExecArray | null;
  while ((match = HTTP_URL_REGEX.exec(text)) !== null) {
    const start = match.index;
    const raw = match[0];
    if (start > lastIdx) {
      pushText(text.slice(lastIdx, start));
    }
    const { url, trailing } = splitTrailingUrlPunctuation(raw);
    if (url.length > 8 && isSafeHttpUrl(url)) {
      tokens.push({ kind: "url", text: url });
      pushText(trailing);
    } else {
      pushText(raw);
    }
    lastIdx = start + raw.length;
  }
  if (lastIdx < text.length) {
    pushText(text.slice(lastIdx));
  }
  return tokens;
}

export type BotLinkSurface = "inline" | "on-bubble-dark" | "on-bubble-light";

export interface BotLinkPresentationOptions {
  surface: BotLinkSurface;
  accentMode: BotAccentMode;
  botColor?: string | null;
  onBeforeOpen?: () => boolean;
}

export function resolveBotLinkStyle(
  options?: Pick<BotLinkPresentationOptions, "surface" | "accentMode" | "botColor">,
  underline = true,
): { className: string; style?: CSSProperties } {
  const surface = options?.surface ?? "inline";
  if (surface === "on-bubble-light") {
    return {
      className: underline
        ? "text-[#141413] underline decoration-[#141413]/70 underline-offset-2"
        : "text-[#141413]",
    };
  }
  if (surface === "on-bubble-dark") {
    return {
      className: underline
        ? "text-white underline decoration-white/80 underline-offset-2"
        : "text-white",
    };
  }
  const accentMode = options?.accentMode ?? "blue";
  const safeAccent = resolveSafeBlueOrBotAccent(accentMode, options?.botColor);
  if (accentMode === "bot_color" && safeAccent !== "#2563EB") {
    return {
      className: underline ? "underline-offset-2 hover:underline" : "",
      style: { color: safeAccent },
    };
  }
  return {
    className: underline
      ? "text-[#2563EB] underline-offset-2 hover:underline dark:text-[#60A5FA]"
      : "text-[#2563EB] dark:text-[#60A5FA]",
  };
}

interface AndroidLinkBridge {
  openNativePreview?: (url?: string) => void;
  openExternal?: (url: string) => void;
}

/**
 * Opens an `http://` or `https://` link inside AndroidCode's built-in browser first
 * (keeping active chats/voice calls uninterrupted), falling back to the system browser.
 */
export function openBotLink(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!isSafeHttpUrl(trimmed)) return false;
  const win =
    typeof window !== "undefined"
      ? (window as unknown as { AndroidCodeBridge?: AndroidLinkBridge })
      : null;
  if (win?.AndroidCodeBridge?.openNativePreview) {
    try {
      win.AndroidCodeBridge.openNativePreview(trimmed);
      return true;
    } catch {
      // fall through to external browser
    }
  }
  if (win?.AndroidCodeBridge?.openExternal) {
    try {
      win.AndroidCodeBridge.openExternal(trimmed);
      return true;
    } catch {
      // fall through to window.open
    }
  }
  if (typeof window !== "undefined") {
    window.open(trimmed, "_blank", "noopener,noreferrer");
    return true;
  }
  return false;
}
