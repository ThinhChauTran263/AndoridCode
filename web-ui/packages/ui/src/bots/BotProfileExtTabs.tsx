/**
 * Modular Wave C-2 UI views for `BotProfileSheet` covering all 13 KiroCrew 0.16.0 Bots features:
 * - #3 Conversation Starters (4 clickable prompts) + Auto-Suggested Goals
 * - #4 Inline Avatar Shape/Color/Photo Editor
 * - #5 Briefing (`briefing.md`) + Sandboxed HTML Dynamic Dashboard (Refresh & Download)
 * - #6 Worker Sessions + Spawn Worker + `Fresh start` (keeps long-term memory)
 * - #7 Per-Bot Hooks (`Runs in: 1 Bot`) + Bot-Linked Messaging Channels
 * - #8 Real `.crewmate` ZIP Export/Import (`zip_vet`) + Memory Backup/Merge + Dreaming
 * - #9 Local Webhook / Wake API + Usage Time-Window (`today|7d|30d|all` + USD)
 * - #10 Semantic (`Meaning`) vs Keyword (`Words`) Memory Search
 * - #11 Held Limits (`CrewHeldLimits`) & Pending Held Offers Approval
 * - #12 Autonudge Config + Check Now + Stop Log
 * - #13 Cron Lessons & Auto-Pin + Memory Origin Audit & Self-Repair
 */
import { useEffect, useRef, useState, type ChangeEvent } from "react";
import {
  AlertTriangle,
  Archive,
  Bell,
  BookOpen,
  Check,
  Copy,
  Download,
  FileArchive,
  FileText,
  ImagePlus,
  LayoutDashboard,
  Link2,
  MessageSquarePlus,
  Moon,
  Pin,
  Play,
  Plus,
  Printer,
  Radio,
  RefreshCw,
  RotateCcw,
  Search,
  Send,
  ShieldCheck,
  Sun,
  Trash2,
  Upload,
  Webhook,
  Zap,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { SoulPersonaIcon } from "./BotCustomIcons.js";
import { BotCustomSelect } from "./BotCustomSelect.js";
import {
  botsApi,
  MASCOT_COLORS,
  MASCOT_SHAPES,
  MASCOT_SHAPE_LABELS,
  type BotDetailResponse,
  type MascotShape,
  type MemoryDreamProposal,
  type UsageWindowResponse,
} from "./botsRpc.js";

function triggerFileDownload(filename: string, content: string | Blob, mimeType: string) {
  const blob = content instanceof Blob ? content : new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function base64ToBlob(b64: string, mimeType: string): Blob {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    bytes[i] = bin.charCodeAt(i);
  }
  return new Blob([bytes], { type: mimeType });
}

// ── #4 Inline Avatar & Custom Image Editor ───────────────────────────────────

export function AvatarFaceEditorCard({
  detail,
  onDetailChange,
  onNotify,
  onClose,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
  onClose: () => void;
}) {
  const { bot } = detail;
  const [shape, setShape] = useState<MascotShape>(bot.avatarShape);
  const [color, setColor] = useState(bot.avatarColor);
  const [imageUrl, setImageUrl] = useState(bot.avatarImageUrl ?? "");
  const [saving, setSaving] = useState(false);

  const handleFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    if (file.size > 512 * 1024) {
      onNotify("Avatar image must be under 512 KB");
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setImageUrl(reader.result);
      }
    };
    reader.readAsDataURL(file);
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      const next = await botsApi.updateAvatar({
        botId: bot.id,
        avatarShape: shape,
        avatarColor: color,
        avatarImageUrl: imageUrl,
      });
      onDetailChange(next);
      onNotify("Updated bot avatar");
      onClose();
    } catch (e) {
      onNotify(e instanceof Error ? e.message : "Failed to update avatar");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      className="w-full py-2"
      data-testid="avatar-face-editor"
    >
      <div className="mb-4 flex items-center justify-between px-1">
        <span className="text-[14px] font-semibold text-foreground">Avatar</span>
        <div className="flex items-center gap-2">
          <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-surface px-3 py-1.5 text-[12px] font-medium text-foreground">
            <ImagePlus className="size-3.5" />
            Upload
            <input
              type="file"
              accept="image/png,image/jpeg,image/webp"
              onChange={handleFileChange}
              className="hidden"
            />
          </label>
          {imageUrl ? (
            <button
              type="button"
              onClick={() => setImageUrl("")}
              className="rounded-full bg-surface px-3 py-1.5 text-[12px] text-foreground-subtle"
            >
              Use Mascot
            </button>
          ) : null}
        </div>
      </div>

      <div className="mb-5 flex justify-center">
        <BotMascotAvatar
          shape={shape}
          color={color}
          imageUrl={imageUrl}
          size={96}
          mood="happy"
          seed={bot.botKey}
        />
      </div>

      <div
        className="mb-5 w-full space-y-2.5"
        data-testid="avatar-editor-shape-grid"
      >
        {Array.from({ length: Math.ceil(MASCOT_SHAPES.length / 6) }, (_, rowIdx) =>
          MASCOT_SHAPES.slice(rowIdx * 6, rowIdx * 6 + 6),
        ).map((rowShapes, rowIdx) => (
          <div key={rowIdx} className="flex w-full items-center justify-center gap-2">
            {rowShapes.map((s) => {
              const label = MASCOT_SHAPE_LABELS[s] ?? s;
              const active = !imageUrl && shape === s;
              return (
                <button
                  key={s}
                  type="button"
                  title={label}
                  aria-label={`Shape ${label}`}
                  data-testid={`avatar-shape-${s}`}
                  onClick={() => {
                    setImageUrl("");
                    setShape(s);
                  }}
                  className={`flex size-[52px] shrink-0 items-center justify-center rounded-2xl transition-colors ${
                    active
                      ? "bg-foreground/[0.05] ring-2 ring-foreground/45"
                      : "hover:bg-surface/50"
                  }`}
                >
                  <BotMascotAvatar shape={s} color={color} size={40} mood="still" seed={`ed-${s}`} />
                </button>
              );
            })}
          </div>
        ))}
      </div>

      <div
        className="mb-5 w-full space-y-3.5"
        data-testid="avatar-editor-color-grid"
      >
        {[MASCOT_COLORS.slice(0, 6), MASCOT_COLORS.slice(6, 12)].map((row, rIdx) => (
          <div key={rIdx} className="flex w-full items-center justify-center gap-3.5">
            {row.map((c) => (
              <button
                key={c}
                type="button"
                aria-label={`Color ${c}`}
                data-testid={`avatar-color-${c.replace("#", "")}`}
                onClick={() => {
                  setImageUrl("");
                  setColor(c);
                }}
                className={`size-10 shrink-0 rounded-full border border-black/12 transition-transform active:scale-90 ${
                  !imageUrl && color.toUpperCase() === c.toUpperCase()
                    ? "ring-2 ring-foreground/60 ring-offset-2 ring-offset-background"
                    : ""
                }`}
                style={{ backgroundColor: c }}
              />
            ))}
          </div>
        ))}
      </div>

      <div className="flex justify-end gap-2">
        <button
          type="button"
          onClick={onClose}
          className="rounded-full bg-surface px-3.5 py-1.5 text-xs text-foreground-subtle"
        >
          Cancel
        </button>
        <button
          type="button"
          disabled={saving}
          onClick={() => void handleSave()}
          className="rounded-full bg-primary px-4 py-1.5 text-xs font-semibold text-primary-foreground disabled:opacity-50"
        >
          {saving ? "Saving..." : "Save Avatar"}
        </button>
      </div>
    </div>
  );
}

// ── #3 Starters (4 clickable prompts) + #5 Briefing Editor ───────────────────

export function StartersAndBriefingCards({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot } = detail;
  const [starters, setStarters] = useState<string[]>(bot.starters ?? []);
  const [newStarter, setNewStarter] = useState("");
  const [briefing, setBriefing] = useState(bot.briefingMarkdown ?? "");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setStarters(bot.starters ?? []);
    setBriefing(bot.briefingMarkdown ?? "");
  }, [bot.id, bot.briefingMarkdown, bot.starters]);

  const saveStarters = async (list: string[]) => {
    setBusy(true);
    try {
      const res = await botsApi.updateStarters(bot.id, list);
      onDetailChange(res);
      if (res.starterWarnings?.length) {
        onNotify(res.starterWarnings[0] ?? "Some starters were trimmed");
      } else {
        onNotify("Saved conversation starters");
      }
    } finally {
      setBusy(false);
    }
  };

  const saveBriefing = async () => {
    setBusy(true);
    try {
      const next = await botsApi.updateBriefing(bot.id, briefing);
      onDetailChange(next);
      onNotify("Saved briefing (briefing.md)");
    } catch (e) {
      onNotify(e instanceof Error ? e.message : "Failed to save briefing");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-3">
      {/* #3 Conversation Starters */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="starters-editor">
        <div className="mb-2 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <MessageSquarePlus className="size-3.5 text-foreground-subtle" />
            Conversation Starters ({starters.length} / 4)
          </div>
          <span className="text-[10.5px] text-foreground-subtle">Max 4 · 120 chars</span>
        </div>
        <div className="space-y-1.5">
          {starters.map((s, idx) => (
            <div
              key={`${idx}-${s}`}
              className="flex items-center justify-between gap-2 rounded-xl bg-surface/70 px-3 py-2 text-xs text-foreground"
            >
              <span className="min-w-0 flex-1 truncate">{s}</span>
              <button
                type="button"
                disabled={busy}
                onClick={() => void saveStarters(starters.filter((_, i) => i !== idx))}
                className="text-foreground-subtle hover:text-red-500"
              >
                <Trash2 className="size-3.5" />
              </button>
            </div>
          ))}
        </div>
        {starters.length < 4 ? (
          <div className="mt-2 flex gap-2">
            <input
              value={newStarter}
              onChange={(e) => setNewStarter(e.target.value)}
              maxLength={120}
              placeholder="Add starter prompt (e.g., Summarize today's schedule)"
              className="min-w-0 flex-1 rounded-xl border border-border/70 bg-background px-3 py-2 text-xs outline-none focus:border-primary"
            />
            <button
              type="button"
              disabled={busy || !newStarter.trim()}
              onClick={() => {
                const next = [...starters, newStarter.trim()];
                setNewStarter("");
                void saveStarters(next);
              }}
              className="inline-flex items-center gap-1 rounded-xl bg-primary px-3 py-2 text-xs font-semibold text-primary-foreground disabled:opacity-40"
            >
              <Plus className="size-3.5" /> Add
            </button>
          </div>
        ) : null}
      </div>

      {/* #5 Self-Maintained Briefing (briefing.md) */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="briefing-editor">
        <div className="mb-2 flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <FileText className="size-3.5 text-primary" />
            Briefing (briefing.md)
          </div>
          <span className="shrink-0 whitespace-nowrap text-[10.5px] text-foreground-subtle">
            {briefing.length} / 8000
          </span>
        </div>
        <textarea
          value={briefing}
          onChange={(e) => setBriefing(e.target.value)}
          rows={4}
          placeholder="Living notes for this bot (also updated via bot_save_briefing)..."
          className="w-full rounded-xl border border-border/70 bg-background px-3 py-2 text-xs text-foreground outline-none focus:border-primary"
        />
        <div className="mt-2 flex justify-end">
          <button
            type="button"
            disabled={busy}
            onClick={() => void saveBriefing()}
            className="rounded-full bg-primary px-4 py-1.5 text-xs font-semibold text-primary-foreground disabled:opacity-40"
          >
            Save Briefing
          </button>
        </div>
      </div>
    </div>
  );
}

// ── #5 Sandboxed Dynamic HTML Dashboard Tab ──────────────────────────────────

export function DashboardTabView({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot, dashboard } = detail;
  const [busy, setBusy] = useState(false);
  const [lightCanvas, setLightCanvas] = useState(false);
  const [commentSelector, setCommentSelector] = useState("#summary");
  const [commentText, setCommentText] = useState("");
  const iframeRef = useRef<HTMLIFrameElement>(null);

  const comments = detail.pageComments ?? [];
  const openComments = comments.filter((c) => c.status === "open");

  // Listen for sandboxed Page `data-bot-action` postMessage requests (confirm before trigger!)
  useEffect(() => {
    const onMessage = (ev: MessageEvent) => {
      const data = ev.data as
        | { type?: string; actionKind?: string; targetId?: string; label?: string }
        | undefined;
      if (!data || data.type !== "androidcode:page-action" || !data.actionKind) return;
      const label = data.label || data.actionKind;
      if (!window.confirm(`Run page action "${label}" for ${bot.name}?`)) {
        return;
      }
      setBusy(true);
      botsApi
        .triggerPageAction({
          botId: bot.id,
          actionKind: data.actionKind,
          targetId: data.targetId,
          label,
        })
        .then((next) => {
          onDetailChange(next);
          onNotify(`Ran page action: ${label}`);
        })
        .catch((e) => onNotify(e instanceof Error ? e.message : "Page action failed"))
        .finally(() => setBusy(false));
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [bot.id, bot.name, onDetailChange, onNotify]);

  const handleRefresh = async () => {
    setBusy(true);
    try {
      const next = await botsApi.refreshDashboard(bot.id);
      onDetailChange(next);
      onNotify("Refreshed live dashboard");
    } finally {
      setBusy(false);
    }
  };

  const handleDownload = () => {
    if (!dashboard?.htmlContent) return;
    triggerFileDownload(
      `${bot.botKey}-dashboard.html`,
      dashboard.htmlContent,
      "text/html;charset=utf-8",
    );
    onNotify("Downloaded dashboard HTML");
  };

  const handlePrintPdf = () => {
    try {
      const win = iframeRef.current?.contentWindow;
      if (win) {
        win.focus();
        win.print();
        return;
      }
    } catch {
      // Sandbox may block contentWindow.print() — open clean print window fallback
    }
    window.print();
  };

  const handleSaveToLib = async () => {
    setBusy(true);
    try {
      const next = await botsApi.saveDashboardToLibrary(bot.id);
      onDetailChange(next);
      onNotify("Saved dashboard snapshot to Library");
    } finally {
      setBusy(false);
    }
  };

  const handleAddComment = async () => {
    if (!commentText.trim()) return;
    setBusy(true);
    try {
      const next = await botsApi.addPageComment({
        botId: bot.id,
        elementSelector: commentSelector.trim() || "#page",
        commentText: commentText.trim(),
      });
      onDetailChange(next);
      setCommentText("");
      onNotify("Pinned comment to page");
    } catch (e) {
      onNotify(e instanceof Error ? e.message : "Failed to add comment");
    } finally {
      setBusy(false);
    }
  };

  const handleApplyComments = async () => {
    setBusy(true);
    try {
      const next = await botsApi.applyPageComments(bot.id);
      onDetailChange(next);
      onNotify("Sent comments to bot to update page");
    } catch (e) {
      onNotify(e instanceof Error ? e.message : "Failed to apply comments");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-3" data-testid="bot-dashboard-tab">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-border/75 bg-card p-3">
        <div className="flex items-center gap-2">
          <LayoutDashboard className="size-4 text-primary" />
          <div>
            <div className="text-xs font-semibold text-foreground">
              {dashboard?.title || `${bot.name} · Interactive Page`}
            </div>
            <div className="text-[10.5px] text-foreground-subtle">
              Offline CSP Sandbox · Comment-to-Edit · Print/PDF
            </div>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleRefresh()}
            data-testid="dashboard-refresh-btn"
            className="inline-flex items-center gap-1 rounded-full bg-primary px-3 py-1.5 text-[11px] font-semibold text-primary-foreground disabled:opacity-40"
          >
            <RefreshCw className={`size-3 ${busy ? "animate-spin" : ""}`} />
            Refresh
          </button>
          {dashboard?.htmlContent ? (
            <>
              <button
                type="button"
                onClick={() => setLightCanvas((v) => !v)}
                aria-label="Toggle light/dark canvas"
                className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1.5 text-[11px] font-medium text-foreground"
              >
                {lightCanvas ? <Moon className="size-3" /> : <Sun className="size-3" />}
              </button>
              <button
                type="button"
                onClick={handlePrintPdf}
                className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1.5 text-[11px] font-medium text-foreground"
              >
                <Printer className="size-3" /> PDF
              </button>
              <button
                type="button"
                onClick={handleDownload}
                className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1.5 text-[11px] font-medium text-foreground"
              >
                <Download className="size-3" /> HTML
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleSaveToLib()}
                className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1.5 text-[11px] font-medium text-foreground"
              >
                <Archive className="size-3" /> Save to Library
              </button>
            </>
          ) : null}
        </div>
      </div>

      {dashboard?.staleReason ? (
        <div className="flex items-center justify-between rounded-xl border border-amber-500/35 bg-amber-500/10 px-3 py-2 text-xs text-amber-500">
          <span>Dashboard needs refresh: {dashboard.staleReason}</span>
          <button
            type="button"
            onClick={() => void handleRefresh()}
            className="font-semibold underline"
          >
            Refresh now
          </button>
        </div>
      ) : null}

      {dashboard?.htmlContent ? (
        <div
          className={`overflow-hidden rounded-2xl border border-border/80 ${
            lightCanvas ? "bg-white" : "bg-[#0b0c10]"
          }`}
        >
          <iframe
            ref={iframeRef}
            title={`${bot.name} Dynamic Dashboard`}
            sandbox="allow-scripts allow-modals"
            srcDoc={
              lightCanvas
                ? `<style>body{background:#ffffff!important;color:#111114!important;}</style>${dashboard.htmlContent}`
                : dashboard.htmlContent
            }
            className="h-[420px] w-full border-0"
          />
        </div>
      ) : (
        <div className="rounded-2xl border border-dashed border-border/80 bg-card/50 px-5 py-10 text-center">
          <LayoutDashboard className="mx-auto mb-2 size-7 text-foreground-subtle" />
          <div className="text-xs font-semibold text-foreground">No live dashboard yet</div>
          <p className="mt-1 text-[11.5px] text-foreground-subtle">
            Tap <strong>Refresh</strong> to generate a live KPI, Goals, and Briefing view, or ask
            the bot to build one via <code className="rounded bg-surface px-1">bot_update_dashboard</code>.
          </p>
        </div>
      )}

      {/* Interactive Page Comment-to-Edit (Grok Bot Pages parity) */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5 space-y-2.5" data-testid="bot-page-comments">
        <div className="flex items-center justify-between gap-2">
          <span className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <MessageSquarePlus className="size-3.5 text-primary" />
            Comment-to-Edit ({openComments.length} open)
          </span>
          {openComments.length > 0 ? (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleApplyComments()}
              data-testid="bot-page-apply-comments"
              className="inline-flex items-center gap-1 rounded-full bg-primary px-3 py-1 text-[11px] font-semibold text-primary-foreground disabled:opacity-40"
            >
              <Send className="size-3" /> Apply ({openComments.length})
            </button>
          ) : null}
        </div>
        <div className="flex gap-1.5">
          <input
            type="text"
            value={commentSelector}
            onChange={(e) => setCommentSelector(e.target.value)}
            placeholder="Target (e.g., #kpi)"
            className="w-32 rounded-xl border border-border/70 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
          />
          <input
            type="text"
            value={commentText}
            onChange={(e) => setCommentText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && commentText.trim()) void handleAddComment();
            }}
            placeholder="Describe what to change on this page..."
            className="min-w-0 flex-1 rounded-xl border border-border/70 bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
          />
          <button
            type="button"
            disabled={busy || !commentText.trim()}
            onClick={() => void handleAddComment()}
            data-testid="bot-page-add-comment"
            className="rounded-xl bg-violet-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 disabled:opacity-40 dark:bg-violet-500"
          >
            Pin
          </button>
        </div>
        {comments.length > 0 ? (
          <div className="space-y-1.5">
            {comments.slice(0, 8).map((c) => (
              <div
                key={c.id}
                className={`flex items-start justify-between gap-2 rounded-xl px-3 py-2 text-xs ${
                  c.status === "resolved"
                    ? "bg-emerald-500/8 text-foreground-subtle line-through"
                    : "bg-surface/75 text-foreground"
                }`}
              >
                <div className="min-w-0 flex-1">
                  <span className="mr-1.5 rounded bg-background px-1.5 py-0.5 font-mono text-[10px] text-primary">
                    {c.elementSelector}
                  </span>
                  <span>{c.commentText}</span>
                </div>
                <button
                  type="button"
                  onClick={async () => {
                    onDetailChange(await botsApi.deletePageComment(bot.id, c.id));
                  }}
                  className="text-foreground-subtle hover:text-red-500"
                >
                  <Trash2 className="size-3" />
                </button>
              </div>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

// ── #7 Bot-Linked Messaging Channels ─────────────────────────────────────────

const CHANNEL_PRESETS = [
  { id: "android.zalo", label: "Zalo (Android)" },
  { id: "android.whatsapp", label: "WhatsApp (Android)" },
  { id: "android.messenger", label: "Messenger (Android)" },
  { id: "social.telegram", label: "Telegram Bot" },
  { id: "mcp.slack", label: "Slack" },
  { id: "social.discord", label: "Discord" },
  { id: "google.gmail", label: "Gmail" },
];

export function LinkedChannelsCard({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot } = detail;
  const channels = detail.linkedChannels ?? [];
  const [connectorId, setConnectorId] = useState("android.zalo");
  const [routingMode, setRoutingMode] = useState("all_mentions");
  const [filterPattern, setFilterPattern] = useState("");
  const [busy, setBusy] = useState(false);

  const handleAdd = async () => {
    setBusy(true);
    try {
      const preset = CHANNEL_PRESETS.find((p) => p.id === connectorId);
      const next = await botsApi.upsertLinkedChannel({
        botId: bot.id,
        connectorId,
        channelLabel: preset?.label ?? connectorId,
        routingMode,
        filterPattern,
        enabled: true,
      });
      onDetailChange(next);
      setFilterPattern("");
      onNotify(`Linked ${preset?.label ?? connectorId} to ${bot.name}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="linked-channels-card">
      <div className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-foreground">
        <Link2 className="size-3.5 text-primary" />
        Linked Channels ({channels.length})
      </div>
      <p className="mb-2.5 text-[11px] text-foreground-subtle">
        Messages from linked channels route directly to this bot (respects DND & Pause).
      </p>

      <div className="space-y-1.5">
        {channels.map((ch) => (
          <div
            key={ch.id}
            className="flex items-center justify-between gap-2 rounded-xl bg-surface/70 px-3 py-2 text-xs"
          >
            <div className="min-w-0 flex-1">
              <div className="font-semibold text-foreground">{ch.channelLabel}</div>
              <div className="text-[10.5px] text-foreground-subtle">
                Mode: {ch.routingMode}
                {ch.filterPattern ? ` · Filter: "${ch.filterPattern}"` : ""}
              </div>
            </div>
            <button
              type="button"
              onClick={async () => {
                const next = await botsApi.deleteLinkedChannel(bot.id, ch.id);
                onDetailChange(next);
              }}
              className="text-foreground-subtle hover:text-red-500"
            >
              <Trash2 className="size-3.5" />
            </button>
          </div>
        ))}
      </div>

      <div className="mt-2.5 grid grid-cols-2 gap-2">
        <BotCustomSelect
          ariaLabel="Channel connector"
          title="Messaging channel"
          variant="compact"
          className="w-full"
          value={connectorId}
          onChange={setConnectorId}
          options={CHANNEL_PRESETS.map((p) => ({ value: p.id, label: p.label }))}
        />
        <BotCustomSelect
          ariaLabel="Routing mode"
          title="Routing mode"
          variant="compact"
          className="w-full"
          value={routingMode}
          onChange={setRoutingMode}
          options={[
            { value: "all_mentions", label: "All mentions" },
            { value: "keyword_filter", label: "Keyword filter" },
            { value: "summarize_only", label: "Summarize only" },
            { value: "auto_reply", label: "Draft auto-reply" },
          ]}
        />
      </div>
      {routingMode === "keyword_filter" ? (
        <input
          value={filterPattern}
          onChange={(e) => setFilterPattern(e.target.value)}
          placeholder="Filter keywords (e.g., urgent, invoice...)"
          className="mt-2 w-full rounded-xl border border-border/70 bg-background px-3 py-2 text-xs outline-none"
        />
      ) : null}
      <button
        type="button"
        disabled={busy}
        onClick={() => void handleAdd()}
        className="mt-2 w-full rounded-xl bg-primary/15 py-2 text-xs font-semibold text-primary"
      >
        + Link Channel
      </button>
    </div>
  );
}

// ── #7 Per-Bot Hooks + #9 Local Webhook + #12 Autonudge + #13 Cron Lessons ──

export function HooksAutonudgeWebhookCards({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot } = detail;
  const hooks = detail.hooks ?? [];
  const lessons = detail.cronLessons ?? [];
  const nudgeLogs = detail.autonudgeLogs ?? [];
  const autonudge = bot.autonudge ?? {
    enabled: false,
    idleMinutes: 15,
    maxNudges: 3,
    nudgesSent: 0,
    stopPhrases: ["stop nudging"],
  };

  const [hookName, setHookName] = useState("");
  const [hookEvent, setHookEvent] = useState("on_user_message");
  const [hookText, setHookText] = useState("");
  const [nudgeEnabled, setNudgeEnabled] = useState(autonudge.enabled);
  const [nudgeIdle, setNudgeIdle] = useState(autonudge.idleMinutes);
  const [nudgeMax, setNudgeMax] = useState(autonudge.maxNudges);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setNudgeEnabled(autonudge.enabled);
    setNudgeIdle(autonudge.idleMinutes);
    setNudgeMax(autonudge.maxNudges);
  }, [bot.id, autonudge.enabled, autonudge.idleMinutes, autonudge.maxNudges]);

  return (
    <div className="space-y-3">
      {/* #7 Per-Bot Hooks (`Runs in: 1 Bot`) */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="per-bot-hooks-card">
        <div className="mb-2 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <Zap className="size-3.5 text-amber-500" />
            Bot Hooks ({hooks.length})
          </div>
          <span className="rounded-full bg-primary/15 px-2 py-0.5 text-[10px] font-semibold text-primary">
            Runs in: {bot.name}
          </span>
        </div>

        <div className="space-y-1.5">
          {hooks.map((h) => (
            <div
              key={h.id}
              className="flex items-center justify-between gap-2 rounded-xl bg-surface/70 px-3 py-2 text-xs"
            >
              <div className="min-w-0 flex-1">
                <div className="font-semibold text-foreground">{h.name}</div>
                <div className="text-[10.5px] text-foreground-subtle">
                  {h.event} · {h.actionKind} · {h.runCount} runs
                </div>
              </div>
              <button
                type="button"
                onClick={async () => {
                  const next = await botsApi.deleteHook(bot.id, h.id);
                  onDetailChange(next);
                }}
                className="text-foreground-subtle hover:text-red-500"
              >
                <Trash2 className="size-3.5" />
              </button>
            </div>
          ))}
        </div>

        <div className="mt-2.5 space-y-2">
          <div className="grid grid-cols-2 gap-2">
            <input
              value={hookName}
              onChange={(e) => setHookName(e.target.value)}
              placeholder="Hook name"
              className="rounded-xl border border-border/70 bg-background px-3 py-2 text-xs outline-none"
            />
            <BotCustomSelect
              ariaLabel="Hook trigger event"
              title="Hook event"
              variant="compact"
              className="w-full"
              value={hookEvent}
              onChange={setHookEvent}
              options={[
                { value: "on_user_message", label: "On user message" },
                { value: "on_bot_reply", label: "On bot reply" },
                { value: "on_tool_call", label: "On tool call" },
                { value: "on_schedule_run", label: "On routine run" },
              ]}
            />
          </div>
          <input
            value={hookText}
            onChange={(e) => setHookText(e.target.value)}
            placeholder="Instructions to inject when this hook fires..."
            className="w-full rounded-xl border border-border/70 bg-background px-3 py-2 text-xs outline-none"
          />
          <button
            type="button"
            disabled={busy || !hookName.trim()}
            onClick={async () => {
              setBusy(true);
              try {
                const next = await botsApi.upsertHook({
                  botId: bot.id,
                  name: hookName.trim(),
                  event: hookEvent,
                  actionKind: hookText.trim() ? "inject_context" : "notify_user",
                  actionConfig: { text: hookText.trim() },
                  enabled: true,
                });
                onDetailChange(next);
                setHookName("");
                setHookText("");
                onNotify("Added bot hook");
              } finally {
                setBusy(false);
              }
            }}
            className="w-full rounded-xl bg-primary/15 py-2 text-xs font-semibold text-primary disabled:opacity-40"
          >
            + Add Hook (Runs in: 1 Bot)
          </button>
        </div>
      </div>

      {/* #9 Local Webhook / Wake API */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="bot-webhook-card">
        <div className="mb-2 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <Webhook className="size-3.5 text-primary" />
            Local Webhook / Wake API
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                await botsApi.configureWebhook(bot.id, !bot.webhookEnabled, false);
                const next = await botsApi.get(bot.id);
                onDetailChange(next);
                onNotify(bot.webhookEnabled ? "Webhook disabled" : "Webhook Wake API enabled");
              } finally {
                setBusy(false);
              }
            }}
            className={`rounded-full px-3 py-1 text-[11px] font-semibold ${
              bot.webhookEnabled
                ? "bg-emerald-500/15 text-emerald-500"
                : "bg-surface text-foreground-subtle"
            }`}
          >
            {bot.webhookEnabled ? "On" : "Off"}
          </button>
        </div>
        <div className="space-y-1.5 rounded-xl bg-background/80 p-2.5 font-mono text-[10.5px] text-foreground-subtle">
          <div className="break-all">POST {bot.webhookUrl}</div>
          {bot.webhookToken ? (
            <div className="break-all text-foreground">
              Authorization: Bearer {bot.webhookToken}
            </div>
          ) : null}
        </div>
        <div className="mt-2 flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => {
              const curl = `curl -X POST "${bot.webhookUrl}" -H "Authorization: Bearer ${bot.webhookToken || "<token>"}" -H "Content-Type: application/json" -d '{"prompt":"Quick status report"}'`;
              void navigator.clipboard?.writeText(curl);
              onNotify("Copied Wake API curl command");
            }}
            className="inline-flex items-center gap-1 rounded-full bg-surface px-3 py-1.5 text-[11px] font-medium text-foreground"
          >
            <Copy className="size-3" /> Copy curl
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                await botsApi.testWakeNow(bot.id);
                const next = await botsApi.get(bot.id);
                onDetailChange(next);
                onNotify("Sent Test Wake ping to bot");
              } finally {
                setBusy(false);
              }
            }}
            className="inline-flex items-center gap-1 rounded-full bg-primary/15 px-3 py-1.5 text-[11px] font-semibold text-primary"
          >
            <Radio className="size-3" /> Test Wake
          </button>
        </div>
      </div>

      {/* #12 Autonudge */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="bot-autonudge-card">
        <div className="mb-2 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <Bell className="size-3.5 text-primary" />
            Autonudge (Follow-up on idle)
          </div>
          <button
            type="button"
            onClick={() => setNudgeEnabled((v) => !v)}
            className={`rounded-full px-3 py-1 text-[11px] font-semibold ${
              nudgeEnabled ? "bg-emerald-500/15 text-emerald-500" : "bg-surface text-foreground-subtle"
            }`}
          >
            {nudgeEnabled ? "On" : "Off"}
          </button>
        </div>
        <div className="grid grid-cols-2 gap-2">
          <label className="text-[11px] text-foreground-subtle">
            Idle wait (mins)
            <input
              type="number"
              min={1}
              max={240}
              value={nudgeIdle}
              onChange={(e) => setNudgeIdle(Number(e.target.value) || 15)}
              className="mt-1 w-full rounded-xl border border-border/70 bg-background px-2.5 py-1.5 text-xs text-foreground"
            />
          </label>
          <label className="text-[11px] text-foreground-subtle">
            Max nudges
            <input
              type="number"
              min={1}
              max={20}
              value={nudgeMax}
              onChange={(e) => setNudgeMax(Number(e.target.value) || 3)}
              className="mt-1 w-full rounded-xl border border-border/70 bg-background px-2.5 py-1.5 text-xs text-foreground"
            />
          </label>
        </div>
        <div className="mt-2 flex items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                const next = await botsApi.updateAutonudge({
                  botId: bot.id,
                  enabled: nudgeEnabled,
                  idleMinutes: nudgeIdle,
                  maxNudges: nudgeMax,
                });
                onDetailChange(next);
                onNotify("Saved Autonudge settings");
              } finally {
                setBusy(false);
              }
            }}
            className="rounded-full bg-primary px-3.5 py-1.5 text-[11px] font-semibold text-primary-foreground"
          >
            Save Autonudge
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                const res = await botsApi.checkAutonudge(bot.id, true);
                const next = await botsApi.get(bot.id);
                onDetailChange(next);
                onNotify(`Autonudge: ${res.reason}`);
              } finally {
                setBusy(false);
              }
            }}
            className="rounded-full bg-surface px-3 py-1.5 text-[11px] font-medium text-foreground"
          >
            Check Now
          </button>
        </div>
        {nudgeLogs.length > 0 ? (
          <div className="mt-2 space-y-1 border-t border-border/50 pt-2">
            {nudgeLogs.slice(0, 3).map((l) => (
              <div key={l.id} className="text-[10.5px] text-foreground-subtle">
                <span className="font-semibold text-foreground">{l.decision}</span>: {l.reason}
              </div>
            ))}
          </div>
        ) : null}
      </div>

      {/* #13 Cron Lessons */}
      {lessons.length > 0 ? (
        <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="cron-lessons-card">
          <div className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <BookOpen className="size-3.5 text-amber-500" />
            Cron Lessons ({lessons.length})
          </div>
          <div className="space-y-1.5">
            {lessons.slice(0, 6).map((l) => (
              <div
                key={l.id}
                className="flex items-start justify-between gap-2 rounded-xl bg-surface/70 px-3 py-2 text-xs"
              >
                <p className="min-w-0 flex-1 text-foreground-subtle leading-relaxed">
                  {l.lessonText}
                </p>
                <div className="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    onClick={async () => {
                      const next = await botsApi.toggleCronLessonPin(bot.id, l.id, !l.autoPinned);
                      onDetailChange(next);
                    }}
                    className={`rounded-full p-1 ${l.autoPinned ? "text-amber-500" : "text-foreground-subtle"}`}
                    title="Pin lesson"
                  >
                    <Pin className="size-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={async () => {
                      const next = await botsApi.deleteCronLesson(bot.id, l.id);
                      onDetailChange(next);
                    }}
                    className="rounded-full p-1 text-foreground-subtle hover:text-red-500"
                  >
                    <Trash2 className="size-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

// ── #8 Dreaming + Backup/Merge + #10 Meaning Search + #13 Origin Audit ───────

export function MemoryExtControls({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot, memoryAudit } = detail;
  const [query, setQuery] = useState("");
  const [mode, setMode] = useState<"words" | "meaning">("meaning");
  const [hits, setHits] = useState<Array<{ id: string; topic: string; content: string; score: number }> | null>(null);
  const [proposals, setProposals] = useState<MemoryDreamProposal[] | null>(null);
  const [backupInput, setBackupInput] = useState("");
  const [showRestore, setShowRestore] = useState(false);
  const [busy, setBusy] = useState(false);

  const runSearch = async (q = query, m = mode) => {
    if (!q.trim()) {
      setHits(null);
      return;
    }
    const res = await botsApi.searchMemories(bot.id, q, m);
    setHits(res.matches);
  };

  return (
    <div className="space-y-3">
      {/* #10 Words vs Meaning Search */}
      <div className="rounded-2xl border border-border/75 bg-card p-3" data-testid="memory-semantic-search">
        <div className="mb-2 flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <Search className="size-3.5 text-primary" /> Search Memory
          </div>
          <div className="inline-flex rounded-full bg-surface p-0.5 text-[10.5px]">
            {(["words", "meaning"] as const).map((m) => (
              <button
                key={m}
                type="button"
                onClick={() => {
                  setMode(m);
                  void runSearch(query, m);
                }}
                className={`rounded-full px-2.5 py-0.5 font-medium ${
                  mode === m ? "bg-primary text-primary-foreground" : "text-foreground-subtle"
                }`}
              >
                {m === "words" ? "Words" : "Meaning"}
              </button>
            ))}
          </div>
        </div>
        <div className="flex gap-2">
          <input
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              void runSearch(e.target.value, mode);
            }}
            placeholder={
              mode === "meaning"
                ? "Search by meaning (e.g., inbox -> matches 'email')..."
                : "Exact keyword search..."
            }
            className="min-w-0 flex-1 rounded-xl border border-border/70 bg-background px-3 py-1.5 text-xs outline-none"
          />
        </div>
        {hits ? (
          <div className="mt-2 space-y-1">
            {hits.length === 0 ? (
              <div className="text-[11px] text-foreground-subtle">No matching memories found.</div>
            ) : (
              hits.slice(0, 5).map((h) => (
                <div key={h.id} className="rounded-lg bg-surface/70 px-2.5 py-1.5 text-[11px]">
                  <span className="font-semibold text-foreground">[{h.topic}]</span>{" "}
                  <span className="text-foreground-subtle">{h.content}</span>{" "}
                  <span className="text-[10px] text-primary">({Math.round(h.score * 100)}%)</span>
                </div>
              ))
            )}
          </div>
        ) : null}
      </div>

      {/* #8 Dreaming + Backup/Merge + #13 Origin Audit & Self-Repair */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="memory-audit-dream-card">
        <div className="mb-2 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
            <ShieldCheck className="size-3.5 text-emerald-500" />
            Origin Gate · Decay Audit & Dreaming
          </div>
          {memoryAudit ? (
            <span className="text-[10.5px] text-foreground-subtle">
              Strong {memoryAudit.strong} · Fading {memoryAudit.fading} · Faded {memoryAudit.faded}
            </span>
          ) : null}
        </div>

        <div className="flex flex-wrap gap-1.5">
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                const res = await botsApi.runMemoryDream(bot.id);
                setProposals(res.proposals);
                onNotify(`Dreaming: found ${res.proposals.length} optimization proposals`);
              } finally {
                setBusy(false);
              }
            }}
            className="inline-flex items-center gap-1 rounded-full bg-primary/15 px-3 py-1.5 text-[11px] font-semibold text-primary"
          >
            <SoulPersonaIcon className="size-3" /> Dreaming
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                const res = await botsApi.repairMemories(bot.id);
                onDetailChange(res);
                onNotify(`Self-Repair: cleaned ${res.repairedRemovedCount ?? 0} invalid/duplicate items`);
              } finally {
                setBusy(false);
              }
            }}
            className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-3 py-1.5 text-[11px] font-semibold text-emerald-500"
          >
            <RefreshCw className="size-3" /> Self-Repair
          </button>
          <button
            type="button"
            onClick={async () => {
              const res = await botsApi.exportMemoryBackup(bot.id);
              triggerFileDownload(
                `${bot.botKey}-memories.json`,
                res.backupJson,
                "application/json",
              );
              onNotify("Exported memory backup JSON");
            }}
            className="inline-flex items-center gap-1 rounded-full bg-surface px-3 py-1.5 text-[11px] font-medium text-foreground"
          >
            <Download className="size-3" /> Backup
          </button>
          <button
            type="button"
            onClick={() => setShowRestore((v) => !v)}
            className="inline-flex items-center gap-1 rounded-full bg-surface px-3 py-1.5 text-[11px] font-medium text-foreground"
          >
            <Upload className="size-3" /> Merge/Restore
          </button>
        </div>

        {proposals ? (
          <div className="mt-2.5 space-y-1.5">
            {proposals.length === 0 ? (
              <div className="text-[11px] text-foreground-subtle">
                Memory is clean — no duplicates or stale items to prune.
              </div>
            ) : (
              proposals.map((p) => (
                <div
                  key={p.id}
                  className="flex items-center justify-between gap-2 rounded-xl bg-surface/80 px-3 py-2 text-xs"
                >
                  <div className="min-w-0 flex-1">
                    <div className="font-semibold text-foreground">{p.title}</div>
                    <div className="text-[10.5px] text-foreground-subtle">{p.reason}</div>
                  </div>
                  <button
                    type="button"
                    onClick={async () => {
                      const next = await botsApi.applyDreamProposal(bot.id, p.action, p.target_ids);
                      onDetailChange(next);
                      setProposals((prev) => (prev ? prev.filter((x) => x.id !== p.id) : null));
                      onNotify("Applied Dreaming proposal");
                    }}
                    className="rounded-full bg-primary px-2.5 py-1 text-[10.5px] font-semibold text-primary-foreground"
                  >
                    Apply
                  </button>
                </div>
              ))
            )}
          </div>
        ) : null}

        {showRestore ? (
          <div className="mt-2.5 space-y-2 border-t border-border/50 pt-2.5">
            <textarea
              value={backupInput}
              onChange={(e) => setBackupInput(e.target.value)}
              rows={3}
              placeholder='Paste backup JSON {"memories":[...]} to merge...'
              className="w-full rounded-xl border border-border/70 bg-background px-2.5 py-1.5 font-mono text-[11px]"
            />
            <button
              type="button"
              disabled={!backupInput.trim()}
              onClick={async () => {
                try {
                  const res = await botsApi.importMemoryBackup(bot.id, backupInput, "merge");
                  onDetailChange(res);
                  setBackupInput("");
                  setShowRestore(false);
                  onNotify(`Merged ${res.importedCount ?? 0} memories (skipped ${res.skippedCount ?? 0} duplicates)`);
                } catch (e) {
                  onNotify(e instanceof Error ? e.message : "Invalid backup JSON");
                }
              }}
              className="rounded-full bg-primary px-3.5 py-1.5 text-xs font-semibold text-primary-foreground disabled:opacity-40"
            >
              Merge Memories
            </button>
          </div>
        ) : null}
      </div>
    </div>
  );
}

// ── #6 Worker Sessions & Fresh Start + #11 Held Limits & Held Offers ─────────

export function SessionsAndLimitsTabView({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot } = detail;
  const sessions = detail.workerSessions ?? [];
  const offers = detail.heldOffers ?? [];
  const limits = bot.heldLimits ?? {
    maxToolCallsPerTurn: 6,
    maxDailyRuns: 120,
    maxDailyTokens: 500000,
    requireApprovalForWrites: true,
    heldRules: [],
  };

  const [workerPrompt, setWorkerPrompt] = useState("");
  const [maxTools, setMaxTools] = useState(limits.maxToolCallsPerTurn);
  const [maxRuns, setMaxRuns] = useState(limits.maxDailyRuns);
  const [reqWriteApproval, setReqWriteApproval] = useState(limits.requireApprovalForWrites);
  const [busy, setBusy] = useState(false);

  return (
    <div className="space-y-3" data-testid="sessions-limits-tab">
      {/* #6 Fresh Start & Worker Launcher */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5">
        <div className="mb-2 flex items-center justify-between">
          <div className="text-xs font-semibold text-foreground">
            Worker Sessions ({sessions.length}) · Cap {bot.workerCap}
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                const res = await botsApi.freshStart(bot.id);
                onDetailChange(res);
                onNotify(
                  `Fresh start complete · Kept ${res.preservedMemoriesCount ?? 0} long-term memories`,
                );
              } finally {
                setBusy(false);
              }
            }}
            data-testid="fresh-start-btn"
            className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1 text-[11px] font-medium text-foreground"
          >
            <RotateCcw className="size-3" /> Fresh start
          </button>
        </div>

        <div className="flex gap-2">
          <input
            value={workerPrompt}
            onChange={(e) => setWorkerPrompt(e.target.value)}
            placeholder="Assign a background task to a worker..."
            className="min-w-0 flex-1 rounded-xl border border-border/70 bg-background px-3 py-2 text-xs outline-none"
          />
          <button
            type="button"
            disabled={busy || !workerPrompt.trim()}
            onClick={async () => {
              setBusy(true);
              try {
                const next = await botsApi.spawnWorkerSession(bot.id, workerPrompt.trim());
                onDetailChange(next);
                setWorkerPrompt("");
                onNotify("Worker session completed");
              } catch (e) {
                onNotify(e instanceof Error ? e.message : "Worker rejected");
              } finally {
                setBusy(false);
              }
            }}
            className="inline-flex items-center gap-1 rounded-xl bg-primary px-3 py-2 text-xs font-semibold text-primary-foreground disabled:opacity-40"
          >
            <Play className="size-3" /> Run
          </button>
        </div>

        {sessions.length > 0 ? (
          <div className="mt-2.5 space-y-1.5">
            {sessions.slice(0, 8).map((w) => (
              <div key={w.id} className="rounded-xl bg-surface/70 px-3 py-2 text-xs">
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate font-semibold text-foreground">{w.title}</span>
                  <span className="shrink-0 rounded-full bg-background px-2 py-0.5 text-[10px] text-foreground-subtle">
                    {w.kind} · {w.status}
                  </span>
                </div>
                {w.summary ? (
                  <p className="mt-1 line-clamp-2 text-[11px] text-foreground-subtle">{w.summary}</p>
                ) : null}
              </div>
            ))}
          </div>
        ) : null}
      </div>

      {/* #11 Held Limits (`CrewHeldLimits`) */}
      <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="held-limits-card">
        <div className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-foreground">
          <ShieldCheck className="size-4 text-amber-500" />
          Safety & Held Limits
        </div>
        <div className="grid grid-cols-2 gap-2">
          <label className="text-[11px] text-foreground-subtle">
            Max tool calls / turn
            <input
              type="number"
              min={1}
              max={12}
              value={maxTools}
              onChange={(e) => setMaxTools(Number(e.target.value) || 6)}
              className="mt-1 w-full rounded-xl border border-border/70 bg-background px-2.5 py-1.5 text-xs text-foreground"
            />
          </label>
          <label className="text-[11px] text-foreground-subtle">
            Max runs / day
            <input
              type="number"
              min={1}
              max={2000}
              value={maxRuns}
              onChange={(e) => setMaxRuns(Number(e.target.value) || 120)}
              className="mt-1 w-full rounded-xl border border-border/70 bg-background px-2.5 py-1.5 text-xs text-foreground"
            />
          </label>
        </div>
        <label className="mt-2.5 flex items-center justify-between rounded-xl bg-surface/70 px-3 py-2 text-xs">
          <span className="text-foreground">Require approval before writes or outbound actions</span>
          <input
            type="checkbox"
            checked={reqWriteApproval}
            onChange={(e) => setReqWriteApproval(e.target.checked)}
            className="size-4 accent-primary"
          />
        </label>
        <button
          type="button"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            try {
              const next = await botsApi.updateHeldLimits({
                botId: bot.id,
                maxToolCallsPerTurn: maxTools,
                maxDailyRuns: maxRuns,
                requireApprovalForWrites: reqWriteApproval,
              });
              onDetailChange(next);
              onNotify("Updated Held Limits");
            } finally {
              setBusy(false);
            }
          }}
          className="mt-2.5 rounded-full bg-primary px-4 py-1.5 text-xs font-semibold text-primary-foreground"
        >
          Save Limits
        </button>

        {/* Pending Held Offers */}
        {offers.length > 0 ? (
          <div className="mt-3 space-y-2 border-t border-border/50 pt-3">
            <div className="text-[11px] font-semibold text-foreground">
              Held Actions ({offers.filter((o) => o.status === "pending").length} pending)
            </div>
            {offers.slice(0, 6).map((o) => (
              <div
                key={o.id}
                className="rounded-xl border border-amber-500/30 bg-amber-500/5 p-2.5 text-xs"
              >
                <div className="flex items-center justify-between">
                  <span className="font-semibold text-foreground">{o.toolName}</span>
                  <span className="rounded-full bg-surface px-2 py-0.5 text-[10px]">{o.status}</span>
                </div>
                <div className="mt-0.5 text-[11px] text-foreground-subtle">{o.reason}</div>
                {o.status === "pending" ? (
                  <div className="mt-2 flex gap-2">
                    <button
                      type="button"
                      onClick={async () => {
                        const next = await botsApi.resolveHeldOffer(bot.id, o.id, true);
                        onDetailChange(next);
                        onNotify(`Approved & ran ${o.toolName}`);
                      }}
                      className="rounded-full bg-emerald-500 px-3 py-1 text-[11px] font-semibold text-white"
                    >
                      Approve & Run
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        const next = await botsApi.resolveHeldOffer(bot.id, o.id, false);
                        onDetailChange(next);
                      }}
                      className="rounded-full bg-surface px-3 py-1 text-[11px] text-foreground-subtle"
                    >
                      Deny
                    </button>
                  </div>
                ) : o.resultSummary ? (
                  <div className="mt-1 text-[10.5px] text-foreground-subtle">{o.resultSummary}</div>
                ) : null}
              </div>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

// ── #9 Usage Time-Window Filter (Today / 7d / 30d / All) + USD Cost ──────────

export function UsageWindowCard({ botId }: { botId: string }) {
  const [win, setWin] = useState<"today" | "7d" | "30d" | "all">("7d");
  const [data, setData] = useState<UsageWindowResponse | null>(null);

  useEffect(() => {
    botsApi
      .getUsageWindow(botId, win)
      .then(setData)
      .catch(() => {});
  }, [botId, win]);

  return (
    <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="usage-window-card">
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <span className="text-xs font-semibold text-foreground">Usage & Est. Cost</span>
        <div className="inline-flex rounded-full bg-surface p-0.5 text-[10.5px]">
          {(
            [
              ["today", "Today"],
              ["7d", "7d"],
              ["30d", "30d"],
              ["all", "All"],
            ] as const
          ).map(([k, label]) => (
            <button
              key={k}
              type="button"
              onClick={() => setWin(k)}
              className={`rounded-full px-2 py-0.5 font-medium ${
                win === k ? "bg-primary text-primary-foreground" : "text-foreground-subtle"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {data ? (
        <div className="space-y-2">
          <div className="grid grid-cols-3 gap-2 text-center">
            <div className="rounded-xl bg-surface/70 p-2">
              <div className="text-sm font-bold text-foreground">{data.totalRuns}</div>
              <div className="text-[10px] text-foreground-subtle">Runs</div>
            </div>
            <div className="rounded-xl bg-surface/70 p-2">
              <div className="text-sm font-bold text-foreground">
                {(data.totalInputTokens + data.totalOutputTokens).toLocaleString()}
              </div>
              <div className="text-[10px] text-foreground-subtle">Tokens</div>
            </div>
            <div className="rounded-xl bg-surface/70 p-2">
              <div className="text-sm font-bold text-emerald-500">
                ${data.estimatedCostUsd.toFixed(4)}
              </div>
              <div className="text-[10px] font-medium text-foreground-subtle">
                Est. Cost
              </div>
            </div>
          </div>
          {data.activityDays.length > 0 ? (
            <div className="flex items-end gap-1 pt-1" style={{ height: 42 }}>
              {data.activityDays.slice(-14).map((d) => {
                const maxT = Math.max(1, ...data.activityDays.map((x) => x.tokens));
                const h = Math.max(18, Math.round((d.tokens / maxT) * 100));
                return (
                  <div
                    key={d.date}
                    title={`${d.date}: ${d.runs} runs · ${d.tokens} tok`}
                    className="flex-1 rounded-t bg-primary/70"
                    style={{ height: `${h}%` }}
                  />
                );
              })}
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

// ── #8 Real `.crewmate` ZIP Export / Import Card ─────────────────────────────

export function CrewmateZipCard({
  botId,
  onImported,
  onNotify,
}: {
  botId: string;
  onImported: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const [busy, setBusy] = useState(false);

  const handleExportZip = async () => {
    setBusy(true);
    try {
      const res = await botsApi.exportCrewmateZip(botId);
      const blob = base64ToBlob(res.base64Zip, "application/zip");
      triggerFileDownload(res.filename, blob, "application/zip");
      onNotify(`Exported ${res.filename} (${res.sizeBytes} bytes · zip_vet OK)`);
    } catch (e) {
      onNotify(e instanceof Error ? e.message : "Failed to export .crewmate ZIP");
    } finally {
      setBusy(false);
    }
  };

  const handleImportZip = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = async () => {
      if (typeof reader.result !== "string") return;
      const b64 = reader.result.split(",")[1] ?? "";
      setBusy(true);
      try {
        const next = await botsApi.importCrewmateZip(b64);
        onImported(next);
        onNotify(`Imported "${next.bot.name}" from .crewmate (zip_vet PASS)`);
      } catch (err) {
        onNotify(err instanceof Error ? err.message : ".crewmate package rejected by zip_vet");
      } finally {
        setBusy(false);
      }
    };
    reader.readAsDataURL(file);
  };

  return (
    <div className="rounded-2xl border border-border/75 bg-card p-3.5" data-testid="crewmate-zip-card">
      <div className="mb-1.5 flex items-center gap-1.5 text-xs font-semibold text-foreground">
        <FileArchive className="size-3.5 text-primary" />
        Bot Package (.zip)
      </div>
      <p className="mb-2.5 text-[11px] text-foreground-subtle">
        Auto-strips secrets, chat history &amp; OAuth tokens on export; blocks zip bombs &amp; path traversal on import.
      </p>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleExportZip()}
          data-testid="export-crewmate-zip-btn"
          className="inline-flex items-center gap-1.5 rounded-full bg-primary px-3.5 py-1.5 text-xs font-semibold text-primary-foreground disabled:opacity-40"
        >
          <Download className="size-3.5" /> Export Package
        </button>
        <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-surface px-3.5 py-1.5 text-xs font-medium text-foreground">
          <Upload className="size-3.5" /> Import Package
          <input
            type="file"
            accept=".crewmate,.zip"
            onChange={handleImportZip}
            className="hidden"
          />
        </label>
      </div>
    </div>
  );
}
