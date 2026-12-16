#!/usr/bin/env node
/**
 * Extracts the exact live JS generator from AndroidCode-Avatar-Production-Bible.html
 * and evaluates 10,000 deterministic test cases into a golden TSV for Kotlin JUnit parity testing.
 */
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..', '..');
const htmlPath = path.join(repoRoot, 'AndroidCode-Avatar-Production-Bible.html');
const outPath = path.join(repoRoot, 'avatars', 'compose', 'src', 'test', 'resources', 'js_golden_10000.tsv');

const html = fs.readFileSync(htmlPath, 'utf8');
const match = html.match(/<script[^>]*>([\s\S]*?)<\/script>/);
if (!match) {
  throw new Error('Could not find <script> block in AndroidCode-Avatar-Production-Bible.html');
}

// Execute the Bible HTML script in a minimal sandbox capturing window.DH
const sandbox = {
  window: { addEventListener: () => {} },
  document: { getElementById: () => null, querySelectorAll: () => [], body: { classList: { toggle: () => {} } } },
  TextEncoder,
  BigInt,
  Math,
  Number,
  String,
  Array,
};
vm.createContext(sandbox);
vm.runInContext(match[1], sandbox);

const DH = sandbox.window.DH;
if (!DH || typeof DH.gen !== 'function') {
  throw new Error('Bible HTML did not expose window.DH.gen');
}

const rolesPool = [
  'coder', 'backend', 'developer', 'reviewer', 'code review', 'qa', 'tester', 'test-runner',
  'security', 'guardrail', 'deployer', 'release', 'ci-cd', 'planner', 'pm', 'product', 'manager',
  'researcher', 'research', 'frontend', 'ui', 'architect', 'subagent', 'worker', 'monitor',
  'devops', 'observability', 'lead', 'orchestrator', '  Security  ', 'FRONTEND-UI',
  'bảo mật', 'lập trình viên', '', 'custom-agent', 'sql-migrator', 'docs-writer',
];
const reposPool = [
  'androidcode', 'payments-api', 'mobile-shell', 'đội-hình-vn', '', 'repo-alpha', 'repo-beta', 'core/rust',
];

const lines = ['role\tpromptHash\trepo\tid\tseedHex\tfigure\tpalette\tpattern\tnumber\taccessory\tbase\tcaptain'];

for (let i = 0; i < 10000; i++) {
  const role = rolesPool[i % rolesPool.length];
  const promptHash = DH.fnv(`prompt-seed-${i}-vi-tiếng-việt`).toString(16);
  const repo = reposPool[(i * 7 + (i >> 4)) % reposPool.length];
  const id = `bot-${i}`;
  const p = DH.gen({ role, promptHash, repo, id });
  const numStr = p.number === null || p.number === undefined ? 'null' : String(p.number);
  lines.push([
    role,
    promptHash,
    repo,
    id,
    p.seed.toString(16),
    p.figure,
    String(p.palette),
    p.pattern,
    numStr,
    p.accessory,
    String(p.base),
    String(p.captain),
  ].join('\t'));
}

fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, lines.join('\n') + '\n', 'utf8');
console.log(`Wrote ${lines.length - 1} golden JS vectors -> ${outPath}`);
