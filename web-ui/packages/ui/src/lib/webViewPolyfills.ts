/**
 * Runtime polyfills for Android System WebView (Chromium 109–131) and Web Workers.
 *
 * Specifically fixes `TypeError: (intermediate value).bytes is not a function`
 * thrown by shiki/oniguruma WASM loaders (`new Response(...).bytes()`) on
 * Android 15's bundled Chromium 124 WebView, plus `URL.parse` (Chrome 126+)
 * and `Promise.withResolvers` (Chrome 119+).
 */
function installWebViewPolyfills(): void {
  const g = globalThis as typeof globalThis & {
    Response?: { prototype?: Record<string, unknown> };
    Request?: { prototype?: Record<string, unknown> };
    Blob?: { prototype?: Record<string, unknown> };
    URL?: { parse?: (url: string | URL, base?: string | URL) => URL | null };
    Promise?: PromiseConstructor & {
      withResolvers?: <T>() => {
        promise: Promise<T>;
        resolve: (value: T | PromiseLike<T>) => void;
        reject: (reason?: unknown) => void;
      };
    };
  };

  if (g.Response?.prototype && typeof g.Response.prototype.bytes !== "function") {
    Object.defineProperty(g.Response.prototype, "bytes", {
      value: async function bytes(this: Response): Promise<Uint8Array> {
        return new Uint8Array(await this.arrayBuffer());
      },
      configurable: true,
      writable: true,
    });
  }

  if (g.Request?.prototype && typeof g.Request.prototype.bytes !== "function") {
    Object.defineProperty(g.Request.prototype, "bytes", {
      value: async function bytes(this: Request): Promise<Uint8Array> {
        return new Uint8Array(await this.arrayBuffer());
      },
      configurable: true,
      writable: true,
    });
  }

  if (g.Blob?.prototype && typeof g.Blob.prototype.bytes !== "function") {
    Object.defineProperty(g.Blob.prototype, "bytes", {
      value: async function bytes(this: Blob): Promise<Uint8Array> {
        return new Uint8Array(await this.arrayBuffer());
      },
      configurable: true,
      writable: true,
    });
  }

  if (g.URL && typeof g.URL.parse !== "function") {
    Object.defineProperty(g.URL, "parse", {
      value: function parse(url: string | URL, base?: string | URL): URL | null {
        try {
          return base !== undefined ? new URL(String(url), base) : new URL(String(url));
        } catch {
          return null;
        }
      },
      configurable: true,
      writable: true,
    });
  }

  if (g.Promise && typeof g.Promise.withResolvers !== "function") {
    Object.defineProperty(g.Promise, "withResolvers", {
      value: function withResolvers<T>() {
        let resolve!: (value: T | PromiseLike<T>) => void;
        let reject!: (reason?: unknown) => void;
        const promise = new Promise<T>((res, rej) => {
          resolve = res;
          reject = rej;
        });
        return { promise, resolve, reject };
      },
      configurable: true,
      writable: true,
    });
  }
}

installWebViewPolyfills();
