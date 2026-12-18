import { describe, expect, it } from "vitest";
import {
  InstantWebPreviewEngine,
  PreviewFeedbackPipeline,
  VirtualFS,
  buildPreviewShimScript,
  mapLocationWithSourceMap,
  type PreviewLock,
} from "../src/index.js";

describe("P1-10 preview shim, sourcemap resolution, deduplication, and Agent context caps", () => {
  it("maps real esbuild-wasm bundle line/col & stacktrace back to original src/... file and line", async () => {
    const todoSource = [
      `export interface Todo { id: number; text: string }`,
      `export function renderTodos(items: Todo[] | undefined) {`,
      `  const prefix = "item:";`,
      `  // deliberate runtime trigger on line 5`,
      `  return items!.map((t) => prefix + t.text);`,
      `}`,
    ].join("\n");

    const vfs = VirtualFS.fromRecord({
      "package.json": JSON.stringify({ dependencies: { react: "19.0.0", "react-dom": "19.0.0" } }),
      "index.html": `<!doctype html><html><body><div id="root"></div><script type="module" src="/src/main.tsx"></script></body></html>`,
      "src/components/TodoList.tsx": todoSource,
      "src/main.tsx": `import { renderTodos } from "./components/TodoList";\nconsole.log(renderTodos(undefined));\n`,
    });

    const engine = new InstantWebPreviewEngine();
    const lock: PreviewLock = {
      v: 1,
      cdn: "esm.sh",
      target: "es2022",
      shared: ["react", "react-dom", "vue"],
      packages: {
        react: { version: "19.0.0" },
        "react-dom": { version: "19.0.0" },
      },
    };

    const built = await engine.build({
      vfs,
      lock,
      previewPort: 45130,
      previewToken: "tok-sm",
    });
    expect(built.ok).toBe(true);
    expect(built.sourcemapJson).toBeTruthy();

    // Locate the generated line & column containing `.map(` inside bundle.js.
    const lines = built.bundleJs.split("\n");
    const genLineIdx = lines.findIndex((l) => l.includes(".map("));
    expect(genLineIdx).toBeGreaterThanOrEqual(0);
    const genLine = genLineIdx + 1;
    const genCol = lines[genLineIdx]!.indexOf(".map(") + 1;

    const mapped = mapLocationWithSourceMap(built.sourcemapJson!, genLine, genCol);
    expect(mapped).not.toBeNull();
    expect(mapped!.file).toContain("src/components/TodoList.tsx");
    expect(mapped!.line).toBe(5);

    // Feed through PreviewFeedbackPipeline with stacktrace, dedup, and secret redaction.
    const pipeline = new PreviewFeedbackPipeline("ws_sm");
    pipeline.setSourceMap(built.sourcemapJson);

    const secret = "sk-proj-secretTokenShouldNeverReachAgent12345";
    const bigStack = [
      `TypeError: Cannot read properties of undefined (reading 'map')`,
      `    at renderTodos (http://127.0.0.1:45130/bundle/bundle.js:${genLine}:${genCol})`,
      ...Array.from({ length: 25 }, (_, i) => `    at frame${i} (http://127.0.0.1:45130/bundle/bundle.js:${genLine}:${genCol}) ${secret}`),
    ].join("\n");

    const ev1 = pipeline.ingest(
      {
        type: "error",
        message: `Cannot read properties of undefined (reading 'map') ${secret}`,
        file: "http://127.0.0.1:45130/bundle/bundle.js",
        line: genLine,
        col: genCol,
        stack: bigStack,
      },
      100_000,
    );
    expect(ev1.type).toBe("preview.runtime_error");
    expect(ev1.location?.file).toContain("src/components/TodoList.tsx");
    expect(ev1.location?.line).toBe(5);
    expect(ev1.count).toBe(1);
    expect(ev1.message).not.toContain(secret);
    expect(ev1.stack).toContain("src/components/TodoList.tsx:5");
    expect(ev1.stack).not.toContain(secret);
    expect(ev1.stack!.split("\n").length).toBeLessThanOrEqual(16);

    // Duplicate inside 2s -> deduped count=2, then 3.
    const ev2 = pipeline.ingest(
      {
        type: "error",
        message: `Cannot read properties of undefined (reading 'map') ${secret}`,
        file: "http://127.0.0.1:45130/bundle/bundle.js",
        line: genLine,
        col: genCol,
      },
      100_800,
    );
    expect(ev2.count).toBe(2);

    // Outside 2s window -> fresh event count=1.
    const ev3 = pipeline.ingest(
      {
        type: "error",
        message: `Cannot read properties of undefined (reading 'map') ${secret}`,
        file: "http://127.0.0.1:45130/bundle/bundle.js",
        line: genLine,
        col: genCol,
      },
      103_500,
    );
    expect(ev3.count).toBe(1);

    // Push 25 distinct console warnings -> agent context capped at 20 events.
    for (let i = 0; i < 25; i++) {
      pipeline.ingest(
        { type: "console.warn", message: `warn-${i}` },
        110_000 + i * 10,
      );
    }
    const agentEvents = pipeline.recentForAgent();
    expect(agentEvents.length).toBe(20);
    expect(agentEvents[agentEvents.length - 1]?.message).toBe("warn-24");

    await engine.dispose();
  });

  it("emits ac-preview-shim script capturing error, unhandledrejection, console.error/warn, reload, and CSS hot swap", () => {
    const script = buildPreviewShimScript({ previewPort: 45131, previewToken: "tok-shim" });
    expect(script).toContain("ws://127.0.0.1:45131/__ac/events?token=");
    expect(script).toContain("console.error");
    expect(script).toContain("console.warn");
    expect(script).toContain("unhandledrejection");
    expect(script).toContain("css-update");
    expect(script).toContain("location.reload");
  });
});
