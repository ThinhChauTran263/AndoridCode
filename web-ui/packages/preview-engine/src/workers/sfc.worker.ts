/**
 * Vue 3 SFC compiler & dedicated Web Worker powered by `@vue/compiler-sfc`
 * (Design Doc §1.3, §1.7 — P1-09).
 *
 * Pipeline: `parse()` -> `compileScript({ id, inlineTemplate: true })` -> `compileStyle({ scoped, id })`.
 * Preserves `lang="ts"` via `loader: "ts"` so `esbuild-wasm` strips TypeScript cleanly.
 */

import { compileScript, compileStyle, compileTemplate, parse } from "@vue/compiler-sfc";
import type { CompiledVueSfc } from "../plugins/vue-plugin.js";
import { hashBytesHex } from "../vfs.js";

const enc = new TextEncoder();

export interface SfcWorkerRequest {
  readonly id: string;
  readonly filename: string;
  readonly source: string;
}

export interface SfcWorkerResponse {
  readonly id: string;
  readonly ok: boolean;
  readonly result?: CompiledVueSfc;
  readonly error?: string;
}

export function compileVueSfc(filename: string, source: string): CompiledVueSfc {
  const scopeId = hashBytesHex(enc.encode(filename)).slice(0, 8);
  const { descriptor, errors } = parse(source, { filename });
  if (errors.length > 0) {
    const msg = errors.map((e) => (e instanceof Error ? e.message : String(e))).join("\n");
    throw new Error(`Vue SFC parse error in ${filename}: ${msg}`);
  }

  const hasScoped = descriptor.styles.some((s) => s.scoped);
  const isTs =
    descriptor.script?.lang === "ts" || descriptor.scriptSetup?.lang === "ts";

  let code: string;
  if (descriptor.script || descriptor.scriptSetup) {
    const compiledScript = compileScript(descriptor, {
      id: scopeId,
      inlineTemplate: true,
      templateOptions: {
        scoped: hasScoped,
        compilerOptions: {
          scopeId: hasScoped ? `data-v-${scopeId}` : null,
        },
      },
    });
    const body = compiledScript.content.replace(
      /\bexport\s+default\b/,
      "const __ac_sfc__ =",
    );
    code = hasScoped
      ? `${body}\n__ac_sfc__.__scopeId = ${JSON.stringify(`data-v-${scopeId}`)};\nexport default __ac_sfc__;`
      : `${body}\nexport default __ac_sfc__;`;
  } else if (descriptor.template) {
    const tpl = compileTemplate({
      source: descriptor.template.content,
      filename,
      id: scopeId,
      scoped: hasScoped,
      compilerOptions: {
        scopeId: hasScoped ? `data-v-${scopeId}` : null,
      },
    });
    if (tpl.errors.length > 0) {
      throw new Error(`Vue template error in ${filename}: ${tpl.errors.join("; ")}`);
    }
    code = `${tpl.code}\nexport default { render${hasScoped ? `, __scopeId: ${JSON.stringify(`data-v-${scopeId}`)}` : ""} };`;
  } else {
    code = "export default {};";
  }

  const styles: Array<{ id: string; css: string }> = [];
  descriptor.styles.forEach((styleBlock, idx) => {
    const compiled = compileStyle({
      source: styleBlock.content,
      filename,
      id: `data-v-${scopeId}`,
      scoped: Boolean(styleBlock.scoped),
    });
    if (compiled.errors.length > 0) {
      throw new Error(
        `Vue style error in ${filename}: ${compiled.errors.map(String).join("; ")}`,
      );
    }
    styles.push({
      id: `${filename}#style-${idx}`,
      css: compiled.code,
    });
  });

  return {
    code,
    loader: isTs ? "ts" : "js",
    styles,
  };
}

export function handleSfcWorkerMessage(req: SfcWorkerRequest): SfcWorkerResponse {
  try {
    return {
      id: req.id,
      ok: true,
      result: compileVueSfc(req.filename, req.source),
    };
  } catch (err) {
    return {
      id: req.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    };
  }
}

if (typeof self !== "undefined" && typeof (self as unknown as Worker).postMessage === "function") {
  const workerSelf = self as unknown as DedicatedWorkerGlobalScope;
  workerSelf.onmessage = (ev: MessageEvent<SfcWorkerRequest>) => {
    workerSelf.postMessage(handleSfcWorkerMessage(ev.data));
  };
}
