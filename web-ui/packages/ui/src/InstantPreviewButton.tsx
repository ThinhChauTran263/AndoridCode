import { useState } from "react";
import { AlertTriangleIcon, Loader2Icon, PlayIcon, XIcon } from "lucide-react";
import { Button } from "@/components/ui/button.js";
import { toast } from "@/components/ui/toast.js";

export interface InstantPreviewSuggestion {
  readonly framework: string;
  readonly reason: string;
  readonly suggestedTiers: readonly string[];
}

interface InstantPreviewGlobalResult {
  readonly ok: boolean;
  readonly url?: string;
  readonly durationMs?: number;
  readonly unsupported?: boolean;
  readonly framework?: string;
  readonly reason?: string;
  readonly suggestedTiers?: readonly string[];
  readonly error?: string;
}

const PREVIEWABLE_FILE_RE = /\.(?:html?|tsx|jsx|ts|js|mjs|vue|css)$/i;

export function isLivePreviewCandidatePath(path?: string): boolean {
  if (!path) return false;
  const lower = path.toLowerCase();
  return lower.endsWith("package.json") || PREVIEWABLE_FILE_RE.test(lower);
}

const TIER_LABELS: Record<string, string> = {
  local_pack: "Local Pack (T1)",
  avf_linux: "AVF Linux VM (T2B)",
  proot_linux: "PRoot Debian (T2A)",
  remote_ssh: "Remote SSH (T3)",
  cloud_sandbox: "Cloud Sandbox (T3)",
};

export interface InstantPreviewButtonProps {
  workspacePath?: string;
  filePath?: string;
  onOpenBrowserUrl?: (url: string) => void;
  compact?: boolean;
}

export function InstantPreviewButton({
  workspacePath,
  filePath,
  onOpenBrowserUrl,
  compact = false,
}: InstantPreviewButtonProps) {
  const [running, setRunning] = useState(false);
  const [suggestion, setSuggestion] = useState<InstantPreviewSuggestion | null>(null);

  if (filePath && !isLivePreviewCandidatePath(filePath)) {
    return null;
  }

  const runner = (
    window as unknown as {
      __AC_RUN_LIVE_PREVIEW__?: (ws?: string) => Promise<InstantPreviewGlobalResult>;
    }
  ).__AC_RUN_LIVE_PREVIEW__;

  if (!runner) {
    return null;
  }

  const handleClick = async () => {
    if (running) return;
    setRunning(true);
    setSuggestion(null);
    try {
      const res = await runner(workspacePath);
      if (res.ok && res.url) {
        onOpenBrowserUrl?.(res.url);
        return;
      }
      if (res.unsupported) {
        setSuggestion({
          framework: res.framework ?? "ssr",
          reason:
            res.reason ??
            "This project uses server-side rendering (Next.js / Nuxt) and requires a full runtime backend.",
          suggestedTiers: res.suggestedTiers ?? ["local_pack", "proot_linux", "remote_ssh"],
        });
        return;
      }
      toast.error(res.error ?? "Live Preview failed to build.");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : String(err));
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="relative inline-flex items-center">
      <Button
        type="button"
        variant="outline"
        size={compact ? "sm" : "xs"}
        disabled={running}
        onClick={() => void handleClick()}
        data-testid="run-live-preview-button"
        className="inline-flex h-7 items-center gap-1.5 rounded-lg px-2.5 text-ui-xs font-medium"
      >
        {running ? (
          <Loader2Icon className="size-3.5 animate-spin" aria-hidden="true" />
        ) : (
          <PlayIcon className="size-3.5" aria-hidden="true" />
        )}
        <span>{compact ? "Live" : "Run Live Preview"}</span>
      </Button>

      {suggestion ? (
        <div
          role="status"
          data-testid="ssr-backend-suggestion-card"
          className="absolute right-0 top-9 z-50 w-72 rounded-xl border border-border bg-popover p-3 text-popover-foreground shadow-lg"
        >
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-center gap-1.5 text-ui-xs font-semibold">
              <AlertTriangleIcon className="size-3.5 shrink-0 text-amber-500" aria-hidden="true" />
              <span>SSR Project Detected</span>
            </div>
            <button
              type="button"
              aria-label="Dismiss backend suggestion"
              onClick={() => setSuggestion(null)}
              className="rounded p-0.5 text-foreground-subtle hover:bg-hover"
            >
              <XIcon className="size-3.5" />
            </button>
          </div>
          <p className="mt-1.5 text-ui-xs leading-relaxed text-foreground-subtle">
            {suggestion.reason}
          </p>
          <div className="mt-2 flex flex-wrap gap-1.5">
            {suggestion.suggestedTiers.map((tier) => (
              <span
                key={tier}
                className="rounded-md border border-border bg-surface px-2 py-0.5 text-[11px] font-medium text-foreground"
              >
                {TIER_LABELS[tier] ?? tier}
              </span>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}
