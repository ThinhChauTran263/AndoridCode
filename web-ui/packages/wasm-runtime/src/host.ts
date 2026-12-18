/**
 * `WasmRuntimeHost` (Design Doc §1.9): owns one Web Worker, serialises runs, enforces the
 * wall-clock timeout with `worker.terminate()` and the output cap (`CappedOutput`). A killed
 * worker is replaced lazily on the next run (runtime state is lost, like a restarted REPL).
 */

import { CappedOutput, WASM_DEFAULT_TIMEOUT_MS, WASM_MAX_OUTPUT_BYTES, clampTimeoutMs } from "./limits.ts";
import type { WasmRuntimeKind, WorkerFactory, WorkerLike, WorkerToHostMsg } from "./protocol.ts";

export interface WasmRunResult {
  readonly runtime: WasmRuntimeKind;
  readonly ok: boolean;
  /** Interleaved stdout/stderr, capped at `maxOutputBytes` (+ truncation marker). */
  readonly output: string;
  readonly value?: string;
  readonly error?: string;
  readonly errorCode?: string;
  readonly timedOut: boolean;
  readonly truncated: boolean;
  readonly durationMs: number;
}

export interface WasmRuntimeHostOptions {
  readonly createWorker: WorkerFactory;
  /** Ceiling for every run; defaults to 60 s. Per-run `timeoutMs` may only shorten it. */
  readonly timeoutMs?: number;
  readonly maxOutputBytes?: number;
  readonly assetBaseUrl?: string;
}

export interface WasmRunOptions {
  readonly timeoutMs?: number;
}

type Outcome = Pick<WasmRunResult, "ok" | "value" | "error" | "errorCode"> & {
  readonly timedOut?: boolean;
};

export class WasmRuntimeHost {
  readonly timeoutMs: number;
  readonly maxOutputBytes: number;
  private readonly createWorker: WorkerFactory;
  private readonly assetBaseUrl: string | undefined;
  private worker: WorkerLike | null = null;
  private queue: Promise<unknown> = Promise.resolve();
  private seq = 0;
  private abortCurrent: ((outcome: Outcome) => void) | null = null;

  constructor(options: WasmRuntimeHostOptions) {
    this.createWorker = options.createWorker;
    this.timeoutMs = clampTimeoutMs(options.timeoutMs);
    this.maxOutputBytes = options.maxOutputBytes ?? WASM_MAX_OUTPUT_BYTES;
    this.assetBaseUrl = options.assetBaseUrl;
  }

  run(runtime: WasmRuntimeKind, code: string, options: WasmRunOptions = {}): Promise<WasmRunResult> {
    const timeout = clampTimeoutMs(options.timeoutMs, this.timeoutMs);
    const next = this.queue.then(() => this.execute(runtime, code, timeout));
    this.queue = next.catch(() => undefined);
    return next;
  }

  /** Kills the worker, failing the in-flight run with `CANCELLED` (Ctrl-C in the REPL). */
  cancel(): void {
    this.abortCurrent?.({ ok: false, error: "run cancelled; worker terminated", errorCode: "CANCELLED" });
  }

  dispose(): void {
    this.cancel();
    this.kill();
  }

  private kill(): void {
    const w = this.worker;
    this.worker = null;
    if (w) {
      w.onmessage = null;
      w.onerror = null;
      void w.terminate();
    }
  }

  private execute(runtime: WasmRuntimeKind, code: string, timeout: number): Promise<WasmRunResult> {
    return new Promise<WasmRunResult>((resolve) => {
      const worker = this.worker ?? (this.worker = this.createWorker());
      const id = `run-${++this.seq}`;
      const started = Date.now();
      const out = new CappedOutput(this.maxOutputBytes);
      let settled = false;

      const finish = (o: Outcome, killWorker: boolean): void => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        this.abortCurrent = null;
        if (killWorker) this.kill();
        resolve({
          runtime,
          ok: o.ok,
          output: out.toString(),
          ...(o.value !== undefined ? { value: o.value } : {}),
          ...(o.error !== undefined ? { error: o.error } : {}),
          ...(o.errorCode !== undefined ? { errorCode: o.errorCode } : {}),
          timedOut: o.timedOut ?? false,
          truncated: out.truncated,
          durationMs: Math.max(1, Date.now() - started),
        });
      };

      const timer = setTimeout(() => {
        finish(
          { ok: false, timedOut: true, error: `timed out after ${timeout} ms; worker terminated`, errorCode: "TIMEOUT" },
          true,
        );
      }, timeout);
      this.abortCurrent = (o) => finish(o, true);

      worker.onmessage = (ev: { readonly data: WorkerToHostMsg }) => {
        const msg = ev.data;
        if (msg.id !== id) return;
        if (msg.type === "output") {
          if (!out.write(msg.text)) {
            finish(
              {
                ok: false,
                error: `output exceeded ${this.maxOutputBytes} bytes; worker terminated`,
                errorCode: "OUTPUT_LIMIT",
              },
              true,
            );
          }
          return;
        }
        finish(
          {
            ok: msg.ok,
            ...(msg.value !== undefined ? { value: msg.value } : {}),
            ...(msg.error !== undefined ? { error: msg.error } : {}),
            ...(msg.code !== undefined ? { errorCode: msg.code } : {}),
          },
          false,
        );
      };
      worker.onerror = (ev: unknown) => {
        const error = ev instanceof Error ? ev.message : String((ev as { message?: unknown })?.message ?? ev);
        finish({ ok: false, error: `worker crashed: ${error}`, errorCode: "WORKER_CRASH" }, true);
      };
      worker.postMessage({
        type: "run",
        id,
        runtime,
        code,
        ...(this.assetBaseUrl ? { assetBaseUrl: this.assetBaseUrl } : {}),
      });
    });
  }
}

export { WASM_DEFAULT_TIMEOUT_MS };
