/**
 * Universal Rich File & Image Viewer Modal for AndroidCode Bots:
 * - Supports 30+ file formats using AndroidCode's full bundled renderers:
 *     - HTML (.html/.htm): Live interactive sandboxed iframe (Preview) | Shiki code (Source)
 *     - SVG (.svg): Crisp scalable canvas with Light/Dark/Checker bg (Preview) | XML code (Source)
 *     - Markdown (.md/.mdx): Full GFM/Mermaid/KaTeX MarkdownPreviewContent (Preview) | Source
 *     - JSON (.json/.jsonc): Interactive collapsible Tree viewer (Preview) | Shiki JSON (Source)
 *     - CSV/TSV (.csv/.tsv): Sortable filterable Spreadsheet Table (Preview) | Raw text (Source)
 *     - Code & Config (.ts/.tsx/.js/.py/.rs/.kt/.java/.go/.cpp/.css/.sql/.sh/.yaml/.toml/.xml/.txt...):
 *       Shiki CodeContent (Source) | Symbols Outline & Metadata (Info)
 *     - PDF (.pdf): Full multi-page pdf.js PdfPreviewContent (Preview) | Document Metadata (Info)
 *     - Excel (.xlsx/.xls/.ods): Multi-sheet SheetJS PreviewPaneOfficeContent (Preview) | Info
 *     - Word (.docx/.doc): Full PreviewPaneOfficeContent (Preview) | Info
 *     - PowerPoint (.pptx/.ppt): Full slide deck PptxPreviewContent (Preview) | Info
 *     - Images (.png/.jpg/.webp/.gif/.bmp/.avif): Full canvas + Pencil region-boxing + Gallery | Info
 *     - Audio & Video (.mp4/.webm/.mov/.mp3/.wav/.ogg/.m4a/.flac): Native media players | Info
 *     - Binary / Archives: Clean card + Download | Info
 * - Context-aware Segmented Pill Toggle (`Preview | Source`, `Source | Info`, `Preview | Info`)
 * - Floating Unified Bottom Dock with `^` / `v` chevron button right above Voice Chat that
 *   smoothly expands upward into the Bot's live interactive Session Chat Drawer!
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Code2,
  Copy,
  Download,
  FileArchive,
  FileAudio2,
  FileCode2,
  FileImage,
  FileJson,
  FileSpreadsheet,
  FileText,
  FileVideo2,
  Globe,
  Info,
  Loader2,
  Mic,
  MicOff,
  Pencil,
  PhoneOff,
  Plus,
  Presentation,
  Search,
  Settings,
  Square,
  WrapText,
  X,
} from "lucide-react";
import { MessageResponse } from "@/components/ai-elements/message.js";
import type { PdfViewerLabels } from "@/components/ui/pdf-viewer.js";
import type { PptxPreviewViewerLabels } from "@/components/ui/pptx-preview-viewer.js";
import { inferCodeLanguage } from "@/lib/codeViewer.js";
import { DEFAULT_CODE_PREVIEW_SETTINGS } from "@/lib/codePreviewSettings.js";
import { decodeBase64ToArrayBuffer } from "@/lib/officeFilePreview.js";
import { CodeContent } from "@/previewPaneCodeContent.js";
import { MarkdownPreviewContent } from "@/previewPaneMarkdownContent.js";
import { PreviewPaneOfficeContent } from "@/previewPaneOfficeContent.js";
import { PdfPreviewContent } from "@/previewPanePdfContent.js";
import { PptxPreviewContent } from "@/previewPanePptxContent.js";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { BotActivityStatusLine, stripStructuredCardBlocks } from "./BotInteractiveForms.js";
import { stripTemplateCardBlocks } from "./BotTemplateShareFlow.js";
import {
  botsApi,
  formatChatTimestampVi,
  type BotLiveStatusResponse,
  type BotMessage,
  type BotMessageAttachment,
  type BotSummary,
} from "./botsRpc.js";
import {
  listenForSpeech,
  type BotVoicePrefs,
  type VoiceCallTurn,
} from "./botVoiceEngine.js";
import { botSprings } from "./motionTokens.js";

export interface BotViewerFileTarget {
  name: string;
  mimeType?: string;
  sizeBytes?: number;
  workspacePath?: string;
  storageBotId?: string;
  absolutePath?: string;
  dataUrl?: string;
  dataBase64?: string;
  textContent?: string;
}

export type UniversalFileKind =
  | "html"
  | "svg"
  | "markdown"
  | "json"
  | "csv"
  | "code"
  | "text"
  | "pdf"
  | "excel"
  | "docx"
  | "doc"
  | "pptx"
  | "image"
  | "video"
  | "audio"
  | "archive"
  | "binary";

interface AnnotationRegion {
  id: number;
  xPct: number;
  yPct: number;
  wPct: number;
  hPct: number;
}

const PDF_LABELS: PdfViewerLabels = {
  loading: "Loading PDF…",
  loadError: "Unable to render this PDF document.",
  noData: "No PDF data available.",
  previousPage: "Previous page",
  nextPage: "Next page",
  pageInput: "Page number",
  zoomIn: "Zoom in",
  zoomOut: "Zoom out",
};

const PPTX_LABELS: PptxPreviewViewerLabels = {
  loading: "Loading presentation…",
  loadError: "Unable to render this PowerPoint presentation.",
  noSlides: "This presentation contains no slides.",
  previousPage: "Previous slide",
  nextPage: "Next slide",
  pageInput: "Slide number",
  zoomIn: "Zoom in",
  zoomOut: "Zoom out",
  thumbnails: "Slides",
  thumbnail: (n) => `Slide ${n}`,
  exportPdf: "Export PDF",
  exportingPdf: "Exporting…",
  exportPdfSuccess: (p) => `Exported to ${p}`,
  exportPdfFailed: "PDF export failed",
  selectElement: "Select element",
  exitElementSelection: "Done selecting",
  aiEdit: "Ask Bot",
  commentPlaceholder: "Add comment…",
  cancelAiEdit: "Cancel",
  addToConversation: "Send to Bot",
  referencedPageMissing: (n) => `Slide ${n} not found`,
  referencedSourceChanged: (n) => `Slide ${n} updated`,
};

export function formatFileSizeHuman(bytes?: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes >= 10_000 ? 0 : 1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function detectUniversalFileKind(name: string, mimeType?: string): UniversalFileKind {
  const ext = (name.split(".").pop() || "").toLowerCase();
  const mime = (mimeType || "").toLowerCase();

  if (ext === "html" || ext === "htm" || mime === "text/html") return "html";
  if (ext === "svg" || mime === "image/svg+xml") return "svg";
  if (ext === "md" || ext === "mdx" || ext === "markdown" || mime === "text/markdown") {
    return "markdown";
  }
  if (ext === "json" || ext === "jsonc" || mime === "application/json") return "json";
  if (ext === "csv" || ext === "tsv" || mime === "text/csv" || mime === "text/tab-separated-values") {
    return "csv";
  }
  if (ext === "pdf" || mime === "application/pdf") return "pdf";
  if (
    ext === "xlsx" ||
    ext === "xls" ||
    ext === "ods" ||
    mime.includes("spreadsheet") ||
    mime.includes("ms-excel")
  ) {
    return "excel";
  }
  if (ext === "docx" || mime.includes("wordprocessingml")) return "docx";
  if (ext === "doc" || mime === "application/msword") return "doc";
  if (
    ext === "pptx" ||
    ext === "ppt" ||
    mime.includes("presentation") ||
    mime.includes("powerpoint")
  ) {
    return "pptx";
  }
  if (
    ["png", "jpg", "jpeg", "webp", "gif", "bmp", "avif", "ico"].includes(ext) ||
    (mime.startsWith("image/") && mime !== "image/svg+xml")
  ) {
    return "image";
  }
  if (["mp4", "webm", "mov", "m4v", "mkv"].includes(ext) || mime.startsWith("video/")) {
    return "video";
  }
  if (["mp3", "wav", "ogg", "oga", "m4a", "flac", "aac"].includes(ext) || mime.startsWith("audio/")) {
    return "audio";
  }
  if (["zip", "gz", "tgz", "tar", "rar", "7z", "apk"].includes(ext)) {
    return "archive";
  }
  if (
    [
      "ts",
      "tsx",
      "mts",
      "cts",
      "js",
      "jsx",
      "mjs",
      "cjs",
      "py",
      "pyw",
      "rs",
      "kt",
      "kts",
      "java",
      "go",
      "c",
      "h",
      "cc",
      "cpp",
      "cxx",
      "hpp",
      "cs",
      "php",
      "rb",
      "swift",
      "dart",
      "css",
      "scss",
      "sass",
      "less",
      "xml",
      "xhtml",
      "yaml",
      "yml",
      "toml",
      "sql",
      "sh",
      "bash",
      "zsh",
      "ps1",
      "gradle",
      "dockerfile",
      "makefile",
      "graphql",
      "gql",
      "vue",
      "svelte",
    ].includes(ext)
  ) {
    return "code";
  }
  if (["txt", "log", "env", "ini", "cfg", "conf", "gitignore"].includes(ext) || mime.startsWith("text/")) {
    return "text";
  }
  return "binary";
}

function getFileTypeMeta(kind: UniversalFileKind, ext: string): {
  label: string;
  colorClass: string;
  bgClass: string;
  Icon: typeof FileText;
} {
  switch (kind) {
    case "html":
      return { label: "HTML", colorClass: "text-orange-500", bgClass: "bg-orange-500/12", Icon: Globe };
    case "svg":
      return { label: "SVG", colorClass: "text-amber-500", bgClass: "bg-amber-500/12", Icon: FileImage };
    case "markdown":
      return { label: "Markdown", colorClass: "text-sky-500", bgClass: "bg-sky-500/12", Icon: FileText };
    case "json":
      return { label: "JSON", colorClass: "text-yellow-600 dark:text-yellow-400", bgClass: "bg-yellow-500/12", Icon: FileJson };
    case "csv":
      return { label: ext.toUpperCase() || "CSV", colorClass: "text-emerald-600 dark:text-emerald-400", bgClass: "bg-emerald-500/12", Icon: FileSpreadsheet };
    case "code":
      return { label: ext ? ext.toUpperCase() : "Code", colorClass: "text-violet-500", bgClass: "bg-violet-500/12", Icon: FileCode2 };
    case "pdf":
      return { label: "PDF", colorClass: "text-rose-500", bgClass: "bg-rose-500/12", Icon: FileText };
    case "excel":
      return { label: "Excel", colorClass: "text-emerald-600 dark:text-emerald-400", bgClass: "bg-emerald-500/12", Icon: FileSpreadsheet };
    case "docx":
    case "doc":
      return { label: "Word", colorClass: "text-blue-500", bgClass: "bg-blue-500/12", Icon: FileText };
    case "pptx":
      return { label: "PowerPoint", colorClass: "text-orange-500", bgClass: "bg-orange-500/12", Icon: Presentation };
    case "image":
      return { label: ext ? ext.toUpperCase() : "Image", colorClass: "text-pink-500", bgClass: "bg-pink-500/12", Icon: FileImage };
    case "video":
      return { label: "Video", colorClass: "text-purple-500", bgClass: "bg-purple-500/12", Icon: FileVideo2 };
    case "audio":
      return { label: "Audio", colorClass: "text-indigo-500", bgClass: "bg-indigo-500/12", Icon: FileAudio2 };
    case "archive":
      return { label: "Archive", colorClass: "text-amber-600", bgClass: "bg-amber-500/12", Icon: FileArchive };
    default:
      return { label: ext ? ext.toUpperCase() : "File", colorClass: "text-foreground-subtle", bgClass: "bg-surface", Icon: FileText };
  }
}

/**
 * Reusable GrokBot-style clickable File Card (matches Screenshot 9 & 11!)
 * Used in BotChatView (user & assistant messages) AND inside the expanded viewer Session Chat Drawer.
 */
export function BotAttachmentFileCard({
  attachment,
  onClick,
  compact = false,
  inverted = false,
}: {
  attachment: BotMessageAttachment;
  onClick: () => void;
  compact?: boolean;
  inverted?: boolean;
}) {
  const kind = detectUniversalFileKind(attachment.name, attachment.mimeType);
  const ext = (attachment.name.split(".").pop() || "").toLowerCase();
  const { label, colorClass, bgClass, Icon } = getFileTypeMeta(kind, ext);
  const sizeStr = formatFileSizeHuman(
    attachment.sizeBytes ?? (attachment.textPreview ? attachment.textPreview.length : undefined),
  );
  const subtitle = sizeStr ? `${label} · ${sizeStr}` : label;

  return (
    <button
      type="button"
      onClick={onClick}
      data-testid={`bot-file-card-${attachment.name}`}
      className={`group flex max-w-full items-center gap-3 rounded-[18px] border text-left transition-all active:scale-[0.99] ${
        compact ? "px-2.5 py-2" : "px-3.5 py-2.5"
      } ${
        inverted
          ? "border-white/25 bg-black/18 text-inherit hover:bg-black/26"
          : "border-border/75 bg-card text-foreground shadow-2xs hover:border-foreground/25 hover:bg-surface/75"
      }`}
    >
      <span
        className={`flex shrink-0 items-center justify-center rounded-xl ${
          compact ? "size-8" : "size-9"
        } ${inverted ? "bg-white/18 text-current" : `${bgClass} ${colorClass}`}`}
      >
        <Icon className={compact ? "size-4" : "size-4.5"} />
      </span>
      <span className="min-w-0 flex-1">
        <span
          className={`block truncate font-semibold leading-snug ${
            compact ? "text-[12.5px]" : "text-[13.5px]"
          }`}
        >
          {attachment.name}
        </span>
        <span
          className={`block truncate text-[11.5px] leading-tight ${
            inverted ? "opacity-80" : "text-foreground-subtle"
          }`}
        >
          {subtitle}
        </span>
      </span>
    </button>
  );
}

function getSegmentedModes(kind: UniversalFileKind): [
  { id: "primary"; label: string },
  { id: "secondary"; label: string },
] {
  if (kind === "html" || kind === "svg" || kind === "markdown" || kind === "json" || kind === "csv") {
    return [
      { id: "primary", label: "Preview" },
      { id: "secondary", label: "Source" },
    ];
  }
  if (kind === "code" || kind === "text") {
    return [
      { id: "primary", label: "Source" },
      { id: "secondary", label: "Info" },
    ];
  }
  return [
    { id: "primary", label: "Preview" },
    { id: "secondary", label: "Info" },
  ];
}

function extractCodeOutline(code: string): Array<{ line: number; kind: string; name: string }> {
  const out: Array<{ line: number; kind: string; name: string }> = [];
  const lines = code.split(/\r?\n/);
  const patterns: Array<{ re: RegExp; kind: string }> = [
    { re: /^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s+([A-Za-z0-9_$]+)/, kind: "fn" },
    { re: /^\s*(?:export\s+)?(?:abstract\s+)?class\s+([A-Za-z0-9_$]+)/, kind: "class" },
    { re: /^\s*(?:export\s+)?interface\s+([A-Za-z0-9_$]+)/, kind: "interface" },
    { re: /^\s*(?:export\s+)?type\s+([A-Za-z0-9_$]+)\s*=/, kind: "type" },
    { re: /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z0-9_]+)/, kind: "fn" },
    { re: /^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait)\s+([A-Za-z0-9_]+)/, kind: "type" },
    { re: /^\s*(?:async\s+)?def\s+([A-Za-z0-9_]+)/, kind: "def" },
    { re: /^\s*(?:public|private|internal|protected)?\s*(?:suspend\s+)?fun\s+([A-Za-z0-9_]+)/, kind: "fun" },
    { re: /^\s*func\s+(?:\([^)]+\)\s*)?([A-Za-z0-9_]+)/, kind: "func" },
    { re: /^\s*(?:export\s+)?const\s+([A-Z][A-Za-z0-9_]*)\s*=/, kind: "const" },
    { re: /^\s*(#{1,3})\s+(.+)/, kind: "heading" },
  ];
  for (let i = 0; i < lines.length && out.length < 48; i += 1) {
    const line = lines[i] ?? "";
    for (const { re, kind } of patterns) {
      const m = line.match(re);
      if (m) {
        const label = kind === "heading" ? (m[2] ?? "").trim() : (m[1] ?? "").trim();
        if (label) {
          out.push({ line: i + 1, kind, name: label.slice(0, 64) });
          break;
        }
      }
    }
  }
  return out;
}

function parseDelimitedTable(text: string, delimiter: "," | "\t"): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let inQuotes = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          cell += '"';
          i += 1;
        } else {
          inQuotes = false;
        }
      } else {
        cell += ch;
      }
    } else if (ch === '"') {
      inQuotes = true;
    } else if (ch === delimiter) {
      row.push(cell);
      cell = "";
    } else if (ch === "\n") {
      row.push(cell);
      if (row.some((c) => c.trim().length > 0)) rows.push(row);
      row = [];
      cell = "";
      if (rows.length >= 500) break;
    } else if (ch !== "\r") {
      cell += ch;
    }
  }
  if (cell.length > 0 || row.length > 0) {
    row.push(cell);
    if (row.some((c) => c.trim().length > 0)) rows.push(row);
  }
  return rows;
}

function CsvTableViewer({ text, isTsv }: { text: string; isTsv: boolean }) {
  const [query, setQuery] = useState("");
  const rows = useMemo(
    () => parseDelimitedTable(text, isTsv ? "\t" : ","),
    [text, isTsv],
  );
  const headers = rows[0] ?? [];
  const bodyRows = rows.slice(1);
  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return bodyRows;
    return bodyRows.filter((r) => r.some((c) => c.toLowerCase().includes(q)));
  }, [bodyRows, query]);

  if (rows.length === 0) {
    return (
      <div className="flex h-full items-center justify-center p-6 text-sm text-foreground-subtle">
        Empty table
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col bg-background">
      <div className="flex items-center justify-between gap-2 border-b border-border/70 px-4 py-2">
        <span className="text-xs font-medium text-foreground-subtle tabular-nums">
          {filtered.length} rows · {headers.length} columns
        </span>
        <div className="flex items-center gap-1.5 rounded-full border border-border/75 bg-card px-2.5 py-1">
          <Search className="size-3.5 text-foreground-subtle" />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter rows…"
            className="w-32 bg-transparent text-xs text-foreground outline-none placeholder:text-foreground-subtle/70"
          />
        </div>
      </div>
      <div className="flex-1 overflow-auto pb-36">
        <table className="w-full border-collapse text-left text-[12.5px]">
          <thead className="sticky top-0 z-10 bg-surface/95 backdrop-blur-xs">
            <tr>
              <th className="w-10 border-b border-r border-border/60 px-2.5 py-2 text-right text-[11px] font-medium text-foreground-subtle">
                #
              </th>
              {headers.map((h, i) => (
                <th
                  key={i}
                  className="border-b border-r border-border/60 px-3 py-2 font-semibold text-foreground whitespace-nowrap"
                >
                  {h || `Col ${i + 1}`}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {filtered.map((r, rIdx) => (
              <tr key={rIdx} className="hover:bg-surface/45">
                <td className="border-b border-r border-border/45 px-2.5 py-1.5 text-right text-[11px] text-foreground-subtle tabular-nums">
                  {rIdx + 1}
                </td>
                {headers.map((_, cIdx) => (
                  <td
                    key={cIdx}
                    className="border-b border-r border-border/45 px-3 py-1.5 text-foreground/90 whitespace-nowrap"
                  >
                    {r[cIdx] ?? ""}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function JsonNode({
  name,
  value,
  depth = 0,
}: {
  name?: string;
  value: unknown;
  depth?: number;
}) {
  const [expanded, setExpanded] = useState(depth < 2);
  const isArr = Array.isArray(value);
  const isObj = typeof value === "object" && value !== null;

  if (!isObj) {
    let valColor = "text-foreground";
    let display = String(value);
    if (typeof value === "string") {
      valColor = "text-emerald-600 dark:text-emerald-400";
      display = `"${value}"`;
    } else if (typeof value === "number") {
      valColor = "text-blue-600 dark:text-blue-400";
    } else if (typeof value === "boolean") {
      valColor = "text-amber-600 dark:text-amber-400";
    } else if (value === null) {
      valColor = "text-rose-500";
      display = "null";
    }
    return (
      <div className="flex items-baseline gap-1.5 py-0.5 font-mono text-[12.5px]" style={{ paddingLeft: depth * 14 }}>
        {name !== undefined ? <span className="text-violet-600 dark:text-violet-400">"{name}":</span> : null}
        <span className={`${valColor} break-all`}>{display}</span>
      </div>
    );
  }

  const entries = isArr
    ? (value as unknown[]).map((v, i) => [String(i), v] as const)
    : Object.entries(value as Record<string, unknown>);

  return (
    <div style={{ paddingLeft: depth * 14 }}>
      <button
        type="button"
        onClick={() => setExpanded((v) => !v)}
        className="inline-flex items-center gap-1 py-0.5 font-mono text-[12.5px] text-foreground hover:opacity-80"
      >
        {expanded ? <ChevronDown className="size-3.5 text-foreground-subtle" /> : <ChevronRight className="size-3.5 text-foreground-subtle" />}
        {name !== undefined ? <span className="text-violet-600 dark:text-violet-400">"{name}":</span> : null}
        <span className="rounded-md bg-surface px-1.5 py-0.2 text-[11px] text-foreground-subtle">
          {isArr ? `[${entries.length}]` : `{${entries.length}}`}
        </span>
      </button>
      {expanded ? (
        <div className="border-l border-border/50 ml-1.5">
          {entries.slice(0, 200).map(([k, v]) => (
            <JsonNode key={k} name={isArr ? undefined : k} value={v} depth={depth + 1} />
          ))}
          {entries.length > 200 ? (
            <div className="pl-5 py-0.5 text-[11px] text-foreground-subtle">
              … {entries.length - 200} more items
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

function JsonTreeViewer({ text }: { text: string }) {
  const parsed = useMemo(() => {
    try {
      return { ok: true as const, data: JSON.parse(text) as unknown };
    } catch (err) {
      return { ok: false as const, error: err instanceof Error ? err.message : "Invalid JSON" };
    }
  }, [text]);

  if (!parsed.ok) {
    return (
      <div className="p-5 text-sm text-rose-500">
        Unable to parse JSON tree: {parsed.error}. Switch to <strong>Source</strong> to inspect raw text.
      </div>
    );
  }
  return (
    <div className="h-full overflow-auto bg-background p-4 pb-36">
      <JsonNode value={parsed.data} />
    </div>
  );
}

function isDarkDocumentTheme(): boolean {
  if (typeof document === "undefined") return false;
  return (
    document.documentElement.classList.contains("dark") ||
    document.documentElement.getAttribute("data-theme") === "dark"
  );
}

function isLightHex(hex: string | undefined): boolean {
  if (!hex || !hex.startsWith("#")) return false;
  const h = hex.replace("#", "");
  if (h.length !== 6) return false;
  const r = parseInt(h.slice(0, 2), 16);
  const g = parseInt(h.slice(2, 4), 16);
  const b = parseInt(h.slice(4, 6), 16);
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.7;
}

export function BotUniversalFileViewerModal({
  file,
  galleryImages,
  bot,
  messages,
  sending,
  liveStatus,
  voiceCallActive,
  voicePhase,
  voiceMuted,
  micLevel,
  voiceTurns,
  partialTranscript,
  voicePrefs,
  onSelectFile,
  onClose,
  onSendMessage,
  onStopRun,
  onStartVoiceCall,
  onExpandVoiceFullScreen,
  onToggleVoiceMute,
  onEndVoiceCall,
  onAttachFile,
}: {
  file: BotViewerFileTarget | null;
  galleryImages: Array<{ dataUrl: string; name: string }>;
  bot: BotSummary;
  messages: BotMessage[];
  sending: boolean;
  liveStatus?: BotLiveStatusResponse | null;
  voiceCallActive: boolean;
  voicePhase: "idle" | "connecting" | "listening" | "thinking" | "speaking" | "ending";
  voiceMuted: boolean;
  micLevel: number;
  voiceTurns: VoiceCallTurn[];
  partialTranscript: string;
  voicePrefs: BotVoicePrefs;
  onSelectFile: (next: BotViewerFileTarget) => void;
  onClose: () => void;
  onSendMessage: (text: string, extraAttachments?: BotMessageAttachment[]) => Promise<void> | void;
  onStopRun: () => void;
  onStartVoiceCall: () => void;
  onExpandVoiceFullScreen: () => void;
  onToggleVoiceMute: () => void;
  onEndVoiceCall: () => void;
  onAttachFile?: () => void;
}) {
  const [viewMode, setViewMode] = useState<"primary" | "secondary">("primary");
  const [loadingFile, setLoadingFile] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [resolvedText, setResolvedText] = useState<string | null>(null);
  const [resolvedBase64, setResolvedBase64] = useState<string | null>(null);
  const [resolvedDataUrl, setResolvedDataUrl] = useState<string | null>(null);
  const [resolvedAbsPath, setResolvedAbsPath] = useState<string | null>(null);
  const [resolvedMime, setResolvedMime] = useState<string>("application/octet-stream");
  const [resolvedSize, setResolvedSize] = useState<number>(0);
  const [resolvedLines, setResolvedLines] = useState<number>(0);
  const [truncated, setTruncated] = useState<boolean>(false);
  const [wrapLines, setWrapLines] = useState<boolean>(true);
  const [copiedSource, setCopiedSource] = useState<boolean>(false);
  const [svgBg, setSvgBg] = useState<"checker" | "light" | "dark">("checker");
  const [imgDims, setImgDims] = useState<{ w: number; h: number } | null>(null);
  const [mediaDuration, setMediaDuration] = useState<number | null>(null);

  // Pencil region-boxing state for Images (preserved 100% from BotImageLightboxModal!)
  const [pencilMode, setPencilMode] = useState(false);
  const [regions, setRegions] = useState<AnnotationRegion[]>([]);
  const [drawingRect, setDrawingRect] = useState<AnnotationRegion | null>(null);
  const dragOriginRef = useRef<{ xPct: number; yPct: number } | null>(null);
  const imgContainerRef = useRef<HTMLDivElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);

  // Floating Bottom Dock & Expandable Live Bot Session Chat Drawer (`^` / `v`)
  const [chatExpanded, setChatExpanded] = useState(false);
  const [draft, setDraft] = useState("");
  const [dictating, setDictating] = useState(false);
  const [drawerAtBottom, setDrawerAtBottom] = useState(true);
  const drawerScrollRef = useRef<HTMLDivElement>(null);

  const fileKey = file ? `${file.workspacePath || ""}|${file.name}|${file.dataUrl?.slice(0, 40) || ""}` : "";
  const fileKind = useMemo(
    () => (file ? detectUniversalFileKind(file.name, resolvedMime || file.mimeType) : "binary"),
    [file, resolvedMime],
  );
  const modes = useMemo(() => getSegmentedModes(fileKind), [fileKind]);
  const resolvedTheme: "light" | "dark" = isDarkDocumentTheme() ? "dark" : "light";

  // Reset & load file content whenever `file` changes
  useEffect(() => {
    if (!file) return;
    let cancelled = false;
    setViewMode("primary");
    setLoadError(null);
    setPencilMode(false);
    setRegions([]);
    setDrawingRect(null);
    setImgDims(null);
    setMediaDuration(null);
    setCopiedSource(false);

    const mimeInitial = file.mimeType || "application/octet-stream";
    setResolvedMime(mimeInitial);
    setResolvedSize(file.sizeBytes ?? 0);
    setResolvedAbsPath(file.absolutePath ?? null);
    setTruncated(false);

    if (file.dataUrl) {
      setResolvedDataUrl(file.dataUrl);
      const b64Idx = file.dataUrl.indexOf(";base64,");
      const pureB64 = b64Idx >= 0 ? file.dataUrl.slice(b64Idx + ";base64,".length) : null;
      setResolvedBase64(pureB64);
      setResolvedText(file.textContent ?? null);
      setResolvedLines(file.textContent ? file.textContent.split(/\r?\n/).length : 0);
      setLoadingFile(false);
      return;
    }

    if (typeof file.textContent === "string" && (!file.workspacePath || file.textContent.length > 0)) {
      setResolvedText(file.textContent);
      setResolvedBase64(file.dataBase64 ?? null);
      setResolvedDataUrl(null);
      setResolvedSize(file.sizeBytes ?? new TextEncoder().encode(file.textContent).length);
      setResolvedLines(file.textContent.split(/\r?\n/).length);
      setLoadingFile(false);
      if (!file.workspacePath) return;
    }

    if (file.dataBase64 && !file.workspacePath) {
      setResolvedBase64(file.dataBase64);
      setResolvedDataUrl(`data:${mimeInitial};base64,${file.dataBase64}`);
      setResolvedText(null);
      setLoadingFile(false);
      return;
    }

    if (file.workspacePath) {
      setLoadingFile(true);
      void botsApi
        .readWorkspaceFile(file.storageBotId || bot.id, file.workspacePath)
        .then((res) => {
          if (cancelled) return;
          setResolvedMime(res.mimeType || mimeInitial);
          setResolvedSize(res.sizeBytes || 0);
          setResolvedLines(res.lineCount || 0);
          if (res.absolutePath) setResolvedAbsPath(res.absolutePath);
          setTruncated(Boolean(res.truncated));
          if (res.textContent !== null && res.textContent !== undefined) {
            setResolvedText(res.textContent);
            setResolvedBase64(null);
            setResolvedDataUrl(null);
          } else if (res.dataBase64) {
            setResolvedBase64(res.dataBase64);
            setResolvedDataUrl(`data:${res.mimeType || mimeInitial};base64,${res.dataBase64}`);
            setResolvedText(null);
          }
          setLoadingFile(false);
        })
        .catch((err) => {
          if (cancelled) return;
          setLoadError(err instanceof Error ? err.message : String(err));
          setLoadingFile(false);
        });
    } else {
      setLoadingFile(false);
    }

    return () => {
      cancelled = true;
    };
  }, [fileKey, bot.id]);

  // Auto-scroll expanded live session drawer when new messages or status arrive
  useEffect(() => {
    if (!chatExpanded) return;
    const el = drawerScrollRef.current;
    if (!el) return;
    if (drawerAtBottom) {
      requestAnimationFrame(() => {
        el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
      });
    }
  }, [chatExpanded, messages.length, sending, liveStatus?.label, liveStatus?.partialReply, drawerAtBottom]);

  // Scroll to bottom immediately upon expanding the chat drawer
  useEffect(() => {
    if (!chatExpanded) return;
    const id = requestAnimationFrame(() => {
      const el = drawerScrollRef.current;
      if (el) {
        el.scrollTop = el.scrollHeight;
        setDrawerAtBottom(true);
      }
    });
    return () => cancelAnimationFrame(id);
  }, [chatExpanded]);

  const pdfBytes = useMemo(() => {
    if (fileKind !== "pdf" || !resolvedBase64) return null;
    try {
      return new Uint8Array(decodeBase64ToArrayBuffer(resolvedBase64));
    } catch {
      return null;
    }
  }, [fileKind, resolvedBase64]);

  const pptxBuffer = useMemo(() => {
    if (fileKind !== "pptx" || !resolvedBase64) return null;
    try {
      return decodeBase64ToArrayBuffer(resolvedBase64);
    } catch {
      return null;
    }
  }, [fileKind, resolvedBase64]);

  const officePreview = useMemo(() => {
    if (!resolvedBase64 || !file) return null;
    if (fileKind !== "excel" && fileKind !== "docx" && fileKind !== "doc") return null;
    return {
      path: file.workspacePath || file.name,
      dataBase64: resolvedBase64,
      totalBytes: resolvedSize || resolvedBase64.length,
    };
  }, [fileKind, resolvedBase64, resolvedSize, file]);

  const codeOutline = useMemo(
    () => (resolvedText && (fileKind === "code" || fileKind === "text" || fileKind === "markdown") ? extractCodeOutline(resolvedText) : []),
    [resolvedText, fileKind],
  );

  const codeSettings = useMemo(
    () => ({
      ...DEFAULT_CODE_PREVIEW_SETTINGS,
      wrapLongLines: wrapLines,
      fontSizePx: 12.5,
    }),
    [wrapLines],
  );

  const getRelativePct = (clientX: number, clientY: number) => {
    const el = imgContainerRef.current;
    if (!el) return { xPct: 0, yPct: 0 };
    const r = el.getBoundingClientRect();
    return {
      xPct: Math.max(0, Math.min(100, ((clientX - r.left) / Math.max(1, r.width)) * 100)),
      yPct: Math.max(0, Math.min(100, ((clientY - r.top) / Math.max(1, r.height)) * 100)),
    };
  };

  const handleImgPointerDown = (e: React.PointerEvent) => {
    if (!pencilMode) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    const pt = getRelativePct(e.clientX, e.clientY);
    dragOriginRef.current = pt;
    setDrawingRect({ id: regions.length + 1, xPct: pt.xPct, yPct: pt.yPct, wPct: 0, hPct: 0 });
  };

  const handleImgPointerMove = (e: React.PointerEvent) => {
    if (!pencilMode || !dragOriginRef.current) return;
    const pt = getRelativePct(e.clientX, e.clientY);
    const orig = dragOriginRef.current;
    setDrawingRect({
      id: regions.length + 1,
      xPct: Math.min(orig.xPct, pt.xPct),
      yPct: Math.min(orig.yPct, pt.yPct),
      wPct: Math.abs(pt.xPct - orig.xPct),
      hPct: Math.abs(pt.yPct - orig.yPct),
    });
  };

  const handleImgPointerUp = () => {
    if (!pencilMode || !drawingRect) return;
    dragOriginRef.current = null;
    if (drawingRect.wPct >= 3 && drawingRect.hPct >= 3) {
      setRegions((prev) => [...prev, { ...drawingRect, id: prev.length + 1 }]);
    }
    setDrawingRect(null);
  };

  const renderAnnotatedImageDataUrl = (): string => {
    const imgEl = imgRef.current;
    const baseSrc = resolvedDataUrl || file?.dataUrl || "";
    if (!imgEl || regions.length === 0) return baseSrc;
    const w = imgEl.naturalWidth || imgEl.width || 640;
    const h = imgEl.naturalHeight || imgEl.height || 480;
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext("2d");
    if (!ctx) return baseSrc;
    ctx.drawImage(imgEl, 0, 0, w, h);
    const strokeW = Math.max(3, Math.round(Math.min(w, h) * 0.008));
    for (const r of regions) {
      const rx = (r.xPct / 100) * w;
      const ry = (r.yPct / 100) * h;
      const rw = (r.wPct / 100) * w;
      const rh = (r.hPct / 100) * h;
      ctx.fillStyle = "rgba(59, 130, 246, 0.16)";
      ctx.fillRect(rx, ry, rw, rh);
      ctx.strokeStyle = "#3B82F6";
      ctx.lineWidth = strokeW;
      ctx.strokeRect(rx, ry, rw, rh);
      const badgeR = Math.max(12, strokeW * 3.5);
      ctx.beginPath();
      ctx.arc(rx + badgeR, ry + badgeR, badgeR, 0, Math.PI * 2);
      ctx.fillStyle = "#3B82F6";
      ctx.fill();
      ctx.fillStyle = "#FFFFFF";
      ctx.font = `700 ${Math.round(badgeR * 1.15)}px system-ui, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(String(r.id), rx + badgeR, ry + badgeR + 1);
    }
    try {
      return canvas.toDataURL("image/png");
    } catch {
      return baseSrc;
    }
  };

  const handleDownload = useCallback(() => {
    if (!file) return;
    let href: string | null = null;
    let revokeUrl: string | null = null;
    if (fileKind === "image" && regions.length > 0) {
      href = renderAnnotatedImageDataUrl();
    } else if (resolvedDataUrl) {
      href = resolvedDataUrl;
    } else if (resolvedBase64) {
      const bytes = new Uint8Array(decodeBase64ToArrayBuffer(resolvedBase64));
      const blob = new Blob([bytes], { type: resolvedMime });
      revokeUrl = URL.createObjectURL(blob);
      href = revokeUrl;
    } else if (resolvedText !== null) {
      const blob = new Blob([resolvedText], { type: resolvedMime });
      revokeUrl = URL.createObjectURL(blob);
      href = revokeUrl;
    }
    if (!href) return;
    const a = document.createElement("a");
    a.href = href;
    a.download = file.name || "file";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    if (revokeUrl) {
      window.setTimeout(() => URL.revokeObjectURL(revokeUrl!), 1500);
    }
  }, [file, fileKind, regions, resolvedDataUrl, resolvedBase64, resolvedMime, resolvedText]);

  const handleCopySource = useCallback(() => {
    if (!resolvedText) return;
    void navigator.clipboard?.writeText(resolvedText);
    setCopiedSource(true);
    window.setTimeout(() => setCopiedSource(false), 1600);
  }, [resolvedText]);

  const handleSendFromDock = async () => {
    if (!file) return;
    const trimmed = draft.trim();
    if (!trimmed && regions.length === 0) return;

    const regionNotes = regions.map(
      (r) =>
        `Region #${r.id} (x:${Math.round(r.xPct)}%, y:${Math.round(r.yPct)}%, w:${Math.round(r.wPct)}%, h:${Math.round(r.hPct)}%)`,
    );

    const promptText =
      trimmed ||
      (regions.length > 0
        ? `Please inspect the ${regions.length} highlighted region(s) in "${file.name}": ${regionNotes.join("; ")}`
        : `Please inspect "${file.name}".`);

    const extraAtts: BotMessageAttachment[] =
      fileKind === "image" && regions.length > 0
        ? [
            {
              name: file.name,
              mimeType: "image/png",
              dataUrl: renderAnnotatedImageDataUrl(),
              markupNotes: regionNotes,
            },
          ]
        : [];

    setDraft("");
    setRegions([]);
    setPencilMode(false);
    setChatExpanded(true);
    await onSendMessage(
      extraAtts.length > 0 || trimmed.includes(file.name)
        ? promptText
        : `[Regarding "${file.name}"${file.workspacePath ? ` (${file.workspacePath})` : ""}]\n${promptText}`,
      extraAtts.length > 0 ? extraAtts : undefined,
    );
  };

  const handleDictate = async () => {
    if (dictating) return;
    setDictating(true);
    try {
      const res = await listenForSpeech(voicePrefs.language);
      if (res.transcript?.trim()) {
        setDraft((prev) =>
          prev.trim() ? `${prev.trim()} ${res.transcript!.trim()}` : res.transcript!.trim(),
        );
      }
    } finally {
      setDictating(false);
    }
  };

  const botAccent = bot.avatarColor || "#7C3AED";
  const accentLight = isLightHex(botAccent);
  const currentGalleryIdx = useMemo(() => {
    if (!file || fileKind !== "image" || !resolvedDataUrl) return -1;
    return galleryImages.findIndex((g) => g.dataUrl === resolvedDataUrl);
  }, [file, fileKind, resolvedDataUrl, galleryImages]);

  const showSourceTab =
    (viewMode === "secondary" && modes[1].label === "Source") ||
    (viewMode === "primary" && modes[0].label === "Source");
  const showInfoTab = viewMode === "secondary" && modes[1].label === "Info";

  return (
    <AnimatePresence>
      {file ? (
        <motion.div
          key="bot-universal-file-viewer"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          data-testid="bot-universal-file-viewer"
          className="fixed inset-0 z-[175] flex flex-col bg-background text-foreground"
        >
          {/* Top Viewer Bar (Matches Screenshot 14: Filename Pill + Notice + Segmented Preview/Source-Info Pill + Actions) */}
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-border/70 bg-background/95 px-3 pb-2.5 pt-[max(env(safe-area-inset-top),0.65rem)] backdrop-blur-md">
            <div className="flex min-w-0 flex-1 items-center gap-2">
              <div
                data-testid="bot-viewer-filename-pill"
                className="flex min-w-0 max-w-full items-center gap-2 rounded-full border border-border/80 bg-card px-3.5 py-1.5 shadow-2xs"
              >
                <span className="truncate text-[13px] font-medium text-foreground">
                  {file.name}
                </span>
              </div>
              {truncated ? (
                <span className="hidden truncate text-[12px] text-foreground-subtle sm:inline">
                  Showing the start of this file
                </span>
              ) : resolvedSize > 0 ? (
                <span className="hidden shrink-0 text-[12px] text-foreground-subtle sm:inline tabular-nums">
                  {formatFileSizeHuman(resolvedSize)}
                </span>
              ) : null}
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              {/* Context-aware Segmented Pill Toggle (`Preview | Source`, `Source | Info`, `Preview | Info`) */}
              <div
                role="tablist"
                aria-label="Viewer mode"
                data-testid="bot-viewer-mode-toggle"
                className="relative inline-flex items-center rounded-full border border-border/80 bg-card p-0.5 shadow-2xs"
              >
                {modes.map((m) => {
                  const active = viewMode === m.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      role="tab"
                      aria-selected={active}
                      data-testid={`bot-viewer-mode-${m.label.toLowerCase()}`}
                      onClick={() => setViewMode(m.id)}
                      className={`relative z-10 rounded-full px-3 py-1 text-[12.5px] font-medium transition-colors ${
                        active ? "text-foreground" : "text-foreground-subtle hover:text-foreground"
                      }`}
                    >
                      {active ? (
                        <motion.span
                          layoutId="bot-viewer-mode-pill"
                          transition={botSprings.snappy}
                          className="absolute inset-0 -z-10 rounded-full bg-surface shadow-2xs"
                        />
                      ) : null}
                      {m.label}
                    </button>
                  );
                })}
              </div>

              {/* Image Pencil Region-Boxing Button */}
              {fileKind === "image" && !showInfoTab ? (
                <button
                  type="button"
                  onClick={() => setPencilMode((v) => !v)}
                  aria-label="Annotate image regions"
                  data-testid="bot-viewer-pencil-btn"
                  className={`flex size-9 items-center justify-center rounded-full border shadow-2xs transition-colors ${
                    pencilMode
                      ? "border-blue-500 bg-blue-500 text-white"
                      : "border-border/80 bg-card text-foreground hover:bg-surface"
                  }`}
                >
                  <Pencil className="size-4" />
                </button>
              ) : null}

              {/* Source-mode Wrap & Copy Buttons */}
              {showSourceTab && resolvedText ? (
                <>
                  <button
                    type="button"
                    onClick={() => setWrapLines((w) => !w)}
                    aria-label="Toggle line wrap"
                    title="Toggle line wrap"
                    className={`hidden size-9 items-center justify-center rounded-full border shadow-2xs transition-colors sm:flex ${
                      wrapLines
                        ? "border-foreground/25 bg-surface text-foreground"
                        : "border-border/80 bg-card text-foreground-subtle hover:text-foreground"
                    }`}
                  >
                    <WrapText className="size-4" />
                  </button>
                  <button
                    type="button"
                    onClick={handleCopySource}
                    aria-label="Copy source"
                    data-testid="bot-viewer-copy-btn"
                    className="flex size-9 items-center justify-center rounded-full border border-border/80 bg-card text-foreground shadow-2xs transition-colors hover:bg-surface"
                  >
                    {copiedSource ? (
                      <Check className="size-4 text-emerald-500" />
                    ) : (
                      <Copy className="size-4" />
                    )}
                  </button>
                </>
              ) : null}

              {/* Open in Built-In Browser Button (when local path or HTML/SVG available) */}
              {(resolvedAbsPath || fileKind === "html" || fileKind === "svg") ? (
                <button
                  type="button"
                  onClick={() => {
                    const win = window as unknown as {
                      AndroidCodeBridge?: {
                        openFileInBrowser?: (path: string) => boolean;
                        openNativePreview?: (url?: string) => void;
                      };
                    };
                    if (resolvedAbsPath && win.AndroidCodeBridge?.openFileInBrowser?.(resolvedAbsPath)) {
                      return;
                    }
                    if (resolvedText && (fileKind === "html" || fileKind === "svg")) {
                      const blob = new Blob([resolvedText], {
                        type: fileKind === "svg" ? "image/svg+xml" : "text/html",
                      });
                      const url = URL.createObjectURL(blob);
                      if (win.AndroidCodeBridge?.openNativePreview) {
                        win.AndroidCodeBridge.openNativePreview(url);
                      } else {
                        window.open(url, "_blank", "noopener,noreferrer");
                      }
                    }
                  }}
                  aria-label="Open in built-in browser"
                  title="Open in built-in browser"
                  data-testid="bot-viewer-open-browser-btn"
                  className="flex size-9 items-center justify-center rounded-full border border-border/80 bg-card text-foreground shadow-2xs transition-colors hover:bg-surface"
                >
                  <Globe className="size-4" />
                </button>
              ) : null}

              {/* Download Button */}
              <button
                type="button"
                onClick={handleDownload}
                aria-label="Download file"
                data-testid="bot-viewer-download-btn"
                className="flex size-9 items-center justify-center rounded-full border border-border/80 bg-card text-foreground shadow-2xs transition-colors hover:bg-surface"
              >
                <Download className="size-4" />
              </button>

              {/* Close Button */}
              <button
                type="button"
                onClick={onClose}
                aria-label="Close file viewer"
                data-testid="bot-viewer-close-btn"
                className="flex size-9 items-center justify-center rounded-full border border-border/80 bg-card text-foreground shadow-2xs transition-colors hover:bg-surface"
              >
                <X className="size-4" />
              </button>
            </div>
          </div>

          {/* Main File Content Canvas */}
          <div className="relative min-h-0 flex-1 overflow-hidden">
            {loadingFile ? (
              <div className="flex h-full flex-col items-center justify-center gap-3 text-foreground-subtle">
                <Loader2 className="size-7 animate-spin" />
                <span className="text-sm font-medium">Opening {file.name}…</span>
              </div>
            ) : loadError ? (
              <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center">
                <div className="text-sm font-semibold text-rose-500">Unable to load file</div>
                <div className="max-w-sm text-xs text-foreground-subtle">{loadError}</div>
              </div>
            ) : showInfoTab ? (
              /* Rich Context-Aware Info & Outline Tab */
              <div
                data-testid="bot-viewer-info-panel"
                className="h-full overflow-y-auto px-4 py-5 pb-40"
              >
                <div className="mx-auto max-w-xl space-y-4">
                  <div className="rounded-[24px] border border-border/75 bg-card p-5 shadow-2xs space-y-4">
                    <div className="flex items-center gap-3">
                      <span className="flex size-11 items-center justify-center rounded-2xl bg-surface text-foreground">
                        <Info className="size-5" />
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[16px] font-semibold text-foreground">
                          {file.name}
                        </div>
                        <div className="text-xs text-foreground-subtle">
                          {getFileTypeMeta(fileKind, (file.name.split(".").pop() || "").toLowerCase()).label} · {resolvedMime}
                        </div>
                      </div>
                    </div>

                    <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
                      <div className="rounded-2xl bg-surface/75 px-3 py-2.5">
                        <div className="text-[11px] text-foreground-subtle">Size</div>
                        <div className="mt-0.5 text-[14px] font-semibold tabular-nums text-foreground">
                          {formatFileSizeHuman(resolvedSize) || "—"}
                        </div>
                      </div>
                      {resolvedLines > 0 ? (
                        <div className="rounded-2xl bg-surface/75 px-3 py-2.5">
                          <div className="text-[11px] text-foreground-subtle">Lines</div>
                          <div className="mt-0.5 text-[14px] font-semibold tabular-nums text-foreground">
                            {resolvedLines.toLocaleString()}
                          </div>
                        </div>
                      ) : null}
                      {imgDims ? (
                        <div className="rounded-2xl bg-surface/75 px-3 py-2.5">
                          <div className="text-[11px] text-foreground-subtle">Dimensions</div>
                          <div className="mt-0.5 text-[14px] font-semibold tabular-nums text-foreground">
                            {imgDims.w} × {imgDims.h}
                          </div>
                        </div>
                      ) : null}
                      {mediaDuration !== null && Number.isFinite(mediaDuration) ? (
                        <div className="rounded-2xl bg-surface/75 px-3 py-2.5">
                          <div className="text-[11px] text-foreground-subtle">Duration</div>
                          <div className="mt-0.5 text-[14px] font-semibold tabular-nums text-foreground">
                            {Math.floor(mediaDuration / 60)}:
                            {String(Math.floor(mediaDuration % 60)).padStart(2, "0")}
                          </div>
                        </div>
                      ) : null}
                      <div className="rounded-2xl bg-surface/75 px-3 py-2.5">
                        <div className="text-[11px] text-foreground-subtle">Format</div>
                        <div className="mt-0.5 text-[14px] font-semibold uppercase text-foreground">
                          {(file.name.split(".").pop() || fileKind).toUpperCase()}
                        </div>
                      </div>
                    </div>

                    {file.workspacePath ? (
                      <div className="rounded-2xl border border-border/60 bg-background px-3.5 py-2.5">
                        <div className="text-[11px] text-foreground-subtle">Workspace path</div>
                        <div className="mt-0.5 break-all font-mono text-[12px] text-foreground">
                          {file.workspacePath}
                        </div>
                      </div>
                    ) : null}
                  </div>

                  {/* Auto-extracted Symbols / Outline for Code & Markdown */}
                  {codeOutline.length > 0 ? (
                    <div className="rounded-[24px] border border-border/75 bg-card p-5 shadow-2xs space-y-2.5">
                      <div className="flex items-center justify-between">
                        <div className="flex items-center gap-2 text-[14px] font-semibold text-foreground">
                          <Code2 className="size-4 text-violet-500" />
                          Symbols &amp; Outline
                        </div>
                        <span className="text-xs text-foreground-subtle tabular-nums">
                          {codeOutline.length} detected
                        </span>
                      </div>
                      <div className="divide-y divide-border/50">
                        {codeOutline.map((sym, idx) => (
                          <button
                            key={`${sym.line}-${idx}`}
                            type="button"
                            onClick={() => setViewMode("primary")}
                            className="flex w-full items-center justify-between gap-2 py-2 text-left text-[13px] hover:opacity-80"
                          >
                            <span className="flex min-w-0 items-center gap-2">
                              <span className="rounded-md bg-violet-500/12 px-1.5 py-0.5 font-mono text-[10.5px] font-semibold text-violet-500">
                                {sym.kind}
                              </span>
                              <span className="truncate font-mono text-foreground">{sym.name}</span>
                            </span>
                            <span className="shrink-0 font-mono text-[11px] text-foreground-subtle tabular-nums">
                              L{sym.line}
                            </span>
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : null}
                </div>
              </div>
            ) : showSourceTab && resolvedText !== null ? (
              /* Shiki Syntax-Highlighted Code & Source Viewer */
              <div
                data-testid="bot-viewer-source-panel"
                className="h-full overflow-hidden pb-32"
              >
                <CodeContent
                  code={resolvedText}
                  language={inferCodeLanguage(file.name, resolvedText)}
                  codePreviewSettings={codeSettings}
                  codeTheme={resolvedTheme === "dark" ? "github-dark" : "github-light"}
                  theme={resolvedTheme}
                  wrapLongLines={wrapLines}
                  className="h-full"
                />
              </div>
            ) : fileKind === "html" && resolvedText !== null ? (
              /* Live Interactive Sandboxed HTML Preview (Screenshot 10!) */
              <div data-testid="bot-viewer-html-preview" className="h-full w-full pb-28">
                <iframe
                  title={file.name}
                  srcDoc={resolvedText}
                  sandbox="allow-scripts allow-forms allow-popups allow-modals"
                  className="h-full w-full border-0 bg-white"
                />
              </div>
            ) : fileKind === "svg" && resolvedText !== null ? (
              /* Crisp Scalable SVG Canvas */
              <div
                data-testid="bot-viewer-svg-preview"
                className="flex h-full flex-col items-center justify-center gap-3 p-4 pb-36"
              >
                <div className="flex items-center gap-1 rounded-full border border-border/75 bg-card p-0.5 text-[11.5px]">
                  {(["checker", "light", "dark"] as const).map((bg) => (
                    <button
                      key={bg}
                      type="button"
                      onClick={() => setSvgBg(bg)}
                      className={`rounded-full px-2.5 py-0.5 capitalize ${
                        svgBg === bg ? "bg-surface font-semibold text-foreground" : "text-foreground-subtle"
                      }`}
                    >
                      {bg}
                    </button>
                  ))}
                </div>
                <div
                  className={`flex max-h-[62vh] max-w-[92vw] items-center justify-center overflow-auto rounded-2xl border border-border/75 p-4 ${
                    svgBg === "light"
                      ? "bg-white"
                      : svgBg === "dark"
                        ? "bg-zinc-900"
                        : "bg-[repeating-conic-gradient(#80808022_0%_25%,transparent_0%_50%)] [background-size:16px_16px]"
                  }`}
                >
                  <img
                    src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(resolvedText)}`}
                    alt={file.name}
                    className="max-h-[56vh] max-w-full object-contain"
                  />
                </div>
              </div>
            ) : fileKind === "markdown" && resolvedText !== null ? (
              /* Full GFM + Mermaid + KaTeX Markdown Renderer */
              <div data-testid="bot-viewer-markdown-preview" className="h-full overflow-hidden pb-32">
                <MarkdownPreviewContent
                  content={resolvedText}
                  sourceTitle={file.name}
                  sourcePath={file.workspacePath}
                  theme={resolvedTheme}
                  codePreviewSettings={codeSettings}
                />
              </div>
            ) : fileKind === "json" && resolvedText !== null ? (
              /* Interactive Collapsible JSON Tree */
              <div data-testid="bot-viewer-json-preview" className="h-full">
                <JsonTreeViewer text={resolvedText} />
              </div>
            ) : fileKind === "csv" && resolvedText !== null ? (
              /* Interactive Spreadsheet Table */
              <div data-testid="bot-viewer-csv-preview" className="h-full">
                <CsvTableViewer
                  text={resolvedText}
                  isTsv={file.name.toLowerCase().endsWith(".tsv") || resolvedMime === "text/tab-separated-values"}
                />
              </div>
            ) : fileKind === "pdf" && pdfBytes ? (
              /* Real Multi-Page PDF.js Viewer */
              <div data-testid="bot-viewer-pdf-preview" className="h-full overflow-hidden pb-32">
                <PdfPreviewContent source={pdfBytes} labels={PDF_LABELS} />
              </div>
            ) : (fileKind === "excel" || fileKind === "docx" || fileKind === "doc") && officePreview ? (
              /* Real SheetJS Excel & Word Document Viewer */
              <div
                data-testid={`bot-viewer-${fileKind}-preview`}
                className="h-full overflow-hidden pb-32"
              >
                <PreviewPaneOfficeContent
                  kind={fileKind}
                  preview={officePreview}
                  loading={false}
                  error={null}
                  resolvedTheme={resolvedTheme}
                  sourcePath={officePreview.path}
                />
              </div>
            ) : fileKind === "pptx" && pptxBuffer ? (
              /* Real Slide Deck PowerPoint Viewer */
              <div data-testid="bot-viewer-pptx-preview" className="h-full overflow-hidden pb-32">
                <PptxPreviewContent data={pptxBuffer} fileName={file.name} labels={PPTX_LABELS} />
              </div>
            ) : fileKind === "image" && resolvedDataUrl ? (
              /* Image Viewer + Pencil Region Boxing + Gallery Strip (Screenshot 12!) */
              <div
                data-testid="bot-viewer-image-preview"
                className="flex h-full flex-col items-center justify-center gap-3 overflow-y-auto px-4 pb-40 pt-3"
              >
                {pencilMode ? (
                  <div className="flex items-center gap-2 rounded-full border border-blue-500/35 bg-blue-500/12 px-3 py-1 text-[12px] font-medium text-blue-600 dark:text-blue-400">
                    <span>Drag on image to box a region for {bot.name}</span>
                    {regions.length > 0 ? (
                      <button
                        type="button"
                        onClick={() => setRegions([])}
                        className="rounded-full bg-blue-500/20 px-2 py-0.5 text-[11px] font-semibold"
                      >
                        Clear ({regions.length})
                      </button>
                    ) : null}
                  </div>
                ) : null}

                <div
                  ref={imgContainerRef}
                  onPointerDown={handleImgPointerDown}
                  onPointerMove={handleImgPointerMove}
                  onPointerUp={handleImgPointerUp}
                  className={`relative inline-block max-h-[58vh] max-w-full overflow-hidden rounded-2xl border border-border/60 shadow-lg select-none ${
                    pencilMode ? "cursor-crosshair touch-none" : ""
                  }`}
                >
                  <img
                    ref={imgRef}
                    src={resolvedDataUrl}
                    alt={file.name}
                    draggable={false}
                    onLoad={(e) => {
                      const img = e.currentTarget;
                      if (img.naturalWidth && img.naturalHeight) {
                        setImgDims({ w: img.naturalWidth, h: img.naturalHeight });
                      }
                    }}
                    className="block max-h-[58vh] max-w-full object-contain"
                  />
                  {[...regions, ...(drawingRect ? [drawingRect] : [])].map((r, idx) => (
                    <div
                      key={`${r.id}-${idx}`}
                      style={{
                        left: `${r.xPct}%`,
                        top: `${r.yPct}%`,
                        width: `${r.wPct}%`,
                        height: `${r.hPct}%`,
                      }}
                      className="pointer-events-none absolute rounded-lg border-2 border-blue-500 bg-blue-500/18"
                    >
                      <span className="absolute -left-1.5 -top-1.5 flex size-5 items-center justify-center rounded-full bg-blue-500 text-[10px] font-bold text-white shadow">
                        {r.id}
                      </span>
                    </div>
                  ))}
                </div>

                {/* Caption + Gallery Strip (Screenshot 12!) */}
                {galleryImages.length > 1 ? (
                  <div className="flex flex-col items-center gap-2">
                    <span className="text-[12px] text-foreground-subtle">
                      {file.name}
                      {currentGalleryIdx >= 0 ? ` · ${currentGalleryIdx + 1} / ${galleryImages.length}` : ""}
                    </span>
                    <div className="flex max-w-full items-center gap-2 overflow-x-auto px-2 py-0.5">
                      {galleryImages.map((g, idx) => {
                        const active = g.dataUrl === resolvedDataUrl;
                        return (
                          <button
                            key={`${g.name}-${idx}`}
                            type="button"
                            onClick={() =>
                              onSelectFile({
                                name: g.name,
                                mimeType: "image/png",
                                dataUrl: g.dataUrl,
                              })
                            }
                            className={`size-11 shrink-0 overflow-hidden rounded-xl border-2 transition-all ${
                              active
                                ? "border-foreground scale-105 shadow-xs"
                                : "border-transparent opacity-60 hover:opacity-95"
                            }`}
                          >
                            <img src={g.dataUrl} alt={g.name} className="size-full object-cover" />
                          </button>
                        );
                      })}
                    </div>
                  </div>
                ) : null}
              </div>
            ) : fileKind === "video" && resolvedDataUrl ? (
              /* Native Video Player */
              <div
                data-testid="bot-viewer-video-preview"
                className="flex h-full items-center justify-center p-4 pb-36"
              >
                <video
                  src={resolvedDataUrl}
                  controls
                  playsInline
                  onLoadedMetadata={(e) => setMediaDuration(e.currentTarget.duration)}
                  className="max-h-[64vh] max-w-full rounded-2xl border border-border/75 bg-black shadow-lg"
                />
              </div>
            ) : fileKind === "audio" && resolvedDataUrl ? (
              /* Styled Audio Player */
              <div
                data-testid="bot-viewer-audio-preview"
                className="flex h-full items-center justify-center p-6 pb-36"
              >
                <div className="w-full max-w-md rounded-[26px] border border-border/75 bg-card p-6 text-center shadow-sm space-y-4">
                  <div className="mx-auto flex size-16 items-center justify-center rounded-2xl bg-indigo-500/12 text-indigo-500">
                    <FileAudio2 className="size-8" />
                  </div>
                  <div className="truncate text-base font-semibold text-foreground">{file.name}</div>
                  <audio
                    src={resolvedDataUrl}
                    controls
                    onLoadedMetadata={(e) => setMediaDuration(e.currentTarget.duration)}
                    className="w-full"
                  />
                </div>
              </div>
            ) : (
              /* Clean Fallback Card for Binary / Archive / Unsupported Formats */
              <div className="flex h-full items-center justify-center p-6 pb-36">
                <div className="w-full max-w-sm rounded-[26px] border border-border/75 bg-card p-6 text-center shadow-sm space-y-3">
                  <div className="mx-auto flex size-14 items-center justify-center rounded-2xl bg-surface text-foreground-subtle">
                    <FileArchive className="size-7" />
                  </div>
                  <div className="truncate text-[15px] font-semibold text-foreground">{file.name}</div>
                  <div className="text-xs text-foreground-subtle">
                    {resolvedMime} {resolvedSize > 0 ? `· ${formatFileSizeHuman(resolvedSize)}` : ""}
                  </div>
                  <button
                    type="button"
                    onClick={handleDownload}
                    className="inline-flex items-center gap-1.5 rounded-full bg-violet-600 px-4 py-2 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                  >
                    <Download className="size-3.5" /> Download file
                  </button>
                </div>
              </div>
            )}

            {/* Floating Unified Bottom Dock + Expandable `^`/`v` Live Bot Session Chat Drawer (Screenshots 10-13!) */}
            <div className="pointer-events-none absolute inset-x-0 bottom-0 top-2 z-30 flex flex-col justify-end items-center px-3 pb-[max(env(safe-area-inset-bottom),0.55rem)]">
              <motion.div
                layout
                transition={botSprings.sheet}
                data-testid="bot-viewer-floating-dock"
                className="pointer-events-auto flex max-h-full w-full max-w-[540px] flex-col overflow-hidden rounded-[24px] border border-border/85 bg-card/98 shadow-[0_14px_44px_rgba(0,0,0,0.22)] backdrop-blur-md"
              >
                {/* Header Row: Collapsed shows `[Bot] <filename> [^]`, Expanded shows `[Bot] <Bot Name> [v]` */}
                <div className="flex shrink-0 items-center justify-between gap-2.5 px-3.5 py-2.5">
                  <button
                    type="button"
                    onClick={() => setChatExpanded((v) => !v)}
                    className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                  >
                    <BotMascotAvatar
                      botId={bot.id}
                      shape={bot.avatarShape}
                      color={bot.avatarColor}
                      imageUrl={bot.avatarImageUrl}
                      size={22}
                      mood={sending ? "thinking" : voiceCallActive ? "listening" : "idle"}
                      seed={bot.botKey}
                    />
                    <span className="truncate text-[13.5px] font-medium text-foreground">
                      {chatExpanded ? bot.name : file.name}
                    </span>
                    {!chatExpanded && regions.length > 0 ? (
                      <span className="shrink-0 rounded-full bg-blue-500/15 px-2 py-0.5 text-[11px] font-semibold text-blue-500">
                        {regions.length} {regions.length === 1 ? "region" : "regions"}
                      </span>
                    ) : null}
                  </button>

                  {/* Chevron `^` / `v` button aligned directly above the Voice/Send button! */}
                  <button
                    type="button"
                    onClick={() => setChatExpanded((v) => !v)}
                    aria-label={chatExpanded ? "Collapse bot chat" : "Expand bot chat"}
                    data-testid={
                      chatExpanded ? "bot-viewer-collapse-chat-btn" : "bot-viewer-expand-chat-btn"
                    }
                    className="flex size-8 shrink-0 items-center justify-center rounded-full text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground"
                  >
                    {chatExpanded ? (
                      <ChevronDown className="size-4.5" />
                    ) : (
                      <ChevronUp className="size-4.5" />
                    )}
                  </button>
                </div>

                {/* Expanded Live Bot Session Chat Panel (Screenshots 11 & 13!) */}
                <AnimatePresence initial={false}>
                  {chatExpanded ? (
                    <motion.div
                      key="viewer-live-chat-drawer"
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: "auto", opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={botSprings.sheet}
                      data-testid="bot-viewer-chat-drawer"
                      className="relative flex min-h-0 flex-1 flex-col overflow-hidden border-t border-border/60"
                    >
                      <div
                        ref={drawerScrollRef}
                        onScroll={(e) => {
                          const el = e.currentTarget;
                          const dist = el.scrollHeight - el.scrollTop - el.clientHeight;
                          setDrawerAtBottom(dist < 48);
                        }}
                        className="max-h-[46vh] min-h-0 flex-1 overflow-y-auto px-3.5 py-3 space-y-2.5"
                      >
                        {messages.length === 0 ? (
                          <div className="py-8 text-center text-xs text-foreground-subtle">
                            Ask {bot.name} anything about {file.name}.
                          </div>
                        ) : (
                          messages.slice(-30).map((m, idx, arr) => {
                            const prev = idx > 0 ? arr[idx - 1] : null;
                            const showTs =
                              idx === 0 || (prev && m.createdAtMs - prev.createdAtMs >= 5 * 60_000);
                            const isUser = m.role === "user";
                            const imgAtts = (m.attachments ?? []).filter((a) => Boolean(a.dataUrl));
                            const fileAtts = (m.attachments ?? []).filter((a) => !a.dataUrl);

                            return (
                              <div key={m.id} className="space-y-1.5">
                                {showTs ? (
                                  <div className="py-0.5 text-center text-[10.5px] font-medium text-foreground-subtle/75">
                                    {formatChatTimestampVi(m.createdAtMs)}
                                  </div>
                                ) : null}
                                {isUser ? (
                                  <div className="flex justify-end">
                                    <div
                                      style={{
                                        backgroundColor: botAccent,
                                        color: accentLight ? "#141413" : "#FFFFFF",
                                      }}
                                      className="max-w-[85%] rounded-[18px] px-3 py-2 text-[13.5px] leading-relaxed shadow-2xs space-y-1.5"
                                    >
                                      {imgAtts.length > 0 ? (
                                        <div className="flex flex-wrap gap-1.5">
                                          {imgAtts.map((a, ai) => (
                                            <button
                                              key={ai}
                                              type="button"
                                              onClick={() =>
                                                onSelectFile({
                                                  name: a.name,
                                                  mimeType: a.mimeType,
                                                  dataUrl: a.dataUrl,
                                                })
                                              }
                                              className="overflow-hidden rounded-xl border border-white/25"
                                            >
                                              <img
                                                src={a.dataUrl}
                                                alt={a.name}
                                                className="max-h-28 object-cover"
                                              />
                                            </button>
                                          ))}
                                        </div>
                                      ) : null}
                                      {fileAtts.length > 0 ? (
                                        <div className="flex flex-col gap-1.5">
                                          {fileAtts.map((a, ai) => (
                                            <BotAttachmentFileCard
                                              key={ai}
                                              attachment={a}
                                              compact
                                              inverted
                                              onClick={() =>
                                                onSelectFile({
                                                  name: a.name,
                                                  mimeType: a.mimeType,
                                                  sizeBytes: a.sizeBytes,
                                                  workspacePath: a.workspacePath,
                                                  textContent: a.textPreview,
                                                })
                                              }
                                            />
                                          ))}
                                        </div>
                                      ) : null}
                                      <div className="whitespace-pre-wrap break-words">{m.content}</div>
                                    </div>
                                  </div>
                                ) : (
                                  <div className="flex flex-col items-start gap-1.5">
                                    {(() => {
                                      const cleanDrawerText = stripTemplateCardBlocks(
                                        stripStructuredCardBlocks(m.content),
                                      ).trim();
                                      if (!cleanDrawerText) return null;
                                      return (
                                        <div
                                          data-testid="bot-viewer-drawer-assistant-bubble"
                                          className="max-w-[92%] overflow-hidden break-words rounded-[18px] bg-surface/85 px-3 py-2 text-[13.5px] leading-relaxed text-foreground"
                                        >
                                          <MessageResponse
                                            className="min-w-0 break-words [&_p]:my-1 [&_ul]:my-1 [&_ol]:my-1"
                                            theme={resolvedTheme}
                                            codePreviewSettings={codeSettings}
                                          >
                                            {cleanDrawerText}
                                          </MessageResponse>
                                        </div>
                                      );
                                    })()}
                                    {imgAtts.length > 0 ? (
                                      <div className="flex flex-wrap gap-1.5">
                                        {imgAtts.map((a, ai) => (
                                          <button
                                            key={ai}
                                            type="button"
                                            onClick={() =>
                                              onSelectFile({
                                                name: a.name,
                                                mimeType: a.mimeType,
                                                dataUrl: a.dataUrl,
                                              })
                                            }
                                            className="overflow-hidden rounded-xl border border-border/70"
                                          >
                                            <img
                                              src={a.dataUrl}
                                              alt={a.name}
                                              className="max-h-28 object-cover"
                                            />
                                          </button>
                                        ))}
                                      </div>
                                    ) : null}
                                    {fileAtts.length > 0 ? (
                                      <div className="flex flex-wrap gap-1.5">
                                        {fileAtts.map((a, ai) => (
                                          <BotAttachmentFileCard
                                            key={ai}
                                            attachment={a}
                                            compact
                                            onClick={() =>
                                              onSelectFile({
                                                name: a.name,
                                                mimeType: a.mimeType,
                                                sizeBytes: a.sizeBytes,
                                                workspacePath: a.workspacePath,
                                                textContent: a.textPreview,
                                              })
                                            }
                                          />
                                        ))}
                                      </div>
                                    ) : null}
                                  </div>
                                )}
                              </div>
                            );
                          })
                        )}

                        {sending && liveStatus?.partialReply?.trim() ? (
                          <div className="max-w-[92%] overflow-hidden break-words rounded-[18px] bg-surface/85 px-3 py-2 text-[13.5px] leading-relaxed text-foreground">
                            <MessageResponse
                              className="min-w-0 break-words [&_p]:my-1 [&_ul]:my-1 [&_ol]:my-1"
                              theme={resolvedTheme}
                              codePreviewSettings={codeSettings}
                            >
                              {stripTemplateCardBlocks(
                                stripStructuredCardBlocks(liveStatus.partialReply),
                              )}
                            </MessageResponse>
                          </div>
                        ) : null}

                        {sending ? (
                          <BotActivityStatusLine bot={bot} mode="thinking" liveStatus={liveStatus} />
                        ) : null}
                      </div>

                      {/* Floating Scroll-to-Bottom Button inside Drawer (Screenshot 13!) */}
                      {!drawerAtBottom ? (
                        <button
                          type="button"
                          onClick={() => {
                            const el = drawerScrollRef.current;
                            if (el) el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
                          }}
                          aria-label="Scroll to latest message"
                          className="absolute bottom-2.5 left-1/2 -translate-x-1/2 flex size-8 items-center justify-center rounded-full border border-border/80 bg-card/95 text-foreground shadow-md"
                        >
                          <ArrowDown className="size-4" />
                        </button>
                      ) : null}
                    </motion.div>
                  ) : null}
                </AnimatePresence>

                {/* Active Voice Call Strip nested seamlessly inside the same unified dock */}
                {voiceCallActive ? (
                  <div className="flex items-center justify-between gap-2 border-t border-border/60 bg-surface/55 px-3.5 py-2">
                    <div className="flex min-w-0 items-center gap-2">
                      <span
                        className="flex h-4 items-center gap-[2.5px] shrink-0"
                        style={{ color: botAccent }}
                        aria-hidden="true"
                      >
                        {[0.45, 0.9, 0.65, 0.35].map((base, idx) => {
                          const scale =
                            voicePhase === "speaking" || voicePhase === "listening"
                              ? Math.min(1, base + Math.max(0.1, micLevel) * 0.55)
                              : 0.3;
                          return (
                            <span
                              key={idx}
                              style={{
                                height: `${Math.max(4, Math.round(scale * 16))}px`,
                                transition: "height 140ms ease",
                              }}
                              className="w-[2.5px] rounded-full bg-current"
                            />
                          );
                        })}
                      </span>
                      <span className="truncate text-[12px] font-medium text-foreground-subtle">
                        {partialTranscript ||
                          (voiceTurns.length > 0
                            ? voiceTurns[voiceTurns.length - 1]?.text
                            : voicePhase === "listening"
                              ? "Listening…"
                              : voicePhase === "speaking"
                                ? "Speaking…"
                                : "Voice connected")}
                      </span>
                    </div>
                    <div className="flex shrink-0 items-center gap-1">
                      <button
                        type="button"
                        onClick={onToggleVoiceMute}
                        aria-label={voiceMuted ? "Unmute" : "Mute"}
                        className="flex size-7 items-center justify-center rounded-full bg-card text-foreground"
                      >
                        {voiceMuted ? <MicOff className="size-3.5 text-rose-500" /> : <Mic className="size-3.5" />}
                      </button>
                      <button
                        type="button"
                        onClick={onExpandVoiceFullScreen}
                        aria-label="Voice settings"
                        className="flex size-7 items-center justify-center rounded-full bg-card text-foreground"
                      >
                        <Settings className="size-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={onEndVoiceCall}
                        aria-label="End voice call"
                        className="flex size-7 items-center justify-center rounded-full bg-rose-500 text-white"
                      >
                        <PhoneOff className="size-3.5" />
                      </button>
                    </div>
                  </div>
                ) : null}

                {/* Unified Bottom Composer Row (`[+] Message about "<filename>" [Mic] [Voice / Send]`) */}
                <div className="flex shrink-0 items-center gap-2 border-t border-border/60 px-2.5 py-2">
                  <button
                    type="button"
                    onClick={() => {
                      if (fileKind === "image") {
                        setPencilMode((v) => !v);
                      } else {
                        onAttachFile?.();
                      }
                    }}
                    aria-label={fileKind === "image" ? "Annotate region" : "Attach file"}
                    className="flex size-9 shrink-0 items-center justify-center rounded-full border border-border/75 bg-background text-foreground hover:bg-surface"
                  >
                    <Plus className="size-4.5" />
                  </button>

                  <input
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        void handleSendFromDock();
                      }
                    }}
                    placeholder={`Message about "${file.name}"`}
                    data-testid="bot-viewer-chat-input"
                    className="min-w-0 flex-1 bg-transparent text-[14px] text-foreground outline-none placeholder:text-foreground-subtle/75"
                  />

                  <button
                    type="button"
                    onClick={() => void handleDictate()}
                    aria-label="Voice dictation"
                    className={`flex size-9 shrink-0 items-center justify-center rounded-full transition-colors ${
                      dictating
                        ? "bg-rose-500/15 text-rose-500"
                        : "bg-surface/80 text-foreground-subtle hover:text-foreground"
                    }`}
                  >
                    <Mic className="size-4" />
                  </button>

                  {!voiceCallActive ? (
                    <button
                      type="button"
                      onClick={onStartVoiceCall}
                      aria-label="Start voice chat"
                      data-testid="bot-viewer-voice-btn"
                      className={`flex size-9 shrink-0 items-center justify-center rounded-full shadow-2xs transition-transform active:scale-95 ${
                        !sending && !draft.trim() && regions.length === 0
                          ? "bg-[#2563EB] text-white shadow-[0_3px_12px_-2px_rgba(37,99,235,0.45)] hover:bg-[#1D4ED8]"
                          : "border border-border/80 bg-surface text-foreground dark:bg-white/12"
                      }`}
                    >
                      <span className="flex items-center gap-[2.5px]">
                        <span className="h-2 w-[2px] rounded-full bg-current" />
                        <span className="h-3.5 w-[2px] rounded-full bg-current" />
                        <span className="h-2.5 w-[2px] rounded-full bg-current" />
                        <span className="h-1.5 w-[2px] rounded-full bg-current" />
                      </span>
                    </button>
                  ) : null}

                  {draft.trim() || regions.length > 0 ? (
                    <button
                      type="button"
                      onClick={() => void handleSendFromDock()}
                      aria-label={sending ? "Queue next task" : "Send message"}
                      data-testid="bot-viewer-chat-send"
                      className="flex size-9 shrink-0 items-center justify-center rounded-full bg-[#2563EB] text-white shadow-[0_3px_12px_-2px_rgba(37,99,235,0.45)] transition-transform active:scale-95 hover:bg-[#1D4ED8]"
                    >
                      <ArrowUp className="size-4.5 stroke-[2.25]" />
                    </button>
                  ) : sending ? (
                    <button
                      type="button"
                      onClick={onStopRun}
                      aria-label="Stop response"
                      className="flex size-9 shrink-0 items-center justify-center rounded-full border border-border/80 bg-surface shadow-2xs transition-colors hover:bg-rose-500/12 dark:bg-white/12"
                    >
                      <Square className="size-3 rounded-[2px] fill-rose-500 text-rose-500" />
                    </button>
                  ) : null}
                </div>
              </motion.div>
            </div>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
