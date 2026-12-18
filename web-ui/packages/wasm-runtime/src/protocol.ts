/**
 * Host <-> Web Worker message protocol for Tier 0B WASM runtimes (Design Doc §1.9).
 * Each runtime (Pyodide, PGlite, sql.js, php-wasm) runs inside a dedicated worker so a hung
 * script can be killed with `worker.terminate()` without freezing the UI thread.
 */

export const WASM_RUNTIME_KINDS = ["python", "postgres", "sqlite", "php"] as const;
export type WasmRuntimeKind = (typeof WASM_RUNTIME_KINDS)[number];

export function isWasmRuntimeKind(value: unknown): value is WasmRuntimeKind {
  return typeof value === "string" && (WASM_RUNTIME_KINDS as readonly string[]).includes(value);
}

export interface WorkerRunMsg {
  readonly type: "run";
  readonly id: string;
  readonly runtime: WasmRuntimeKind;
  readonly code: string;
  /** Base URL of locally bundled runtime assets (APK `assets/ui/wasm-runtime`). Omit under Node. */
  readonly assetBaseUrl?: string;
}

export type HostToWorkerMsg = WorkerRunMsg;

export interface WorkerOutputMsg {
  readonly type: "output";
  readonly id: string;
  readonly stream: "stdout" | "stderr";
  readonly text: string;
}

export interface WorkerDoneMsg {
  readonly type: "done";
  readonly id: string;
  readonly ok: boolean;
  /** Printable value of the last expression (Python REPL), if any. */
  readonly value?: string;
  readonly error?: string;
  readonly code?: string;
}

export type WorkerToHostMsg = WorkerOutputMsg | WorkerDoneMsg;

/** Minimal surface shared by DOM `Worker` and test adapters over `node:worker_threads`. */
export interface WorkerLike {
  postMessage(message: HostToWorkerMsg): void;
  terminate(): unknown;
  onmessage: ((ev: { readonly data: WorkerToHostMsg }) => void) | null;
  onerror: ((ev: unknown) => void) | null;
}

export type WorkerFactory = () => WorkerLike;
