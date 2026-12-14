"use client";

import type { CSSProperties, HTMLAttributes } from "react";
import { memo, useMemo } from "react";
import type { BundledTheme } from "shiki";
import type { FileContents, FileDiffOptions } from "@pierre/diffs";
import { MultiFileDiff, PatchDiff } from "@pierre/diffs/react";

import { cn } from "@/components/lib/utils.js";
import { HighlightedLightweightDiffPreview } from "@/components/ui/highlighted-lightweight-diff-preview.js";
import { inferCodeLanguage } from "@/lib/codeViewer.js";
import { DIFFS_PREFERRED_HIGHLIGHTER } from "@/lib/diffsHighlighterEngine.js";
import { getPlainTextPatchPreviewLines } from "@/lib/patchDiffPreview.js";
import { buildUnifiedDiff } from "@/lib/toolDiffPreview.js";

function isAndroidWebViewRuntime(): boolean {
  if (typeof window === "undefined") {
    return false;
  }
  return "AndroidCodeBridge" in window || /Android/i.test(window.navigator?.userAgent ?? "");
}

function extractPatchFilePath(patch: string): string | undefined {
  for (const line of patch.split(/\r?\n/)) {
    if (line.startsWith("+++ ") || line.startsWith("--- ")) {
      const candidate = line.slice(4).trim().split("\t", 1)[0]?.trim() ?? "";
      if (candidate && candidate !== "/dev/null") {
        return candidate.replace(/^[ab]\//, "");
      }
    }
  }
  return undefined;
}

type DiffViewerStyle = CSSProperties & {
  "--diffs-bg"?: string;
  "--diffs-light-bg"?: string;
  "--diffs-dark-bg"?: string;
  "--diffs-font-family"?: string;
  "--diffs-font-size"?: string;
};

const DIFF_VIEWER_UNSAFE_CSS = ``;

type DiffViewerPatchInput = {
  patch: string;
  oldFile?: never;
  newFile?: never;
};

type DiffViewerMultiFileInput = {
  patch?: never;
  oldFile: FileContents;
  newFile: FileContents;
};

export type DiffViewerProps = Omit<HTMLAttributes<HTMLDivElement>, "children"> &
  (DiffViewerPatchInput | DiffViewerMultiFileInput) & {
    options?: FileDiffOptions<undefined>;
    disableWorkerPool?: boolean;
    diffClassName?: string;
    fontSizePx?: number;
    lightTheme?: BundledTheme;
    darkTheme?: BundledTheme;
    themeType?: "light" | "dark";
    selectedLines?: DiffViewerSelectedLineRange | null;
  };

export interface DiffViewerSelectedLineRange {
  start: number;
  end: number;
  side: "additions" | "deletions";
}

function DiffViewerComponent(props: DiffViewerProps) {
  const rendersPatch = isPatchDiffProps(props);
  const {
    options: optionsOverride,
    disableWorkerPool = false,
    lightTheme,
    darkTheme,
    themeType,
    diffClassName,
    fontSizePx = 12,
    selectedLines,
    className,
    style,
  } = props;
  const resolvedColorScheme: "light" | "dark" =
    themeType ??
    (typeof document !== "undefined" && document.documentElement.classList.contains("dark")
      ? "dark"
      : "light");
  const viewerStyle = useMemo<DiffViewerStyle>(
    () => ({
      colorScheme: resolvedColorScheme,
      "--diffs-bg": "var(--color-background)",
      "--diffs-light-bg": "var(--color-background)",
      "--diffs-dark-bg": "var(--color-background)",
      // 完整 diff 运行在 @pierre/diffs Shadow DOM 中，不会自动继承外层 font-mono class。
      "--diffs-font-family": "var(--font-mono)",
      "--diffs-font-size": `${fontSizePx}px`,
      ...style,
    }),
    [fontSizePx, resolvedColorScheme, style],
  );
  const options = useMemo<FileDiffOptions<undefined>>(
    () => ({
      diffStyle: "unified",
      diffIndicators: "bars",
      disableFileHeader: true,
      // PatchDiff 只有 patch 里的局部上下文，未包含完整 before/after 内容。
      // 使用 simple 避免展示无法点击展开的 “unmodified lines”；MultiFileDiff 保留可展开提示。
      hunkSeparators: rendersPatch ? "simple" : "line-info",
      lineDiffType: "word-alt",
      overflow: "scroll",
      unsafeCSS: DIFF_VIEWER_UNSAFE_CSS,
      // @pierre/diffs 的 code 节点在 Shadow DOM 内，外层 Tailwind class 无法命中；
      // 需要覆盖其内部样式时走 unsafeCSS 注入，且只做最小覆盖，不做大范围样式重写。
      theme:
        lightTheme && darkTheme
          ? {
              light: lightTheme,
              dark: darkTheme,
            }
          : undefined,
      themeType,
      preferredHighlighter: DIFFS_PREFERRED_HIGHLIGHTER,
      ...optionsOverride,
    }),
    [darkTheme, lightTheme, optionsOverride, rendersPatch, themeType],
  );

  const useAndroidLightweight = isAndroidWebViewRuntime();
  const patchText = rendersPatch ? props.patch : undefined;
  const oldFile = rendersPatch ? undefined : props.oldFile;
  const newFile = rendersPatch ? undefined : props.newFile;
  const androidDiffPayload = useMemo(() => {
    if (!useAndroidLightweight) {
      return null;
    }
    if (typeof patchText === "string") {
      const path = extractPatchFilePath(patchText);
      const lines = getPlainTextPatchPreviewLines(patchText);
      return {
        language: inferCodeLanguage(path, patchText),
        lines,
        path,
      };
    }
    if (oldFile && newFile) {
      const path = newFile.name || oldFile.name;
      const unified = buildUnifiedDiff(oldFile.contents, newFile.contents, path) ?? "";
      const lines = unified
        ? getPlainTextPatchPreviewLines(unified)
        : newFile.contents.split(/\r?\n/).map((line) => ` ${line}`);
      const explicitLang = newFile.lang && newFile.lang !== "text" ? String(newFile.lang) : undefined;
      return {
        language: explicitLang ?? inferCodeLanguage(path, newFile.contents || oldFile.contents),
        lines,
        path,
      };
    }
    return null;
  }, [newFile, oldFile, patchText, useAndroidLightweight]);

  const androidDiffPreviewSettings = useMemo(
    () => ({
      fontSizePx,
      showLineNumbers: !(optionsOverride?.disableLineNumbers ?? false),
      wrapLongLines: optionsOverride?.overflow === "wrap",
    }),
    [fontSizePx, optionsOverride?.disableLineNumbers, optionsOverride?.overflow],
  );

  const highlightTheme: BundledTheme =
    resolvedColorScheme === "dark" ? (darkTheme ?? "github-dark") : (lightTheme ?? "github-light");

  const diffNode =
    useAndroidLightweight && androidDiffPayload ? (
      <HighlightedLightweightDiffPreview
        className={cn("min-h-full w-full", diffClassName)}
        codePreviewSettings={androidDiffPreviewSettings}
        language={androidDiffPayload.language}
        lines={androidDiffPayload.lines}
        path={androidDiffPayload.path}
        theme={highlightTheme}
      />
    ) : rendersPatch ? (
      <PatchDiff
        patch={props.patch}
        options={options}
        disableWorkerPool={disableWorkerPool}
        selectedLines={selectedLines}
        className={cn("min-h-full w-full", diffClassName)}
        style={viewerStyle}
      />
    ) : (
      <MultiFileDiff
        oldFile={props.oldFile}
        newFile={props.newFile}
        options={options}
        disableWorkerPool={disableWorkerPool}
        selectedLines={selectedLines}
        className={cn("min-h-full w-full", diffClassName)}
        style={viewerStyle}
      />
    );

  const divProps = rendersPatch ? omitPatchDiffProps(props) : omitMultiFileDiffProps(props);

  return (
    <div
      className={cn("h-full w-full overflow-auto", className)}
      data-diff-viewer=""
      style={viewerStyle}
      {...divProps}
    >
      {diffNode}
    </div>
  );
}

export const DiffViewer = memo(DiffViewerComponent);
DiffViewer.displayName = "DiffViewer";

function isPatchDiffProps(
  props: DiffViewerPatchInput | DiffViewerMultiFileInput,
): props is DiffViewerPatchInput {
  return typeof props.patch === "string";
}

function omitPatchDiffProps({
  patch: _patch,
  options: _options,
  disableWorkerPool: _disableWorkerPool,
  diffClassName: _diffClassName,
  fontSizePx: _fontSizePx,
  lightTheme: _lightTheme,
  darkTheme: _darkTheme,
  themeType: _themeType,
  selectedLines: _selectedLines,
  className: _className,
  style: _style,
  ...divProps
}: DiffViewerProps & DiffViewerPatchInput) {
  return divProps;
}

function omitMultiFileDiffProps({
  oldFile: _oldFile,
  newFile: _newFile,
  options: _options,
  disableWorkerPool: _disableWorkerPool,
  diffClassName: _diffClassName,
  fontSizePx: _fontSizePx,
  lightTheme: _lightTheme,
  darkTheme: _darkTheme,
  themeType: _themeType,
  selectedLines: _selectedLines,
  className: _className,
  style: _style,
  ...divProps
}: DiffViewerProps & DiffViewerMultiFileInput) {
  return divProps;
}
