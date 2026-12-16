/**
 * Complete GrokBot-grade "Share as template..." conversational workflow:
 * - Image 6: `ShareAsTemplateConfirmModal` ("Share as template?" Cancel / Continue)
 * - Image 7: `CreateShareLinkConfirmModal` ("Create share link?" Cancel / Share)
 * - Image 9: `BotInlineTemplateCard` rendered inline inside the Bot chat timeline
 * - Images 10–13: `BotTemplateDetailsSheet` with full drill-down into
 *   Instructions, Memories, and Skills (`getting-started` + Bot skills) + Copy link + Settings menu!
 */
import { useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Copy,
  EyeOff,
  Globe,
  Settings,
  Share,
  Trash2,
  X,
} from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import type { BotSharedTemplate } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

const TEMPLATE_CARD_RE =
  /<<<ANDROIDCODE_BOT_TEMPLATE_CARD>>>([\s\S]*?)<<<END_ANDROIDCODE_BOT_TEMPLATE_CARD>>>/g;

export function extractTemplateCardIds(content: string): string[] {
  const ids: string[] = [];
  if (!content.includes("<<<ANDROIDCODE_BOT_TEMPLATE_CARD>>>")) return ids;
  TEMPLATE_CARD_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = TEMPLATE_CARD_RE.exec(content)) !== null) {
    try {
      const parsed = JSON.parse(match[1].trim()) as { templateId?: string };
      if (parsed.templateId) ids.push(parsed.templateId);
    } catch {
      // ignore malformed token
    }
  }
  return ids;
}

export function stripTemplateCardBlocks(content: string): string {
  if (!content.includes("<<<ANDROIDCODE_BOT_TEMPLATE_CARD>>>")) return content;
  return content.replace(TEMPLATE_CARD_RE, "").trim();
}

/**
 * Image 6: "Share as template?" confirmation dialog before Bot drafts a sanitized template in chat.
 */
export function ShareAsTemplateConfirmModal({
  open,
  busy,
  onCancel,
  onContinue,
}: {
  open: boolean;
  busy: boolean;
  onCancel: () => void;
  onContinue: () => void;
}) {
  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="share-template-confirm-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[150] flex items-center justify-center bg-black/45 px-6 backdrop-blur-[2px]"
          onClick={() => {
            if (!busy) onCancel();
          }}
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.94, y: 10 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.94, y: 8 }}
            transition={botSprings.snappy}
            onClick={(e) => e.stopPropagation()}
            data-testid="bots-share-template-confirm"
            className="w-full max-w-[330px] rounded-[28px] border border-border/75 bg-card p-6 shadow-2xl"
          >
            <h3 className="text-[19px] font-semibold tracking-tight text-foreground">
              Share as template?
            </h3>
            <p className="mt-2.5 text-[14.5px] leading-[1.52] text-foreground-subtle">
              Your Bot will create a template in the conversation from its instructions,
              memories, skills, and routines.
            </p>
            <div className="mt-6 flex items-center justify-end gap-5">
              <button
                type="button"
                disabled={busy}
                onClick={onCancel}
                data-testid="bots-share-confirm-cancel"
                className="text-[15px] font-medium text-foreground-subtle hover:text-foreground disabled:opacity-40"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={onContinue}
                data-testid="bots-share-confirm-continue"
                className="text-[15px] font-semibold text-foreground hover:opacity-80 disabled:opacity-40"
              >
                {busy ? "Creating..." : "Continue"}
              </button>
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}

/**
 * Image 7: "Create share link?" confirmation dialog when publishing a draft template.
 */
export function CreateShareLinkConfirmModal({
  open,
  busy,
  onCancel,
  onConfirmShare,
}: {
  open: boolean;
  busy: boolean;
  onCancel: () => void;
  onConfirmShare: () => void;
}) {
  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="publish-link-confirm-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[155] flex items-center justify-center bg-black/45 px-6 backdrop-blur-[2px]"
          onClick={() => {
            if (!busy) onCancel();
          }}
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.94, y: 10 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.94, y: 8 }}
            transition={botSprings.snappy}
            onClick={(e) => e.stopPropagation()}
            data-testid="bots-publish-link-confirm"
            className="w-full max-w-[330px] rounded-[28px] border border-border/75 bg-card p-6 shadow-2xl"
          >
            <h3 className="text-[19px] font-semibold tracking-tight text-foreground">
              Create share link?
            </h3>
            <p className="mt-2.5 text-[14.5px] leading-[1.52] text-foreground-subtle">
              This creates a shareable link to a copy of your Bot setup. If you delete or
              unpublish the template later, the link will be disabled.
            </p>
            <div className="mt-6 flex items-center justify-end gap-5">
              <button
                type="button"
                disabled={busy}
                onClick={onCancel}
                data-testid="bots-publish-confirm-cancel"
                className="text-[15px] font-medium text-foreground-subtle hover:text-foreground disabled:opacity-40"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={onConfirmShare}
                data-testid="bots-publish-confirm-share"
                className="text-[15px] font-semibold text-foreground hover:opacity-80 disabled:opacity-40"
              >
                {busy ? "Sharing..." : "Share"}
              </button>
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}

/**
 * Image 9: Inline Bot Template Card rendered directly inside the conversation timeline.
 */
export function BotInlineTemplateCard({
  template,
  onViewDetails,
  onRequestPublish,
  onCopyLink,
}: {
  template: BotSharedTemplate;
  onViewDetails: (tpl: BotSharedTemplate) => void;
  onRequestPublish: (tpl: BotSharedTemplate) => void;
  onCopyLink: (tpl: BotSharedTemplate) => void;
}) {
  const [copied, setCopied] = useState(false);

  const handleCopy = () => {
    onCopyLink(template);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div
      data-testid={`bot-inline-template-card-${template.id}`}
      className="w-full max-w-[320px] overflow-hidden rounded-[24px] border border-border/75 bg-card p-4 shadow-[0_2px_12px_rgba(0,0,0,0.04)]"
    >
      {/* Top Meta Row */}
      <div className="flex items-center gap-1.5 text-[12.5px]">
        <Share className="size-3.5 text-foreground-subtle" />
        <span className="font-semibold text-foreground">Template</span>
        <span
          data-testid={`bot-template-status-${template.id}`}
          className={
            template.published
              ? "font-medium text-emerald-600 dark:text-emerald-400"
              : "text-foreground-subtle"
          }
        >
          {template.published ? "Published" : "Unpublished"}
        </span>
      </div>

      {/* Title & 3-line Description */}
      <h4 className="mt-2.5 text-[17px] font-semibold tracking-tight text-foreground leading-snug">
        {template.name}
      </h4>
      <p className="mt-1 line-clamp-3 text-[13.5px] leading-[1.45] text-foreground-subtle">
        {template.description}
      </p>

      {/* Soft Tinted Mascot Stage */}
      <div
        className="mt-3.5 flex h-[156px] w-full items-center justify-center rounded-[18px]"
        style={{
          background: `radial-gradient(circle at 50% 44%, ${template.avatarColor}2E 0%, ${template.avatarColor}16 58%, ${template.avatarColor}08 100%)`,
        }}
      >
        <BotMascotAvatar
          shape={template.avatarShape}
          color={template.avatarColor}
          size={72}
          mood="idle"
          seed={template.id}
          interactive
        />
      </div>

      {/* Action Buttons: View details | Publish (or Copy link) */}
      <div className="mt-3.5 grid grid-cols-2 gap-2">
        <button
          type="button"
          onClick={() => onViewDetails(template)}
          data-testid={`bot-template-view-details-${template.id}`}
          className="flex h-10 items-center justify-center rounded-full bg-surface px-3 text-[13.5px] font-semibold text-foreground transition-colors active:opacity-80 hover:bg-surface/80"
        >
          View details
        </button>
        {template.published ? (
          <button
            type="button"
            onClick={handleCopy}
            data-testid={`bot-template-copy-link-${template.id}`}
            className="flex h-10 items-center justify-center gap-1.5 rounded-full bg-violet-600 px-3 text-[13.5px] font-semibold text-white transition-colors hover:bg-violet-700 active:opacity-85 dark:bg-violet-500"
          >
            {copied ? <Check className="size-3.5" /> : null}
            {copied ? "Copied" : "Copy link"}
          </button>
        ) : (
          <button
            type="button"
            onClick={() => onRequestPublish(template)}
            data-testid={`bot-template-publish-btn-${template.id}`}
            className="flex h-10 items-center justify-center rounded-full bg-violet-600 px-3 text-[13.5px] font-semibold text-white transition-colors hover:bg-violet-700 active:opacity-85 dark:bg-violet-500"
          >
            Publish
          </button>
        )}
      </div>
    </div>
  );
}

type DetailSection = "root" | "instructions" | "memories" | "skills";

/**
 * Images 10–13: Full-screen Template Details Sheet with drill-down into
 * Instructions, Memories, and Skills + Settings gear + Sticky "Copy link" footer!
 */
export function BotTemplateDetailsSheet({
  template,
  onClose,
  onRequestPublish,
  onUnpublish,
  onDelete,
  onCopyLink,
}: {
  template: BotSharedTemplate | null;
  onClose: () => void;
  onRequestPublish: (tpl: BotSharedTemplate) => void;
  onUnpublish: (tpl: BotSharedTemplate) => Promise<void>;
  onDelete: (tpl: BotSharedTemplate) => Promise<void>;
  onCopyLink: (tpl: BotSharedTemplate) => void;
}) {
  const [section, setSection] = useState<DetailSection>("root");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [expandedMemId, setExpandedMemId] = useState<string | null>(null);
  const [selectedSkillId, setSelectedSkillId] = useState<string | null>(null);
  const [copiedFooter, setCopiedFooter] = useState(false);
  const [copiedJson, setCopiedJson] = useState(false);

  const handleClose = () => {
    setSection("root");
    setSettingsOpen(false);
    setExpandedMemId(null);
    setSelectedSkillId(null);
    onClose();
  };

  const handleFooterAction = () => {
    if (!template) return;
    if (!template.published) {
      onRequestPublish(template);
      return;
    }
    onCopyLink(template);
    setCopiedFooter(true);
    window.setTimeout(() => setCopiedFooter(false), 1800);
  };

  const selectedSkill =
    template && selectedSkillId
      ? template.skills.find((s) => s.id === selectedSkillId) ?? null
      : null;

  return (
    <AnimatePresence>
      {template ? (
        <motion.div
          key="bot-template-details-sheet"
          initial={{ opacity: 0, y: 28 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 24 }}
          transition={botSprings.sheet}
          data-testid="bots-template-details-sheet"
          className="fixed inset-0 z-[142] flex flex-col bg-background"
        >
          {/* Top Bar */}
          <div className="relative flex items-center justify-between px-4 pt-3.5 pb-2.5">
            {section === "root" ? (
              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                onClick={handleClose}
                aria-label="Close template details"
                data-testid="bots-template-details-close"
                className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
              >
                <X className="size-4.5" />
              </motion.button>
            ) : (
              <div className="flex items-center gap-3">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => {
                    if (selectedSkillId) {
                      setSelectedSkillId(null);
                    } else {
                      setSection("root");
                    }
                  }}
                  aria-label="Back"
                  data-testid="bots-template-sub-back"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <h2 className="text-[18px] font-semibold text-foreground">
                  {selectedSkill
                    ? selectedSkill.name
                    : section === "instructions"
                      ? "Instructions"
                      : section === "memories"
                        ? "Memories"
                        : "Skills"}
                </h2>
              </div>
            )}

            {section === "root" ? (
              <div className="relative">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setSettingsOpen((v) => !v)}
                  aria-label="Template settings"
                  data-testid="bots-template-settings-btn"
                  className="flex size-10 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-xs"
                >
                  <Settings className="size-4.5" />
                </motion.button>

                <AnimatePresence>
                  {settingsOpen ? (
                    <>
                      <div
                        className="fixed inset-0 z-10"
                        onClick={() => setSettingsOpen(false)}
                      />
                      <motion.div
                        initial={{ opacity: 0, scale: 0.94, y: -6 }}
                        animate={{ opacity: 1, scale: 1, y: 0 }}
                        exit={{ opacity: 0, scale: 0.94, y: -6 }}
                        transition={botSprings.snappy}
                        style={{ transformOrigin: "top right" }}
                        data-testid="bots-template-settings-menu"
                        className="absolute top-12 right-0 z-20 w-56 rounded-2xl border border-border/80 bg-card p-1.5 shadow-2xl"
                      >
                        {template.published ? (
                          <button
                            type="button"
                            onClick={async () => {
                              setSettingsOpen(false);
                              await onUnpublish(template);
                            }}
                            data-testid="bots-template-unpublish-btn"
                            className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[14px] font-medium text-foreground hover:bg-surface"
                          >
                            <EyeOff className="size-4 text-foreground-subtle" />
                            <span>Unpublish template</span>
                          </button>
                        ) : (
                          <button
                            type="button"
                            onClick={() => {
                              setSettingsOpen(false);
                              onRequestPublish(template);
                            }}
                            className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[14px] font-medium text-foreground hover:bg-surface"
                          >
                            <Globe className="size-4 text-foreground-subtle" />
                            <span>Publish template</span>
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => {
                            void navigator.clipboard?.writeText(template.blueprintJson);
                            setCopiedJson(true);
                            window.setTimeout(() => setCopiedJson(false), 1600);
                            setSettingsOpen(false);
                          }}
                          className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[14px] font-medium text-foreground hover:bg-surface"
                        >
                          <Copy className="size-4 text-foreground-subtle" />
                          <span>{copiedJson ? "Copied JSON" : "Copy blueprint JSON"}</span>
                        </button>
                        <button
                          type="button"
                          onClick={async () => {
                            setSettingsOpen(false);
                            await onDelete(template);
                            handleClose();
                          }}
                          data-testid="bots-template-delete-btn"
                          className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2.5 text-left text-[14px] font-medium text-red-500 hover:bg-red-500/10"
                        >
                          <Trash2 className="size-4" />
                          <span>Delete template</span>
                        </button>
                      </motion.div>
                    </>
                  ) : null}
                </AnimatePresence>
              </div>
            ) : (
              <div className="size-10" />
            )}
          </div>

          {/* Scrollable Body */}
          <div className="flex-1 overflow-y-auto px-4 pb-28">
            {section === "root" ? (
              <div className="mx-auto max-w-md pt-4">
                {/* Centered Mascot + Title + Description (Image 10) */}
                <div className="flex flex-col items-center text-center px-3">
                  <BotMascotAvatar
                    shape={template.avatarShape}
                    color={template.avatarColor}
                    size={76}
                    mood="idle"
                    seed={template.id}
                    interactive
                  />
                  <h2 className="mt-4 text-[21px] font-semibold tracking-tight text-foreground">
                    {template.name}
                  </h2>
                  <p className="mt-2 max-w-[320px] text-[14.5px] leading-[1.52] text-foreground-subtle">
                    {template.description}
                  </p>
                  <div className="mt-3 inline-flex items-center gap-1.5 rounded-full border border-border/75 bg-card px-3 py-1 text-[11.5px] font-medium text-foreground-subtle">
                    <span
                      className={`size-2 rounded-full ${
                        template.published ? "bg-emerald-500" : "bg-foreground-subtle/40"
                      }`}
                    />
                    {template.published
                      ? "Published · Live in Marketplace"
                      : "Unpublished draft · Private"}
                  </div>
                </div>

                {/* Details Grouped Card (Image 10) */}
                <div className="mt-7">
                  <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                    Details
                  </div>
                  <div className="overflow-hidden rounded-[22px] border border-border/70 bg-card divide-y divide-border/55">
                    <button
                      type="button"
                      onClick={() => setSection("instructions")}
                      data-testid="bots-template-row-instructions"
                      className="flex w-full items-center justify-between px-4 py-4 text-left text-[15.5px] font-medium text-foreground active:bg-surface hover:bg-surface/60"
                    >
                      <span>Instructions</span>
                      <ChevronRight className="size-4.5 text-foreground-subtle" />
                    </button>
                    <button
                      type="button"
                      onClick={() => setSection("memories")}
                      data-testid="bots-template-row-memories"
                      className="flex w-full items-center justify-between px-4 py-4 text-left text-[15.5px] font-medium text-foreground active:bg-surface hover:bg-surface/60"
                    >
                      <span>Memories</span>
                      <div className="flex items-center gap-2 text-foreground-subtle">
                        <span className="text-[13.5px]">{template.memories.length}</span>
                        <ChevronRight className="size-4.5" />
                      </div>
                    </button>
                    <button
                      type="button"
                      onClick={() => setSection("skills")}
                      data-testid="bots-template-row-skills"
                      className="flex w-full items-center justify-between px-4 py-4 text-left text-[15.5px] font-medium text-foreground active:bg-surface hover:bg-surface/60"
                    >
                      <span>Skills</span>
                      <div className="flex items-center gap-2 text-foreground-subtle">
                        <span className="text-[13.5px]">{template.skills.length}</span>
                        <ChevronRight className="size-4.5" />
                      </div>
                    </button>
                  </div>
                </div>

                {/* Stripped Privacy Notice */}
                {template.strippedSummary.length > 0 ? (
                  <div className="mt-4 rounded-2xl border border-border/60 bg-surface/60 px-3.5 py-2.5 text-[12px] text-foreground-subtle">
                    <span className="font-semibold text-foreground">Privacy protected:</span>{" "}
                    {template.strippedSummary.join(" · ")}
                  </div>
                ) : null}
              </div>
            ) : section === "instructions" ? (
              /* Image 11: Instructions Sub-view */
              <div className="mx-auto max-w-md pt-3" data-testid="bots-template-instructions-view">
                <div className="mb-2 px-3 text-[13px] font-medium text-foreground-subtle">
                  Instructions
                </div>
                <div className="rounded-[22px] border border-border/70 bg-card p-4 text-[15px] leading-[1.6] text-foreground whitespace-pre-wrap">
                  {template.instructions}
                </div>
              </div>
            ) : section === "memories" ? (
              /* Image 12: Memories Sub-view */
              <div className="mx-auto max-w-md pt-3" data-testid="bots-template-memories-view">
                {template.memories.length === 0 ? (
                  <div className="rounded-[22px] border border-border/70 bg-card px-5 py-8 text-center text-sm text-foreground-subtle">
                    No reusable memories included in this template.
                  </div>
                ) : (
                  <div className="overflow-hidden rounded-[22px] border border-border/70 bg-card divide-y divide-border/55">
                    {template.memories.map((mem) => {
                      const expanded = expandedMemId === mem.id;
                      return (
                        <button
                          key={mem.id}
                          type="button"
                          onClick={() => setExpandedMemId(expanded ? null : mem.id)}
                          className="w-full px-4 py-3.5 text-left transition-colors active:bg-surface hover:bg-surface/50"
                        >
                          <div className="flex items-center justify-between gap-3">
                            <span
                              className={`text-[15px] text-foreground ${
                                expanded ? "font-medium whitespace-pre-wrap" : "truncate"
                              }`}
                            >
                              {mem.content}
                            </span>
                            {expanded ? (
                              <ChevronDown className="size-4 shrink-0 text-foreground-subtle" />
                            ) : (
                              <ChevronRight className="size-4 shrink-0 text-foreground-subtle" />
                            )}
                          </div>
                          {expanded && mem.topic ? (
                            <div className="mt-1.5 text-[11.5px] font-medium text-foreground-subtle">
                              Topic: {mem.topic}
                            </div>
                          ) : null}
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            ) : selectedSkill ? (
              /* Skill Markdown Inspector */
              <div className="mx-auto max-w-md pt-3" data-testid="bots-template-skill-detail">
                <div className="rounded-[22px] border border-border/70 bg-card p-4 space-y-2">
                  <div className="text-[13px] font-medium text-foreground-subtle">
                    {selectedSkill.description}
                  </div>
                  <pre className="mt-2 whitespace-pre-wrap font-mono text-[12.5px] leading-relaxed text-foreground">
                    {selectedSkill.markdown}
                  </pre>
                </div>
              </div>
            ) : (
              /* Image 13: Skills Sub-view */
              <div className="mx-auto max-w-md pt-3" data-testid="bots-template-skills-view">
                {template.skills.length === 0 ? (
                  <div className="rounded-[22px] border border-border/70 bg-card px-5 py-8 text-center text-sm text-foreground-subtle">
                    No skills included in this template.
                  </div>
                ) : (
                  <div className="overflow-hidden rounded-[22px] border border-border/70 bg-card divide-y divide-border/55">
                    {template.skills.map((sk) => (
                      <button
                        key={sk.id}
                        type="button"
                        onClick={() => setSelectedSkillId(sk.id)}
                        data-testid={`bots-template-skill-${sk.slug}`}
                        className="flex w-full items-center justify-between gap-3 px-4 py-4 text-left transition-colors active:bg-surface hover:bg-surface/50"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="text-[16px] font-medium text-foreground">
                            {sk.name}
                          </div>
                          <p className="mt-0.5 line-clamp-2 text-[13.5px] leading-snug text-foreground-subtle">
                            {sk.description}
                          </p>
                        </div>
                        <ChevronRight className="size-4.5 shrink-0 text-foreground-subtle" />
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Sticky Bottom Full-Width Black Pill CTA (Images 10–13) */}
          <div className="pointer-events-none fixed inset-x-0 bottom-0 z-10 bg-gradient-to-t from-background via-background/95 to-transparent px-4 pt-4 pb-5">
            <div className="pointer-events-auto mx-auto max-w-md">
              <motion.button
                type="button"
                whileTap={{ scale: 0.98 }}
                onClick={handleFooterAction}
                data-testid="bots-template-footer-copy-link"
                className="flex h-[52px] w-full items-center justify-center gap-2 rounded-full bg-violet-600 text-[16px] font-semibold text-white shadow-lg hover:bg-violet-700 dark:bg-violet-500"
              >
                {copiedFooter ? <Check className="size-4.5" /> : null}
                <span>
                  {copiedFooter
                    ? "Link copied"
                    : template.published
                      ? "Copy link"
                      : "Publish & copy link"}
                </span>
              </motion.button>
            </div>
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
