/**
 * `run_wasm` Agent tool (Design Doc §1.9): runs a snippet on a Tier 0B runtime inside the Web
 * Worker host, bounded by the 60 s timeout ceiling and the 1 MB output cap. Never throws; invalid
 * input and runtime failures come back as `ok: false` with an `error_code`.
 */

import type { WasmRuntimeHost } from "./host.ts";
import { WASM_DEFAULT_TIMEOUT_MS, clampTimeoutMs } from "./limits.ts";
import { WASM_RUNTIME_KINDS, type WasmRuntimeKind, isWasmRuntimeKind } from "./protocol.ts";

export const RUN_WASM_TOOL_NAME = "run_wasm";
export const RUN_WASM_MAX_CODE_BYTES = 256 * 1024;

export const RUN_WASM_DESCRIPTION =
  "Run a Python (Pyodide), Postgres (PGlite) or SQLite (sql.js) snippet in an offline Tier 0B " +
  "WASM Web Worker. State persists per runtime until timeout/cancel. Timeout <= 60000 ms, output <= 1 MB.";

export const RUN_WASM_INPUT_SCHEMA = {
  type: "object",
  properties: {
    runtime: { type: "string", enum: [...WASM_RUNTIME_KINDS] },
    code: { type: "string", description: "Source code / SQL to execute" },
    timeout_ms: { type: "integer", minimum: 1, maximum: WASM_DEFAULT_TIMEOUT_MS },
  },
  required: ["runtime", "code"],
} as const;

export interface RunWasmInput {
  readonly runtime: WasmRuntimeKind;
  readonly code: string;
  readonly timeout_ms?: number;
}

export interface RunWasmToolOutput {
  readonly ok: boolean;
  readonly runtime: string;
  readonly output: string;
  readonly value?: string;
  readonly error?: string;
  readonly error_code?: string;
  readonly timed_out: boolean;
  readonly truncated: boolean;
  readonly duration_ms: number;
}

export class RunWasmInputError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "RunWasmInputError";
  }
}

export function parseRunWasmInput(raw: unknown): RunWasmInput {
  if (typeof raw !== "object" || raw === null) throw new RunWasmInputError("input must be an object");
  const rec = raw as Record<string, unknown>;
  if (!isWasmRuntimeKind(rec.runtime)) {
    throw new RunWasmInputError(`runtime must be one of ${WASM_RUNTIME_KINDS.join(", ")}`);
  }
  if (typeof rec.code !== "string") throw new RunWasmInputError("code must be a string");
  if (new TextEncoder().encode(rec.code).byteLength > RUN_WASM_MAX_CODE_BYTES) {
    throw new RunWasmInputError(`code exceeds ${RUN_WASM_MAX_CODE_BYTES} bytes`);
  }
  if (rec.timeout_ms !== undefined && (typeof rec.timeout_ms !== "number" || !Number.isFinite(rec.timeout_ms))) {
    throw new RunWasmInputError("timeout_ms must be a finite number");
  }
  return {
    runtime: rec.runtime,
    code: rec.code,
    ...(typeof rec.timeout_ms === "number" ? { timeout_ms: clampTimeoutMs(rec.timeout_ms) } : {}),
  };
}

export async function runWasmTool(host: WasmRuntimeHost, raw: unknown): Promise<RunWasmToolOutput> {
  let input: RunWasmInput;
  try {
    input = parseRunWasmInput(raw);
  } catch (err) {
    const runtime = (raw as { runtime?: unknown } | null)?.runtime;
    return {
      ok: false,
      runtime: typeof runtime === "string" ? runtime : "",
      output: "",
      error: err instanceof Error ? err.message : String(err),
      error_code: "INVALID_INPUT",
      timed_out: false,
      truncated: false,
      duration_ms: 0,
    };
  }
  const res = await host.run(
    input.runtime,
    input.code,
    input.timeout_ms !== undefined ? { timeoutMs: input.timeout_ms } : {},
  );
  return {
    ok: res.ok,
    runtime: res.runtime,
    output: res.output,
    ...(res.value !== undefined ? { value: res.value } : {}),
    ...(res.error !== undefined ? { error: res.error } : {}),
    ...(res.errorCode !== undefined ? { error_code: res.errorCode } : {}),
    timed_out: res.timedOut,
    truncated: res.truncated,
    duration_ms: res.durationMs,
  };
}
