/**
 * Pinned manifest of Tier 0B runtime assets shipped inside the APK (`assets/ui/wasm-runtime/`).
 * Nothing is downloaded at runtime (I-1); every file is pinned to SHA-256 and verified before it
 * is emitted into the build (I-7). Bumping a package version requires re-pinning these hashes.
 */

export const WASM_ASSETS_OUTPUT_DIR = "wasm-runtime";

export interface WasmAssetEntry {
  /** npm package that owns the file. */
  readonly pkg: "pyodide" | "sql.js" | "@electric-sql/pglite";
  /** Path inside the package directory. */
  readonly path: string;
  /** Output path relative to `WASM_ASSETS_OUTPUT_DIR`. */
  readonly out: string;
  readonly sha256: string;
  readonly size: number;
  readonly contentType: string;
}

export const WASM_ASSET_MANIFEST: readonly WasmAssetEntry[] = [
  { pkg: "pyodide", path: "pyodide.asm.wasm", out: "pyodide/pyodide.asm.wasm", sha256: "e14d49ceca9b4a0e274ea918f3a898de2d3880b6e5573a6cfe1a2267ecc70329", size: 9597892, contentType: "application/wasm" },
  { pkg: "pyodide", path: "pyodide.asm.mjs", out: "pyodide/pyodide.asm.mjs", sha256: "22514b8be6980e28a02c8b1d6387ce8dfe666fc4edf8d547cff5dce29ff4d972", size: 1250259, contentType: "text/javascript" },
  { pkg: "pyodide", path: "python_stdlib.zip", out: "pyodide/python_stdlib.zip", sha256: "2bd3394a145bfbbe5bbc9d9d6ab9136abbb986c6fef6c142b3a2962227aa5c28", size: 2545550, contentType: "application/zip" },
  { pkg: "pyodide", path: "pyodide-lock.json", out: "pyodide/pyodide-lock.json", sha256: "5dc2fc119108bc148c7457dc86e7675b5c87e1cafd420b9c34c1eaef7b36c010", size: 119077, contentType: "application/json" },
  { pkg: "sql.js", path: "dist/sql-wasm-browser.wasm", out: "sql.js/sql-wasm-browser.wasm", sha256: "6918fd54c1192011b85af0365a819411285bb5579b9ae6a7308778a1750a2765", size: 688280, contentType: "application/wasm" },
  { pkg: "@electric-sql/pglite", path: "dist/pglite.wasm", out: "pglite/pglite.wasm", sha256: "7bff1593788f8125cd9d1aeaef1ec7fd6f078f1f3949966d13023b900f7663e0", size: 9465583, contentType: "application/wasm" },
  { pkg: "@electric-sql/pglite", path: "dist/pglite.data", out: "pglite/pglite.data", sha256: "5585c97caed99887444d9910803384acc6a9a966d49302b61a56e6e7ed0c13bd", size: 6298042, contentType: "application/octet-stream" },
  { pkg: "@electric-sql/pglite", path: "dist/initdb.wasm", out: "pglite/initdb.wasm", sha256: "c2c2d7405169331202a2cdeb8cf7a5fe617c5f5b012e1f35186ae0d08b026584", size: 299102, contentType: "application/wasm" },
];

export async function sha256Hex(bytes: Uint8Array): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", bytes as Uint8Array<ArrayBuffer>);
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

export async function verifySha256(bytes: Uint8Array, expectedHex: string): Promise<boolean> {
  return (await sha256Hex(bytes)) === expectedHex.toLowerCase();
}

/** Fetches a bundled asset and refuses to hand it out unless its SHA-256 matches the pin. */
export async function fetchVerifiedAsset(baseUrl: string, entry: WasmAssetEntry): Promise<Uint8Array> {
  const res = await fetch(`${baseUrl.replace(/\/+$/u, "")}/${entry.out}`);
  if (!res.ok) throw new Error(`asset ${entry.out}: HTTP ${res.status}`);
  const bytes = new Uint8Array(await res.arrayBuffer());
  if (!(await verifySha256(bytes, entry.sha256))) {
    throw new Error(`asset ${entry.out}: SHA-256 mismatch, refusing to use it`);
  }
  return bytes;
}
