/**
 * Importmap builder & multi-CDN fallback resolver for Tier 0 Instant Preview
 * (Design Doc §1.5, §1.6, §1.8 — P1-08).
 *
 * Guarantees:
 * - Every URL points to same-origin `/npm/...` on `PreviewHost` (CSP-safe & EsmMirror-cached).
 * - Shared singletons (`react`, `react-dom`, `vue`, etc.) map to ONE canonical URL.
 * - Non-shared packages carry `?external=<shared>&target=es2022` so peer frameworks never duplicate.
 * - Subpath mappings (`react/jsx-runtime`, `react-dom/client`, `<pkg>/`) are emitted automatically.
 * - Supports >= 2 CDN providers (`esm.sh` primary, `cdn.jsdelivr.net` fallback, `unpkg.com`).
 */

export type PreviewCdnProvider = "esm.sh" | "cdn.jsdelivr.net" | "unpkg.com";

export const DEFAULT_CDN_PROVIDERS: readonly PreviewCdnProvider[] = [
  "esm.sh",
  "cdn.jsdelivr.net",
  "unpkg.com",
];

export const DEFAULT_SHARED_SINGLETONS: readonly string[] = [
  "react",
  "react-dom",
  "vue",
  "preact",
];

export interface LockPackageEntry {
  readonly version: string;
}

export interface PreviewLock {
  readonly v: number;
  readonly cdn: PreviewCdnProvider;
  readonly target: string;
  readonly shared: readonly string[];
  readonly packages: Record<string, LockPackageEntry>;
}

export interface ImportMapSpec {
  readonly imports: Record<string, string>;
}

export interface ImportMapOptions {
  readonly dev?: boolean;
  /** Map `vue` to its runtime-only ESM build when compiling SFCs via @vue/compiler-sfc. */
  readonly vueRuntimeOnly?: boolean;
}

function buildQuery(params: Array<[string, string | null]>): string {
  const parts = params.map(([k, v]) => (v === null ? k : `${k}=${v}`));
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

function formatCdnSpecUrl(
  cdn: PreviewCdnProvider,
  pkg: string,
  version: string,
  subpath: string,
  sharedList: readonly string[],
  isShared: boolean,
  target: string,
  dev: boolean,
): string {
  const cleanSub = subpath ? `/${subpath.replace(/^\/+/, "")}` : "";
  if (cdn === "esm.sh") {
    const query: Array<[string, string | null]> = [];
    if (dev) query.push(["dev", null]);
    if (!isShared && sharedList.length > 0) {
      query.push(["external", sharedList.join(",")]);
    }
    query.push(["target", target]);
    return `/npm/${pkg}@${version}${cleanSub}${buildQuery(query)}`;
  }
  if (cdn === "cdn.jsdelivr.net") {
    return `/npm/@cdn/cdn.jsdelivr.net/npm/${pkg}@${version}${cleanSub}/+esm`;
  }
  return `/npm/@cdn/unpkg.com/${pkg}@${version}${cleanSub}?module`;
}

function formatCdnPrefixUrl(
  cdn: PreviewCdnProvider,
  pkg: string,
  version: string,
  sharedList: readonly string[],
  isShared: boolean,
  target: string,
  dev: boolean,
): string {
  if (cdn === "esm.sh") {
    const query: Array<[string, string | null]> = [];
    if (dev) query.push(["dev", null]);
    if (!isShared && sharedList.length > 0) {
      query.push(["external", sharedList.join(",")]);
    }
    query.push(["target", target]);
    // Prefix paths in importmap must end with `/` without query string breaking path join;
    // esm.sh supports `/npm/*<pkg>@<ver>/` or query-less prefix routed via EsmMirror.
    return `/npm/${pkg}@${version}/`;
  }
  if (cdn === "cdn.jsdelivr.net") {
    return `/npm/@cdn/cdn.jsdelivr.net/npm/${pkg}@${version}/`;
  }
  return `/npm/@cdn/unpkg.com/${pkg}@${version}/`;
}

export function buildImportMap(lock: PreviewLock, options: ImportMapOptions = {}): ImportMapSpec {
  const dev = options.dev ?? true;
  const cdn = lock.cdn || "esm.sh";
  const target = lock.target || "es2022";
  const shared = lock.shared.length > 0 ? lock.shared : DEFAULT_SHARED_SINGLETONS;
  const sharedSet = new Set(shared);
  const imports: Record<string, string> = {};

  const sortedPkgs = Object.keys(lock.packages).sort();
  for (const pkg of sortedPkgs) {
    const entry = lock.packages[pkg];
    if (!entry) continue;
    const ver = entry.version;
    const isShared = sharedSet.has(pkg);

    if (pkg === "vue" && options.vueRuntimeOnly) {
      const sub = dev
        ? "dist/vue.runtime.esm-browser.js"
        : "dist/vue.runtime.esm-browser.prod.js";
      imports["vue"] = formatCdnSpecUrl(cdn, "vue", ver, sub, shared, true, target, dev);
    } else {
      imports[pkg] = formatCdnSpecUrl(cdn, pkg, ver, "", shared, isShared, target, dev);
    }

    // Explicit canonical subpaths for major UI runtimes.
    if (pkg === "react") {
      imports["react/jsx-runtime"] = formatCdnSpecUrl(
        cdn,
        "react",
        ver,
        "jsx-runtime",
        shared,
        true,
        target,
        dev,
      );
      imports["react/jsx-dev-runtime"] = formatCdnSpecUrl(
        cdn,
        "react",
        ver,
        "jsx-dev-runtime",
        shared,
        true,
        target,
        dev,
      );
    } else if (pkg === "react-dom") {
      imports["react-dom/client"] = formatCdnSpecUrl(
        cdn,
        "react-dom",
        ver,
        "client",
        shared,
        true,
        target,
        dev,
      );
    } else if (pkg === "preact") {
      imports["preact/hooks"] = formatCdnSpecUrl(cdn, "preact", ver, "hooks", shared, true, target, dev);
      imports["preact/jsx-runtime"] = formatCdnSpecUrl(
        cdn,
        "preact",
        ver,
        "jsx-runtime",
        shared,
        true,
        target,
        dev,
      );
      imports["preact/jsx-dev-runtime"] = formatCdnSpecUrl(
        cdn,
        "preact",
        ver,
        "jsx-dev-runtime",
        shared,
        true,
        target,
        dev,
      );
    }

    // Prefix mapping for arbitrary deep subpaths (e.g. `dayjs/plugin/utc`).
    imports[`${pkg}/`] = formatCdnPrefixUrl(cdn, pkg, ver, shared, isShared, target, dev);
  }

  return { imports };
}

/**
 * Probes CDN providers in priority order (`esm.sh` -> `cdn.jsdelivr.net` -> `unpkg.com`)
 * and returns the first healthy provider, defaulting to `esm.sh` if all probes fail (offline).
 */
export async function selectCdnWithFallback(
  probe: (cdn: PreviewCdnProvider) => Promise<boolean>,
  providers: readonly PreviewCdnProvider[] = DEFAULT_CDN_PROVIDERS,
): Promise<PreviewCdnProvider> {
  for (const cdn of providers) {
    try {
      if (await probe(cdn)) {
        return cdn;
      }
    } catch {
      // Try next CDN provider.
    }
  }
  return providers[0] ?? "esm.sh";
}
