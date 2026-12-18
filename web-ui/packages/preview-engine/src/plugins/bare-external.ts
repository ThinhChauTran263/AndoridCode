/**
 * Plugin 2: Marks bare npm package imports (`react`, `lucide-react`, `react-dom/client`, etc.)
 * as external so the browser resolves them through `<script type="importmap">` + `EsmMirror`
 * (Design Doc §1.3, §1.5 — P1-08).
 */

import type * as esbuild from "esbuild-wasm";

export function isBarePackageSpecifier(specifier: string): boolean {
  if (!specifier) return false;
  if (
    specifier.startsWith(".") ||
    specifier.startsWith("/") ||
    specifier.startsWith("@/") ||
    specifier.startsWith("http://") ||
    specifier.startsWith("https://") ||
    specifier.startsWith("data:") ||
    specifier.startsWith("virtual:")
  ) {
    return false;
  }
  return true;
}

export function createBareExternalPlugin(onExternalSpec?: (spec: string) => void): esbuild.Plugin {
  return {
    name: "ac-bare-external",
    setup(build) {
      build.onResolve({ filter: /^[^./]/ }, (args) => {
        if (args.kind === "entry-point") return null;
        if (!isBarePackageSpecifier(args.path)) return null;
        onExternalSpec?.(args.path);
        return { path: args.path, external: true };
      });
    },
  };
}
