/**
 * Tier 0B execution limits (Design Doc §1.9): default 60 s wall-clock timeout enforced by
 * `worker.terminate()`, and a 1 MB cap on captured output with an explicit truncation marker.
 */

export const WASM_DEFAULT_TIMEOUT_MS = 60_000;
export const WASM_MAX_OUTPUT_BYTES = 1024 * 1024;

export function truncationMarker(maxBytes: number): string {
  return `\n[androidcode: output truncated, exceeded ${maxBytes} bytes]\n`;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: false });

/**
 * Accumulates UTF-8 output up to `maxBytes`. Once the cap is hit, further writes are dropped
 * and `toString()` appends a truncation marker so callers (Agent / Terminal) can tell.
 */
export class CappedOutput {
  private readonly chunks: string[] = [];
  private used = 0;
  private overflow = false;

  readonly maxBytes: number;

  constructor(maxBytes: number = WASM_MAX_OUTPUT_BYTES) {
    if (!Number.isInteger(maxBytes) || maxBytes <= 0) {
      throw new RangeError(`maxBytes must be a positive integer, got ${maxBytes}`);
    }
    this.maxBytes = maxBytes;
  }

  get truncated(): boolean {
    return this.overflow;
  }

  get byteLength(): number {
    return this.used;
  }

  /** Returns `false` once the cap has been exceeded (caller may stop the producer). */
  write(text: string): boolean {
    if (this.overflow) return false;
    const bytes = encoder.encode(text);
    const room = this.maxBytes - this.used;
    if (bytes.byteLength <= room) {
      this.chunks.push(text);
      this.used += bytes.byteLength;
      return true;
    }
    if (room > 0) {
      // Drop a possibly split trailing code point instead of emitting U+FFFD garbage.
      const head = decoder.decode(bytes.subarray(0, room)).replace(/�$/u, "");
      this.chunks.push(head);
      this.used += encoder.encode(head).byteLength;
    }
    this.overflow = true;
    return false;
  }

  toString(): string {
    const body = this.chunks.join("");
    return this.overflow ? body + truncationMarker(this.maxBytes) : body;
  }
}

/** Clamp a caller-supplied timeout into `[1, WASM_DEFAULT_TIMEOUT_MS]`. */
export function clampTimeoutMs(requested: number | undefined, ceiling = WASM_DEFAULT_TIMEOUT_MS): number {
  if (requested === undefined || !Number.isFinite(requested)) return ceiling;
  return Math.min(ceiling, Math.max(1, Math.floor(requested)));
}
