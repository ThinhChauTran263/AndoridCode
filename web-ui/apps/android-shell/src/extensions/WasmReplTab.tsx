import { useCallback, useEffect, useRef, useState } from "react";
import { Terminal as XTerm } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import {
  WasmReplSession,
  WasmRuntimeHost,
  type WasmRuntimeKind,
  type WorkerLike,
} from "@androidcode/wasm-runtime";
import WasmWorker from "@androidcode/wasm-runtime/worker?worker";

/** Tier 0B runtimes offered in v1. php-wasm is intentionally absent (decision C8: GPL, out of v1). */
const RUNTIMES: ReadonlyArray<{ id: Exclude<WasmRuntimeKind, "php">; label: string }> = [
  { id: "python", label: "Python (Pyodide)" },
  { id: "sqlite", label: "SQLite (sql.js)" },
  { id: "postgres", label: "PostgreSQL (PGlite)" },
];

interface WasmTestHook {
  screen: () => string;
  input: (text: string) => void;
}

declare global {
  interface Window {
    __acWasm?: WasmTestHook;
  }
}

function screenText(term: XTerm): string {
  const buf = term.buffer.active;
  let out = "";
  for (let i = 0; i < buf.length; i++) {
    const line = buf.getLine(i);
    if (!line) continue;
    out += (i > 0 && !line.isWrapped ? "\n" : "") + line.translateToString(true);
  }
  return out;
}

function assetBaseUrl(): string {
  return new URL("wasm-runtime", document.baseURI).href;
}

/** Terminal REPL for the offline WASM runtimes (Python, SQLite, PostgreSQL). Assets come from the APK, never the network. */
export function WasmReplTab() {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<XTerm | null>(null);
  const hostRef = useRef<WasmRuntimeHost | null>(null);
  const replRef = useRef<WasmReplSession | null>(null);
  const [runtime, setRuntime] = useState<Exclude<WasmRuntimeKind, "php">>("python");

  const startRepl = useCallback((kind: WasmRuntimeKind) => {
    const term = termRef.current;
    const host = hostRef.current;
    if (!term || !host) return;
    host.cancel();
    term.reset();
    const repl = new WasmReplSession({ host, runtime: kind, write: (s) => term.write(s) });
    replRef.current = repl;
    repl.start();
  }, []);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return undefined;
    const term = new XTerm({
      cols: 60,
      rows: 16,
      fontSize: 12,
      convertEol: false,
      cursorBlink: true,
      scrollback: 2000,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(container);
    try {
      fit.fit();
    } catch {
      /* container not measurable yet; the fixed size above stays */
    }
    const host = new WasmRuntimeHost({
      createWorker: () => new WasmWorker() as unknown as WorkerLike,
      assetBaseUrl: assetBaseUrl(),
    });
    termRef.current = term;
    hostRef.current = host;
    const sub = term.onData((d) => {
      void replRef.current?.input(d);
    });
    window.__acWasm = {
      screen: () => screenText(term),
      input: (text) => {
        void replRef.current?.input(text);
      },
    };
    startRepl("python");
    return () => {
      sub.dispose();
      delete window.__acWasm;
      host.dispose();
      term.dispose();
      termRef.current = null;
      hostRef.current = null;
      replRef.current = null;
    };
  }, [startRepl]);

  const select = (id: Exclude<WasmRuntimeKind, "php">) => {
    setRuntime(id);
    startRepl(id);
  };

  return (
    <div data-testid="wasm-repl-tab" className="space-y-2">
      <div className="text-ui-xs text-foreground-subtle">
        Offline Tier 0B runtimes bundled in the app. Timeout 60 s, output 1 MB. Ctrl-C stops a running program.
      </div>
      <div className="flex flex-wrap gap-1.5" role="group" aria-label="WASM runtime">
        {RUNTIMES.map((rt) => (
          <button
            key={rt.id}
            type="button"
            data-testid={`wasm-rt-${rt.id}`}
            aria-pressed={runtime === rt.id}
            onClick={() => select(rt.id)}
            className={`ac-touch-target rounded-md px-2.5 py-1.5 text-ui-sm font-medium ring-1 ring-border ${
              runtime === rt.id ? "bg-card text-foreground" : "text-foreground-subtle hover:bg-surface-hover"
            }`}
          >
            {rt.label}
          </button>
        ))}
      </div>
      <div ref={containerRef} className="overflow-x-auto rounded-md bg-black p-1" />
    </div>
  );
}
