/**
 * Real, End-to-End Functional In-Chat Interactive Forms & Step Traces
 * Modeled after `AndroidCode-GrokBot-Chat-Hieu-ung.html`, `AndroidCode-GrokBot-UI-Clone.html`,
 * ZCode `AskUserQuestion`, and KiroCrew interactive cards (User Images 3, 6, 8, 10):
 *
 * 1. `BotQuestionFormCard`:
 *    - Single-step OR Multi-step interactive question card (`A/B/C/D` lettered rows,
 *      single-select OR multi-select "Choose all that apply", custom free-text input,
 *      progress dots `• • •`, `Back` / `Skip` / `Next` / `Submit`)
 *    - Persists answered state so cards stay settled, and submits real structured answers
 *      directly back to the Bot to continue the workflow!
 * 2. `BotApprovalPermissionCard`:
 *    - Sleek Grok Bot permission card (`Use Google Calendar?` + `Details` expandable payload
 *      + `Don't allow` + `Always allow` + `Allow`)
 *    - Wired directly to `botsApi.resolveHeldOffer`, `botsApi.applyChangeCard`,
 *      `botsApi.addCustomRule` ("Always allow"), and Bot replies!
 * 3. `BotToolStepsCard`:
 *    - Collapsible `"Did N steps"` card with spring `grid-template-rows` accordion,
 *      green checkmarks, spinner morph, reasoning trace & one-tap Copy!
 * 4. `BotSecretVaultFormCard`:
 *    - Masked secret input (eye toggle + HTTPS origin + Bearer/Header placement)
 *      wired directly to AndroidCode's real Mediated Secret Vault (`botsApi.addVaultItem`)
 *      so secrets NEVER leak to LLM plaintext!
 * 5. `BotStructuredFieldsFormCard`:
 *    - Login / OTP / Address / Contact / Structured multi-field form with real validation
 *      and direct submission back to the Bot or Vault!
 * 6. `BotActivityStatusLine`:
 *    - Living 22px synced `<BotMascotAvatar>` + vertical-rolling silk shimmer label
 *      + live elapsed seconds (`Thinking it through… · 4s` / `Needs your input… · 6s`)!
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  AlertCircle,
  Calendar,
  Check,
  ChevronDown,
  Copy,
  CreditCard,
  Eye,
  EyeOff,
  FileText,
  Globe,
  KeyRound,
  Lock,
  Mail,
  Monitor,
  Send,
  Shield,
  Terminal,
  Undo2,
  X,
} from "lucide-react";
import {
  ConnectorBrandGlyph,
  resolveConnectorBrandKey,
} from "../settings/ConnectorBrandIcons.js";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { BotSkillsIcon, SoulPersonaIcon } from "./BotCustomIcons.js";
import { BotCustomSelect } from "./BotCustomSelect.js";
import {
  botsApi,
  type BotDetailResponse,
  type BotSummary,
} from "./botsRpc.js";
import {
  BOT_STATUS_PHRASES,
  pickBotStatusPhrase,
  setBotEmotion,
  type BotExpressionState,
} from "./botEmotionStore.js";
import { botSprings } from "./motionTokens.js";
import "./botChatEffects.css";

// ── Shared Structured Markdown Parser Helpers ────────────────────────────────

export interface QuestionOptionItem {
  label: string;
  description?: string;
}

export interface QuestionStepSpec {
  question: string;
  multiSelect?: boolean;
  allowCustom?: boolean;
  options: QuestionOptionItem[];
}

export interface ParsedQuestionForm {
  id: string;
  steps: QuestionStepSpec[];
}

export interface ParsedApprovalForm {
  id: string;
  title: string;
  description: string;
  toolName?: string;
  connectorId?: string;
  icon?: "calendar" | "mail" | "shield" | "tool";
  details?: Record<string, unknown> | string;
}

export interface ParsedSecretForm {
  id: string;
  title: string;
  description?: string;
  envName?: string;
  origin?: string;
  placement?: "bearer" | "header";
  headerName?: string;
}

export interface StructuredFieldItem {
  name: string;
  label: string;
  type?: "text" | "email" | "password" | "otp" | "textarea" | "select";
  placeholder?: string;
  required?: boolean;
  options?: string[];
}

export interface ParsedFieldsForm {
  id: string;
  kind?: "login" | "otp" | "address" | "card" | "form";
  title: string;
  description?: string;
  submitLabel?: string;
  fields: StructuredFieldItem[];
}

export interface ParsedEmailDraftForm {
  id: string;
  channel: "email" | "x" | "message";
  xMode?: "post" | "reply" | "dm";
  replyTo?: string;
  subject?: string;
  from?: string;
  to?: string;
  cc?: string;
  body: string;
  signature?: string;
}

export interface ParsedBankCardForm {
  id: string;
  title: string;
  description?: string;
  cardholderPlaceholder?: string;
}

export interface ExtractedFormsBundle {
  questions: ParsedQuestionForm[];
  approvals: ParsedApprovalForm[];
  secrets: ParsedSecretForm[];
  bankCards: ParsedBankCardForm[];
  fieldForms: ParsedFieldsForm[];
  draftForms: ParsedEmailDraftForm[];
}

const STRUCTURED_FENCE_RE =
  /```(?:form:(question|approval|secret|bank_card|fields|email_draft|x_draft)|card:(weather|place|places|product|products|flight|hotel|car_rental|restaurant|cart|order|call|x_post|chart|diagram|video|file|summary|delta|destination))\s*\n([\s\S]*?)```/gi;

/**
 * Strips rendered ```` ```form:* ```` and ```` ```card:* ```` fenced blocks from markdown prose
 * so Bot bubbles never show duplicate raw JSON alongside rich interactive cards.
 */
export function stripStructuredCardBlocks(raw: string): string {
  return raw.replace(STRUCTURED_FENCE_RE, "").replace(/\n{3,}/g, "\n\n").trim();
}

export function extractInteractiveForms(
  messageId: string,
  content: string,
): ExtractedFormsBundle {
  const bundle: ExtractedFormsBundle = {
    questions: [],
    approvals: [],
    secrets: [],
    bankCards: [],
    fieldForms: [],
    draftForms: [],
  };

  // 1. Parse legacy/KiroCrew `<decision question="...">` XML tags into unified QuestionFormCard
  const decisionRe = /<decision(?:\s+question="([^"]*)")?(?:\s+multi="([^"]*)")?\s*>([\s\S]*?)<\/decision>/gi;
  let decMatch: RegExpExecArray | null;
  let decIdx = 0;
  while ((decMatch = decisionRe.exec(content)) !== null) {
    const qText = (decMatch[1] ?? "").trim() || "Choose an option";
    const multi = (decMatch[2] ?? "").toLowerCase() === "true";
    const inner = decMatch[3] ?? "";
    const options: QuestionOptionItem[] = [];
    const optRe = /<option(?:\s+description="([^"]*)")?\s*>([\s\S]*?)<\/option>/gi;
    let om: RegExpExecArray | null;
    while ((om = optRe.exec(inner)) !== null) {
      const label = (om[2] ?? "").trim();
      if (label) {
        options.push({ label, description: (om[1] ?? "").trim() || undefined });
      }
    }
    if (options.length > 0) {
      bundle.questions.push({
        id: `${messageId}_dec_${decIdx++}`,
        steps: [{ question: qText, multiSelect: multi, allowCustom: true, options }],
      });
    }
  }

  // 2. Parse structured ```form:* JSON blocks
  const formRe = /```form:(question|approval|secret|bank_card|fields|email_draft|x_draft)\s*\n([\s\S]*?)```/gi;
  let m: RegExpExecArray | null;
  let idx = 0;
  while ((m = formRe.exec(content)) !== null) {
    const kind = (m[1] ?? "").toLowerCase();
    const rawJson = (m[2] ?? "").trim();
    try {
      const data = JSON.parse(rawJson) as Record<string, unknown>;
      const formId = `${messageId}_f_${kind}_${idx++}`;
      if (kind === "question") {
        const rawSteps = Array.isArray(data.steps)
          ? (data.steps as Array<Record<string, unknown>>)
          : [data];
        const steps: QuestionStepSpec[] = rawSteps
          .map((st) => {
            const rawOpts = Array.isArray(st.options) ? st.options : [];
            const options: QuestionOptionItem[] = rawOpts
              .map((o) => {
                if (typeof o === "string") return { label: o.trim() };
                if (o && typeof o === "object") {
                  const rec = o as Record<string, unknown>;
                  return {
                    label: String(rec.label ?? rec.title ?? "").trim(),
                    description: rec.description ? String(rec.description).trim() : undefined,
                  };
                }
                return { label: "" };
              })
              .filter((o) => o.label.length > 0);
            return {
              question: String(st.question ?? st.title ?? "Choose an option").trim(),
              multiSelect: Boolean(st.multiSelect ?? st.multi_select ?? st.multiple),
              allowCustom: st.allowCustom !== false && st.allow_custom !== false,
              options,
            };
          })
          .filter((st) => st.options.length > 0 || st.allowCustom);
        if (steps.length > 0) {
          bundle.questions.push({ id: formId, steps });
        }
      } else if (kind === "approval") {
        bundle.approvals.push({
          id: formId,
          title: String(data.title ?? "Allow this action?"),
          description: String(data.description ?? data.summary ?? ""),
          toolName: data.toolName ? String(data.toolName) : data.tool_name ? String(data.tool_name) : undefined,
          connectorId: data.connectorId ? String(data.connectorId) : undefined,
          icon:
            data.icon === "calendar" || data.icon === "mail" || data.icon === "shield"
              ? data.icon
              : "tool",
          details: (data.details as Record<string, unknown> | string | undefined) ?? undefined,
        });
      } else if (kind === "secret") {
        bundle.secrets.push({
          id: formId,
          title: String(data.title ?? "Save an environment secret"),
          description: data.description ? String(data.description) : undefined,
          envName: data.envName
            ? String(data.envName)
            : data.label
              ? String(data.label)
              : undefined,
          origin: data.origin ? String(data.origin) : undefined,
          placement: data.placement === "header" ? "header" : "bearer",
          headerName: data.headerName ? String(data.headerName) : undefined,
        });
      } else if (kind === "bank_card") {
        bundle.bankCards.push({
          id: formId,
          title: String(data.title ?? "Save payment card to Vault"),
          description: data.description ? String(data.description) : undefined,
          cardholderPlaceholder: data.cardholderPlaceholder
            ? String(data.cardholderPlaceholder)
            : undefined,
        });
      } else if (kind === "fields") {
        const rawFields = Array.isArray(data.fields)
          ? (data.fields as Array<Record<string, unknown>>)
          : [];
        const fields: StructuredFieldItem[] = rawFields
          .map((f, fi) => ({
            name: String(f.name ?? `field_${fi}`),
            label: String(f.label ?? f.name ?? `Field ${fi + 1}`),
            type: (
              ["text", "email", "password", "otp", "textarea", "select"].includes(String(f.type))
                ? String(f.type)
                : "text"
            ) as StructuredFieldItem["type"],
            placeholder: f.placeholder ? String(f.placeholder) : undefined,
            required: Boolean(f.required),
            options: Array.isArray(f.options) ? f.options.map(String) : undefined,
          }))
          .filter((f) => f.label.trim().length > 0);
        if (fields.length > 0) {
          bundle.fieldForms.push({
            id: formId,
            kind:
              data.kind === "login" ||
              data.kind === "otp" ||
              data.kind === "address" ||
              data.kind === "card"
                ? data.kind
                : "form",
            title: String(data.title ?? "Fill in details"),
            description: data.description ? String(data.description) : undefined,
            submitLabel: data.submitLabel ? String(data.submitLabel) : "Submit",
            fields,
          });
        }
      } else if (kind === "email_draft" || kind === "x_draft") {
        const rawMode = String(data.mode ?? data.xMode ?? "").toLowerCase();
        bundle.draftForms.push({
          id: formId,
          channel: kind === "x_draft" ? "x" : "email",
          xMode:
            kind === "x_draft"
              ? rawMode === "reply"
                ? "reply"
                : rawMode === "dm" || rawMode === "chat"
                  ? "dm"
                  : "post"
              : undefined,
          replyTo: data.replyTo ? String(data.replyTo) : undefined,
          subject: data.subject ? String(data.subject) : undefined,
          from: data.from ? String(data.from) : undefined,
          to: data.to ? String(data.to) : data.recipient ? String(data.recipient) : data.dmTo ? String(data.dmTo) : undefined,
          cc: data.cc ? String(data.cc) : undefined,
          body: String(data.body ?? data.text ?? ""),
          signature: data.signature ? String(data.signature) : undefined,
        });
      }
    } catch {
      // ignore malformed JSON fence gracefully
    }
  }

  return bundle;
}

const SETTLED_STORAGE_KEY = "androidcode.bot.settled_forms.v1";

function loadSettledFormState(formId: string): string | null {
  try {
    const raw = window.localStorage.getItem(SETTLED_STORAGE_KEY);
    if (!raw) return null;
    const map = JSON.parse(raw) as Record<string, string>;
    return typeof map[formId] === "string" ? map[formId] : null;
  } catch {
    return null;
  }
}

function saveSettledFormState(formId: string, summary: string): void {
  try {
    const raw = window.localStorage.getItem(SETTLED_STORAGE_KEY);
    const map = raw ? (JSON.parse(raw) as Record<string, string>) : {};
    map[formId] = summary;
    const keys = Object.keys(map);
    if (keys.length > 120) {
      for (const k of keys.slice(0, keys.length - 120)) {
        delete map[k];
      }
    }
    window.localStorage.setItem(SETTLED_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // ignore storage errors
  }
}

// ── 1. Multi-Step / Single / Multi-Select Question Card (Image 8!) ───────────

const OPTION_LETTERS = ["A", "B", "C", "D", "E", "F", "G", "H"];

function isLightHex(hex: string): boolean {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return false;
  const r = Number.parseInt(clean.slice(0, 2), 16);
  const g = Number.parseInt(clean.slice(2, 4), 16);
  const b = Number.parseInt(clean.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return false;
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.68;
}

export function BotQuestionFormCard({
  form,
  accentColor = "#1A73E8",
  onSubmitAnswer,
}: {
  form: ParsedQuestionForm;
  accentColor?: string;
  onSubmitAnswer: (answerText: string) => void;
}) {
  const safeAccent =
    typeof accentColor === "string" && /^#[0-9a-fA-F]{6}$/.test(accentColor.trim())
      ? accentColor.trim()
      : "#1A73E8";
  const accentFg = isLightHex(safeAccent) ? "#111114" : "#FFFFFF";
  const [settledSummary, setSettledSummary] = useState<string | null>(() =>
    loadSettledFormState(form.id),
  );
  const [dismissed, setDismissed] = useState(false);
  const [stepIdx, setStepIdx] = useState(0);
  const [selectedByStep, setSelectedByStep] = useState<Record<number, string[]>>({});
  const [customByStep, setCustomByStep] = useState<Record<number, string>>({});

  const totalSteps = form.steps.length;
  const current = form.steps[stepIdx] ?? form.steps[0];
  if (!current) return null;

  if (dismissed) {
    return (
      <div className="inline-flex items-center gap-1.5 rounded-full bg-surface px-3 py-1 text-xs font-medium text-foreground-subtle">
        Dismissed
      </div>
    );
  }

  if (settledSummary) {
    return (
      <div
        data-testid={`bot-question-settled-${form.id}`}
        className="w-full max-w-[94%] rounded-[22px] border border-border/70 bg-card/85 px-4 py-3 text-xs shadow-2xs space-y-1"
      >
        <div className="flex items-center justify-between gap-2">
          <span className="font-semibold text-foreground">{form.steps[0]?.question}</span>
          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/12 px-2 py-0.5 text-[10.5px] font-semibold text-emerald-600 dark:text-emerald-400">
            <Check className="size-3" /> Answered
          </span>
        </div>
        <div className="whitespace-pre-line text-foreground-subtle">{settledSummary}</div>
      </div>
    );
  }

  const chosenList = selectedByStep[stepIdx] ?? [];
  const customVal = customByStep[stepIdx] ?? "";
  const isMulti = Boolean(current.multiSelect);
  const isLastStep = stepIdx >= totalSteps - 1;
  const hasCurrentInput = chosenList.length > 0 || customVal.trim().length > 0;

  const toggleOption = (label: string) => {
    setSelectedByStep((prev) => {
      const cur = prev[stepIdx] ?? [];
      if (isMulti) {
        const next = cur.includes(label) ? cur.filter((x) => x !== label) : [...cur, label];
        return { ...prev, [stepIdx]: next };
      }
      return { ...prev, [stepIdx]: [label] };
    });
  };

  const commitAllAnswers = (skipCurrent = false) => {
    const lines: string[] = [];
    for (let s = 0; s < totalSteps; s += 1) {
      const st = form.steps[s];
      if (!st) continue;
      if (skipCurrent && s === stepIdx) continue;
      const picks = [...(selectedByStep[s] ?? [])];
      const typed = (customByStep[s] ?? "").trim();
      if (typed) picks.push(typed);
      if (picks.length > 0) {
        lines.push(
          totalSteps > 1 ? `${st.question}: ${picks.join(", ")}` : picks.join(", "),
        );
      }
    }
    const finalText = lines.join("\n").trim() || "Skipped";
    saveSettledFormState(form.id, finalText);
    setSettledSummary(finalText);
    onSubmitAnswer(finalText);
  };

  const handleNextOrSubmit = () => {
    if (!isLastStep) {
      setStepIdx((i) => Math.min(totalSteps - 1, i + 1));
      return;
    }
    commitAllAnswers(false);
  };

  const handleSkip = () => {
    if (!isLastStep) {
      setStepIdx((i) => Math.min(totalSteps - 1, i + 1));
    } else {
      commitAllAnswers(true);
    }
  };

  return (
    <div
      data-testid="bot-question-form-card"
      className="bot-widget-in w-full max-w-[96%] rounded-[24px] border border-border/80 bg-card p-3.5 shadow-[0_4px_18px_-4px_rgba(0,0,0,0.08)] space-y-2.5"
    >
      {/* Question Header */}
      <div className="flex items-start justify-between gap-2 px-1">
        <div className="min-w-0 flex-1">
          <div className="text-[15.5px] font-semibold leading-snug text-foreground">
            {current.question}
          </div>
          {isMulti ? (
            <div className="mt-0.5 text-[12.5px] text-foreground-subtle">
              Choose all that apply
            </div>
          ) : null}
        </div>
        <button
          type="button"
          onClick={() => setDismissed(true)}
          aria-label="Dismiss question"
          className="flex size-6 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-surface hover:text-foreground"
        >
          <X className="size-3.5" />
        </button>
      </div>

      {/* Lettered Option Rows (A / B / C / D — exact match to Image 8!) */}
      <div className="space-y-1">
        {current.options.map((opt, idx) => {
          const checked = chosenList.includes(opt.label);
          const badge = OPTION_LETTERS[idx] ?? String(idx + 1);
          return (
            <button
              key={`${stepIdx}-${idx}`}
              type="button"
              role={isMulti ? "checkbox" : "radio"}
              aria-checked={checked}
              data-testid={`bot-question-opt-${idx}`}
              onClick={() => toggleOption(opt.label)}
              style={
                checked
                  ? {
                      backgroundColor: `${safeAccent}18`,
                      borderColor: `${safeAccent}55`,
                    }
                  : undefined
              }
              className={`flex min-h-[42px] w-full items-center gap-3 rounded-[14px] border px-2.5 py-2 text-left transition-colors active:scale-[0.99] ${
                checked
                  ? ""
                  : "border-transparent hover:bg-surface/80 active:bg-surface"
              }`}
            >
              <span
                style={
                  checked
                    ? { backgroundColor: safeAccent, color: accentFg }
                    : undefined
                }
                className={`flex size-[24px] shrink-0 items-center justify-center rounded-[7px] text-[12px] font-semibold transition-colors ${
                  checked
                    ? "shadow-2xs"
                    : "border border-border/80 bg-surface text-foreground-subtle"
                }`}
              >
                {checked && isMulti ? <Check className="size-3.5 stroke-[2.5]" /> : badge}
              </span>
              <div className="min-w-0 flex-1">
                <div className="text-[14.5px] font-medium leading-snug text-foreground">
                  {opt.label}
                </div>
                {opt.description ? (
                  <div className="mt-0.5 text-[12px] text-foreground-subtle">
                    {opt.description}
                  </div>
                ) : null}
              </div>
            </button>
          );
        })}
      </div>

      {/* Inline Custom Answer Input */}
      {current.allowCustom !== false ? (
        <div className="flex items-center gap-2 rounded-[14px] border border-border/75 bg-background/70 px-3 py-1.5">
          <input
            type="text"
            value={customVal}
            onChange={(e) =>
              setCustomByStep((prev) => ({ ...prev, [stepIdx]: e.target.value }))
            }
            onKeyDown={(e) => {
              if (e.key === "Enter" && hasCurrentInput) {
                e.preventDefault();
                handleNextOrSubmit();
              }
            }}
            placeholder="Type your own answer"
            data-testid="bot-question-custom-input"
            className="min-w-0 flex-1 bg-transparent text-[13.5px] text-foreground placeholder:text-foreground-subtle/70 outline-none"
          />
          {totalSteps === 1 && hasCurrentInput ? (
            <button
              type="button"
              onClick={handleNextOrSubmit}
              data-testid="bot-question-submit-btn"
              className="bot-submit-in shrink-0 rounded-full bg-violet-600 px-3.5 py-1.5 text-[12.5px] font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
            >
              Submit
            </button>
          ) : null}
        </div>
      ) : null}

      {/* Footer Navigation Bar (Progress Dots `• • •` + Back / Skip / Next or Submit — Image 8!) */}
      {(totalSteps > 1 || current.allowCustom === false) ? (
        <div className="flex items-center justify-between gap-2 pt-1 px-1">
          {/* Progress Dots */}
          <div className="flex items-center gap-1.5" aria-label={`Step ${stepIdx + 1} of ${totalSteps}`}>
            {form.steps.map((_, i) => (
              <span
                key={i}
                className={`size-[6px] rounded-full transition-colors ${
                  i === stepIdx
                    ? "bg-foreground"
                    : i < stepIdx
                      ? "bg-foreground/45"
                      : "bg-foreground-subtle/25"
                }`}
              />
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            {totalSteps > 1 && stepIdx > 0 ? (
              <button
                type="button"
                onClick={() => setStepIdx((i) => Math.max(0, i - 1))}
                className="rounded-full bg-surface px-3.5 py-1.5 text-[13px] font-medium text-foreground hover:bg-surface/80"
              >
                Back
              </button>
            ) : null}
            <button
              type="button"
              onClick={handleSkip}
              className="rounded-full bg-surface px-3.5 py-1.5 text-[13px] font-medium text-foreground-subtle hover:text-foreground"
            >
              Skip
            </button>
            <button
              type="button"
              disabled={!hasCurrentInput && totalSteps === 1}
              onClick={handleNextOrSubmit}
              data-testid="bot-question-next-btn"
              className="rounded-full bg-violet-600 px-4 py-1.5 text-[13px] font-semibold text-white hover:bg-violet-700 disabled:opacity-40 dark:bg-violet-500"
            >
              {isLastStep ? "Submit" : "Next"}
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}

// ── 2. Collapsible "Did N steps" Tool & Reasoning Accordion (Image 10!) ──────

export interface BotStepTraceItem {
  id: string;
  label: string;
  /** Optional present-continuous label while running (e.g. "Reading the fuel contracts") */
  runningLabel?: string;
  detail?: string;
  connectorId?: string;
  toolName?: string;
  status: "running" | "done" | "held" | "error";
}

function renderInlineStepIcon(step: BotStepTraceItem) {
  if (step.status === "error") {
    return (
      <span className="flex size-4 items-center justify-center rounded-full bg-rose-500/15 text-rose-500">
        <AlertCircle className="size-3" />
      </span>
    );
  }
  if (step.status === "held") {
    return (
      <span className="flex size-4 items-center justify-center rounded-full bg-amber-500/15 text-amber-600 dark:text-amber-400">
        <Shield className="size-3" />
      </span>
    );
  }

  const brandKey =
    resolveConnectorBrandKey(step.connectorId) ??
    resolveConnectorBrandKey(step.toolName) ??
    resolveConnectorBrandKey(step.label);

  if (brandKey) {
    return (
      <span
        className={`flex size-4 shrink-0 items-center justify-center transition-opacity duration-200 ${
          step.status === "running" ? "opacity-95" : "opacity-90"
        }`}
      >
        <ConnectorBrandGlyph iconKey={brandKey} size={15} />
      </span>
    );
  }

  const hint = `${step.connectorId ?? ""} ${step.toolName ?? ""} ${step.label}`.toLowerCase();
  if (/browser|portal|navigate|open_url|http|website|tab/.test(hint)) {
    return <Monitor className="size-[14px] shrink-0 text-foreground-subtle" strokeWidth={1.9} />;
  }
  if (/shell|terminal|bash|command|exec|run_cmd/.test(hint)) {
    return <Terminal className="size-[14px] shrink-0 text-foreground-subtle" strokeWidth={1.9} />;
  }
  if (/file|read|write|workspace|doc|pdf|csv|sheet|code/.test(hint)) {
    return <FileText className="size-[14px] shrink-0 text-foreground-subtle" strokeWidth={1.9} />;
  }
  if (/web|search|fetch|notice|supplier|news/.test(hint)) {
    return <Globe className="size-[14px] shrink-0 text-foreground-subtle" strokeWidth={1.9} />;
  }

  return (
    <span className="bot-glyph" data-done={step.status === "done" ? "true" : "false"}>
      <span className="bot-glyph-spin" />
      <span className="bot-glyph-ok flex items-center justify-center rounded-full bg-emerald-500/16 text-emerald-600 dark:text-emerald-400">
        <Check className="size-2.5 stroke-[2.8]" />
      </span>
    </span>
  );
}

/**
 * Inline App / Document Reference Pill (`[Drive Travel policy]`, `[Notion Filed in Fuel costs]`,
 * `[Slack Posted to #ops-daily]`): soft tinted pill with real crisp app brand logo.
 */
export function BotInlineAppPill({
  brand,
  label,
  onClick,
  testId,
  className = "",
}: {
  brand?: string;
  label: string;
  onClick?: () => void;
  testId?: string;
  className?: string;
}) {
  const brandKey = resolveConnectorBrandKey(brand) ?? resolveConnectorBrandKey(label);
  const iconNode = brandKey ? (
    <ConnectorBrandGlyph iconKey={brandKey} size={14} />
  ) : (
    <FileText className="size-3.5 shrink-0 text-indigo-600 dark:text-indigo-400" strokeWidth={1.9} />
  );
  const baseClass = `inline-flex max-w-full items-center gap-1.5 rounded-full border border-indigo-500/22 bg-indigo-500/[0.08] px-2.5 py-[2px] align-baseline text-[13px] font-medium leading-[1.35] text-foreground transition-colors dark:border-indigo-400/25 dark:bg-indigo-400/14 ${
    onClick ? "cursor-pointer hover:bg-indigo-500/[0.14] active:scale-[0.97]" : ""
  } ${className}`;

  if (onClick) {
    return (
      <button type="button" onClick={onClick} data-testid={testId} className={baseClass}>
        {iconNode}
        <span className="truncate">{label}</span>
      </button>
    );
  }
  return (
    <span data-testid={testId} className={baseClass}>
      {iconNode}
      <span className="truncate">{label}</span>
    </span>
  );
}

/**
 * Clickable Output Destination Pill rendered below assistant replies / summary cards
 * (e.g. `[Notion Filed in Fuel costs]`, `[Slack Posted to #ops-daily]`).
 */
export function BotOutputDestinationPill({
  brand,
  label,
  url,
  onClick,
  testId,
}: {
  brand?: string;
  label: string;
  url?: string;
  onClick?: () => void;
  testId?: string;
}) {
  const handleTap = () => {
    if (onClick) {
      onClick();
      return;
    }
    if (url && typeof window !== "undefined") {
      try {
        window.open(url, "_blank", "noopener,noreferrer");
      } catch {
        // ignore
      }
    }
  };
  return (
    <BotInlineAppPill
      brand={brand}
      label={label}
      onClick={onClick || url ? handleTap : undefined}
      testId={testId ?? "bot-output-destination-pill"}
      className="bot-widget-in py-1 px-3 text-[13px]"
    />
  );
}

/**
 * Dots-Style Frameless Inline App-Branded Tool Step Stream:
 * - Renders steps directly inline in chat with real app brand icons (Drive, Notion, Slack, Gmail,
 *   Linear, Browser, Terminal, Workspace File) — no cramped box hiding completed work.
 * - Running steps animate with `.bot-trace-shimmer` on present-continuous text and settle cleanly
 *   into crisp muted past-tense lines once done.
 * - Automatically folds older steps only when > 5 steps exist, and keeps optional Reasoning
 *   neatly collapsible underneath with 1-tap Copy.
 */
export function BotToolStepsCard({
  steps,
  reasoningText,
  defaultOpen = false,
}: {
  steps: BotStepTraceItem[];
  reasoningText?: string;
  defaultOpen?: boolean;
}) {
  const [showAllSteps, setShowAllSteps] = useState(defaultOpen);
  const [reasoningOpen, setReasoningOpen] = useState(defaultOpen && Boolean(reasoningText));
  const [copied, setCopied] = useState(false);

  if (steps.length === 0 && !reasoningText) return null;

  const MAX_INLINE_STEPS = 5;
  const hiddenCount = !showAllSteps && steps.length > MAX_INLINE_STEPS ? steps.length - MAX_INLINE_STEPS : 0;
  const visibleSteps = hiddenCount > 0 ? steps.slice(hiddenCount) : steps;

  return (
    <div
      data-testid="bot-steps-accordion"
      data-open={showAllSteps || reasoningOpen ? "true" : "false"}
      className="w-full space-y-1.5 py-0.5"
    >
      {hiddenCount > 0 ? (
        <button
          type="button"
          onClick={() => setShowAllSteps(true)}
          className="inline-flex items-center gap-1 text-[12px] font-medium text-foreground-subtle/80 transition-colors hover:text-foreground"
        >
          <ChevronDown className="size-3.5" />
          Show {hiddenCount} earlier {hiddenCount === 1 ? "step" : "steps"}
        </button>
      ) : null}

      {visibleSteps.length > 0 ? (
        <div className="space-y-1.5" data-testid="bot-inline-tool-stream">
          {visibleSteps.map((st, idx) => {
            const isRunning = st.status === "running";
            const displayLabel = isRunning ? (st.runningLabel || st.label) : st.label;
            return (
              <div
                key={st.id}
                style={{ animationDelay: `${Math.min(idx * 45, 220)}ms` }}
                data-step-status={st.status}
                className="bot-trace-row-in flex items-start gap-2 text-[13.5px] leading-[1.4]"
              >
                <span className="mt-[2.5px] flex size-4 shrink-0 items-center justify-center">
                  {renderInlineStepIcon(st)}
                </span>
                <div className="min-w-0 flex-1">
                  <span
                    className={
                      isRunning
                        ? "bot-trace-shimmer font-medium"
                        : st.status === "error"
                          ? "text-rose-600 dark:text-rose-400"
                          : "text-foreground-subtle transition-colors duration-200"
                    }
                  >
                    {displayLabel}
                  </span>
                  {st.detail ? (
                    <span className="ml-1.5 text-[12px] text-foreground-subtle/65">
                      {st.detail}
                    </span>
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>
      ) : null}

      {reasoningText ? (
        <div className="pt-0.5">
          <button
            type="button"
            onClick={() => setReasoningOpen((v) => !v)}
            className="inline-flex items-center gap-1 rounded-full px-1 py-0.5 text-[12px] font-medium text-foreground-subtle/80 transition-colors hover:text-foreground"
          >
            <span>Thought process</span>
            <ChevronDown
              className={`size-3.5 transition-transform duration-200 ${
                reasoningOpen ? "rotate-180" : ""
              }`}
            />
          </button>
          <div
            className="bot-steps-card"
            data-open={reasoningOpen ? "true" : "false"}
          >
            <div className="bot-steps-body">
              <div className="bot-steps-inner">
                <div className="mt-1.5 rounded-2xl border border-border/65 bg-card/85 p-3 text-[12px] leading-relaxed text-foreground-subtle">
                  <div className="mb-1 flex items-center justify-between">
                    <span className="text-[11px] font-semibold text-foreground-subtle/80">
                      Reasoning
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        void navigator.clipboard?.writeText(reasoningText);
                        setCopied(true);
                        window.setTimeout(() => setCopied(false), 1500);
                      }}
                      className="inline-flex items-center gap-1 rounded-full bg-surface px-2 py-0.5 text-[10.5px] font-medium text-foreground"
                    >
                      <Copy className="size-2.5" />
                      {copied ? "Copied" : "Copy"}
                    </button>
                  </div>
                  <p className="whitespace-pre-wrap">{reasoningText}</p>
                </div>
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

// ── 3. Dots-Style Tool Permission Card -> 1-Line Audit Receipt Morph ─────────

function formatNowHHMM(): string {
  const d = new Date();
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

export function BotApprovalPermissionCard({
  testId,
  title,
  description,
  icon = "tool",
  toolScope,
  policyBadge = "Ask first",
  actorName = "You",
  resolvedAtLabel,
  showProgressBar = true,
  detailsPayload,
  status = "pending",
  allowAlways = true,
  onAllow,
  onAlwaysAllow,
  onDeny,
  onUndo,
}: {
  testId?: string;
  title: string;
  description?: string;
  icon?: "calendar" | "mail" | "shield" | "sparkle" | "tool";
  toolScope?: string;
  policyBadge?: string;
  actorName?: string;
  resolvedAtLabel?: string;
  showProgressBar?: boolean;
  detailsPayload?: unknown;
  status?: "pending" | "approved" | "always_allowed" | "denied";
  allowAlways?: boolean;
  onAllow: () => Promise<void> | void;
  onAlwaysAllow?: () => Promise<void> | void;
  onDeny: () => Promise<void> | void;
  onUndo?: () => Promise<void> | void;
}) {
  const [showDetails, setShowDetails] = useState(false);
  const [busy, setBusy] = useState(false);
  const [pressedBtn, setPressedBtn] = useState<string | null>(null);
  const [capturedTime, setCapturedTime] = useState<string>(() => resolvedAtLabel || formatNowHHMM());

  const IconComp =
    icon === "calendar"
      ? Calendar
      : icon === "mail"
        ? Mail
        : icon === "shield"
          ? Shield
          : icon === "sparkle"
            ? SoulPersonaIcon
            : BotSkillsIcon;

  const formattedDetails = useMemo(() => {
    if (!detailsPayload) return null;
    if (typeof detailsPayload === "string") return detailsPayload;
    try {
      return JSON.stringify(detailsPayload, null, 2);
    } catch {
      return String(detailsPayload);
    }
  }, [detailsPayload]);

  const runAction = async (key: string, fn: () => Promise<void> | void) => {
    if (busy) return;
    setPressedBtn(key);
    setBusy(true);
    setCapturedTime(formatNowHHMM());
    try {
      await fn();
    } finally {
      setBusy(false);
      window.setTimeout(() => setPressedBtn(null), 260);
    }
  };

  const displayTime = resolvedAtLabel || capturedTime;

  return (
    <motion.div
      layout
      transition={{ type: "spring", stiffness: 270, damping: 28, mass: 0.9 }}
      data-testid={testId ?? "bot-approval-card"}
      data-approval-status={status}
      className={`bot-card-in relative w-full max-w-[96%] overflow-hidden border bg-card ${
        status === "pending"
          ? "rounded-[20px] border-border/80 shadow-[0_6px_22px_-8px_rgba(0,0,0,0.1)] ring-4 ring-foreground/[0.03]"
          : "rounded-[16px] border-border/70 shadow-[0_2px_8px_-4px_rgba(0,0,0,0.06)]"
      }`}
    >
      <AnimatePresence mode="wait" initial={false}>
        {status === "pending" ? (
          <motion.div
            key="pending"
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="p-3.5"
          >
            {/* Header Row: Shield Icon + Title (+ optional toolScope chip) + Amber "Ask first" badge */}
            <div className="flex items-start justify-between gap-2.5">
              <div className="flex min-w-0 items-start gap-2.5">
                <span className="mt-0.5 flex size-6 shrink-0 items-center justify-center text-foreground">
                  <IconComp className="size-[17px]" strokeWidth={1.9} />
                </span>
                <div className="min-w-0">
                  <div className="text-[14.5px] font-medium leading-snug text-foreground">
                    <span>{title}</span>
                    {toolScope ? (
                      <code className="ml-1.5 inline-block rounded-md bg-surface px-1.5 py-0.5 font-mono text-[12px] font-medium text-foreground-subtle">
                        {toolScope}
                      </code>
                    ) : null}
                  </div>
                  {description ? (
                    <div className="mt-0.5 text-[12.5px] leading-snug text-foreground-subtle">
                      {description}
                    </div>
                  ) : null}
                </div>
              </div>

              {policyBadge ? (
                <span
                  data-testid="bot-approval-ask-first-badge"
                  className="shrink-0 rounded-lg bg-amber-500/14 px-2 py-0.5 text-[11.5px] font-semibold text-amber-700 dark:bg-amber-400/16 dark:text-amber-300"
                >
                  {policyBadge}
                </span>
              ) : null}
            </div>

            {/* Expandable Details */}
            <AnimatePresence>
              {showDetails && formattedDetails ? (
                <motion.pre
                  initial={{ height: 0, opacity: 0 }}
                  animate={{ height: "auto", opacity: 1 }}
                  exit={{ height: 0, opacity: 0 }}
                  transition={botSprings.snappy}
                  className="mt-2.5 max-h-36 overflow-auto rounded-xl border border-border/65 bg-background/80 p-2.5 font-mono text-[11px] text-foreground-subtle"
                >
                  {formattedDetails}
                </motion.pre>
              ) : null}
            </AnimatePresence>

            {/* Footer Action Row: [Allow] [Deny] [Always allow] [Details]   ...   • Your turn */}
            <div className="mt-3.5 flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  disabled={busy}
                  data-testid="bot-approval-allow-btn"
                  onClick={() => void runAction("allow", onAllow)}
                  className={`whitespace-nowrap rounded-[11px] bg-violet-600 px-3.5 py-1.5 text-[13px] font-semibold text-white shadow-xs transition-transform hover:bg-violet-700 active:scale-95 disabled:opacity-50 ${
                    pressedBtn === "allow" ? "bot-press" : ""
                  }`}
                >
                  Allow
                </button>

                <button
                  type="button"
                  disabled={busy}
                  data-testid="bot-approval-deny-btn"
                  onClick={() => void runAction("deny", onDeny)}
                  className={`whitespace-nowrap rounded-[11px] border border-border/80 bg-background px-3 py-1.5 text-[13px] font-medium text-foreground hover:bg-surface disabled:opacity-50 ${
                    pressedBtn === "deny" ? "bot-press" : ""
                  }`}
                >
                  Deny
                </button>

                {allowAlways && onAlwaysAllow ? (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void runAction("always", onAlwaysAllow)}
                    className={`whitespace-nowrap rounded-[11px] bg-surface px-2.5 py-1.5 text-[12px] font-medium text-foreground-subtle hover:text-foreground disabled:opacity-50 ${
                      pressedBtn === "always" ? "bot-press" : ""
                    }`}
                  >
                    Always
                  </button>
                ) : null}

                {formattedDetails ? (
                  <button
                    type="button"
                    onClick={() => setShowDetails((v) => !v)}
                    className="whitespace-nowrap rounded-[11px] px-2 py-1.5 text-[12px] font-medium text-foreground-subtle hover:bg-surface hover:text-foreground"
                  >
                    {showDetails ? "Hide" : "Details"}
                  </button>
                ) : null}
              </div>

              <span
                data-testid="bot-approval-your-turn"
                className="inline-flex shrink-0 items-center gap-1.5 text-[12px] font-medium text-foreground-subtle"
              >
                <span className="bot-your-turn-dot size-1.5 rounded-full bg-foreground/80" />
                Your turn
              </span>
            </div>

            {/* Bottom Edge Hairline Progress Track */}
            {showProgressBar ? (
              <div className="pointer-events-none absolute inset-x-0 bottom-0 h-[2.5px] bg-border/35 overflow-hidden">
                <div className="bot-approval-progress-bar h-full w-3/4 rounded-full bg-foreground/35 dark:bg-foreground/40" />
              </div>
            ) : null}
          </motion.div>
        ) : (
          /* Compact 1-Line Audit Receipt Bar (`✓ Allowed by You       10:42`) */
          <motion.div
            key="resolved"
            initial={{ opacity: 0, y: -3 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 3 }}
            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
            data-testid="bot-approval-receipt-bar"
            className="flex items-center justify-between gap-2.5 px-3.5 py-2.5"
          >
            <span className="flex min-w-0 items-center gap-2 text-[13.5px] font-medium text-foreground">
              {status === "denied" ? (
                <X className="size-4 shrink-0 text-foreground-subtle" strokeWidth={2.2} />
              ) : (
                <Check
                  className="size-4 shrink-0 text-emerald-600 dark:text-emerald-400"
                  strokeWidth={2.4}
                />
              )}
              <span className="truncate">
                {status === "always_allowed"
                  ? `Always allowed by ${actorName}`
                  : status === "approved"
                    ? `Allowed by ${actorName}`
                    : `Denied by ${actorName}`}
              </span>
            </span>

            <div className="flex shrink-0 items-center gap-2">
              {status === "approved" && onUndo ? (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void runAction("undo", onUndo)}
                  className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-0.5 text-[11.5px] font-medium text-foreground-subtle hover:text-foreground"
                >
                  <Undo2 className="size-3" /> Undo
                </button>
              ) : null}
              <span className="font-mono text-[12px] text-foreground-subtle/75 tabular-nums">
                {displayTime}
              </span>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </motion.div>
  );
}

// ── 4. Mediated Secret Vault Form Card (Image 3 & CARD-SECRET!) ──────────────

export function BotSecretVaultFormCard({
  botId,
  form,
  onDetailChange,
  onNotifyBot,
}: {
  botId: string;
  form: ParsedSecretForm;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotifyBot: (msg: string) => void;
}) {
  const [settled, setSettled] = useState<string | null>(() => loadSettledFormState(form.id));
  const [label, setLabel] = useState(form.envName ?? "");
  const [secretValue, setSecretValue] = useState("");
  const [origin, setOrigin] = useState(form.origin ?? "https://");
  const [placement, setPlacement] = useState<"bearer" | "header">(form.placement ?? "bearer");
  const [headerName, setHeaderName] = useState(form.headerName ?? "X-Api-Key");
  const [showSecret, setShowSecret] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  if (settled) {
    return (
      <div className="w-full max-w-[96%] rounded-[20px] border border-violet-500/30 bg-card px-4 py-3 text-xs flex items-center justify-between gap-2">
        <span className="flex items-center gap-2 font-medium text-foreground">
          <Lock className="size-3.5 text-violet-500" />
          {settled}
        </span>
        <span className="rounded-full bg-emerald-500/14 px-2 py-0.5 text-[10.5px] font-semibold text-emerald-600 dark:text-emerald-400">
          Secured
        </span>
      </div>
    );
  }

  const handleSave = async () => {
    const cleanLabel = label.trim();
    const cleanSecret = secretValue.trim();
    const cleanOrigin = origin.trim();
    if (!cleanLabel || !cleanSecret) {
      setErr("Secret name and value are required.");
      return;
    }
    if (!cleanOrigin.startsWith("https://")) {
      setErr("Allowed origin must start with https://");
      return;
    }
    setErr(null);
    setBusy(true);
    try {
      await botsApi.saveVaultItem({
        label: cleanLabel,
        kind: "api_key",
        hint: form.description || `Added via chat form for ${cleanLabel}`,
        allowedOrigin: cleanOrigin,
        placementType: placement,
        placementHeader: placement === "header" ? headerName.trim() || "X-Api-Key" : "",
        secretValue: cleanSecret,
        botScopeId: botId,
        needsBiometric: false,
      });
      const next = await botsApi.get(botId);
      onDetailChange(next);
      setSecretValue("");
      const summary = `Saved secret "${cleanLabel}" to Mediated Vault (${cleanOrigin})`;
      saveSettledFormState(form.id, summary);
      setSettled(summary);
      onNotifyBot(`I saved secret "${cleanLabel}" into the Mediated Vault for ${cleanOrigin}. You can now call it securely via bot_call_api_with_vault_secret.`);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      data-testid="bot-secret-form-card"
      className="bot-card-in w-full max-w-[96%] rounded-[22px] border border-violet-500/35 bg-card p-3.5 shadow-sm space-y-2.5"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2">
          <span className="flex size-8 items-center justify-center rounded-[10px] bg-violet-500/12 text-violet-500">
            <KeyRound className="size-4" />
          </span>
          <div>
            <div className="text-[14.5px] font-semibold text-foreground">{form.title}</div>
            <div className="text-[11.5px] text-foreground-subtle">
              {form.description || "Stored write-only in Android Keystore — hidden from the LLM."}
            </div>
          </div>
        </div>
      </div>

      <div className="space-y-2">
        <input
          type="text"
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          placeholder="Secret variable name (e.g., OPENAI_API_KEY)"
          className="w-full rounded-xl border border-border/75 bg-background px-3 py-2 font-mono text-xs text-foreground outline-none"
        />
        <div className="flex items-center rounded-xl border border-border/75 bg-background px-3 py-1.5">
          <input
            type={showSecret ? "text" : "password"}
            value={secretValue}
            onChange={(e) => setSecretValue(e.target.value)}
            placeholder="Paste secret value"
            className="min-w-0 flex-1 bg-transparent font-mono text-xs text-foreground outline-none"
          />
          <button
            type="button"
            onClick={() => setShowSecret((v) => !v)}
            aria-label={showSecret ? "Hide secret" : "Show secret"}
            className="ml-2 text-foreground-subtle hover:text-foreground"
          >
            {showSecret ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
          </button>
        </div>
        <input
          type="text"
          value={origin}
          onChange={(e) => setOrigin(e.target.value)}
          placeholder="Allowed HTTPS origin (e.g., https://api.openai.com)"
          className="w-full rounded-xl border border-border/75 bg-background px-3 py-2 font-mono text-xs text-foreground outline-none"
        />
        <div className="grid grid-cols-2 gap-2">
          <BotCustomSelect
            ariaLabel="Credential placement"
            title="HTTP Placement"
            variant="compact"
            value={placement}
            onChange={(v) => setPlacement(v as "bearer" | "header")}
            options={[
              { value: "bearer", label: "Bearer Token" },
              { value: "header", label: "Custom Header" },
            ]}
          />
          {placement === "header" ? (
            <input
              type="text"
              value={headerName}
              onChange={(e) => setHeaderName(e.target.value)}
              placeholder="X-Api-Key"
              className="rounded-xl border border-border/75 bg-background px-2.5 py-1.5 font-mono text-xs text-foreground outline-none"
            />
          ) : null}
        </div>
      </div>

      {err ? <div className="text-[11.5px] font-medium text-red-500">{err}</div> : null}

      <div className="flex justify-end gap-2 pt-0.5">
        <button
          type="button"
          onClick={() => {
            saveSettledFormState(form.id, "Declined secret request");
            setSettled("Declined secret request");
            onNotifyBot(
              `I declined the secret form request for "${form.title}". Do not ask for raw API keys or secrets in plain chat — let me know how else we can proceed.`,
            );
          }}
          className="rounded-full border border-border/75 bg-surface px-3.5 py-1.5 text-xs font-medium text-foreground hover:bg-surface/80"
        >
          Decline
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleSave()}
          className="rounded-full bg-[#2563EB] px-4 py-1.5 text-xs font-semibold text-white hover:bg-[#1D4ED8] disabled:opacity-45"
        >
          {busy ? "Saving..." : "Save & Confirm"}
        </button>
      </div>
    </div>
  );
}

// ── 4b. Write-Only Bank Card Vault Form Card (`form:bank_card`) ──────────────

function detectCardBrand(digits: string): string {
  if (/^4/.test(digits)) return "VISA";
  if (/^(5[1-5]|2[2-7])/.test(digits)) return "Mastercard";
  if (/^3[47]/.test(digits)) return "AMEX";
  if (/^35/.test(digits)) return "JCB";
  return "Card";
}

function formatCardDigits(raw: string): string {
  const digits = raw.replace(/\D/g, "").slice(0, 16);
  return digits.replace(/(\d{4})(?=\d)/g, "$1 ");
}

function formatExpiryInput(raw: string): string {
  const digits = raw.replace(/\D/g, "").slice(0, 4);
  if (digits.length <= 2) return digits;
  return `${digits.slice(0, 2)}/${digits.slice(2)}`;
}

export function BotBankCardVaultFormCard({
  botId,
  form,
  onDetailChange,
  onNotifyBot,
}: {
  botId: string;
  form: ParsedBankCardForm;
  onDetailChange: (next: BotDetailResponse) => void;
  onNotifyBot: (msg: string) => void;
}) {
  const [settled, setSettled] = useState<string | null>(() => loadSettledFormState(form.id));
  const [holder, setHolder] = useState("");
  const [cardNumber, setCardNumber] = useState("");
  const [expiry, setExpiry] = useState("");
  const [cvv, setCvv] = useState("");
  const [zip, setZip] = useState("");
  const [showCvv, setShowCvv] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const digitsOnly = cardNumber.replace(/\D/g, "");
  const brand = detectCardBrand(digitsOnly);

  if (settled) {
    return (
      <div className="w-full max-w-[96%] rounded-[20px] border border-emerald-500/30 bg-card px-4 py-3 text-xs flex items-center justify-between gap-2">
        <span className="flex items-center gap-2 font-medium text-foreground">
          <CreditCard className="size-3.5 text-emerald-500" />
          {settled}
        </span>
        <span className="rounded-full bg-emerald-500/14 px-2 py-0.5 text-[10.5px] font-semibold text-emerald-600 dark:text-emerald-400">
          Vaulted
        </span>
      </div>
    );
  }

  const handleSave = async () => {
    if (!holder.trim()) {
      setErr("Cardholder name is required.");
      return;
    }
    if (digitsOnly.length < 13 || digitsOnly.length > 16) {
      setErr("Please enter a valid 13–16 digit card number.");
      return;
    }
    if (!/^(0[1-9]|1[0-2])\/\d{2}$/.test(expiry)) {
      setErr("Expiry must be MM/YY.");
      return;
    }
    if (cvv.replace(/\D/g, "").length < 3) {
      setErr("CVV must be 3–4 digits.");
      return;
    }
    setErr(null);
    setBusy(true);
    try {
      const last4 = digitsOnly.slice(-4);
      const label = `${brand} •••• ${last4}`;
      await botsApi.saveVaultItem({
        label,
        kind: "card",
        hint: JSON.stringify({
          v: 1,
          brand: brand.toLowerCase(),
          last4,
          expiry,
          cardholderName: holder.trim(),
          nickname: "",
          billingAddressId: "",
          notes: zip.trim() ? `ZIP ${zip.trim()}` : "",
        }),
        allowedOrigin: "",
        placementType: "bearer",
        placementHeader: "",
        secretValue: JSON.stringify({
          brand,
          holder: holder.trim(),
          number: digitsOnly,
          expiry,
          cvv: cvv.replace(/\D/g, ""),
          zip: zip.trim(),
        }),
        botScopeId: botId,
        needsBiometric: true,
      });
      onDetailChange(await botsApi.get(botId));
      // Immediately clear sensitive fields from component state
      setCardNumber("");
      setCvv("");
      const summary = `Saved ${label} (Exp ${expiry}) to Keystore Vault`;
      saveSettledFormState(form.id, summary);
      setSettled(summary);
      onNotifyBot(
        `I saved my ${brand} card ending in ${last4} (exp ${expiry}) to the biometric-protected Mediated Vault. Raw card numbers stay hidden from chat.`,
      );
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      data-testid="bot-bank-card-form"
      className="bot-card-in w-full max-w-[96%] rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)] space-y-2.5"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2.5">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-[10px] bg-emerald-500/12 text-emerald-600 dark:text-emerald-400">
            <CreditCard className="size-4" />
          </span>
          <div>
            <div className="text-[14.5px] font-semibold text-foreground">{form.title}</div>
            <div className="text-[11.5px] text-foreground-subtle">
              {form.description || "Encrypted write-only in Android Keystore · Biometric protected."}
            </div>
          </div>
        </div>
        {digitsOnly.length > 0 ? (
          <span className="rounded-md bg-surface px-2 py-0.5 font-mono text-[10.5px] font-bold text-foreground">
            {brand}
          </span>
        ) : null}
      </div>

      <div className="space-y-2">
        <input
          type="text"
          value={holder}
          onChange={(e) => setHolder(e.target.value)}
          placeholder={form.cardholderPlaceholder || "Cardholder full name"}
          className="w-full rounded-xl border border-border/75 bg-background px-3 py-2 text-xs text-foreground outline-none"
        />
        <input
          type="text"
          inputMode="numeric"
          value={cardNumber}
          onChange={(e) => setCardNumber(formatCardDigits(e.target.value))}
          placeholder="0000 0000 0000 0000"
          className="w-full rounded-xl border border-border/75 bg-background px-3 py-2 font-mono text-xs tracking-wider text-foreground outline-none"
        />
        <div className="grid grid-cols-3 gap-2">
          <input
            type="text"
            inputMode="numeric"
            value={expiry}
            onChange={(e) => setExpiry(formatExpiryInput(e.target.value))}
            placeholder="MM/YY"
            className="rounded-xl border border-border/75 bg-background px-3 py-2 font-mono text-xs text-foreground outline-none"
          />
          <div className="flex items-center rounded-xl border border-border/75 bg-background px-2.5 py-1.5">
            <input
              type={showCvv ? "text" : "password"}
              inputMode="numeric"
              maxLength={4}
              value={cvv}
              onChange={(e) => setCvv(e.target.value.replace(/\D/g, "").slice(0, 4))}
              placeholder="CVV"
              className="min-w-0 flex-1 bg-transparent font-mono text-xs text-foreground outline-none"
            />
            <button
              type="button"
              onClick={() => setShowCvv((v) => !v)}
              aria-label={showCvv ? "Hide CVV" : "Show CVV"}
              className="ml-1 text-foreground-subtle"
            >
              {showCvv ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
            </button>
          </div>
          <input
            type="text"
            value={zip}
            onChange={(e) => setZip(e.target.value.slice(0, 12))}
            placeholder="ZIP"
            className="rounded-xl border border-border/75 bg-background px-3 py-2 font-mono text-xs text-foreground outline-none"
          />
        </div>
      </div>

      {err ? <div className="text-[11.5px] font-medium text-red-500">{err}</div> : null}

      <div className="flex justify-end gap-2 pt-0.5">
        <button
          type="button"
          onClick={() => {
            saveSettledFormState(form.id, "Declined card entry");
            setSettled("Declined card entry");
            onNotifyBot(
              `I declined the payment card form for "${form.title}". Do not ask for card details in plain chat — pause here or ask how I want to proceed.`,
            );
          }}
          className="rounded-full border border-border/75 bg-surface px-3.5 py-1.5 text-xs font-medium text-foreground hover:bg-surface/80"
        >
          Decline
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleSave()}
          className="inline-flex items-center gap-1.5 rounded-full bg-[#2563EB] px-4 py-1.5 text-xs font-semibold text-white hover:bg-[#1D4ED8] disabled:opacity-45"
        >
          <Lock className="size-3" /> {busy ? "Encrypting..." : "Save to Vault"}
        </button>
      </div>
    </div>
  );
}

// ── 5. Structured Fields Form Card (Login / OTP / Address / Card — Image 3) ──

export function BotStructuredFieldsFormCard({
  form,
  onSubmitFields,
}: {
  form: ParsedFieldsForm;
  onSubmitFields: (formatted: string) => void;
}) {
  const [settled, setSettled] = useState<string | null>(() => loadSettledFormState(form.id));
  const [values, setValues] = useState<Record<string, string>>({});
  const [revealed, setRevealed] = useState<Record<string, boolean>>({});
  const [err, setErr] = useState<string | null>(null);

  if (settled) {
    return (
      <div className="w-full max-w-[96%] rounded-[20px] border border-border/75 bg-card px-4 py-3 text-xs flex items-center justify-between gap-2">
        <span className="font-medium text-foreground">{form.title}</span>
        <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/14 px-2 py-0.5 text-[10.5px] font-semibold text-emerald-600 dark:text-emerald-400">
          <Check className="size-3" /> Submitted
        </span>
      </div>
    );
  }

  const handleSubmit = () => {
    for (const f of form.fields) {
      if (f.required && !(values[f.name] ?? "").trim()) {
        setErr(`Please fill in "${f.label}".`);
        return;
      }
    }
    setErr(null);
    const lines = form.fields
      .map((f) => {
        const val = (values[f.name] ?? "").trim();
        if (!val) return null;
        return `${f.label}: ${f.type === "password" ? "••••••••" : val}`;
      })
      .filter((x): x is string => Boolean(x));
    const displaySummary = lines.join("\n") || "Submitted";
    const sendPayload = form.fields
      .map((f) => {
        const val = (values[f.name] ?? "").trim();
        return val ? `${f.label}: ${val}` : null;
      })
      .filter(Boolean)
      .join("\n");
    saveSettledFormState(form.id, displaySummary);
    setSettled(displaySummary);
    onSubmitFields(sendPayload || form.title);
  };

  return (
    <div
      data-testid="bot-fields-form-card"
      className="bot-card-in w-full max-w-[96%] rounded-[22px] border border-border/80 bg-card p-3.5 shadow-sm space-y-2.5"
    >
      <div>
        <div className="text-[14.5px] font-semibold text-foreground">{form.title}</div>
        {form.description ? (
          <div className="mt-0.5 text-[12px] text-foreground-subtle">{form.description}</div>
        ) : null}
      </div>

      <div className="space-y-2">
        {form.fields.map((f) => {
          const val = values[f.name] ?? "";
          if (f.type === "select" && f.options && f.options.length > 0) {
            return (
              <div key={f.name} className="space-y-1">
                <label className="text-[11.5px] font-medium text-foreground-subtle">{f.label}</label>
                <BotCustomSelect
                  title={f.label}
                  value={val}
                  onChange={(v) => setValues((prev) => ({ ...prev, [f.name]: v }))}
                  placeholder={f.placeholder || `Choose ${f.label}`}
                  options={f.options.map((o) => ({ value: o, label: o }))}
                />
              </div>
            );
          }
          if (f.type === "textarea") {
            return (
              <div key={f.name} className="space-y-1">
                <label className="text-[11.5px] font-medium text-foreground-subtle">{f.label}</label>
                <textarea
                  rows={3}
                  value={val}
                  onChange={(e) => setValues((prev) => ({ ...prev, [f.name]: e.target.value }))}
                  placeholder={f.placeholder || f.label}
                  className="w-full rounded-xl border border-border/75 bg-background px-3 py-2 text-xs text-foreground outline-none"
                />
              </div>
            );
          }
          if (f.type === "password") {
            const isShown = Boolean(revealed[f.name]);
            return (
              <div key={f.name} className="space-y-1">
                <label className="text-[11.5px] font-medium text-foreground-subtle">{f.label}</label>
                <div className="flex items-center rounded-xl border border-border/75 bg-background px-3 py-1.5">
                  <input
                    type={isShown ? "text" : "password"}
                    value={val}
                    onChange={(e) => setValues((prev) => ({ ...prev, [f.name]: e.target.value }))}
                    placeholder={f.placeholder || f.label}
                    className="min-w-0 flex-1 bg-transparent text-xs text-foreground outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => setRevealed((r) => ({ ...r, [f.name]: !r[f.name] }))}
                    className="ml-2 text-foreground-subtle"
                  >
                    {isShown ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                  </button>
                </div>
              </div>
            );
          }
          return (
            <div key={f.name} className="space-y-1">
              <label className="text-[11.5px] font-medium text-foreground-subtle">{f.label}</label>
              <input
                type={f.type === "email" ? "email" : "text"}
                inputMode={f.type === "otp" ? "numeric" : undefined}
                value={val}
                onChange={(e) => setValues((prev) => ({ ...prev, [f.name]: e.target.value }))}
                placeholder={f.placeholder || f.label}
                className={`w-full rounded-xl border border-border/75 bg-background px-3 py-2 text-xs text-foreground outline-none ${
                  f.type === "otp" ? "font-mono tracking-[0.28em] text-center text-sm font-semibold" : ""
                }`}
              />
            </div>
          );
        })}
      </div>

      {err ? <div className="text-[11.5px] font-medium text-red-500">{err}</div> : null}

      <div className="flex justify-end gap-2 pt-0.5">
        <button
          type="button"
          onClick={() => {
            saveSettledFormState(form.id, "Cancelled");
            setSettled("Cancelled");
          }}
          className="rounded-full bg-surface px-3.5 py-1.5 text-xs font-medium text-foreground-subtle"
        >
          Cancel
        </button>
        <button
          type="button"
          onClick={handleSubmit}
          className="inline-flex items-center gap-1.5 rounded-full bg-violet-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
        >
          <Send className="size-3" /> {form.submitLabel || "Submit"}
        </button>
      </div>
    </div>
  );
}

// ── 6. Living Synchronized Activity Line + Typing Dots (GrokBot Effects Gallery) ──

export function BotTypingDotsBubble({
  calm = false,
  noEnterAnim = false,
}: {
  calm?: boolean;
  noEnterAnim?: boolean;
}) {
  return (
    <div
      data-testid="bot-typing-dots"
      className={`${noEnterAnim ? "" : "bot-msg-rise "}bot-typing-pill ${calm ? "calm" : ""}`}
      aria-label="Bot is typing"
    >
      <span className="bot-typing-dot" />
      <span className="bot-typing-dot" />
      <span className="bot-typing-dot" />
    </div>
  );
}

function normalizeLivePhase(rawPhase: string | undefined, fallback: BotExpressionState): BotExpressionState {
  switch ((rawPhase || "").toLowerCase()) {
    case "searching":
      return "searching";
    case "reading":
      return "reading";
    case "writing":
    case "streaming":
      return "writing";
    case "running":
      return "running";
    case "controlling":
      return "controlling";
    case "working":
      return "working";
    case "blocked":
      return "blocked";
    case "thinking":
      return "thinking";
    default:
      return fallback;
  }
}

export function BotActivityStatusLine({
  bot,
  mode,
  customLabel,
  liveStatus,
  exiting = false,
}: {
  bot: BotSummary;
  mode: "thinking" | "blocked" | "working";
  customLabel?: string;
  liveStatus?: {
    active?: boolean;
    phase?: string;
    label?: string;
    detail?: string;
    modelUsed?: string;
    elapsedMs?: number;
  } | null;
  exiting?: boolean;
}) {
  const [localElapsedSecs, setLocalElapsedSecs] = useState(0);

  const rawPhase = useMemo<{
    verb: BotExpressionState;
    label: string;
    detail: string;
  }>(() => {
    if (customLabel) {
      return {
        verb: mode === "blocked" ? "blocked" : mode === "working" ? "working" : "thinking",
        label: customLabel,
        detail: "",
      };
    }
    if (mode === "blocked") {
      return { verb: "blocked", label: BOT_STATUS_PHRASES.blocked[0], detail: "" };
    }
    if (liveStatus?.active && liveStatus.label?.trim()) {
      return {
        verb: normalizeLivePhase(liveStatus.phase, mode === "working" ? "working" : "thinking"),
        label: liveStatus.label.trim().replace(/\.{1,3}$|…$/, ""),
        detail: (liveStatus.detail || "").trim(),
      };
    }
    if (mode === "working") {
      return { verb: "working", label: "Working", detail: "" };
    }
    return { verb: "thinking", label: "Thinking", detail: "" };
  }, [customLabel, mode, liveStatus?.active, liveStatus?.phase, liveStatus?.label, liveStatus?.detail]);

  // Exact GrokBot T3t 1200ms minimum hold rule so rapid real status transitions roll cleanly
  // instead of flickering unreadable text frames.
  const [displayedPhase, setDisplayedPhase] = useState(rawPhase);
  const lastRollMsRef = useRef<number>(Date.now());
  const rollTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (rawPhase.label === displayedPhase.label && rawPhase.verb === displayedPhase.verb) {
      if (rawPhase.detail !== displayedPhase.detail) {
        setDisplayedPhase((prev) => ({ ...prev, detail: rawPhase.detail }));
      }
      return;
    }
    const elapsedSinceRoll = Date.now() - lastRollMsRef.current;
    const waitMs = Math.max(0, 1200 - elapsedSinceRoll);
    if (rollTimerRef.current !== null) {
      window.clearTimeout(rollTimerRef.current);
      rollTimerRef.current = null;
    }
    if (waitMs === 0) {
      lastRollMsRef.current = Date.now();
      setDisplayedPhase(rawPhase);
    } else {
      rollTimerRef.current = window.setTimeout(() => {
        rollTimerRef.current = null;
        lastRollMsRef.current = Date.now();
        setDisplayedPhase(rawPhase);
      }, waitMs);
    }
    return () => {
      if (rollTimerRef.current !== null) {
        window.clearTimeout(rollTimerRef.current);
        rollTimerRef.current = null;
      }
    };
  }, [rawPhase, displayedPhase.label, displayedPhase.verb, displayedPhase.detail]);

  const currentPhase = displayedPhase;

  // Synchronize the Bot's live engine state across Header, Sidebar, Voice & Activity line
  // driven strictly by REAL model/tool telemetry (zero fake timers!).
  useEffect(() => {
    setBotEmotion(bot.id, currentPhase.verb, {
      statusLabel: currentPhase.label,
    });
  }, [bot.id, currentPhase.verb, currentPhase.label]);

  useEffect(() => {
    const start = Date.now();
    setLocalElapsedSecs(0);
    const secTimer = window.setInterval(() => {
      setLocalElapsedSecs(Math.floor((Date.now() - start) / 1000));
    }, 500);
    return () => {
      window.clearInterval(secTimer);
    };
  }, [mode, customLabel]);

  const elapsedSecs =
    liveStatus?.active && typeof liveStatus.elapsedMs === "number" && liveStatus.elapsedMs > 0
      ? Math.max(localElapsedSecs, Math.floor(liveStatus.elapsedMs / 1000))
      : localElapsedSecs;

  return (
    <div
      data-testid="bot-activity-status-line"
      data-exiting={exiting ? "true" : "false"}
      className={`flex min-h-9 flex-col justify-center gap-0.5 pl-1 pt-0.5 ${
        exiting ? "bot-activity-exiting" : ""
      }`}
    >
      <div className="flex items-center gap-2.5">
        <span className="bot-activity-mark shrink-0">
          <BotMascotAvatar
            botId={bot.id}
            shape={bot.avatarShape}
            color={bot.avatarColor}
            imageUrl={bot.avatarImageUrl}
            size={22}
            mood={currentPhase.verb}
            seed={bot.botKey}
          />
        </span>
        <div className="bot-activity-bub flex min-w-0 items-center gap-1.5 text-[14.5px] leading-snug">
          <div className="relative inline-flex min-w-0 items-center overflow-hidden">
            <AnimatePresence mode="wait" initial={false}>
              <motion.span
                key={currentPhase.label}
                initial={{ opacity: 0, y: 12 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -12 }}
                transition={{ duration: 0.28, ease: [0.165, 0.84, 0.44, 1] }}
                className="bot-shimmer-subtle block truncate font-medium"
                data-testid="bot-activity-status-label"
              >
                {currentPhase.label}…
              </motion.span>
            </AnimatePresence>
          </div>
          {elapsedSecs >= 1 ? (
            <span className="shrink-0 text-[13.5px] text-foreground-subtle/75 tabular-nums">
              · {elapsedSecs}s
            </span>
          ) : null}
        </div>
      </div>
      {currentPhase.detail ? (
        <div
          data-testid="bot-activity-status-detail"
          className="pl-[32px] pr-2 text-[12px] leading-snug text-foreground-subtle/75 line-clamp-1"
        >
          {currentPhase.detail}
        </div>
      ) : null}
    </div>
  );
}
