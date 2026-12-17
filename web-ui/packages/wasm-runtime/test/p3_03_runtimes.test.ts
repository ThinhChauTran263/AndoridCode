/**
 * P3-03 integration: real Pyodide / sql.js / PGlite inside real worker threads (no mocks),
 * timeout cut via terminate(), and the 1 MB output cap with a truncation marker.
 */

import { afterAll, describe, expect, it } from "vitest";
import { WasmRuntimeHost } from "../src/host.ts";
import { WASM_DEFAULT_TIMEOUT_MS, WASM_MAX_OUTPUT_BYTES, truncationMarker } from "../src/limits.ts";
import { createNodeWorkerFactory, type NodeWorkerStats } from "./helpers/nodeWorker.ts";

const hosts: WasmRuntimeHost[] = [];
function newHost(stats?: NodeWorkerStats): WasmRuntimeHost {
  const host = new WasmRuntimeHost({ createWorker: createNodeWorkerFactory(stats) });
  hosts.push(host);
  return host;
}

afterAll(() => {
  for (const h of hosts) h.dispose();
});

describe("P3-03 defaults", () => {
  it("keeps the Design Doc §1.9 defaults: 60 s timeout, 1 MB output", () => {
    expect(WASM_DEFAULT_TIMEOUT_MS).toBe(60_000);
    expect(WASM_MAX_OUTPUT_BYTES).toBe(1_048_576);
    const host = newHost();
    expect(host.timeoutMs).toBe(60_000);
    expect(host.maxOutputBytes).toBe(1_048_576);
  });
});

describe("P3-03 Python (Pyodide)", () => {
  it("runs a small script and returns stdout + last-expression value", async () => {
    const host = newHost();
    const res = await host.run("python", "import sqlite3\nprint(sum(range(10)))\n6 * 7");
    expect(res.error).toBeUndefined();
    expect(res.ok).toBe(true);
    expect(res.output).toBe("45\n");
    expect(res.value).toBe("42");
    expect(res.timedOut).toBe(false);
    expect(res.truncated).toBe(false);
  });

  it("reports Python exceptions as ok=false with the traceback", async () => {
    const host = newHost();
    const res = await host.run("python", "raise ValueError('boom')");
    expect(res.ok).toBe(false);
    expect(res.error).toContain("ValueError: boom");
  });

  it("terminates a hung worker after the (shortened) timeout and recovers", async () => {
    const stats: NodeWorkerStats = { spawned: 0, terminated: 0 };
    const host = newHost(stats);
    const warm = await host.run("python", "1 + 1");
    expect(warm.value).toBe("2");

    const started = Date.now();
    const hung = await host.run("python", "while True:\n    pass", { timeoutMs: 1_500 });
    const elapsed = Date.now() - started;
    expect(hung.ok).toBe(false);
    expect(hung.timedOut).toBe(true);
    expect(hung.errorCode).toBe("TIMEOUT");
    expect(elapsed).toBeGreaterThanOrEqual(1_400);
    expect(elapsed).toBeLessThan(10_000);
    expect(stats.terminated).toBe(1);

    const after = await host.run("python", "print('alive')");
    expect(after.ok).toBe(true);
    expect(after.output).toBe("alive\n");
    expect(stats.spawned).toBe(2);
  });

  it("caps output at 1 MB and marks the truncation", async () => {
    const host = newHost();
    const res = await host.run("python", "for _ in range(3):\n    print('x' * (1024 * 1024))");
    expect(res.truncated).toBe(true);
    expect(res.errorCode).toBe("OUTPUT_LIMIT");
    const marker = truncationMarker(WASM_MAX_OUTPUT_BYTES);
    expect(res.output.endsWith(marker)).toBe(true);
    const body = res.output.slice(0, -marker.length);
    expect(Buffer.byteLength(body, "utf8")).toBe(WASM_MAX_OUTPUT_BYTES);
  });
});

describe("P3-03 SQLite (sql.js)", () => {
  it("executes DDL/DML and prints the SELECT result", async () => {
    const host = newHost();
    const res = await host.run(
      "sqlite",
      "CREATE TABLE t(id INTEGER, name TEXT); INSERT INTO t VALUES (1,'a'),(2,'b'),(3,'c'); SELECT count(*) AS n, max(name) AS last FROM t;",
    );
    expect(res.error).toBeUndefined();
    expect(res.ok).toBe(true);
    expect(res.output).toBe("n | last\n--+-----\n3 | c\n(1 row)\n");
  });

  it("keeps database state across runs on the same host", async () => {
    const host = newHost();
    await host.run("sqlite", "CREATE TABLE k(v INTEGER); INSERT INTO k VALUES (5);");
    const res = await host.run("sqlite", "SELECT v * 2 AS d FROM k;");
    expect(res.output).toBe("d\n--\n10\n(1 row)\n");
  });

  it("reports SQL errors", async () => {
    const res = await newHost().run("sqlite", "SELEC 1;");
    expect(res.ok).toBe(false);
    expect(res.error).toMatch(/syntax error/i);
  });
});

describe("P3-03 Postgres (PGlite)", () => {
  it("runs a query against in-memory Postgres", async () => {
    const host = newHost();
    const res = await host.run(
      "postgres",
      "CREATE TABLE p(x int); INSERT INTO p VALUES (20),(22); SELECT sum(x)::int AS total FROM p;",
    );
    expect(res.error).toBeUndefined();
    expect(res.ok).toBe(true);
    expect(res.output).toContain("total");
    expect(res.output).toContain("42");
    expect(res.output).toContain("(1 row)");
  });
});

describe("P3-03 PHP (php-wasm licence gate)", () => {
  it("rejects php with an explicit RUNTIME_UNAVAILABLE error instead of faking output", async () => {
    const res = await newHost().run("php", "<?php echo 1;");
    expect(res.ok).toBe(false);
    expect(res.errorCode).toBe("RUNTIME_UNAVAILABLE");
    expect(res.error).toContain("GPL-2.0-or-later");
  });
});
