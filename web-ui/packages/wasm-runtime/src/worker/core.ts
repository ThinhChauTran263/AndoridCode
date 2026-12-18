/**
 * Environment-agnostic worker core: shared by the browser `runtime.worker.ts` entry and the
 * Node `worker_threads` test fixture. Engines are cached per worker so state persists.
 */

import { createEngine, type Engine, type EngineOptions, WasmRuntimeError } from "../engines.ts";
import type { HostToWorkerMsg, WasmRuntimeKind, WorkerToHostMsg } from "../protocol.ts";
import { isWasmRuntimeKind } from "../protocol.ts";

export type EngineFactory = (kind: WasmRuntimeKind, opts: EngineOptions) => Promise<Engine>;

export function createWorkerCore(
  post: (msg: WorkerToHostMsg) => void,
  factory: EngineFactory = createEngine,
): (msg: HostToWorkerMsg) => Promise<void> {
  const engines = new Map<WasmRuntimeKind, Promise<Engine>>();
  let chain: Promise<void> = Promise.resolve();

  const getEngine = (kind: WasmRuntimeKind, opts: EngineOptions): Promise<Engine> => {
    let engine = engines.get(kind);
    if (!engine) {
      engine = factory(kind, opts);
      engines.set(kind, engine);
      engine.catch(() => engines.delete(kind));
    }
    return engine;
  };

  const execute = async (msg: HostToWorkerMsg): Promise<void> => {
    const { id } = msg;
    try {
      if (msg.type !== "run" || !isWasmRuntimeKind(msg.runtime)) {
        throw new WasmRuntimeError("INVALID_INPUT", `unsupported worker message`);
      }
      const engine = await getEngine(
        msg.runtime,
        msg.assetBaseUrl ? { assetBaseUrl: msg.assetBaseUrl } : {},
      );
      const value = await engine.run(msg.code, {
        stdout: (text) => post({ type: "output", id, stream: "stdout", text }),
        stderr: (text) => post({ type: "output", id, stream: "stderr", text }),
      });
      post({ type: "done", id, ok: true, ...(value !== undefined ? { value } : {}) });
    } catch (err) {
      const error = err instanceof Error ? err.message : String(err);
      const code = err instanceof WasmRuntimeError ? err.code : "RUNTIME_ERROR";
      post({ type: "done", id, ok: false, error, code });
    }
  };

  return (msg) => {
    chain = chain.then(() => execute(msg));
    return chain;
  };
}
