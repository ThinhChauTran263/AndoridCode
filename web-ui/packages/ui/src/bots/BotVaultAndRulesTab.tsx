/**
 * Wave C-3 Surpass-GrokBot Profile Tabs:
 * 1. `SafetyVaultRulesTabView`:
 *    - Approval Mode (Auto-Review / Normal / Run Everything w/ expiry warning)
 *    - Outbound Draft-Before-Send & Peer Messaging & Hidden & Bubble Color toggles
 *    - Custom Policy Rules (`Ask first` ALWAYS beats `Allow auto`)
 *    - Mediated Secret Vault (Bot NEVER sees secret values — exact HTTPS origin + placement)
 *    - Developer Mode / Audit Log CSV & JSON Exporter
 * 2. `SkillsAndTeachTabView`:
 *    - On-device `SKILL.md` library editor (create, edit, share across Bots)
 *    - Teach a Task recorder (Accessibility UI recording on Android + manual step builder -> `SKILL.md`)
 */
import { useState } from "react";
import {
  BookOpen,
  Download,
  EyeOff,
  FileCode2,
  FileText,
  KeyRound,
  Lock,
  Plus,
  Radio,
  Shield,
  ShieldCheck,
  Square,
  Trash2,
  Volume2,
} from "lucide-react";
import { BotModelChipIcon } from "./BotCustomIcons.js";
import {
  BotEffortSlider,
  buildRealBotModelSelectOptions,
  resolveBotModelSelection,
} from "./BotModelEffortPicker.js";
import {
  botsApi,
  type AvailableModelOption,
  type BotDetailResponse,
} from "./botsRpc.js";

function downloadText(filename: string, text: string, mime: string) {
  const blob = new Blob([text], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

import {
  BOT_VOICE_LANGUAGES,
  BOT_VOICE_PERSONAS,
  BOT_VOICE_SPEED_OPTIONS,
  loadBotVoicePrefs,
  saveBotVoicePrefs,
} from "./botVoiceEngine.js";
import { BotCustomSelect } from "./BotCustomSelect.js";

export function ModelBudgetVoiceCard({
  detail,
  models,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  models: AvailableModelOption[];
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot } = detail;
  const initialVoice = loadBotVoicePrefs(bot.id, {
    voiceLocale: bot.voiceLocale,
    voiceRate: bot.voiceRate,
  });
  const [modelOverride, setModelOverride] = useState(bot.modelOverride);
  const [effortLevel, setEffortLevel] = useState(bot.effortLevel || "");
  const [budgetUsd, setBudgetUsd] = useState(String(bot.budgetDailyUsd ?? 0));
  const [voiceId, setVoiceId] = useState(initialVoice.voiceId);
  const [voiceLocale, setVoiceLocale] = useState(initialVoice.language);
  const [voiceRate, setVoiceRate] = useState(initialVoice.speed);
  const [sectionName, setSectionName] = useState(bot.sectionName ?? "");
  const [busy, setBusy] = useState(false);

  const syntheticCatalog = {
    models,
    defaultTarget:
      models.find((m) => !m.isAuto && m.isDefaultModel) ??
      models.find((m) => !m.isAuto) ??
      null,
  };
  const resolvedModel = resolveBotModelSelection(syntheticCatalog, modelOverride);
  const modelSelectOptions = buildRealBotModelSelectOptions(syntheticCatalog);

  const handleSave = async () => {
    setBusy(true);
    try {
      saveBotVoicePrefs(bot.id, {
        voiceId,
        speed: voiceRate,
        language: voiceLocale,
      });
      await botsApi.update({ botId: bot.id, modelOverride, effortLevel });
      const next = await botsApi.updateSurpassSettings({
        botId: bot.id,
        budgetDailyUsd: Number.parseFloat(budgetUsd) || 0,
        voiceLocale,
        voiceRate,
        sectionName,
      });
      onDetailChange(next);
      onNotify("Saved model, budget & voice settings");
    } catch (e) {
      onNotify(e instanceof Error ? e.message : "Failed to save settings");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="rounded-2xl border border-primary/35 bg-card p-4 space-y-3" data-testid="bot-model-voice-card">
      <div className="flex items-center justify-between">
        <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
          <BotModelChipIcon className="size-4 text-primary" />
          Model, Budget & Voice
        </span>
        <span className="rounded-full bg-primary/12 px-2 py-0.5 text-[10px] font-semibold text-primary">
          Per-Bot
        </span>
      </div>

      <div className="space-y-2.5">
        <div className="space-y-1">
          <label className="text-xs font-semibold text-foreground-subtle">
            Model override for this bot
          </label>
          <BotCustomSelect
            ariaLabel="Model override for this bot"
            title="Choose Model"
            testId="bot-model-override-select"
            value={modelOverride}
            onChange={(nextVal) => {
              setModelOverride(nextVal);
              if (effortLevel) {
                const nextRes = resolveBotModelSelection(syntheticCatalog, nextVal);
                if (!nextRes.effortLevels.some((l) => l.toLowerCase() === effortLevel.toLowerCase())) {
                  setEffortLevel("");
                }
              }
            }}
            options={modelSelectOptions}
          />
        </div>
        {resolvedModel.effortLevels.length > 0 ? (
          <div className="rounded-xl border border-border/60 bg-background/60 px-3 py-2.5">
            <BotEffortSlider
              effortLevels={resolvedModel.effortLevels}
              value={effortLevel}
              modelName={resolvedModel.displayModelName}
              onChange={setEffortLevel}
              testId="bot-vault-effort-slider"
            />
          </div>
        ) : null}
      </div>

      <div className="grid grid-cols-2 gap-2">
        <div>
          <label className="text-[11px] font-semibold text-foreground-subtle">
            Daily budget (USD · 0 = unlimited)
          </label>
          <input
            type="number"
            min="0"
            step="0.5"
            value={budgetUsd}
            onChange={(e) => setBudgetUsd(e.target.value)}
            className="mt-1 w-full rounded-xl border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground"
          />
          <div className="mt-0.5 text-[10px] text-foreground-subtle" data-testid="bot-budget-vnd-preview">
            {Number.parseFloat(budgetUsd) > 0
              ? `Cap: $${(Number.parseFloat(budgetUsd) || 0).toFixed(2)} / day (~${Math.round((Number.parseFloat(budgetUsd) || 0) * 25450).toLocaleString("vi-VN")} ₫)`
              : "No daily spend cap (0 ₫)"}
          </div>
        </div>
        <div>
          <label className="text-[11px] font-semibold text-foreground-subtle">
            Section
          </label>
          <input
            type="text"
            value={sectionName}
            onChange={(e) => setSectionName(e.target.value)}
            placeholder="e.g., Work, Personal..."
            className="mt-1 w-full rounded-xl border border-border/80 bg-background px-2.5 py-1.5 text-xs text-foreground"
          />
        </div>
      </div>

      <div className="space-y-2 rounded-xl border border-border/70 bg-background/60 p-3">
        <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
          <Volume2 className="size-3.5 text-primary" />
          Voice chat
        </div>
        <div className="grid grid-cols-3 gap-2">
          <div>
            <label className="text-[11px] font-medium text-foreground-subtle">Voice</label>
            <BotCustomSelect
              ariaLabel="Voice persona"
              title="Voice persona"
              variant="compact"
              className="mt-1 w-full"
              value={voiceId}
              onChange={setVoiceId}
              options={BOT_VOICE_PERSONAS.map((p) => ({
                value: p.id,
                label: p.label,
                description: p.tagline,
              }))}
            />
          </div>
          <div>
            <label className="text-[11px] font-medium text-foreground-subtle">Speed</label>
            <BotCustomSelect
              ariaLabel="Voice speed"
              title="Voice speed"
              variant="compact"
              className="mt-1 w-full"
              value={String(voiceRate)}
              onChange={(v) => setVoiceRate(Number.parseFloat(v))}
              options={BOT_VOICE_SPEED_OPTIONS.map((opt) => ({
                value: String(opt.value),
                label: opt.label,
              }))}
            />
          </div>
          <div>
            <label className="text-[11px] font-medium text-foreground-subtle">Language</label>
            <BotCustomSelect
              ariaLabel="Voice language"
              title="Voice language"
              variant="compact"
              className="mt-1 w-full"
              searchable
              value={voiceLocale}
              onChange={setVoiceLocale}
              options={BOT_VOICE_LANGUAGES.map((l) => ({
                value: l.code,
                label: l.label,
              }))}
            />
          </div>
        </div>
      </div>

      <button
        type="button"
        disabled={busy}
        onClick={() => void handleSave()}
        data-testid="bot-model-voice-save"
        className="w-full rounded-full bg-primary py-2 text-xs font-semibold text-primary-foreground"
      >
        {busy ? "Saving..." : "Save Model, Budget & Voice"}
      </button>
    </div>
  );
}

export function SafetyVaultRulesTabView({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot } = detail;
  const [busy, setBusy] = useState(false);

  // New custom rule state
  const [ruleEffect, setRuleEffect] = useState<"ask_first" | "allow_auto" | "deny">("ask_first");
  const [ruleText, setRuleText] = useState("");
  const [ruleTool, setRuleTool] = useState("");
  const [ruleDomain, setRuleDomain] = useState("");

  // New mediated vault item state
  const [vaultLabel, setVaultLabel] = useState("");
  const [vaultHint, setVaultHint] = useState("");
  const [vaultOrigin, setVaultOrigin] = useState("https://");
  const [vaultPlacement, setVaultPlacement] = useState<"bearer" | "header">("bearer");
  const [vaultHeader, setVaultHeader] = useState("X-Api-Key");
  const [vaultSecret, setVaultSecret] = useState("");
  const [vaultBiometric, setVaultBiometric] = useState(false);

  // Audit log inspector
  const [auditCount, setAuditCount] = useState<number | null>(null);

  const toggleSetting = async (patch: Record<string, unknown>, label: string) => {
    setBusy(true);
    try {
      const next = await botsApi.updateSurpassSettings({ botId: bot.id, ...patch });
      onDetailChange(next);
      onNotify(label);
    } finally {
      setBusy(false);
    }
  };

  const handleAddRule = async () => {
    if (!ruleText.trim()) return;
    setBusy(true);
    try {
      await botsApi.upsertCustomRule({
        botId: bot.id,
        effect: ruleEffect,
        naturalRule: ruleText.trim(),
        toolPattern: ruleTool.trim(),
        domainPattern: ruleDomain.trim(),
      });
      setRuleText("");
      setRuleTool("");
      setRuleDomain("");
      onDetailChange(await botsApi.get(bot.id));
      onNotify("Added custom rule (Ask first always overrides Allow auto)");
    } finally {
      setBusy(false);
    }
  };

  const handleSaveVault = async () => {
    if (!vaultLabel.trim()) return;
    setBusy(true);
    try {
      await botsApi.saveVaultItem({
        label: vaultLabel.trim(),
        kind: "api_key",
        hint: vaultHint.trim(),
        allowedOrigin: vaultOrigin.trim() === "https://" ? "" : vaultOrigin.trim(),
        placementType: vaultPlacement,
        placementHeader: vaultPlacement === "header" ? vaultHeader.trim() : "",
        secretValue: vaultSecret,
        botScopeId: bot.id,
        needsBiometric: vaultBiometric,
      });
      setVaultLabel("");
      setVaultHint("");
      setVaultSecret("");
      onDetailChange(await botsApi.get(bot.id));
      onNotify("Saved secret to Android Keystore Vault (hidden from bot)");
    } catch (e) {
      onNotify(e instanceof Error ? e.message : "Failed to save secret");
    } finally {
      setBusy(false);
    }
  };

  const handleExportAudit = async () => {
    const res = await botsApi.exportAuditLog(200);
    setAuditCount(res.count);
    let copied = false;
    try {
      await navigator.clipboard?.writeText(res.csv);
      copied = true;
    } catch {
      // clipboard optional
    }
    try {
      downloadText(`androidcode-audit-${bot.botKey}.csv`, res.csv, "text/csv;charset=utf-8");
    } catch {
      // ignore WebView blob download fallback
    }
    onNotify(
      copied
        ? `Exported ${res.count} audit entries (copied to clipboard)`
        : `Exported ${res.count} audit log entries (CSV)`,
    );
  };

  return (
    <div className="space-y-4" data-testid="bots-safety-vault-tab">
      {/* Approval Mode & Toggles */}
      <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
        <div className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
          <ShieldCheck className="size-4 text-emerald-500" />
          Auto-Review & Bot Boundaries
        </div>
        <div className="grid grid-cols-3 gap-1.5">
          {(
            [
              ["normal", "Ask before changes"],
              ["auto_review", "Autonomous mode"],
              ["run_everything", "Full access"],
            ] as const
          ).map(([mode, label]) => (
            <button
              key={mode}
              type="button"
              disabled={busy}
              onClick={() =>
                void toggleSetting(
                  { approvalMode: mode },
                  `Permission mode set to ${label}`,
                )
              }
              className={`rounded-xl border px-2 py-2 text-[11px] font-semibold transition-colors ${
                (bot.approvalMode ?? "auto_review") === mode
                  ? "border-violet-500/40 bg-violet-600/12 text-violet-700 dark:bg-violet-500/20 dark:text-violet-200"
                  : "border-border/70 bg-background text-foreground-subtle"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="space-y-2 pt-1 text-xs">
          {[
            {
              key: "draftsEnabled",
              val: bot.draftsEnabled ?? true,
              title: "Require draft cards before sending messages",
              sub: "Review and edit Email, Zalo, or Telegram drafts before sending.",
            },
            {
              key: "allowPeerMessaging",
              val: bot.allowPeerMessaging ?? true,
              title: "Allow bot-to-bot messaging (20-turn cap)",
              sub: "Turn off to prevent this bot from messaging other bots.",
            },
            {
              key: "readSharedMemory",
              val: bot.readSharedMemory ?? true,
              title: "Read Shared User Memory",
              sub: "Turn off to isolate this bot from your global profile.",
            },
            {
              key: "bubbleThemeColor",
              val: bot.bubbleThemeColor ?? true,
              title: "Tint chat bubbles to bot color",
              sub: "Match your outgoing bubbles to this bot's accent color.",
            },
            {
              key: "hidden",
              val: bot.hidden ?? false,
              title: "Hide in Hidden Bots",
              sub: "Keep your main list tidy without deleting data.",
            },
          ].map((row) => (
            <label
              key={row.key}
              className="flex items-center justify-between gap-3 rounded-xl bg-surface/60 px-3 py-2"
            >
              <div>
                <div className="font-semibold text-foreground">{row.title}</div>
                <div className="text-[11px] text-foreground-subtle">{row.sub}</div>
              </div>
              <input
                type="checkbox"
                checked={row.val}
                onChange={(e) =>
                  void toggleSetting({ [row.key]: e.target.checked }, "Updated bot settings")
                }
                className="size-4 accent-primary"
              />
            </label>
          ))}
        </div>
      </div>

      {/* Custom Rules (Ask first > Allow automatically) */}
      <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-3">
        <div className="flex items-center justify-between">
          <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
            <Shield className="size-4 text-amber-500" />
            Custom Rules
          </span>
          <span className="text-[10.5px] text-amber-500 font-semibold">Ask first always wins</span>
        </div>

        <div className="space-y-2">
          <div className="flex gap-1.5">
            <BotCustomSelect
              ariaLabel="Rule effect"
              title="Policy rule effect"
              variant="compact"
              className="shrink-0"
              value={ruleEffect}
              onChange={(v) => setRuleEffect(v as "ask_first" | "allow_auto" | "deny")}
              options={[
                { value: "ask_first", label: "Ask first", description: "Prompt owner before executing" },
                { value: "allow_auto", label: "Allow auto", description: "Run without asking" },
                { value: "deny", label: "Always deny", description: "Block automatically" },
              ]}
            />
            <input
              type="text"
              value={ruleText}
              onChange={(e) => setRuleText(e.target.value)}
              placeholder="e.g., Never message my boss after 10 PM..."
              className="flex-1 rounded-xl border border-border bg-background px-3 py-2 text-xs text-foreground outline-none"
            />
          </div>
          <div className="grid grid-cols-2 gap-2">
            <input
              type="text"
              value={ruleTool}
              onChange={(e) => setRuleTool(e.target.value)}
              placeholder="Tool filter (e.g., gmail, calendar)"
              className="rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
            />
            <input
              type="text"
              value={ruleDomain}
              onChange={(e) => setRuleDomain(e.target.value)}
              placeholder="Domain filter (e.g., github.com)"
              className="rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground outline-none"
            />
          </div>
          <button
            type="button"
            disabled={!ruleText.trim() || busy}
            onClick={() => void handleAddRule()}
            data-testid="bots-custom-rule-add"
            className="w-full rounded-full bg-violet-600 py-2 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
          >
            + Add Policy Rule
          </button>
        </div>

        <div className="space-y-1.5">
          {(detail.customRules ?? []).map((r) => (
            <div
              key={r.id}
              className="flex items-center justify-between gap-2 rounded-xl border border-border/60 bg-background/70 px-3 py-2 text-xs"
            >
              <div className="min-w-0 flex-1">
                <span
                  className={`mr-1.5 rounded-full px-2 py-0.5 text-[10px] font-bold ${
                    r.effect === "deny"
                      ? "bg-red-500/15 text-red-500"
                      : r.effect === "ask_first"
                        ? "bg-amber-500/15 text-amber-500"
                        : "bg-emerald-500/15 text-emerald-500"
                  }`}
                >
                  {r.effect}
                </span>
                <span className="text-foreground">{r.naturalRule}</span>
              </div>
              <button
                type="button"
                onClick={async () => {
                  await botsApi.deleteCustomRule(r.id, bot.id);
                  onDetailChange(await botsApi.get(bot.id));
                }}
                className="text-foreground-subtle hover:text-red-500"
              >
                <Trash2 className="size-3.5" />
              </button>
            </div>
          ))}
        </div>
      </div>

      {/* Mediated Secret Vault */}
      <div className="rounded-2xl border border-violet-500/35 bg-card p-4 space-y-3">
        <div className="flex items-center justify-between">
          <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
            <KeyRound className="size-4 text-violet-500" />
            Mediated Secret Vault (Keystore)
          </span>
          <span className="inline-flex items-center gap-1 rounded-full bg-violet-500/12 px-2 py-0.5 text-[10px] font-semibold text-violet-500">
            <EyeOff className="size-2.5" /> Hidden from bot
          </span>
        </div>
        <p className="text-[11px] text-foreground-subtle leading-relaxed">
          Store write-only API keys in Android Keystore locked to an exact HTTPS origin. The Rust core injects the header on request — the LLM never sees the secret.
        </p>

        <div className="space-y-2">
          <div className="grid grid-cols-2 gap-2">
            <input
              type="text"
              value={vaultLabel}
              onChange={(e) => setVaultLabel(e.target.value)}
              placeholder="Secret name (e.g., GITHUB_TOKEN)"
              className="rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
            />
            <input
              type="password"
              value={vaultSecret}
              onChange={(e) => setVaultSecret(e.target.value)}
              placeholder="Secret value (write-only)"
              className="rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
            />
          </div>
          <input
            type="text"
            value={vaultOrigin}
            onChange={(e) => setVaultOrigin(e.target.value)}
            placeholder="Allowed HTTPS origin (e.g., https://api.github.com)"
            className="w-full rounded-xl border border-border bg-background px-2.5 py-1.5 font-mono text-xs text-foreground"
          />
          <div className="grid grid-cols-2 gap-2">
            <BotCustomSelect
              ariaLabel="Vault secret placement"
              title="HTTP credential placement"
              variant="compact"
              className="w-full"
              value={vaultPlacement}
              onChange={(v) => setVaultPlacement(v as "bearer" | "header")}
              options={[
                { value: "bearer", label: "Authorization: Bearer" },
                { value: "header", label: "Custom HTTP Header" },
              ]}
            />
            {vaultPlacement === "header" ? (
              <input
                type="text"
                value={vaultHeader}
                onChange={(e) => setVaultHeader(e.target.value)}
                placeholder="X-Api-Key"
                className="rounded-xl border border-border bg-background px-2.5 py-1.5 font-mono text-xs text-foreground"
              />
            ) : (
              <input
                type="text"
                value={vaultHint}
                onChange={(e) => setVaultHint(e.target.value)}
                placeholder="Hint on when the bot should use this..."
                className="rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
              />
            )}
          </div>
          <div className="flex items-center justify-between">
            <label className="inline-flex items-center gap-1.5 text-xs text-foreground-subtle">
              <input
                type="checkbox"
                checked={vaultBiometric}
                onChange={(e) => setVaultBiometric(e.target.checked)}
                className="size-3.5 accent-violet-500"
              />
              <Lock className="size-3" /> Require biometric
            </label>
            <button
              type="button"
              disabled={!vaultLabel.trim() || busy}
              onClick={() => void handleSaveVault()}
              data-testid="bots-vault-save-btn"
              className="inline-flex items-center gap-1 rounded-full bg-violet-600 px-3.5 py-1.5 text-xs font-semibold text-white"
            >
              <Plus className="size-3" /> Save to Vault
            </button>
          </div>
        </div>

        <div className="space-y-1.5">
          {(detail.vaultItems ?? []).map((v) => (
            <div
              key={v.id}
              className="flex items-center justify-between gap-2 rounded-xl border border-border/60 bg-background/70 px-3 py-2 text-xs"
            >
              <div className="min-w-0">
                <div className="font-semibold text-foreground">
                  {v.label}{" "}
                  <span className="font-mono text-[10px] text-emerald-500">
                    {v.hasSecret ? "● Keystore" : "○ Hint only"}
                  </span>
                </div>
                <div className="truncate font-mono text-[10.5px] text-foreground-subtle">
                  {v.allowedOrigin || "No origin locked"} · {v.placementType}
                  {v.hint ? ` · ${v.hint}` : ""}
                </div>
              </div>
              <button
                type="button"
                onClick={async () => {
                  await botsApi.deleteVaultItem(v.id, bot.id);
                  onDetailChange(await botsApi.get(bot.id));
                }}
                className="text-foreground-subtle hover:text-red-500"
              >
                <Trash2 className="size-3.5" />
              </button>
            </div>
          ))}
        </div>
      </div>

      {/* Developer Mode & Audit Log Export */}
      <div className="rounded-2xl border border-border/80 bg-card p-4 flex items-center justify-between gap-3">
        <div>
          <div className="flex items-center gap-1.5 text-xs font-bold text-foreground">
            <FileText className="size-3.5 text-primary" />
            Audit Log & MCP Inspector
          </div>
          <div className="text-[11px] text-foreground-subtle">
            All tool calls are logged locally with secrets redacted.
            {auditCount !== null ? ` Exported ${auditCount} entries.` : ""}
          </div>
        </div>
        <button
          type="button"
          onClick={() => void handleExportAudit()}
          className="inline-flex shrink-0 items-center gap-1 rounded-full bg-surface px-3 py-1.5 text-xs font-semibold text-foreground"
        >
          <Download className="size-3.5" /> Export CSV
        </button>
      </div>
    </div>
  );
}

export function SkillsAndTeachTabView({
  detail,
  onDetailChange,
  onNotify,
}: {
  detail: BotDetailResponse;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotify: (msg: string) => void;
}) {
  const { bot } = detail;
  const [skillName, setSkillName] = useState("");
  const [skillDesc, setSkillDesc] = useState("");
  const [skillMd, setSkillMd] = useState(
    "---\nname: my-skill\ndescription: Standard workflow\n---\n\n## Steps\n1. Check inputs\n2. Confirm before sending\n",
  );
  const [shared, setShared] = useState(true);

  // Teach a Task Recorder state
  const [recording, setRecording] = useState(false);
  const [teachName, setTeachName] = useState("");
  const [teachSteps, setTeachSteps] = useState<
    Array<{ action: string; packageName: string; targetText: string; value: string; tsMs: number }>
  >([]);
  const [manualStepText, setManualStepText] = useState("");

  const handleSaveSkill = async () => {
    if (!skillName.trim()) return;
    await botsApi.saveSkill({
      botId: bot.id,
      name: skillName.trim(),
      description: skillDesc.trim(),
      markdown: skillMd,
      shared,
      source: "manual",
    });
    setSkillName("");
    setSkillDesc("");
    onDetailChange(await botsApi.get(bot.id));
    onNotify("Saved on-device SKILL.md");
  };

  const handleToggleRecord = async () => {
    if (!recording) {
      const res = await botsApi.teachRecordControl("start");
      setRecording(true);
      onNotify(
        res.manualFallback
          ? res.message ?? "Manual recording mode active"
          : "Recording Android Accessibility actions (banking & OTP apps auto-blocked)",
      );
    } else {
      const res = await botsApi.teachRecordControl("stop");
      setRecording(false);
      if (res.steps && res.steps.length > 0) {
        setTeachSteps((prev) => [...prev, ...(res.steps ?? [])]);
      }
      onNotify(`Recording stopped — captured ${res.steps?.length ?? 0} actions`);
    }
  };

  const handleSaveTaughtSkill = async () => {
    if (!teachName.trim()) return;
    await botsApi.saveTaughtSkill({
      botId: bot.id,
      name: teachName.trim(),
      description: `Taught from ${teachSteps.length} on-device steps`,
      steps: teachSteps,
      shared: true,
    });
    setTeachName("");
    setTeachSteps([]);
    onDetailChange(await botsApi.get(bot.id));
    onNotify("Created SKILL.md from Teach a Task");
  };

  return (
    <div className="space-y-4" data-testid="bots-skills-teach-tab">
      {/* Teach a Task Recorder */}
      <div className="rounded-2xl border border-primary/40 bg-card p-4 space-y-3">
        <div className="flex items-center justify-between">
          <span className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
            <Radio className={`size-4 ${recording ? "animate-pulse text-red-500" : "text-primary"}`} />
            Teach a Task
          </span>
          <button
            type="button"
            onClick={() => void handleToggleRecord()}
            className={`inline-flex items-center gap-1 rounded-full px-3 py-1 text-xs font-semibold text-white ${
              recording ? "bg-red-500" : "bg-primary"
            }`}
          >
            {recording ? <Square className="size-3" /> : <Radio className="size-3" />}
            {recording ? "Stop" : "Record"}
          </button>
        </div>
        <p className="text-[11px] text-foreground-subtle">
          Record Android app interactions (via Accessibility) or add steps to generate a reusable{" "}
          <code className="font-mono">SKILL.md</code>.
        </p>

        <div className="flex gap-2">
          <input
            type="text"
            value={manualStepText}
            onChange={(e) => setManualStepText(e.target.value)}
            placeholder="Add manual step (e.g., Open Gmail -> Check unread invoices)"
            className="flex-1 rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
          />
          <button
            type="button"
            onClick={() => {
              if (!manualStepText.trim()) return;
              setTeachSteps((prev) => [
                ...prev,
                {
                  action: "note",
                  packageName: "",
                  targetText: manualStepText.trim(),
                  value: "",
                  tsMs: Date.now(),
                },
              ]);
              setManualStepText("");
            }}
            className="rounded-xl bg-surface px-3 py-1.5 text-xs font-semibold text-foreground"
          >
            + Step
          </button>
        </div>

        {teachSteps.length > 0 ? (
          <div className="space-y-1.5 rounded-xl bg-surface/60 p-2.5 text-xs">
            {teachSteps.map((st, idx) => (
              <div key={idx} className="text-foreground">
                {idx + 1}. <span className="font-mono text-[10px] text-primary">[{st.action}]</span>{" "}
                {st.targetText} {st.value}
              </div>
            ))}
            <div className="flex gap-2 pt-2">
              <input
                type="text"
                value={teachName}
                onChange={(e) => setTeachName(e.target.value)}
                placeholder="Skill name..."
                className="flex-1 rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
              />
              <button
                type="button"
                disabled={!teachName.trim()}
                onClick={() => void handleSaveTaughtSkill()}
                className="rounded-full bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-white"
              >
                Create SKILL.md
              </button>
            </div>
          </div>
        ) : null}
      </div>

      {/* On-Device SKILL.md Editor */}
      <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-2.5">
        <div className="flex items-center gap-1.5 text-sm font-semibold text-foreground">
          <FileCode2 className="size-4 text-violet-500" />
          On-Device SKILL.md Editor
        </div>
        <div className="grid grid-cols-2 gap-2">
          <input
            type="text"
            value={skillName}
            onChange={(e) => setSkillName(e.target.value)}
            placeholder="Skill name (e.g., Daily Inbox Triage)"
            className="rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
          />
          <input
            type="text"
            value={skillDesc}
            onChange={(e) => setSkillDesc(e.target.value)}
            placeholder="Short description"
            className="rounded-xl border border-border bg-background px-2.5 py-1.5 text-xs text-foreground"
          />
        </div>
        <textarea
          rows={5}
          value={skillMd}
          onChange={(e) => setSkillMd(e.target.value)}
          className="w-full rounded-xl border border-border bg-background p-2.5 font-mono text-xs text-foreground outline-none"
        />
        <div className="flex items-center justify-between">
          <label className="inline-flex items-center gap-1.5 text-xs text-foreground-subtle">
            <input
              type="checkbox"
              checked={shared}
              onChange={(e) => setShared(e.target.checked)}
              className="size-3.5 accent-primary"
            />
            Share across all bots
          </label>
          <button
            type="button"
            disabled={!skillName.trim()}
            onClick={() => void handleSaveSkill()}
            className="rounded-full bg-violet-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
          >
            Save SKILL.md
          </button>
        </div>
      </div>

      {/* Existing Skills List */}
      <div className="space-y-2">
        {(detail.skills ?? []).map((sk) => (
          <div
            key={sk.id}
            className="rounded-2xl border border-border/70 bg-card p-3 space-y-1"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-1.5 text-xs font-bold text-foreground">
                <BookOpen className="size-3.5 text-primary" />
                {sk.name}
                <span className="rounded-full bg-surface px-2 py-0.5 text-[10px] font-medium text-foreground-subtle">
                  {sk.source} {sk.shared ? "· Shared" : "· Bot only"}
                </span>
              </div>
              <button
                type="button"
                onClick={async () => {
                  await botsApi.deleteSkill(sk.id, bot.id);
                  onDetailChange(await botsApi.get(bot.id));
                }}
                className="text-foreground-subtle hover:text-red-500"
              >
                <Trash2 className="size-3.5" />
              </button>
            </div>
            {sk.description ? (
              <p className="text-[11px] text-foreground-subtle">{sk.description}</p>
            ) : null}
          </div>
        ))}
      </div>
    </div>
  );
}
