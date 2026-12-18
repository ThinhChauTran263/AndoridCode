/**
 * Sourcemap stacktrace resolver, 2-second deduplicator, secret redactor, and Agent context
 * budget cap for preview feedback events (Design Doc §0.7, §1.8 — P1-10).
 */

import { SourceMapConsumer, type RawSourceMap } from "source-map-js";

export const PREVIEW_DEDUP_WINDOW_MS = 2_000;
export const PREVIEW_MAX_AGENT_EVENTS = 20;
export const PREVIEW_MAX_STACK_LINES = 15;

export interface RawShimEvent {
  readonly type: "error" | "unhandledrejection" | "console.error" | "console.warn" | "console.log";
  readonly message: string;
  readonly file?: string;
  readonly line?: number;
  readonly col?: number;
  readonly stack?: string;
}

export interface MappedLocation {
  readonly file: string;
  readonly line: number;
  readonly col: number;
}

export interface AgentRuntimeEvent {
  readonly v: 1;
  readonly type: "preview.runtime_error" | "preview.console" | "build.error" | "build.ok";
  readonly ws: string;
  readonly backend: "instant";
  readonly ts: string;
  readonly severity: "info" | "warn" | "error";
  readonly message: string;
  readonly location: MappedLocation | null;
  readonly stack: string | null;
  readonly count: number;
  readonly hint: string | null;
}

const SECRET_PATTERNS: readonly RegExp[] = [
  /-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----/g,
  /\bsk-(?:proj-|ant-|live-)?[A-Za-z0-9_-]{12,}\b/g,
  /\b(?:ghp|gho|ghu|ghs)_[A-Za-z0-9]{16,}\b/g,
  /\bAKIA[0-9A-Z]{16}\b/g,
  /\bBearer\s+[A-Za-z0-9._-]{16,}\b/gi,
];

export function redactPreviewSecrets(text: string): string {
  let out = text;
  for (const re of SECRET_PATTERNS) {
    out = out.replace(re, "[REDACTED]");
  }
  return out;
}

function normalizeSourcePath(raw: string): string {
  return raw
    .replace(/^ac-vfs:/, "")
    .replace(/^ac-vue:/, "")
    .replace(/^ac-css:/, "")
    .replace(/^\/+/, "");
}

function createSourceMapConsumer(sourcemapJson: string): SourceMapConsumer | null {
  try {
    const parsed = JSON.parse(sourcemapJson) as RawSourceMap;
    return new SourceMapConsumer(parsed);
  } catch {
    return null;
  }
}

export function mapLocationWithSourceMap(
  sourcemapJson: string,
  generatedLine: number,
  generatedColumn: number,
): MappedLocation | null {
  if (generatedLine <= 0) return null;
  const consumer = createSourceMapConsumer(sourcemapJson);
  if (!consumer) return null;
  const pos = consumer.originalPositionFor({
    line: generatedLine,
    column: Math.max(0, generatedColumn - 1),
  });
  if (!pos.source || pos.line === null || pos.line === undefined) return null;
  return {
    file: normalizeSourcePath(pos.source),
    line: pos.line,
    col: (pos.column ?? 0) + 1,
  };
}

export function remapStackWithSourceMap(stack: string, sourcemapJson: string | null): string {
  const consumer = sourcemapJson ? createSourceMapConsumer(sourcemapJson) : null;
  const bundleFrameRe = /(?:https?:\/\/127\.0\.0\.1:\d+)?\/bundle\/bundle\.js:(\d+):(\d+)/g;

  const remapped = stack
    .split("\n")
    .map((line) => {
      if (!consumer) return line;
      return line.replace(bundleFrameRe, (full, lineStr: string, colStr: string) => {
        const genLine = Number(lineStr);
        const genCol = Number(colStr);
        if (!Number.isFinite(genLine) || genLine <= 0) return full;
        const pos = consumer.originalPositionFor({
          line: genLine,
          column: Math.max(0, (Number.isFinite(genCol) ? genCol : 1) - 1),
        });
        if (!pos.source || pos.line === null || pos.line === undefined) return full;
        return `${normalizeSourcePath(pos.source)}:${pos.line}:${(pos.column ?? 0) + 1}`;
      });
    });

  const capped =
    remapped.length > PREVIEW_MAX_STACK_LINES
      ? [
          ...remapped.slice(0, PREVIEW_MAX_STACK_LINES),
          `... (+${remapped.length - PREVIEW_MAX_STACK_LINES} stack lines omitted)`,
        ]
      : remapped;

  return redactPreviewSecrets(capped.join("\n"));
}

interface StoredFeedbackEvent {
  tsMs: number;
  event: AgentRuntimeEvent;
}

export class PreviewFeedbackPipeline {
  private readonly workspaceId: string;
  private sourcemapJson: string | null = null;
  private readonly events: StoredFeedbackEvent[] = [];

  constructor(workspaceId: string) {
    this.workspaceId = workspaceId;
  }

  setSourceMap(sourcemapJson: string | null): void {
    this.sourcemapJson = sourcemapJson;
  }

  ingest(raw: RawShimEvent, nowMs: number = Date.now()): AgentRuntimeEvent {
    const isRuntimeErr = raw.type === "error" || raw.type === "unhandledrejection";
    const eventType: AgentRuntimeEvent["type"] = isRuntimeErr
      ? "preview.runtime_error"
      : "preview.console";
    const severity: AgentRuntimeEvent["severity"] =
      isRuntimeErr || raw.type === "console.error"
        ? "error"
        : raw.type === "console.warn"
          ? "warn"
          : "info";

    const cleanMessage = redactPreviewSecrets(raw.message);

    let location: MappedLocation | null = null;
    if (raw.file && raw.line && raw.line > 0) {
      if (this.sourcemapJson && raw.file.includes("/bundle/bundle.js")) {
        location = mapLocationWithSourceMap(
          this.sourcemapJson,
          raw.line,
          raw.col ?? 1,
        );
      }
      if (!location) {
        location = {
          file: normalizeSourcePath(raw.file),
          line: raw.line,
          col: raw.col ?? 0,
        };
      }
    }

    const cleanStack = raw.stack
      ? remapStackWithSourceMap(raw.stack, this.sourcemapJson)
      : null;

    const dedupFile = location?.file ?? "";
    const dedupLine = location?.line ?? 0;

    for (let i = this.events.length - 1; i >= 0; i--) {
      const existing = this.events[i];
      if (!existing) continue;
      if (nowMs - existing.tsMs > PREVIEW_DEDUP_WINDOW_MS) break;
      if (
        existing.event.type === eventType &&
        existing.event.message === cleanMessage &&
        (existing.event.location?.file ?? "") === dedupFile &&
        (existing.event.location?.line ?? 0) === dedupLine
      ) {
        existing.tsMs = nowMs;
        existing.event = {
          ...existing.event,
          ts: new Date(nowMs).toISOString(),
          count: existing.event.count + 1,
          stack: cleanStack ?? existing.event.stack,
        };
        return existing.event;
      }
    }

    const created: AgentRuntimeEvent = {
      v: 1,
      type: eventType,
      ws: this.workspaceId,
      backend: "instant",
      ts: new Date(nowMs).toISOString(),
      severity,
      message: cleanMessage,
      location,
      stack: cleanStack,
      count: 1,
      hint: null,
    };

    this.events.push({ tsMs: nowMs, event: created });
    if (this.events.length > 200) {
      this.events.shift();
    }
    return created;
  }

  recentForAgent(sinceMs?: number): AgentRuntimeEvent[] {
    const filtered = this.events
      .filter((entry) => (sinceMs === undefined ? true : entry.tsMs >= sinceMs))
      .map((entry) => entry.event);
    return filtered.slice(-PREVIEW_MAX_AGENT_EVENTS);
  }

  clear(): void {
    this.events.length = 0;
  }
}
