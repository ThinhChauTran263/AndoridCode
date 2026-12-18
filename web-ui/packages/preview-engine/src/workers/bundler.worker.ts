/**
 * Dedicated Web Worker hosting `esbuild-wasm` so user SPA bundling never blocks the main UI thread
 * (Design Doc §1.2, §1.3, §1.4 — P1-08).
 */

import { EsbuildWasmTransformer, type TransformResult } from "../transformer.js";
import { VirtualFS } from "../vfs.js";

export interface BundlerWorkerInitMsg {
  readonly type: "init";
  readonly id: string;
  readonly wasmURL: string;
}

export interface BundlerWorkerBuildMsg {
  readonly type: "build";
  readonly id: string;
  readonly entryPath: string;
  readonly files: Array<readonly [string, Uint8Array]>;
  readonly env?: Record<string, string>;
  readonly jsxImportSource?: string;
}

export interface BundlerWorkerDisposeMsg {
  readonly type: "dispose";
  readonly id: string;
}

export type BundlerWorkerRequest =
  | BundlerWorkerInitMsg
  | BundlerWorkerBuildMsg
  | BundlerWorkerDisposeMsg;

export interface BundlerWorkerResponse {
  readonly id: string;
  readonly ok: boolean;
  readonly result?: Omit<TransformResult, "cssFiles" | "assets"> & {
    readonly cssFiles: Array<[string, string]>;
    readonly assets: Array<[string, { hash: string; contentType: string; bytes: Uint8Array; sourcePath: string }]>;
  };
  readonly error?: string;
}

const transformer = new EsbuildWasmTransformer();

export async function handleBundlerWorkerMessage(
  msg: BundlerWorkerRequest,
): Promise<BundlerWorkerResponse> {
  try {
    if (msg.type === "init") {
      await transformer.init({ wasmURL: msg.wasmURL });
      return { id: msg.id, ok: true };
    }
    if (msg.type === "dispose") {
      await transformer.dispose();
      return { id: msg.id, ok: true };
    }
    const vfs = new VirtualFS(msg.files);
    const res = await transformer.bundle({
      entryPath: msg.entryPath,
      vfs,
      ...(msg.env ? { env: msg.env } : {}),
      ...(msg.jsxImportSource ? { jsxImportSource: msg.jsxImportSource } : {}),
    });
    return {
      id: msg.id,
      ok: true,
      result: {
        ...res,
        cssFiles: Array.from(res.cssFiles.entries()),
        assets: Array.from(res.assets.entries()),
      },
    };
  } catch (err) {
    return {
      id: msg.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    };
  }
}

if (typeof self !== "undefined" && typeof (self as unknown as Worker).postMessage === "function") {
  const workerSelf = self as unknown as DedicatedWorkerGlobalScope;
  workerSelf.onmessage = (ev: MessageEvent<BundlerWorkerRequest>) => {
    void handleBundlerWorkerMessage(ev.data).then((resp) => {
      workerSelf.postMessage(resp);
    });
  };
}
