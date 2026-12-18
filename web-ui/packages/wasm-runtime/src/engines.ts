/**
 * Tier 0B engines (Design Doc §1.9). Each engine is created lazily inside the worker and kept
 * for the worker's lifetime so REPL state (Python globals, SQL databases) survives between runs.
 * Assets are loaded from `assetBaseUrl` (locally bundled in the APK, never a CDN — I-1/I-7);
 * under Node the packages resolve their own files from `node_modules`.
 */

import type { WasmRuntimeKind } from "./protocol.ts";

export interface EngineIO {
  stdout(text: string): void;
  stderr(text: string): void;
}

export interface Engine {
  /** Runs code; resolves with a printable last-expression value (Python) or `undefined`. */
  run(code: string, io: EngineIO): Promise<string | undefined>;
}

export interface EngineOptions {
  readonly assetBaseUrl?: string;
}

export class WasmRuntimeError extends Error {
  readonly code: string;
  constructor(code: string, message: string) {
    super(message);
    this.name = "WasmRuntimeError";
    this.code = code;
  }
}

export const PHP_UNAVAILABLE_MESSAGE =
  "php runtime is not bundled: php-wasm (@php-wasm/web 3.1.71) is licensed GPL-2.0-or-later, " +
  "which cannot ship inside the Apache-2.0 AndroidCode APK without a licence decision; " +
  "run PHP on Tier 2/3 instead.";

function assetUrl(base: string, path: string): string {
  return `${base.replace(/\/+$/u, "")}/${path}`;
}

function formatCell(value: unknown): string {
  if (value === null || value === undefined) return "NULL";
  if (value instanceof Uint8Array) {
    return `\\x${Array.from(value, (b) => b.toString(16).padStart(2, "0")).join("")}`;
  }
  if (value instanceof Date) return value.toISOString();
  if (typeof value === "object") return JSON.stringify(value);
  return String(value);
}

/** psql-like aligned table: header, separator, rows, `(n rows)` footer. */
export function formatTable(columns: readonly string[], rows: readonly (readonly unknown[])[]): string {
  const cells = rows.map((r) => columns.map((_, i) => formatCell(r[i])));
  const widths = columns.map((c, i) => Math.max(c.length, ...cells.map((r) => (r[i] ?? "").length)));
  const line = (vals: readonly string[]) =>
    vals.map((v, i) => v.padEnd(widths[i] ?? 0)).join(" | ").trimEnd();
  const sep = widths.map((w) => "-".repeat(w)).join("-+-");
  const footer = `(${rows.length} ${rows.length === 1 ? "row" : "rows"})`;
  return [line(columns), sep, ...cells.map(line), footer].join("\n") + "\n";
}

function formatPyValue(value: unknown): string | undefined {
  if (value === undefined || value === null) return undefined;
  const text = String(value);
  const proxy = value as { destroy?: () => void };
  if (typeof value === "object" && typeof proxy.destroy === "function") proxy.destroy();
  return text;
}

async function createPythonEngine(opts: EngineOptions): Promise<Engine> {
  const { loadPyodide } = await import("pyodide");
  const py = await loadPyodide(
    opts.assetBaseUrl ? { indexURL: assetUrl(opts.assetBaseUrl, "pyodide/") } : {},
  );
  let io: EngineIO | null = null;
  py.setStdout({ batched: (s: string) => io?.stdout(`${s}\n`) });
  py.setStderr({ batched: (s: string) => io?.stderr(`${s}\n`) });
  return {
    async run(code, current) {
      io = current;
      try {
        return formatPyValue(await py.runPythonAsync(code));
      } finally {
        io = null;
      }
    },
  };
}

async function createSqliteEngine(opts: EngineOptions): Promise<Engine> {
  const { default: initSqlJs } = await import("sql.js");
  const base = opts.assetBaseUrl;
  const SQL = await initSqlJs(
    base ? { locateFile: (file: string) => assetUrl(base, `sql.js/${file}`) } : undefined,
  );
  const db = new SQL.Database();
  return {
    async run(code, io) {
      for (const res of db.exec(code)) io.stdout(formatTable(res.columns, res.values));
      return undefined;
    },
  };
}

async function createPostgresEngine(): Promise<Engine> {
  const { PGlite } = await import("@electric-sql/pglite");
  const pg = await PGlite.create();
  return {
    async run(code, io) {
      for (const res of await pg.exec(code)) {
        if (res.fields.length === 0) continue;
        const cols = res.fields.map((f) => f.name);
        const rows = res.rows.map((row) => cols.map((c) => (row as Record<string, unknown>)[c]));
        io.stdout(formatTable(cols, rows));
      }
      return undefined;
    },
  };
}

export async function createEngine(kind: WasmRuntimeKind, opts: EngineOptions): Promise<Engine> {
  switch (kind) {
    case "python":
      return createPythonEngine(opts);
    case "sqlite":
      return createSqliteEngine(opts);
    case "postgres":
      return createPostgresEngine();
    case "php":
      throw new WasmRuntimeError("RUNTIME_UNAVAILABLE", PHP_UNAVAILABLE_MESSAGE);
  }
}
