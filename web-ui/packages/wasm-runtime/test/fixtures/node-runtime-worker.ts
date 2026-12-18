/** `node:worker_threads` entry hosting the real worker core (same code as `runtime.worker.ts`). */

import { parentPort } from "node:worker_threads";
import type { HostToWorkerMsg } from "../../src/protocol.ts";
import { createWorkerCore } from "../../src/worker/core.ts";

const port = parentPort;
if (!port) throw new Error("node-runtime-worker must run inside worker_threads");

const handle = createWorkerCore((msg) => port.postMessage(msg));
port.on("message", (msg: HostToWorkerMsg) => {
  void handle(msg);
});
