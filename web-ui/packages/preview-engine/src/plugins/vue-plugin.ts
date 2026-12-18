/**
 * Plugin 6: Vue 3 Single File Component (`.vue`) plugin delegating compilation to an injected
 * SFC compiler (wired to `@vue/compiler-sfc` in `workers/sfc.worker.ts` — Design Doc §1.3, §1.7).
 */

import type * as esbuild from "esbuild-wasm";
import { resolveInVfs } from "./vfs-plugin.js";
import type { VirtualFS } from "../vfs.js";

export interface CompiledVueSfc {
  readonly code: string;
  readonly loader: "js" | "ts";
  readonly styles: readonly { readonly id: string; readonly css: string }[];
}

export type VueSfcCompiler = (
  filename: string,
  source: string,
) => Promise<CompiledVueSfc> | CompiledVueSfc;

export function createVuePlugin(
  getVfs: () => VirtualFS,
  compileSfc: VueSfcCompiler | undefined,
  collectedCss: Map<string, string>,
): esbuild.Plugin {
  return {
    name: "ac-vue-plugin",
    setup(build) {
      build.onResolve({ filter: /\.vue$/ }, (args) => {
        const resolved = resolveInVfs(getVfs(), args.path, args.importer);
        if (!resolved) return null;
        return { path: resolved, namespace: "ac-vue" };
      });

      build.onLoad({ filter: /.*/, namespace: "ac-vue" }, async (args) => {
        const source = getVfs().readText(args.path);
        if (source === undefined) {
          return { errors: [{ text: `Vue SFC not found in VirtualFS: ${args.path}` }] };
        }
        if (!compileSfc) {
          return {
            errors: [
              {
                text: `Vue SFC compiler is not configured for '${args.path}'`,
              },
            ],
          };
        }
        try {
          const compiled = await compileSfc(args.path, source);
          let styleInject = "";
          for (const st of compiled.styles) {
            collectedCss.set(st.id, st.css);
            styleInject += `\n(function(){if(typeof document==="undefined")return;var id=${JSON.stringify(st.id)};var el=document.querySelector('style[data-ac-css="'+id+'"]');if(!el){el=document.createElement("style");el.setAttribute("data-ac-css",id);document.head.appendChild(el);}el.textContent=${JSON.stringify(st.css)};})();`;
          }
          const dirIdx = args.path.lastIndexOf("/");
          const resolveDir = dirIdx <= 0 ? "" : args.path.slice(0, dirIdx);
          return {
            contents: `${compiled.code}\n${styleInject}`,
            loader: compiled.loader,
            resolveDir,
          };
        } catch (err) {
          return {
            errors: [{ text: err instanceof Error ? err.message : String(err) }],
          };
        }
      });
    },
  };
}
