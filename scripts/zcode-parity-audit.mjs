#!/usr/bin/env node
/**
 * Layer 1 Automated Static Parity Audit:
 * Machine-verifies AndroidCode against RepoPhanTich/ZCode (v4.2.0) across:
 *   1. All ZCode RPC channels & LocalCore service interface methods vs Rust zcode_bridge_adapter.rs
 *   2. All V4 Protocol commands (commandPayloadSchemas) vs agent_send_command_v4
 *   3. All V4 Row kinds, Tool display names, ActionAvailability keys vs Rust emitters
 *   4. All androidPlatform.ts stubs & wsConnection.ts offline proxies vs active UI callers
 *   5. File-level diff across shared packages (ui, shared, services, rpc, client, provider, etc.)
 *   6. Settings navigation, sidebar entries, and remaining desktop/cloud-only UI surfaces
 */
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve("d:/VibeCodeProject/AndroidCode");
const UPSTREAM = path.join(ROOT, "RepoPhanTich/ZCode");
const WEB_UI = path.join(ROOT, "web-ui");
const RUST_BRIDGE = path.join(ROOT, "rust/crates/ac-zcode-bridge/src");
const RUST_ADAPTER = path.join(ROOT, "rust/crates/ac-daemon/src/zcode_bridge_adapter.rs");
const RUST_AGENT = path.join(ROOT, "rust/crates/ac-agent/src");
const ANDROID_SHELL = path.join(WEB_UI, "apps/android-shell/src");

function read(p) {
  return fs.readFileSync(p, "utf8");
}

function walkFiles(dir, filter = () => true) {
  const out = [];
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "node_modules" || entry.name === "dist" || entry.name === ".git") continue;
      out.push(...walkFiles(full, filter));
    } else if (filter(full)) {
      out.push(full);
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// 1. Parse all service descriptors (channelName -> interfaceName) from ZCode
// ---------------------------------------------------------------------------
const serviceFiles = walkFiles(path.join(UPSTREAM, "packages/services/src"), (f) =>
  f.endsWith(".ts") && !f.endsWith(".test.ts") && !f.endsWith(".example.ts"),
);

// Map interfaceName -> { channelName, file, methods: Set<string>, events: Set<string> }
const servicesByInterface = new Map();
const channelToInterface = new Map();

for (const file of serviceFiles) {
  const src = read(file);
  // Find createDecorator / ServiceChannels declarations:
  // e.g. export const IFileService = createDecorator<IFileService>("file");
  // or export const IFileService = createDecorator<IFileService>(ServiceChannels.FILE);
  const channelConsts = new Map();
  for (const m of src.matchAll(/(\w+)\s*:\s*["']([a-z0-9-]+)["']/g)) {
    channelConsts.set(m[1], m[2]);
  }
  for (const m of src.matchAll(
    /export\s+const\s+(I[A-Z]\w+)\s*=\s*createServiceDescriptor<([^>]+)>\(\s*(?:["']([^"']+)["']|ServiceChannels\.(\w+)|(\w+))\s*,?\s*\)/g,
  )) {
    const iface = m[1];
    const typeName = m[2].trim();
    let ch = m[3] || null;
    if (!ch && m[4]) ch = m[4];
    if (!ch && m[5]) ch = channelConsts.get(m[5]) || m[5];
    servicesByInterface.set(iface, {
      interfaceName: iface,
      typeName,
      channelName: ch,
      file: path.relative(UPSTREAM, file).replaceAll("\\", "/"),
      methods: new Set(),
      events: new Set(),
    });
  }
}

// Parse ServiceChannels directly from RepoPhanTich/ZCode/packages/shared/src/channels.ts
const serviceChannelsMap = new Map();
const channelsTsPath = path.join(UPSTREAM, "packages/shared/src/channels.ts");
if (fs.existsSync(channelsTsPath)) {
  const csrc = read(channelsTsPath);
  for (const m of csrc.matchAll(/([A-Za-z0-9_]+)\s*:\s*["']([a-z0-9-]+)["']/g)) {
    serviceChannelsMap.set(m[1], m[2]);
  }
}
for (const file of serviceFiles) {
  const dsrc = read(file);
  for (const m of dsrc.matchAll(/(?:const|readonly)\s+([A-Za-z0-9_]+)\s*[:=]\s*["']([a-z0-9-]+)["']/g)) {
    if (!serviceChannelsMap.has(m[1])) serviceChannelsMap.set(m[1], m[2]);
  }
}

// Resolve ServiceChannels constant names
for (const info of servicesByInterface.values()) {
  if (info.channelName && serviceChannelsMap.has(info.channelName)) {
    info.channelName = serviceChannelsMap.get(info.channelName);
  }
  if (info.channelName) {
    channelToInterface.set(info.channelName, info);
  }
}

// Extract methods & events from each `export interface IXxxService { ... }`
for (const file of serviceFiles) {
  const src = read(file);
  const ifaceRe = /export\s+interface\s+(I[A-Z]\w+)(?:\s+extends\s+[^{]+)?\s*\{/g;
  let m;
  while ((m = ifaceRe.exec(src)) !== null) {
    const iface = m[1];
    if (!servicesByInterface.has(iface)) continue;
    // Balanced brace scan
    let depth = 1;
    let idx = m.index + m[0].length;
    while (idx < src.length && depth > 0) {
      const c = src[idx];
      if (c === "{") depth++;
      else if (c === "}") depth--;
      idx++;
    }
    const body = src.slice(m.index + m[0].length, idx - 1);
    const info = servicesByInterface.get(iface);
    info.defFile = path.relative(UPSTREAM, file).replaceAll("\\", "/");
    // Match top-level members (depth 0 inside interface body)
    let curDepth = 0;
    let inBlockComment = false;
    for (const rawLine of body.split("\n")) {
      const line = rawLine.trim();
      if (inBlockComment) {
        if (line.includes("*/")) inBlockComment = false;
        continue;
      }
      if (line.startsWith("/*")) {
        if (!line.includes("*/")) inBlockComment = true;
        continue;
      }
      if (!line || line.startsWith("//") || line.startsWith("*")) continue;
      if (curDepth === 0) {
        const eventMatch = line.match(/^(?:readonly\s+)?(on[A-Z]\w*)\s*\??\s*[:(]/);
        const methodMatch = line.match(/^(?:readonly\s+)?([a-z][A-Za-z0-9_]*)\s*\??\s*(?:<[^>]*>)?\s*\(/);
        if (eventMatch) {
          info.events.add(eventMatch[1]);
        } else if (methodMatch && methodMatch[1] !== "dispose") {
          info.methods.add(methodMatch[1]);
        }
      }
      for (const ch of line) {
        if (ch === "{" || ch === "(" || ch === "[") curDepth++;
        else if (ch === "}" || ch === ")" || ch === "]") curDepth = Math.max(0, curDepth - 1);
      }
    }
  }
}

// ---------------------------------------------------------------------------
// 2. Parse Rust channels.rs & zcode_bridge_adapter.rs
// ---------------------------------------------------------------------------
const channelsRs = read(path.join(RUST_BRIDGE, "channels.rs"));
const adapterRs = read(RUST_ADAPTER);
const backendRs = read(path.join(RUST_BRIDGE, "backend.rs"));

// Parse channel_names consts
const rustChannelConsts = new Map();
for (const m of channelsRs.matchAll(/pub const (\w+):\s*&str\s*=\s*"([^"]+)";/g)) {
  rustChannelConsts.set(m[1], m[2]);
}

function parseConstArray(src, arrayName) {
  const m = src.match(new RegExp(`pub const ${arrayName}:[^=]+=\\s*&\\[([\\s\\S]*?)\\];`));
  if (!m) return [];
  const out = [];
  for (const item of m[1].matchAll(/channel_names::(\w+)/g)) {
    const val = rustChannelConsts.get(item[1]);
    if (val) out.push(val);
  }
  return out;
}

const localCoreChannels = parseConstArray(channelsRs, "LOCAL_CORE_CHANNELS");
const offlineChannels = parseConstArray(channelsRs, "OFFLINE_DEFAULT_CHANNELS");

// Map channelName -> backend method name (`call_xxx`) from ChannelRouter::call
const channelToRustFn = new Map();
channelToRustFn.set("zcode-agent", "call_zcode_agent");
for (const m of channelsRs.matchAll(
  /((?:channel_names::\w+|"[^"]+")(?:\s*\|\s*(?:channel_names::\w+|"[^"]+"))*)\s*=>\s*\{?\s*self\.backend\s*\.\s*(call_\w+)/g,
)) {
  const fnName = m[2];
  for (const tok of m[1].matchAll(/channel_names::(\w+)|"([^"]+)"/g)) {
    const ch = tok[1] ? rustChannelConsts.get(tok[1]) : tok[2];
    if (ch) channelToRustFn.set(ch, fnName);
  }
}

// Extract handled method string literals from a Rust `async fn <fnName>(...) { ... }` block
// Skipping string literals, char literals, and line/block comments so `{` / `}` inside strings never skew brace depth!
function extractRustFnBlock(src, fnName) {
  const re = new RegExp(`async fn ${fnName}\\b[\\s\\S]*?\\{`);
  const m = re.exec(src);
  if (!m) return null;
  let depth = 1;
  let i = m.index + m[0].length;
  const n = src.length;
  while (i < n && depth > 0) {
    const c = src[i];
    const next = src[i + 1];
    // Line comment
    if (c === "/" && next === "/") {
      i += 2;
      while (i < n && src[i] !== "\n") i++;
      continue;
    }
    // Block comment
    if (c === "/" && next === "*") {
      i += 2;
      while (i + 1 < n && !(src[i] === "*" && src[i + 1] === "/")) i++;
      i += 2;
      continue;
    }
    // Raw string r#"..."#
    if (c === "r" && (next === '"' || next === "#")) {
      let hashes = 0;
      let j = i + 1;
      while (j < n && src[j] === "#") {
        hashes++;
        j++;
      }
      if (src[j] === '"') {
        i = j + 1;
        const endSeq = '"' + "#".repeat(hashes);
        const endIdx = src.indexOf(endSeq, i);
        i = endIdx === -1 ? n : endIdx + endSeq.length;
        continue;
      }
    }
    // Normal string literal
    if (c === '"') {
      i++;
      while (i < n) {
        if (src[i] === "\\") {
          i += 2;
          continue;
        }
        if (src[i] === '"') {
          i++;
          break;
        }
        i++;
      }
      continue;
    }
    // Char literal '{' or '}'
    if (c === "'") {
      if (src[i + 1] === "\\" && i + 3 < n && src[i + 3] === "'") {
        i += 4;
        continue;
      }
      if (i + 2 < n && src[i + 2] === "'") {
        i += 3;
        continue;
      }
    }
    if (c === "{") depth++;
    else if (c === "}") depth--;
    i++;
  }
  return {
    startLine: src.slice(0, m.index).split("\n").length,
    body: src.slice(m.index, i),
  };
}

function extractMatchMethodArms(fnBody) {
  const arms = new Set();
  let hasWildcardOk = false;
  let wildcardLine = null;
  // Find `match method {` or `match cmd_type {` or `match command_type {`
  for (const m of fnBody.matchAll(/"([a-zA-Z0-9_.:/-]+)"\s*(?:\||=>)/g)) {
    arms.add(m[1]);
  }
  if (/_\s*=>\s*(?:Ok\(|return\s+Ok\()/m.test(fnBody)) {
    hasWildcardOk = true;
    const wm = fnBody.match(/_\s*=>\s*(?:Ok\([^\n]*|return\s+Ok\([^\n]*)/m);
    wildcardLine = wm ? wm[0].trim() : "_ => Ok(...)";
  }
  return { arms, hasWildcardOk, wildcardLine };
}

// Also grab zcode-agent typed fast-path methods in channels.rs (`dispatch_zcode_agent_call`)
const zcodeAgentDispatch = extractRustFnBlock(channelsRs, "dispatch_zcode_agent_call");
const zcodeAgentFastPath = zcodeAgentDispatch
  ? extractMatchMethodArms(zcodeAgentDispatch.body).arms
  : new Set();

const EXCLUDED_LOCAL_CHANNELS = new Map([
  ["plugin-ui-bridge", "Electron App Plugins (BrowserWindow sandbox) — hidden on Android"],
  ["voice-input", "Replaced by native Android SpeechRecognizer (androidPlatform.requestNativeVoiceTranscript)"],
  ["onboarding-record", "Wrapped by offline safeOnboarding proxy in wsConnection.ts (no ZCode Cloud onboarding)"],
]);
const EXCLUDED_CHANNEL_METHODS = new Map([
  ["gen-ui.prepareSandbox", "Electron BrowserWindow sandbox — Android renders HTML in local preview WebView"],
]);

const channelAudit = [];
for (const ch of localCoreChannels) {
  const iface = channelToInterface.get(ch);
  const rustFn = channelToRustFn.get(ch);
  const implBlock = rustFn ? extractRustFnBlock(adapterRs, rustFn) : null;
  const defaultBlock = rustFn ? extractRustFnBlock(backendRs, rustFn) : null;
  const implArms = implBlock ? extractMatchMethodArms(implBlock.body) : { arms: new Set(), hasWildcardOk: false, wildcardLine: null };
  // Follow direct single-hop delegations such as `self.call_plugin_management(method, args)`
  if (implBlock) {
    for (const del of implBlock.body.matchAll(/self\.(call_\w+)\(\s*method\s*,/g)) {
      const targetBlock = extractRustFnBlock(adapterRs, del[1]);
      if (targetBlock) {
        for (const a of extractMatchMethodArms(targetBlock.body).arms) {
          implArms.arms.add(a);
        }
      }
    }
  }
  const defaultArms = defaultBlock ? extractMatchMethodArms(defaultBlock.body) : { arms: new Set(), hasWildcardOk: false, wildcardLine: null };
  const allHandled = new Set([...implArms.arms, ...(ch === "zcode-agent" ? zcodeAgentFastPath : [])]);
  const onlyInDefault = new Set([...defaultArms.arms].filter((x) => !allHandled.has(x)));

  const missingMethods = [];
  const defaultOnlyMethods = [];
  const implementedMethods = [];
  if (iface) {
    for (const method of iface.methods) {
      if (allHandled.has(method)) implementedMethods.push(method);
      else if (onlyInDefault.has(method)) defaultOnlyMethods.push(method);
      else missingMethods.push(method);
    }
  }
  channelAudit.push({
    channel: ch,
    interfaceName: iface?.interfaceName ?? "(custom/none)",
    rustFn: rustFn ?? "(none)",
    implStartLine: implBlock?.startLine ?? null,
    excludedReason: EXCLUDED_LOCAL_CHANNELS.get(ch) ?? null,
    totalMethods: iface?.methods.size ?? 0,
    implementedCount: implementedMethods.length,
    defaultOnlyMethods,
    missingMethods,
    hasWildcardOk: implArms.hasWildcardOk,
    wildcardLine: implArms.wildcardLine,
  });
}

// ---------------------------------------------------------------------------
// 3. V4 Protocol commands (command.ts) vs agent_send_command_v4
// ---------------------------------------------------------------------------
const commandTs = read(path.join(UPSTREAM, "packages/shared/src/zcode-protocol-v4/command.ts"));
const schemasStart = commandTs.indexOf("export const commandPayloadSchemas = {");
const schemasEnd = commandTs.indexOf("} as const;", schemasStart);
const schemasBody = commandTs.slice(schemasStart, schemasEnd);
const v4Commands = [];
let braceDepth = 0;
for (const rawLine of schemasBody.split("\n").slice(1)) {
  const line = rawLine.trim();
  if (braceDepth === 0) {
    const cm = line.match(/^([a-zA-Z0-9_]+)\s*:/);
    if (cm && !line.startsWith("//") && !line.startsWith("*")) {
      v4Commands.push(cm[1]);
    }
  }
  for (const c of line) {
    if (c === "{" || c === "(" || c === "[") braceDepth++;
    else if (c === "}" || c === ")" || c === "]") braceDepth = Math.max(0, braceDepth - 1);
  }
}

const sendCmdBlock = extractRustFnBlock(adapterRs, "agent_send_command_v4");
const handledV4Cmds = sendCmdBlock ? extractMatchMethodArms(sendCmdBlock.body) : { arms: new Set(), hasWildcardOk: false };
const missingV4Cmds = v4Commands.filter((c) => !handledV4Cmds.arms.has(c));

// Also check which V4 commands in agent_send_command_v4 return CommandAck::noop / rejected / unimplemented
const v4CmdDetails = [];
for (const cmd of v4Commands) {
  const handled = handledV4Cmds.arms.has(cmd);
  let note = handled ? "handled" : "MISSING";
  if (handled && sendCmdBlock) {
    const idx = sendCmdBlock.body.indexOf(`"${cmd}"`);
    const snippet = sendCmdBlock.body.slice(idx, idx + 450);
    if (/CommandAck::rejected\(.*unsupported|not implemented/i.test(snippet)) {
      note = "REJECTED_STUB";
    } else if (/CommandAck::noop\(/i.test(snippet) && !snippet.includes("CommandAck::accepted")) {
      note = "NOOP_ONLY";
    }
  }
  v4CmdDetails.push({ cmd, handled, note });
}

// ---------------------------------------------------------------------------
// 4. V4 Row kinds & ActionAvailability & Tool display names
// ---------------------------------------------------------------------------
const rowsTs = read(path.join(UPSTREAM, "packages/shared/src/zcode-protocol-v4/rows.ts"));
const rowKinds = [...new Set([...rowsTs.matchAll(/kind:\s*z\.literal\("([^"]+)"\)/g)].map((m) => m[1]))];
const v4ProtoRs = read(path.join(RUST_BRIDGE, "v4_protocol.rs"));
const rowKindAudit = rowKinds.map((k) => ({
  kind: k,
  inRustSchema: v4ProtoRs.includes(`"${k}"`),
  emittedByAdapter: adapterRs.includes(`"${k}"`) || adapterRs.includes(k[0].toUpperCase() + k.slice(1)),
}));

// Check UI tool renderers in web-ui/packages/ui
const toolDisplayTs = read(path.join(UPSTREAM, "packages/shared/src/zcode-protocol-v4/toolDisplay.ts"));
const zcodeToolNames = [
  ...new Set([...toolDisplayTs.matchAll(/["']([A-Z][A-Za-z0-9]+)["']/g)].map((m) => m[1])),
].filter((t) =>
  [
    "Read", "Write", "Edit", "MultiEdit", "NotebookEdit", "Bash", "Glob", "Grep",
    "LS", "WebFetch", "WebSearch", "TodoWrite", "TodoRead", "Task", "Agent",
    "Skill", "AskUserQuestion", "EnterPlanMode", "ExitPlanMode", "ApplyPatch",
    "CreateWorkflow", "UpdateWorkflow", "CronCreate", "CronDelete", "CronList",
    "OffPeakCreate", "OffPeakList", "Subagent", "LSP",
  ].includes(t),
);
const toolNormalizationBlock = adapterRs.slice(
  adapterRs.indexOf("fn normalize_zcode_tool_name"),
  adapterRs.indexOf("fn normalize_zcode_tool_name") + 2500,
);
const toolAudit = zcodeToolNames.map((t) => ({
  tool: t,
  normalizedInAdapter: toolNormalizationBlock.includes(`"${t}"`),
  referencedInAdapter: adapterRs.includes(`"${t}"`),
}));

// ---------------------------------------------------------------------------
// 5. androidPlatform.ts & wsConnection.ts stubs cross-checked against UI callers
// ---------------------------------------------------------------------------
const platformTs = read(path.join(ANDROID_SHELL, "bridge/androidPlatform.ts"));
const uiFiles = walkFiles(path.join(WEB_UI, "packages/ui/src"), (f) =>
  (f.endsWith(".ts") || f.endsWith(".tsx")) && !f.endsWith(".test.ts") && !f.endsWith(".test.tsx"),
);
const uiContentMap = new Map(uiFiles.map((f) => [path.relative(WEB_UI, f).replaceAll("\\", "/"), read(f)]));

const platformStubs = [];
for (const line of platformTs.split("\n")) {
  const m = line.match(/^\s*([a-zA-Z0-9_]+)\s*:\s*(.*)/);
  if (!m) continue;
  const name = m[1];
  const rhs = m[2].trim();
  const isStub =
    rhs.includes("noopDisposer") ||
    rhs.includes("() => {}") ||
    rhs.includes("Promise.resolve(false)") ||
    rhs.includes("Promise.resolve([])") ||
    rhs.includes("Promise.resolve(null)") ||
    rhs.includes("Promise.resolve(),") ||
    rhs.includes("not_supported") ||
    rhs.includes("disabled on Android") ||
    rhs.includes("=> null");
  if (!isStub) continue;
  const callers = [];
  const callRe = new RegExp(`\\b${name}\\b`);
  for (const [rel, content] of uiContentMap) {
    if (callRe.test(content)) callers.push(rel);
  }
  platformStubs.push({ name, rhs: rhs.slice(0, 80), callerCount: callers.length, sampleCallers: callers.slice(0, 5) });
}

// Also check ALL UI calls to any channel in OFFLINE_DEFAULT_CHANNELS (services wrapped in offline fallback)
const wsConnTs = read(path.join(ANDROID_SHELL, "bridge/wsConnection.ts"));
const offlineOverrides = [...wsConnTs.matchAll(/^\s*(\w+Service)\s*:\s*safe\w+/gm)].map((m) => m[1]);
const offlineServiceUsage = offlineOverrides.map((svc) => {
  const callers = [];
  const re = new RegExp(`\\b${svc}\\b`);
  for (const [rel, content] of uiContentMap) {
    if (re.test(content)) callers.push(rel);
  }
  return { service: svc, callerCount: callers.length, sampleCallers: callers.slice(0, 5) };
});

// ---------------------------------------------------------------------------
// 6. File-level diff across shared packages vs RepoPhanTich/ZCode (v4.2.0)
// ---------------------------------------------------------------------------
const sharedPkgs = [
  "ui",
  "shared",
  "services",
  "rpc",
  "client",
  "provider",
  "session-control",
  "design-runtime",
  "model-option-map",
];
const pkgDiffs = [];
for (const pkg of sharedPkgs) {
  const upDir = path.join(UPSTREAM, "packages", pkg, "src");
  const curDir = path.join(WEB_UI, "packages", pkg, "src");
  const upFiles = new Set(
    walkFiles(upDir, (f) => !f.endsWith(".test.ts") && !f.endsWith(".test.tsx")).map((f) =>
      path.relative(upDir, f).replaceAll("\\", "/"),
    ),
  );
  const curFiles = new Set(
    walkFiles(curDir, (f) => !f.endsWith(".test.ts") && !f.endsWith(".test.tsx")).map((f) =>
      path.relative(curDir, f).replaceAll("\\", "/"),
    ),
  );
  const missing = [...upFiles].filter((f) => !curFiles.has(f));
  const added = [...curFiles].filter((f) => !upFiles.has(f));
  const modified = [];
  for (const rel of upFiles) {
    if (!curFiles.has(rel)) continue;
    const a = fs.readFileSync(path.join(upDir, rel));
    const b = fs.readFileSync(path.join(curDir, rel));
    if (!a.equals(b)) modified.push(rel);
  }
  pkgDiffs.push({
    pkg,
    upstreamFiles: upFiles.size,
    currentFiles: curFiles.size,
    missing,
    added,
    modified,
  });
}

// ---------------------------------------------------------------------------
// 7. Check ALL UI calls to `services.<x>.<method>(` on LocalCore services!
// ---------------------------------------------------------------------------
// Find every real method actually invoked by web-ui/packages/ui/src & android-shell/src!
const allFrontendFiles = [
  ...uiFiles,
  ...walkFiles(ANDROID_SHELL, (f) => f.endsWith(".ts") || f.endsWith(".tsx")),
];
const frontendText = allFrontendFiles.map((f) => read(f)).join("\n");

// Annotate missingMethods with whether web-ui actually calls them (filtering documented exclusions)
for (const ch of channelAudit) {
  if (ch.excludedReason) {
    ch.missingUsedByUi = [];
    ch.missingUnusedByUi = ch.missingMethods;
    ch.defaultOnlyUsedByUi = [];
    continue;
  }
  const activeMissing = ch.missingMethods.filter(
    (m) => !EXCLUDED_CHANNEL_METHODS.has(`${ch.channel}.${m}`),
  );
  ch.missingUsedByUi = activeMissing.filter((m) => new RegExp(`\\.${m}\\s*\\(`).test(frontendText));
  ch.missingUnusedByUi = ch.missingMethods.filter((m) => !ch.missingUsedByUi.includes(m));
  ch.defaultOnlyUsedByUi = ch.defaultOnlyMethods.filter((m) => new RegExp(`\\.${m}\\s*\\(`).test(frontendText));
}

// ---------------------------------------------------------------------------
// Output JSON report + concise summary to stdout
// ---------------------------------------------------------------------------
const report = {
  generatedAt: new Date().toISOString(),
  upstreamPath: "RepoPhanTich/ZCode (v4.2.0 @ 82a618d4)",
  summary: {
    localCoreChannels: localCoreChannels.length,
    offlineDefaultChannels: offlineChannels.length,
    v4CommandsTotal: v4Commands.length,
    v4CommandsHandled: v4Commands.length - missingV4Cmds.length,
    v4CommandsMissing: missingV4Cmds,
    channelsWithMissingUiUsedMethods: channelAudit
      .filter((c) => c.missingUsedByUi.length > 0 || c.defaultOnlyUsedByUi.length > 0)
      .map((c) => ({
        channel: c.channel,
        interfaceName: c.interfaceName,
        missingUsedByUi: c.missingUsedByUi,
        defaultOnlyUsedByUi: c.defaultOnlyUsedByUi,
        hasWildcardOk: c.hasWildcardOk,
      })),
    channelsWithWildcardOk: channelAudit
      .filter((c) => c.hasWildcardOk)
      .map((c) => ({ channel: c.channel, rustFn: c.rustFn, wildcardLine: c.wildcardLine })),
    rowKindsMissingFromAdapter: rowKindAudit.filter((r) => !r.emittedByAdapter),
    toolNamesNotNormalized: toolAudit.filter((t) => !t.normalizedInAdapter),
    pkgDiffSummary: pkgDiffs.map((p) => ({
      pkg: p.pkg,
      upstream: p.upstreamFiles,
      current: p.currentFiles,
      missingCount: p.missing.length,
      addedCount: p.added.length,
      modifiedCount: p.modified.length,
    })),
  },
  channelAudit,
  v4CmdDetails,
  rowKindAudit,
  toolAudit,
  platformStubs,
  offlineServiceUsage,
  pkgDiffs,
};

const outPath = path.join(ROOT, "scripts/zcode-parity-audit-report.json");
fs.writeFileSync(outPath, JSON.stringify(report, null, 2));

console.log("=== LAYER 1 STATIC PARITY AUDIT SUMMARY ===");
console.log(`LocalCore channels: ${report.summary.localCoreChannels}, OfflineDefault channels: ${report.summary.offlineDefaultChannels}`);
console.log(`V4 Commands: ${report.summary.v4CommandsHandled}/${report.summary.v4CommandsTotal} handled | Missing: ${JSON.stringify(report.summary.v4CommandsMissing)}`);
console.log("\n--- V4 Command Special Notes (NOOP / REJECTED / MISSING) ---");
for (const d of v4CmdDetails.filter((x) => x.note !== "handled")) {
  console.log(`  [${d.note}] ${d.cmd}`);
}
console.log("\n--- LocalCore Channels with Missing or Default-Only UI-Used Methods ---");
for (const c of report.summary.channelsWithMissingUiUsedMethods) {
  console.log(`  ${c.channel} (${c.interfaceName}): missingUsed=${JSON.stringify(c.missingUsedByUi)} defaultOnlyUsed=${JSON.stringify(c.defaultOnlyUsedByUi)} wildcardOk=${c.hasWildcardOk}`);
}
console.log("\n--- LocalCore Channels with Wildcard `_ => Ok(...)` Fallbacks ---");
for (const c of report.summary.channelsWithWildcardOk) {
  console.log(`  ${c.channel} (${c.rustFn}): ${c.wildcardLine}`);
}
console.log("\n--- V4 Row Kinds NOT Emitted by Adapter ---");
console.log(JSON.stringify(report.summary.rowKindsMissingFromAdapter, null, 2));
console.log("\n--- Package Diff Summary vs RepoPhanTich/ZCode v4.2.0 ---");
for (const p of pkgDiffs) {
  console.log(`  ${p.pkg}: up=${p.upstreamFiles} cur=${p.currentFiles} missing=${p.missing.length} added=${p.added.length} modified=${p.modified.length}`);
  if (p.missing.length > 0) console.log(`    MISSING: ${p.missing.slice(0, 10).join(", ")}${p.missing.length > 10 ? " ..." : ""}`);
}
console.log(`\nFull JSON saved to: ${outPath}`);

const strictMode = process.argv.includes("--strict");
const gapCount =
  report.summary.v4CommandsMissing.length +
  report.summary.rowKindsMissingFromAdapter.length +
  report.summary.channelsWithMissingUiUsedMethods.reduce(
    (acc, c) => acc + c.missingUsedByUi.length + c.defaultOnlyUsedByUi.length,
    0,
  );
console.log(`\nACTIVE_GAP_COUNT=${gapCount}`);
if (strictMode && gapCount > 0) {
  console.error(`STRICT PARITY GATE FAILED: ${gapCount} active gap(s) remain!`);
  process.exit(1);
}
