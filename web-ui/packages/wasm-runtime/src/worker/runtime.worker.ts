/**
 * Browser / Android WebView Web Worker entry for Tier 0B runtimes (Design Doc §1.9).
 * Spawn with `new Worker(new URL("./runtime.worker.ts", import.meta.url), { type: "module" })`.
 */

import type { HostToWorkerMsg } from "../protocol.ts";
import { createWorkerCore } from "./core.ts";

if (typeof self !== "undefined" && typeof (self as unknown as Worker).postMessage === "function") {
  const scope = self as unknown as DedicatedWorkerGlobalScope;
  const handle = createWorkerCore((msg) => scope.postMessage(msg));
  scope.onmessage = (ev: MessageEvent<HostToWorkerMsg>) => {
    void handle(ev.data);
  };
}
