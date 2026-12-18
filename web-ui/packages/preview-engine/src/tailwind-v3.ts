/**
 * Static Tailwind v3 runtime utility compiler for Tier 0 Instant Preview
 * (Design Doc §1.7 — P1-09).
 *
 * Scans class tokens in VFS HTML/JSX/TSX/Vue files plus simple `theme.extend.colors` entries
 * in `tailwind.config.*`, emitting deterministic CSS without needing Node/PostCSS.
 */

import type { VirtualFS } from "./vfs.js";

export interface TailwindV3CompileResult {
  readonly css: string;
  readonly matchedClasses: readonly string[];
}

const BUILTIN_COLORS: Record<string, string> = {
  white: "#ffffff",
  black: "#000000",
  transparent: "transparent",
  "slate-50": "#f8fafc",
  "slate-100": "#f1f5f9",
  "slate-200": "#e2e8f0",
  "slate-500": "#64748b",
  "slate-700": "#334155",
  "slate-800": "#1e293b",
  "slate-900": "#0f172a",
  "gray-100": "#f3f4f6",
  "gray-200": "#e5e7eb",
  "gray-500": "#6b7280",
  "gray-800": "#1f2937",
  "gray-900": "#111827",
  "blue-500": "#3b82f6",
  "blue-600": "#2563eb",
  "indigo-500": "#6366f1",
  "indigo-600": "#4f46e5",
  "emerald-500": "#10b981",
  "emerald-600": "#059669",
  "red-500": "#ef4444",
  "amber-500": "#f59e0b",
};

const SPACING_SCALE: Record<string, string> = {
  "0": "0px",
  "0.5": "0.125rem",
  "1": "0.25rem",
  "1.5": "0.375rem",
  "2": "0.5rem",
  "3": "0.75rem",
  "4": "1rem",
  "5": "1.25rem",
  "6": "1.5rem",
  "8": "2rem",
  "10": "2.5rem",
  "12": "3rem",
  "16": "4rem",
  full: "100%",
  screen: "100vh",
  auto: "auto",
};

const STATIC_UTILITIES: Record<string, string> = {
  block: "display:block",
  inline: "display:inline",
  "inline-block": "display:inline-block",
  flex: "display:flex",
  "inline-flex": "display:inline-flex",
  grid: "display:grid",
  hidden: "display:none",
  "flex-row": "flex-direction:row",
  "flex-col": "flex-direction:column",
  "flex-wrap": "flex-wrap:wrap",
  "flex-1": "flex:1 1 0%",
  "items-start": "align-items:flex-start",
  "items-center": "align-items:center",
  "items-end": "align-items:flex-end",
  "justify-start": "justify-content:flex-start",
  "justify-center": "justify-content:center",
  "justify-between": "justify-content:space-between",
  "justify-end": "justify-content:flex-end",
  "text-xs": "font-size:0.75rem;line-height:1rem",
  "text-sm": "font-size:0.875rem;line-height:1.25rem",
  "text-base": "font-size:1rem;line-height:1.5rem",
  "text-lg": "font-size:1.125rem;line-height:1.75rem",
  "text-xl": "font-size:1.25rem;line-height:1.75rem",
  "text-2xl": "font-size:1.5rem;line-height:2rem",
  "font-normal": "font-weight:400",
  "font-medium": "font-weight:500",
  "font-semibold": "font-weight:600",
  "font-bold": "font-weight:700",
  "text-center": "text-align:center",
  rounded: "border-radius:0.25rem",
  "rounded-md": "border-radius:0.375rem",
  "rounded-lg": "border-radius:0.5rem",
  "rounded-xl": "border-radius:0.75rem",
  "rounded-2xl": "border-radius:1rem",
  "rounded-full": "border-radius:9999px",
  border: "border-width:1px;border-style:solid",
  shadow: "box-shadow:0 1px 3px 0 rgb(0 0 0 / 0.1)",
  "shadow-md": "box-shadow:0 4px 6px -1px rgb(0 0 0 / 0.1)",
  "shadow-lg": "box-shadow:0 10px 15px -3px rgb(0 0 0 / 0.1)",
  "cursor-pointer": "cursor:pointer",
  "min-h-screen": "min-height:100vh",
  "w-full": "width:100%",
  "h-full": "height:100%",
  "mx-auto": "margin-left:auto;margin-right:auto",
};

function extractCustomThemeColors(vfs: VirtualFS): Record<string, string> {
  const colors: Record<string, string> = {};
  for (const cfgName of ["tailwind.config.js", "tailwind.config.cjs", "tailwind.config.mjs", "tailwind.config.ts"]) {
    const raw = vfs.readText(cfgName);
    if (!raw) continue;
    const colorsBlock = /colors\s*:\s*\{([^}]+)\}/.exec(raw)?.[1];
    if (!colorsBlock) continue;
    const pairRe = /["']?([A-Za-z0-9_-]+)["']?\s*:\s*["'](#[0-9a-fA-F]{3,8}|rgb\([^)]+\)|hsl\([^)]+\))["']/g;
    let m: RegExpExecArray | null;
    while ((m = pairRe.exec(colorsBlock)) !== null) {
      const name = m[1];
      const val = m[2];
      if (name && val) colors[name] = val;
    }
  }
  return colors;
}

function escapeCssSelector(cls: string): string {
  return cls.replace(/([:/.[\]#])/g, "\\$1");
}

function resolveUtilityDeclaration(token: string, colors: Record<string, string>): string | null {
  const staticDecl = STATIC_UTILITIES[token];
  if (staticDecl) return staticDecl;

  const spacingMatch = /^(p|px|py|pt|pr|pb|pl|m|mx|my|mt|mr|mb|ml|gap|w|h)-([0-9.]+|full|screen|auto)$/.exec(token);
  if (spacingMatch) {
    const kind = spacingMatch[1];
    const scaleKey = spacingMatch[2];
    const val = scaleKey ? SPACING_SCALE[scaleKey] : undefined;
    if (kind && val) {
      switch (kind) {
        case "p": return `padding:${val}`;
        case "px": return `padding-left:${val};padding-right:${val}`;
        case "py": return `padding-top:${val};padding-bottom:${val}`;
        case "pt": return `padding-top:${val}`;
        case "pr": return `padding-right:${val}`;
        case "pb": return `padding-bottom:${val}`;
        case "pl": return `padding-left:${val}`;
        case "m": return `margin:${val}`;
        case "mx": return `margin-left:${val};margin-right:${val}`;
        case "my": return `margin-top:${val};margin-bottom:${val}`;
        case "mt": return `margin-top:${val}`;
        case "mr": return `margin-right:${val}`;
        case "mb": return `margin-bottom:${val}`;
        case "ml": return `margin-left:${val}`;
        case "gap": return `gap:${val}`;
        case "w": return `width:${val}`;
        case "h": return `height:${val}`;
      }
    }
  }

  const gridCols = /^grid-cols-(\d+)$/.exec(token);
  if (gridCols?.[1]) {
    return `grid-template-columns:repeat(${gridCols[1]},minmax(0,1fr))`;
  }

  const colorMatch = /^(bg|text|border)-([A-Za-z0-9_-]+)$/.exec(token);
  if (colorMatch) {
    const prefix = colorMatch[1];
    const colorKey = colorMatch[2];
    const hex = colorKey ? colors[colorKey] : undefined;
    if (prefix && hex) {
      if (prefix === "bg") return `background-color:${hex}`;
      if (prefix === "text") return `color:${hex}`;
      if (prefix === "border") return `border-color:${hex}`;
    }
  }

  return null;
}

export function compileTailwindV3Runtime(vfs: VirtualFS): TailwindV3CompileResult {
  const colors = { ...BUILTIN_COLORS, ...extractCustomThemeColors(vfs) };
  const tokens = new Set<string>();

  for (const path of vfs.paths()) {
    if (!/\.(?:html|tsx|ts|jsx|js|vue)$/.test(path)) continue;
    const text = vfs.readText(path) ?? "";
    const strRe = /["'`]([^"'`\r\n]{1,300})["'`]/g;
    let m: RegExpExecArray | null;
    while ((m = strRe.exec(text)) !== null) {
      const candidate = m[1] ?? "";
      for (const word of candidate.split(/\s+/)) {
        if (word && /^[A-Za-z0-9_:.\-\/[\]]+$/.test(word)) {
          tokens.add(word);
        }
      }
    }
  }

  const rules: string[] = [
    "*,::before,::after{box-sizing:border-box;border-width:0;border-style:solid}",
    "body{margin:0;line-height:inherit;font-family:ui-sans-serif,system-ui,sans-serif}",
  ];
  const matchedClasses: string[] = [];

  for (const token of Array.from(tokens).sort()) {
    const hover = token.startsWith("hover:");
    const baseToken = hover ? token.slice("hover:".length) : token;
    const decl = resolveUtilityDeclaration(baseToken, colors);
    if (!decl) continue;
    matchedClasses.push(token);
    const sel = `.${escapeCssSelector(token)}${hover ? ":hover" : ""}`;
    rules.push(`${sel}{${decl}}`);
  }

  return {
    css: rules.join("\n"),
    matchedClasses,
  };
}
