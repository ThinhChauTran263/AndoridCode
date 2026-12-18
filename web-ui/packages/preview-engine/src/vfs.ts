/**
 * VirtualFS snapshot with deterministic content hashing and incremental diffing
 * (Design Doc §1.2, §1.3, §1.4 — P1-08).
 */

export interface VfsFileEntry {
  readonly path: string;
  readonly bytes: Uint8Array;
  readonly hash: string;
}

export interface VfsDiff {
  readonly added: string[];
  readonly changed: string[];
  readonly removed: string[];
  /** True iff at least one file changed and EVERY touched path is a `.css` file. */
  readonly cssOnly: boolean;
}

const IGNORED_SEGMENTS = new Set([
  "node_modules",
  ".git",
  "dist",
  "build",
  ".next",
  ".nuxt",
  "target",
  ".venv",
  "__pycache__",
]);

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder("utf-8", { fatal: false });

/** Normalizes a workspace-relative path to POSIX format without leading `./` or `/`. */
export function normalizeVfsPath(raw: string): string {
  const unified = raw.replace(/\\/g, "/").replace(/^\/+/, "");
  const parts: string[] = [];
  for (const seg of unified.split("/")) {
    if (!seg || seg === ".") continue;
    if (seg === "..") {
      parts.pop();
    } else {
      parts.push(seg);
    }
  }
  return parts.join("/");
}

export function isIgnoredVfsPath(normalizedPath: string): boolean {
  if (!normalizedPath) return true;
  for (const seg of normalizedPath.split("/")) {
    if (IGNORED_SEGMENTS.has(seg)) return true;
  }
  return false;
}

/** Fast deterministic 64-bit FNV-1a hex digest (works synchronously in Node, WebView & Workers). */
export function hashBytesHex(bytes: Uint8Array): string {
  let h1 = 0xcbf29ce484222325n;
  const prime = 0x100000001b3n;
  const mask = 0xffffffffffffffffn;
  for (let i = 0; i < bytes.length; i++) {
    h1 ^= BigInt(bytes[i] ?? 0);
    h1 = (h1 * prime) & mask;
  }
  return h1.toString(16).padStart(16, "0");
}

export class VirtualFS {
  private readonly files: Map<string, VfsFileEntry>;

  constructor(entries?: Iterable<readonly [string, Uint8Array | string]>) {
    this.files = new Map();
    if (entries) {
      for (const [rawPath, content] of entries) {
        const path = normalizeVfsPath(rawPath);
        if (isIgnoredVfsPath(path)) continue;
        const bytes = typeof content === "string" ? textEncoder.encode(content) : content;
        this.files.set(path, { path, bytes, hash: hashBytesHex(bytes) });
      }
    }
  }

  static fromRecord(record: Record<string, string | Uint8Array>): VirtualFS {
    return new VirtualFS(Object.entries(record));
  }

  has(rawPath: string): boolean {
    return this.files.has(normalizeVfsPath(rawPath));
  }

  get(rawPath: string): VfsFileEntry | undefined {
    return this.files.get(normalizeVfsPath(rawPath));
  }

  readText(rawPath: string): string | undefined {
    const entry = this.get(rawPath);
    return entry ? textDecoder.decode(entry.bytes) : undefined;
  }

  readBytes(rawPath: string): Uint8Array | undefined {
    return this.get(rawPath)?.bytes;
  }

  paths(): string[] {
    return Array.from(this.files.keys()).sort();
  }

  entries(): VfsFileEntry[] {
    return Array.from(this.files.values());
  }

  size(): number {
    return this.files.size;
  }

  withFile(rawPath: string, content: string | Uint8Array): VirtualFS {
    const next = new Map(this.files);
    const path = normalizeVfsPath(rawPath);
    if (!isIgnoredVfsPath(path)) {
      const bytes = typeof content === "string" ? textEncoder.encode(content) : content;
      next.set(path, { path, bytes, hash: hashBytesHex(bytes) });
    }
    const vfs = new VirtualFS();
    for (const [k, v] of next) {
      vfs.files.set(k, v);
    }
    return vfs;
  }

  diff(next: VirtualFS): VfsDiff {
    const added: string[] = [];
    const changed: string[] = [];
    const removed: string[] = [];

    for (const [path, entry] of next.files) {
      const prev = this.files.get(path);
      if (!prev) {
        added.push(path);
      } else if (prev.hash !== entry.hash) {
        changed.push(path);
      }
    }
    for (const path of this.files.keys()) {
      if (!next.files.has(path)) {
        removed.push(path);
      }
    }

    added.sort();
    changed.sort();
    removed.sort();

    const allTouched = [...added, ...changed, ...removed];
    const cssOnly =
      allTouched.length > 0 &&
      allTouched.every((p) => p.endsWith(".css") && !p.endsWith(".module.css"));

    return { added, changed, removed, cssOnly };
  }
}
