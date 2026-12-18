/**
 * Terminal REPL for Tier 0B runtimes (`python>`, `psql>`, `sqlite>`). Consumes raw xterm input
 * (`onData` chunks: CR, DEL/BS, Ctrl-C, printable text) and writes CRLF-terminated output.
 * Multi-line input: Python blocks end with a blank line; SQL statements end with `;`.
 */

import type { WasmRunResult, WasmRuntimeHost } from "./host.ts";
import type { WasmRuntimeKind } from "./protocol.ts";

export const REPL_PROMPTS: Readonly<Record<WasmRuntimeKind, string>> = {
  python: "python> ",
  postgres: "psql> ",
  sqlite: "sqlite> ",
  php: "php> ",
};

const CONTINUATION: Readonly<Record<WasmRuntimeKind, string>> = {
  python: "... ",
  postgres: "...> ",
  sqlite: "...> ",
  php: "... ",
};

// eslint-style note: matches CSI / SS3 escape sequences (arrows, function keys) we do not edit with.
const ESCAPE_SEQ = /\u001b(?:\[[0-9;?]*[ -/]*[@-~]|O.)/gu;

export interface WasmReplOptions {
  readonly host: WasmRuntimeHost;
  readonly runtime: WasmRuntimeKind;
  readonly write: (text: string) => void;
}

export class WasmReplSession {
  private readonly host: WasmRuntimeHost;
  private readonly runtime: WasmRuntimeKind;
  private readonly write: (text: string) => void;
  private line = "";
  private pending: string[] = [];
  private busy = false;

  constructor(options: WasmReplOptions) {
    this.host = options.host;
    this.runtime = options.runtime;
    this.write = options.write;
  }

  get prompt(): string {
    return this.pending.length > 0 ? CONTINUATION[this.runtime] : REPL_PROMPTS[this.runtime];
  }

  start(): void {
    const secs = Math.round(this.host.timeoutMs / 1000);
    this.write(
      `AndroidCode ${this.runtime} REPL (Tier 0B WASM, offline; timeout ${secs}s, output <= 1 MB)\r\n` +
        REPL_PROMPTS[this.runtime],
    );
  }

  async input(data: string): Promise<void> {
    if (this.busy) {
      if (data.includes("\u0003")) this.host.cancel();
      return;
    }
    for (const ch of data.replace(ESCAPE_SEQ, "")) {
      if (ch === "\r" || ch === "\n") {
        this.write("\r\n");
        await this.submit();
      } else if (ch === "\u007f" || ch === "\b") {
        if (this.line.length > 0) {
          this.line = Array.from(this.line).slice(0, -1).join("");
          this.write("\b \b");
        }
      } else if (ch === "\u0003") {
        this.line = "";
        this.pending = [];
        this.write(`^C\r\n${this.prompt}`);
      } else if (ch >= " " || ch === "\t") {
        this.line += ch;
        this.write(ch);
      }
    }
  }

  private isComplete(line: string): boolean {
    if (this.runtime === "python") {
      if (this.pending.length > 0) return line.trim() === "";
      const t = line.trimEnd();
      return !(t.endsWith(":") || t.endsWith("\\"));
    }
    if (this.runtime === "php") return true;
    if (this.pending.length === 0 && line.trim() === "") return true;
    return [...this.pending, line].join("\n").trimEnd().endsWith(";");
  }

  private async submit(): Promise<void> {
    const line = this.line;
    this.line = "";
    if (!this.isComplete(line)) {
      this.pending.push(line);
      this.write(this.prompt);
      return;
    }
    const code = [...this.pending, line].join("\n");
    this.pending = [];
    if (code.trim() !== "") {
      this.busy = true;
      try {
        this.render(await this.host.run(this.runtime, code));
      } finally {
        this.busy = false;
      }
    }
    this.write(this.prompt);
  }

  private render(res: WasmRunResult): void {
    const crlf = (s: string) => s.replace(/\r?\n/gu, "\r\n");
    if (res.output) this.write(crlf(res.output.endsWith("\n") ? res.output : `${res.output}\n`));
    if (res.value !== undefined) this.write(`${crlf(res.value)}\r\n`);
    if (!res.ok && res.error) this.write(`${crlf(res.error.trimEnd())}\r\n`);
    if (res.timedOut || res.errorCode === "CANCELLED" || res.errorCode === "OUTPUT_LIMIT") {
      this.write("[runtime restarted: previous session state was discarded]\r\n");
    }
  }
}
