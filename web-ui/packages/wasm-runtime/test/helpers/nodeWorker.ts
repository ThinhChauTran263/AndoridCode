/**
 * Adapts a real `node:worker_threads` Worker to the `WorkerLike` surface so integration tests
 * exercise the same host/worker code paths as the browser, with real Pyodide/PGlite/sql.js.
 * Node >= 23.6 strips TypeScript types natively, so the fixture worker runs as `.ts`.
 */

import { Worker } from "node:worker_threads";
import type { HostToWorkerMsg, WorkerFactory, WorkerLike, WorkerToHostMsg } from "../../src/protocol.ts";

const FIXTURE = new URL("../fixtures/node-runtime-worker.ts", import.meta.url);

export interface NodeWorkerStats {
  spawned: number;
  terminated: number;
}

export function createNodeWorkerFactory(stats?: NodeWorkerStats): WorkerFactory {
  return () => {
    const worker = new Worker(FIXTURE);
    if (stats) stats.spawned += 1;
    const adapter: WorkerLike = {
      onmessage: null,
      onerror: null,
      postMessage(message: HostToWorkerMsg) {
        worker.postMessage(message);
      },
      terminate() {
        if (stats) stats.terminated += 1;
        return worker.terminate();
      },
    };
    worker.on("message", (data: WorkerToHostMsg) => adapter.onmessage?.({ data }));
    worker.on("error", (err: Error) => adapter.onerror?.(err));
    return adapter;
  };
}
