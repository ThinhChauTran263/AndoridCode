/**
 * P3-03: `run_wasm` tool contract, Terminal REPL sessions (real runtimes in worker threads),
 * output-cap unit behaviour and pinned SHA-256 integrity of bundled WASM assets (I-7).
 */

import { readFile } from "node:fs/promises";
import { afterAll, describe, expect, it } from "vitest";
import { WASM_ASSET_MANIFEST, verifySha256 } from "../src/assets.ts";
import { readVerifiedWasmAsset, resolveWasmAssetSource } from "../vite/wasmAssetsPlugin.ts";
import { WasmRuntimeHost } from "../src/host.ts";
import { CappedOutput, clampTimeoutMs, truncationMarker } from "../src/limits.ts";
import { WasmReplSession } from "../src/repl.ts";
import { RUN_WASM_TOOL_NAME, parseRunWasmInput, runWasmTool } from "../src/runWasm.ts";
import { createNodeWorkerFactory } from "./helpers/nodeWorker.ts";

const hosts: WasmRuntimeHost[] = [];
function newHost(): WasmRuntimeHost {
  const host = new WasmRuntimeHost({ createWorker: createNodeWorkerFactory() });
  hosts.push(host);
  return host;
}
afterAll(() => {
  for (const h of hosts) h.dispose();
});

describe("CappedOutput / clampTimeoutMs", () => {
  it("truncates on byte budget without splitting a UTF-8 code point", () => {
    const out = new CappedOutput(5);
    expect(out.write("abc")).toBe(true);
    expect(out.write("éé")).toBe(false);
    expect(out.truncated).toBe(true);
    expect(out.toString()).toBe("abcé" + truncationMarker(5));
    expect(out.write("more")).toBe(false);
  });

  it("never lets a caller exceed the 60 s ceiling", () => {
    expect(clampTimeoutMs(undefined)).toBe(60_000);
    expect(clampTimeoutMs(120_000)).toBe(60_000);
    expect(clampTimeoutMs(0)).toBe(1);
    expect(clampTimeoutMs(2_500.7)).toBe(2_500);
  });
});

describe("run_wasm tool", () => {
  it("validates input", () => {
    expect(RUN_WASM_TOOL_NAME).toBe("run_wasm");
    expect(() => parseRunWasmInput({ runtime: "ruby", code: "1" })).toThrow(/runtime/);
    expect(() => parseRunWasmInput({ runtime: "python" })).toThrow(/code/);
    expect(() => parseRunWasmInput({ runtime: "python", code: "1", timeout_ms: "x" })).toThrow(/timeout_ms/);
    expect(parseRunWasmInput({ runtime: "sqlite", code: "SELECT 1;", timeout_ms: 90_000 })).toEqual({
      runtime: "sqlite",
      code: "SELECT 1;",
      timeout_ms: 60_000,
    });
  });

  it("runs real Python through the tool and returns a structured result", async () => {
    const res = await runWasmTool(newHost(), { runtime: "python", code: "print('hi from pyodide')" });
    expect(res.ok).toBe(true);
    expect(res.runtime).toBe("python");
    expect(res.output).toBe("hi from pyodide\n");
    expect(res.timed_out).toBe(false);
    expect(res.truncated).toBe(false);
    expect(res.duration_ms).toBeGreaterThan(0);
  });

  it("returns ok=false with an error for invalid input instead of throwing", async () => {
    const res = await runWasmTool(newHost(), { runtime: "cobol", code: "x" });
    expect(res.ok).toBe(false);
    expect(res.error_code).toBe("INVALID_INPUT");
  });
});

describe("Terminal REPL", () => {
  it("python> keeps state across lines and echoes values", async () => {
    let screen = "";
    const repl = new WasmReplSession({ host: newHost(), runtime: "python", write: (s) => (screen += s) });
    repl.start();
    expect(screen).toContain("python> ");
    await repl.input("x = 21\r");
    await repl.input("x * 2\r");
    expect(screen).toContain("42\r\n");
    await repl.input("def f(n):\r");
    expect(screen.endsWith("... ")).toBe(true);
    await repl.input("    return n + 1\r");
    await repl.input("\r");
    await repl.input("f(x)\r");
    expect(screen).toContain("22\r\n");
    expect(screen.endsWith("python> ")).toBe(true);
  });

  it("sqlite> buffers until ';' and supports backspace", async () => {
    let screen = "";
    const repl = new WasmReplSession({ host: newHost(), runtime: "sqlite", write: (s) => (screen += s) });
    repl.start();
    await repl.input("SELECT 1 +\r");
    expect(screen.endsWith("...> ")).toBe(true);
    await repl.input(" 3x\x7f AS v;\r");
    expect(screen).toContain("4\r\n(1 row)");
    expect(screen.endsWith("sqlite> ")).toBe(true);
  });

  it("uses psql> for postgres", () => {
    let screen = "";
    new WasmReplSession({ host: newHost(), runtime: "postgres", write: (s) => (screen += s) }).start();
    expect(screen.endsWith("psql> ")).toBe(true);
  });
});

describe("bundled asset integrity (I-1 local assets, I-7 SHA-256 pin)", () => {
  it("pins every shipped asset to the installed package bytes", async () => {
    expect(WASM_ASSET_MANIFEST.length).toBeGreaterThanOrEqual(5);
    for (const asset of WASM_ASSET_MANIFEST) {
      const bytes = new Uint8Array(await readFile(resolveWasmAssetSource(asset)));
      await expect(verifySha256(bytes, asset.sha256)).resolves.toBe(true);
      expect(bytes.byteLength).toBe(asset.size);
      await expect(readVerifiedWasmAsset(asset)).resolves.toHaveLength(asset.size);
    }
  });

  it("rejects tampered bytes", async () => {
    const first = WASM_ASSET_MANIFEST[0];
    if (!first) throw new Error("empty manifest");
    const bytes = new Uint8Array(await readFile(resolveWasmAssetSource(first)));
    bytes[0] = (bytes[0] ?? 0) ^ 0xff;
    await expect(verifySha256(bytes, first.sha256)).resolves.toBe(false);
  });
});
