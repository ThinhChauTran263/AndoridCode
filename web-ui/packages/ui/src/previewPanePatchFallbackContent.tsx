import { useMemo } from "react";
import { DiffViewer } from "@/components/ui/diff-viewer.js";
import { HighlightedLightweightDiffPreview } from "@/components/ui/highlighted-lightweight-diff-preview.js";
import { inferCodeLanguage } from "@/lib/codeViewer.js";
import {
  getPlainTextPatchFallbackLines,
  getPlainTextPatchPreviewLines,
} from "@/lib/patchDiffPreview.js";
import type { CodePreviewSettings } from "@/store/index.js";

function isAndroidWebViewRuntime(): boolean {
  if (typeof window === "undefined") {
    return false;
  }
  return "AndroidCodeBridge" in window || /Android/i.test(window.navigator?.userAgent ?? "");
}

interface PatchFallbackContentProps {
  patch: string;
  codePreviewSettings: CodePreviewSettings;
  resolvedTheme: "light" | "dark";
  sourcePath?: string;
  sourceTitle?: string;
}

export function PatchFallbackContent({
  patch,
  codePreviewSettings,
  resolvedTheme,
  sourcePath,
  sourceTitle,
}: PatchFallbackContentProps) {
  const useLightweightOnAndroid = isAndroidWebViewRuntime();
  const plainTextFallbackLines = useMemo(
    () =>
      useLightweightOnAndroid
        ? getPlainTextPatchPreviewLines(patch)
        : getPlainTextPatchFallbackLines(patch),
    [patch, useLightweightOnAndroid],
  );
  const highlightPath = sourcePath ?? sourceTitle;
  const highlightLanguage = useMemo(
    () => inferCodeLanguage(highlightPath, patch),
    [highlightPath, patch],
  );
  const highlightTheme =
    resolvedTheme === "dark" ? codePreviewSettings.darkTheme : codePreviewSettings.lightTheme;

  if (plainTextFallbackLines) {
    // @pierre/diffs 的 PatchDiff 只支持单文件 patch，且在 Android Chromium WebView
    // 的 Shadow DOM 样式重算中可能触发 SIGTRAP 崩溃；在 Android WebView 与降级场景下统一走
    // 轻量 Shiki 语法高亮 Diff 预览，保留完整彩色高亮与红绿增删指示条。
    return (
      <HighlightedLightweightDiffPreview
        className="h-full"
        codePreviewSettings={codePreviewSettings}
        data-patch-plain-text-preview
        language={highlightLanguage}
        lines={plainTextFallbackLines}
        path={highlightPath}
        theme={highlightTheme}
      />
    );
  }

  return (
    <DiffViewer
      patch={patch}
      diffClassName="block"
      fontSizePx={codePreviewSettings.fontSizePx}
      lightTheme={codePreviewSettings.lightTheme}
      darkTheme={codePreviewSettings.darkTheme}
      themeType={resolvedTheme}
    />
  );
}
