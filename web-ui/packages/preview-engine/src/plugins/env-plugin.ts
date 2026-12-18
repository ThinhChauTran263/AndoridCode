/**
 * Plugin 5: Safe `import.meta.env.*` substitution for `VITE_*` variables
 * (Design Doc §1.3 — P1-08, Invariant I-4 secret scrubbing).
 */

import type * as esbuild from "esbuild-wasm";

const SECRET_KEY_RE = /(SECRET|TOKEN|PASSWORD|PASSWD|PRIVATE|CREDENTIAL|API_KEY|AUTH_KEY)/i;

export function buildSafePreviewEnv(rawEnv: Record<string, string>): Record<string, string | boolean> {
  const safe: Record<string, string | boolean> = {
    MODE: "development",
    DEV: true,
    PROD: false,
    SSR: false,
    BASE_URL: "/",
  };
  for (const [k, v] of Object.entries(rawEnv)) {
    if (!k.startsWith("VITE_")) continue;
    if (SECRET_KEY_RE.test(k)) continue;
    safe[k] = v;
  }
  return safe;
}

export function createEnvDefineMap(rawEnv: Record<string, string>): Record<string, string> {
  const safe = buildSafePreviewEnv(rawEnv);
  const define: Record<string, string> = {
    "import.meta.env": JSON.stringify(safe),
  };
  for (const [k, v] of Object.entries(safe)) {
    define[`import.meta.env.${k}`] = JSON.stringify(v);
  }
  return define;
}

export function createEnvPlugin(rawEnv: Record<string, string>): esbuild.Plugin {
  return {
    name: "ac-env-plugin",
    setup(build) {
      const existing = build.initialOptions.define ?? {};
      build.initialOptions.define = {
        ...createEnvDefineMap(rawEnv),
        ...existing,
      };
    },
  };
}
