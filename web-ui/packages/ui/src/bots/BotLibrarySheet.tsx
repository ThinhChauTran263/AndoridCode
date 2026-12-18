/**
 * Dedicated Full-Screen Bot Library Sheet (Image 5):
 * - Top bar: `<` Back | `Library` | `[Starred-only Filter]` `[Search]`
 * - Filter chips: `All` | `Media` | `Links` | `Files`
 * - Automatically aggregates:
 *     1. Real Media (images attached in chat + image artifacts)
 *     2. Real Links (every http/https URL extracted from chat with site favicon & domain)
 *     3. Real Files (saved Library artifacts + non-image attachments with reader/download)
 * - Grouped chronologically under `Today`, `This Week`, and `Earlier`
 * - Real SQLite-persisted Star toggle on EVERY item (`botsApi.toggleLibraryStar`)!
 */
import { useEffect, useMemo, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  ChevronLeft,
  Copy,
  Download,
  ExternalLink,
  FileCode2,
  FileText,
  Globe,
  ListFilter,
  Search,
  Star,
  X,
} from "lucide-react";
import { botsApi, type BotDetailResponse } from "./botsRpc.js";
import type { BotViewerFileTarget } from "./BotUniversalFileViewerModal.js";
import { botSprings } from "./motionTokens.js";

type LibraryTab = "all" | "media" | "links" | "files";

interface UnifiedLibraryEntry {
  refKey: string;
  category: "media" | "links" | "files";
  title: string;
  subtitle: string;
  createdAtMs: number;
  imageDataUrl?: string;
  url?: string;
  host?: string;
  fileContent?: string;
  fileName?: string;
  mimeType?: string;
  sizeBytes?: number;
  workspacePath?: string;
}

const URL_EXTRACT_RE = /https?:\/\/[^\s<>)"'`\]]+/gi;

function formatRelativeAge(tsMs: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
  if (diffSec < 60) return "Just now";
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h ago`;
  const days = Math.floor(hrs / 24);
  if (days < 7) return `${days}d ago`;
  const d = new Date(tsMs);
  const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  return `${months[d.getMonth()] ?? ""} ${d.getDate()}`;
}

function bucketLabel(tsMs: number): "Today" | "This Week" | "Earlier" {
  const now = new Date();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  if (tsMs >= startToday) return "Today";
  if (tsMs >= startToday - 6 * 86_400_000) return "This Week";
  return "Earlier";
}

function LinkFavicon({ host }: { host: string }) {
  const [failed, setFailed] = useState(false);
  if (failed || !host) {
    return (
      <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-surface text-foreground-subtle">
        <Globe className="size-4.5" />
      </span>
    );
  }
  return (
    <span className="flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-xl border border-border/60 bg-background">
      <img
        src={`https://www.google.com/s2/favicons?domain=${encodeURIComponent(host)}&sz=64`}
        alt={host}
        onError={() => setFailed(true)}
        className="size-6 rounded-md object-contain"
      />
    </span>
  );
}

function openExternalUrlSafe(url: string) {
  const win = window as unknown as {
    AndroidCodeBridge?: { openExternalUrl?: (u: string) => void };
  };
  if (win.AndroidCodeBridge?.openExternalUrl) {
    try {
      win.AndroidCodeBridge.openExternalUrl(url);
      return;
    } catch {
      // fall back to window.open
    }
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

export function BotLibrarySheet({
  open,
  detail,
  onClose,
  onDetailChange,
  onOpenImage,
  onOpenFile,
}: {
  open: boolean;
  detail: BotDetailResponse;
  onClose: () => void;
  onDetailChange: (next: BotDetailResponse) => void;
  onOpenImage?: (img: { dataUrl: string; name: string }) => void;
  onOpenFile?: (file: BotViewerFileTarget) => void;
}) {
  const { bot } = detail;
  const [tab, setTab] = useState<LibraryTab>("all");
  const [starredOnly, setStarredOnly] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [previewFile, setPreviewFile] = useState<UnifiedLibraryEntry | null>(null);
  const [copiedFile, setCopiedFile] = useState(false);
  const [starringKey, setStarringKey] = useState<string | null>(null);

  // Refresh bot detail whenever Library opens so newly saved/created workspace files appear immediately.
  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    void botsApi
      .get(bot.id)
      .then((fresh) => {
        if (!cancelled) onDetailChange(fresh);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [open, bot.id]);

  const starSet = useMemo(
    () => new Set(detail.libraryStars ?? []),
    [detail.libraryStars],
  );

  const allEntries = useMemo<UnifiedLibraryEntry[]>(() => {
    const entries: UnifiedLibraryEntry[] = [];
    const seenUrls = new Set<string>();

    // 1. Scan messages newest-first for Media attachments, File attachments, and Links
    const sortedMsgs = [...(detail.messages ?? [])].sort(
      (a, b) => b.createdAtMs - a.createdAtMs,
    );
    for (const msg of sortedMsgs) {
      // Attachments (Images & Files)
      for (let i = 0; i < (msg.attachments ?? []).length; i += 1) {
        const att = msg.attachments![i];
        if (!att) continue;
        if (att.dataUrl) {
          entries.push({
            refKey: `media:${msg.id}:${i}`,
            category: "media",
            title: att.name || "Image",
            subtitle: `Image · ${formatRelativeAge(msg.createdAtMs)}`,
            createdAtMs: msg.createdAtMs,
            imageDataUrl: att.dataUrl,
            mimeType: att.mimeType,
            sizeBytes: att.sizeBytes,
            workspacePath: att.workspacePath,
          });
        } else {
          entries.push({
            refKey: `attfile:${msg.id}:${i}`,
            category: "files",
            title: att.name || "Attachment",
            subtitle: `File · ${formatRelativeAge(msg.createdAtMs)}`,
            createdAtMs: msg.createdAtMs,
            fileContent: att.textPreview || "",
            fileName: att.name,
            mimeType: att.mimeType,
            sizeBytes: att.sizeBytes,
            workspacePath: att.workspacePath,
          });
        }
      }

      // Extracted Links
      URL_EXTRACT_RE.lastIndex = 0;
      let match: RegExpExecArray | null;
      while ((match = URL_EXTRACT_RE.exec(msg.content)) !== null) {
        const rawUrl = match[0].replace(/[.,;:!?)]+$/, "");
        if (!rawUrl || seenUrls.has(rawUrl)) continue;
        seenUrls.add(rawUrl);
        let host = "";
        let displayTitle = rawUrl;
        try {
          const parsed = new URL(rawUrl);
          host = parsed.hostname.replace(/^www\./, "");
          const pathPart = `${parsed.pathname}${parsed.search}`.replace(/\/$/, "");
          displayTitle = pathPart ? `${host}${pathPart}` : host;
        } catch {
          displayTitle = rawUrl;
        }
        entries.push({
          refKey: `link:${rawUrl}`,
          category: "links",
          title: displayTitle,
          subtitle: host || rawUrl,
          createdAtMs: msg.createdAtMs,
          url: rawUrl,
          host,
        });
      }
    }

    // 2. Saved Bot Library Artifacts (Markdown reports, code blocks, files)
    for (const lib of detail.library ?? []) {
      const isImg = lib.kind === "image" && lib.pathOrRef.startsWith("data:image/");
      const looksWorkspacePath =
        Boolean(lib.pathOrRef) &&
        !lib.pathOrRef.startsWith("data:") &&
        !lib.pathOrRef.startsWith("http://") &&
        !lib.pathOrRef.startsWith("https://");
      const resolvedFileName =
        looksWorkspacePath && lib.pathOrRef.includes(".")
          ? lib.pathOrRef.split("/").pop() || lib.title
          : lib.title.includes(".")
            ? lib.title
            : `${lib.title.replace(/[^\w.-]+/g, "_") || "artifact"}.md`;
      entries.push({
        refKey: `lib:${lib.id}`,
        category: isImg ? "media" : "files",
        title: lib.title || "Saved Artifact",
        subtitle: `${isImg ? "Image" : lib.kind === "report" ? "Report" : "File"} · ${formatRelativeAge(lib.createdAtMs)}`,
        createdAtMs: lib.createdAtMs,
        imageDataUrl: isImg ? lib.pathOrRef : undefined,
        fileContent: lib.content || (!looksWorkspacePath ? lib.summary || lib.pathOrRef : undefined),
        fileName: resolvedFileName,
        mimeType: lib.mimeType,
        workspacePath: looksWorkspacePath ? lib.pathOrRef : undefined,
      });
    }

    entries.sort((a, b) => b.createdAtMs - a.createdAtMs);
    return entries;
  }, [detail.messages, detail.library]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return allEntries.filter((item) => {
      if (tab !== "all" && item.category !== tab) return false;
      if (starredOnly && !starSet.has(item.refKey)) return false;
      if (q) {
        return (
          item.title.toLowerCase().includes(q) ||
          item.subtitle.toLowerCase().includes(q) ||
          (item.url?.toLowerCase().includes(q) ?? false)
        );
      }
      return true;
    });
  }, [allEntries, tab, starredOnly, starSet, query]);

  const grouped = useMemo(() => {
    const buckets: Array<{ label: "Today" | "This Week" | "Earlier"; items: UnifiedLibraryEntry[] }> = [
      { label: "Today", items: [] },
      { label: "This Week", items: [] },
      { label: "Earlier", items: [] },
    ];
    for (const item of filtered) {
      const b = bucketLabel(item.createdAtMs);
      const target = buckets.find((x) => x.label === b);
      target?.items.push(item);
    }
    return buckets.filter((b) => b.items.length > 0);
  }, [filtered]);

  const handleToggleStar = async (refKey: string) => {
    if (starringKey === refKey) return;
    setStarringKey(refKey);
    try {
      const next = await botsApi.toggleLibraryStar(bot.id, refKey, !starSet.has(refKey));
      onDetailChange(next);
    } finally {
      setStarringKey(null);
    }
  };

  const handleDownloadFile = (entry: UnifiedLibraryEntry) => {
    const blob = new Blob([entry.fileContent ?? ""], { type: "text/markdown;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = entry.fileName || "artifact.md";
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="bot-library-sheet"
          initial={{ opacity: 0, x: 24 }}
          animate={{ opacity: 1, x: 0 }}
          exit={{ opacity: 0, x: 20 }}
          transition={botSprings.sheet}
          data-testid="bots-library-sheet"
          className="fixed inset-0 z-[138] flex flex-col bg-background"
        >
          {/* Top Bar (Image 5) */}
          <div className="flex items-center justify-between px-4 pt-3.5 pb-2.5">
            <motion.button
              type="button"
              whileTap={{ scale: 0.92 }}
              onClick={onClose}
              aria-label="Back"
              data-testid="bots-library-back"
              className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
            >
              <ChevronLeft className="size-5" />
            </motion.button>

            <h2 className="text-[18px] font-semibold tracking-tight text-foreground">
              Library
            </h2>

            <div className="flex items-center gap-2">
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={() => setStarredOnly((v) => !v)}
                aria-label="Filter starred items"
                data-testid="bots-library-filter-starred"
                className={`flex size-10 items-center justify-center rounded-full border shadow-xs transition-colors ${
                  starredOnly
                    ? "border-amber-500/50 bg-amber-500/15 text-amber-500"
                    : "border-border/75 bg-card text-foreground"
                }`}
              >
                <ListFilter className="size-4.5" />
              </motion.button>
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={() => {
                  setSearchOpen((v) => {
                    if (v) setQuery("");
                    return !v;
                  });
                }}
                aria-label="Search library"
                data-testid="bots-library-search-toggle"
                className={`flex size-10 items-center justify-center rounded-full border shadow-xs transition-colors ${
                  searchOpen
                    ? "border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                    : "border-border/75 bg-card text-foreground"
                }`}
              >
                <Search className="size-4.5" />
              </motion.button>
            </div>
          </div>

          {/* Inline Search Input when active */}
          <AnimatePresence>
            {searchOpen ? (
              <motion.div
                initial={{ opacity: 0, height: 0 }}
                animate={{ opacity: 1, height: "auto" }}
                exit={{ opacity: 0, height: 0 }}
                className="overflow-hidden px-4 pb-2"
              >
                <div className="flex items-center gap-2 rounded-full border border-border/80 bg-card px-3.5 py-2">
                  <Search className="size-4 text-foreground-subtle" />
                  <input
                    type="text"
                    autoFocus
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder="Filter media, links, and files..."
                    data-testid="bots-library-search-input"
                    className="min-w-0 flex-1 bg-transparent text-sm text-foreground outline-none placeholder:text-foreground-subtle/75"
                  />
                  {query ? (
                    <button
                      type="button"
                      onClick={() => setQuery("")}
                      className="text-foreground-subtle"
                    >
                      <X className="size-4" />
                    </button>
                  ) : null}
                </div>
              </motion.div>
            ) : null}
          </AnimatePresence>

          {/* 4 Category Filter Pills: All | Media | Links | Files (Image 5) */}
          <div className="flex items-center gap-2 overflow-x-auto px-4 pt-1 pb-3 no-scrollbar">
            {(
              [
                { id: "all", label: "All" },
                { id: "media", label: "Media" },
                { id: "links", label: "Links" },
                { id: "files", label: "Files" },
              ] as const
            ).map((pill) => {
              const active = tab === pill.id;
              return (
                <button
                  key={pill.id}
                  type="button"
                  onClick={() => setTab(pill.id)}
                  data-testid={`bots-library-tab-${pill.id}`}
                  className={`shrink-0 rounded-full px-4 py-2 text-[14px] font-medium transition-colors ${
                    active
                      ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                      : "bg-surface/90 text-foreground hover:bg-surface"
                  }`}
                >
                  {pill.label}
                </button>
              );
            })}
          </div>

          {/* Grouped Chronological List */}
          <div className="flex-1 overflow-y-auto px-4 pb-10 space-y-5">
            {grouped.length === 0 ? (
              <div
                data-testid="bots-library-empty"
                className="mx-auto mt-14 max-w-xs text-center space-y-2"
              >
                <p className="text-[15px] font-semibold text-foreground">
                  {starredOnly ? "No starred items yet" : "Library is empty"}
                </p>
                <p className="text-xs leading-relaxed text-foreground-subtle">
                  {starredOnly
                    ? "Tap the star on any image, link, or file to keep it here."
                    : "Images, links, and generated files from this Bot's chat appear here automatically."}
                </p>
              </div>
            ) : (
              grouped.map((group) => (
                <div key={group.label}>
                  <div className="mb-2 px-2 text-[13px] font-medium text-foreground-subtle">
                    {group.label}
                  </div>
                  <div className="overflow-hidden rounded-[22px] border border-border/65 bg-card divide-y divide-border/50">
                    {group.items.map((item) => {
                      const isStarred = starSet.has(item.refKey);
                      return (
                        <div
                          key={item.refKey}
                          data-testid={`bots-library-row-${item.category}`}
                          className="flex items-center gap-3 px-3.5 py-3 transition-colors active:bg-surface/80 hover:bg-surface/40"
                        >
                          <button
                            type="button"
                            onClick={() => {
                              if (item.category === "media" && item.imageDataUrl) {
                                if (onOpenFile) {
                                  onOpenFile({
                                    name: item.title,
                                    mimeType: item.mimeType || "image/png",
                                    dataUrl: item.imageDataUrl,
                                    sizeBytes: item.sizeBytes,
                                    workspacePath: item.workspacePath,
                                  });
                                } else {
                                  onOpenImage?.({ dataUrl: item.imageDataUrl, name: item.title });
                                }
                              } else if (item.category === "links" && item.url) {
                                openExternalUrlSafe(item.url);
                              } else if (onOpenFile) {
                                onOpenFile({
                                  name: item.fileName || item.title,
                                  mimeType: item.mimeType,
                                  sizeBytes: item.sizeBytes,
                                  workspacePath: item.workspacePath,
                                  textContent: item.fileContent,
                                });
                              } else {
                                setPreviewFile(item);
                              }
                            }}
                            className="flex min-w-0 flex-1 items-center gap-3 text-left"
                          >
                            {item.category === "media" && item.imageDataUrl ? (
                              <img
                                src={item.imageDataUrl}
                                alt={item.title}
                                className="size-9 shrink-0 rounded-xl border border-border/60 object-cover"
                              />
                            ) : item.category === "links" ? (
                              <LinkFavicon host={item.host ?? ""} />
                            ) : (
                              <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-surface text-foreground-subtle">
                                {item.fileName?.endsWith(".md") ? (
                                  <FileText className="size-4.5" />
                                ) : (
                                  <FileCode2 className="size-4.5" />
                                )}
                              </span>
                            )}
                            <div className="min-w-0 flex-1">
                              <div className="truncate text-[15px] font-medium text-foreground leading-snug">
                                {item.title}
                              </div>
                              <div className="truncate text-[12.5px] text-foreground-subtle">
                                {item.subtitle}
                              </div>
                            </div>
                          </button>

                          <button
                            type="button"
                            onClick={() => void handleToggleStar(item.refKey)}
                            aria-label={isStarred ? "Unstar item" : "Star item"}
                            data-testid="bots-library-star-btn"
                            className="flex size-9 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface"
                          >
                            <Star
                              className={`size-[18px] transition-colors ${
                                isStarred
                                  ? "fill-amber-400 text-amber-400"
                                  : "text-foreground-subtle/75"
                              }`}
                            />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              ))
            )}
          </div>

          {/* File Content Reader Modal */}
          <AnimatePresence>
            {previewFile ? (
              <motion.div
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                className="fixed inset-0 z-50 flex items-end sm:items-center justify-center bg-black/50 p-4 backdrop-blur-xs"
                onClick={() => setPreviewFile(null)}
              >
                <motion.div
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 16, scale: 0.96 }}
                  transition={botSprings.snappy}
                  onClick={(e) => e.stopPropagation()}
                  className="flex max-h-[78vh] w-full max-w-md flex-col overflow-hidden rounded-3xl border border-border bg-card shadow-2xl"
                >
                  <div className="flex items-center justify-between border-b border-border/60 px-4 py-3">
                    <div className="min-w-0">
                      <div className="truncate text-sm font-semibold text-foreground">
                        {previewFile.title}
                      </div>
                      <div className="text-[11px] text-foreground-subtle">
                        {previewFile.subtitle}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => setPreviewFile(null)}
                      className="flex size-8 items-center justify-center rounded-full bg-surface text-foreground-subtle"
                    >
                      <X className="size-4" />
                    </button>
                  </div>
                  <div className="flex-1 overflow-y-auto p-4">
                    <pre className="whitespace-pre-wrap font-mono text-xs leading-relaxed text-foreground">
                      {previewFile.fileContent || "No preview text available."}
                    </pre>
                  </div>
                  <div className="flex items-center justify-end gap-2 border-t border-border/60 px-4 py-3">
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard?.writeText(previewFile.fileContent ?? "");
                        setCopiedFile(true);
                        window.setTimeout(() => setCopiedFile(false), 1500);
                      }}
                      className="inline-flex items-center gap-1.5 rounded-full bg-surface px-3.5 py-2 text-xs font-semibold text-foreground"
                    >
                      <Copy className="size-3.5" />
                      {copiedFile ? "Copied" : "Copy"}
                    </button>
                    <button
                      type="button"
                      onClick={() => handleDownloadFile(previewFile)}
                      className="inline-flex items-center gap-1.5 rounded-full bg-violet-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                    >
                      <Download className="size-3.5" />
                      Download
                    </button>
                  </div>
                </motion.div>
              </motion.div>
            ) : null}
          </AnimatePresence>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
