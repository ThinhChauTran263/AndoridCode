/**
 * Bot Team Setup Wizard ("Build a Bot Team")
 * + Shared User Memory & External Memory Importer (ChatGPT / Claude / Grok / Markdown).
 */
import { useEffect, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  Brain,
  Check,
  Lock,
  Plus,
  Trash2,
  Unlock,
  Upload,
  X,
} from "lucide-react";
import { BotCrewIcon } from "./BotCustomIcons.js";
import {
  botsApi,
  type BotListResponse,
  type TeamWizardPack,
  type UserSharedMemory,
} from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";
import { BotCustomSelect } from "./BotCustomSelect.js";

export function BotTeamWizardSheet({
  open,
  initialTab = "wizard",
  onClose,
  onTeamLaunched,
}: {
  open: boolean;
  initialTab?: "wizard" | "shared_memory";
  onClose: () => void;
  onTeamLaunched: (next: BotListResponse, createdGroupId?: string) => void;
}) {
  const [tab, setTab] = useState<"wizard" | "shared_memory">(initialTab);
  const [packs, setPacks] = useState<TeamWizardPack[]>([]);
  const [sharedMemories, setSharedMemories] = useState<UserSharedMemory[]>([]);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  // Add shared memory form
  const [newCategory, setNewCategory] = useState("Profile");
  const [newContent, setNewContent] = useState("");
  const [newLocked, setNewLocked] = useState(true);

  // External import form (ChatGPT / Claude / Grok / Markdown)
  const [importSource, setImportSource] = useState<"auto" | "chatgpt" | "claude" | "grok" | "markdown">("auto");
  const [importText, setImportText] = useState("");

  useEffect(() => {
    if (!open) return;
    setTab(initialTab);
    botsApi
      .listTeamWizardPacks()
      .then((r) => setPacks(r.packs ?? []))
      .catch(() => {});
    botsApi
      .listSharedMemories()
      .then((r) => setSharedMemories(r.memories ?? []))
      .catch(() => {});
  }, [open, initialTab]);

  const flash = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3600);
  };

  const handleLaunchPack = async (packId: string) => {
    setBusyId(packId);
    try {
      const res = await botsApi.launchTeamWizardPack(packId);
      onTeamLaunched(res, res.createdGroupId);
      onClose();
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to launch team");
    } finally {
      setBusyId(null);
    }
  };

  const handleAddShared = async () => {
    if (!newContent.trim()) return;
    setBusyId("add-shared");
    try {
      const res = await botsApi.saveSharedMemory({
        category: newCategory.trim() || "Profile",
        content: newContent.trim(),
        locked: newLocked,
      });
      setSharedMemories(res.memories ?? []);
      setNewContent("");
      flash("Saved to Shared Memory");
    } catch (e) {
      flash(e instanceof Error ? e.message : "Failed to save");
    } finally {
      setBusyId(null);
    }
  };

  const handleImportExternal = async () => {
    if (!importText.trim()) return;
    setBusyId("import");
    try {
      const res = await botsApi.importExternalMemory({
        rawText: importText,
        source: importSource,
      });
      const updated = await botsApi.listSharedMemories();
      setSharedMemories(updated.memories ?? []);
      setImportText("");
      flash(
        `Imported ${res.importedCount} memories (${res.detectedSource}) · skipped ${res.skippedSecrets} secrets, ${res.skippedForgotten} forgotten.`,
      );
    } catch (e) {
      flash(e instanceof Error ? e.message : "Memory import failed");
    } finally {
      setBusyId(null);
    }
  };

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="team-wizard-sheet"
          initial={{ opacity: 0, y: 24 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 20 }}
          transition={botSprings.sheet}
          className="fixed inset-0 z-[140] flex flex-col bg-background"
          data-testid="bots-team-wizard-sheet"
        >
          {/* Header */}
          <div className="flex items-center justify-between border-b border-border/60 px-4 py-3">
            <div className="flex items-center gap-2.5">
              <button
                type="button"
                onClick={onClose}
                className="flex size-9 items-center justify-center rounded-full border border-border/70 bg-card text-foreground"
              >
                <X className="size-4" />
              </button>
              <div>
                <h2 className="text-base font-bold text-foreground">
                  {tab === "wizard" ? "Bot Team Wizard" : "Shared Memory & Import"}
                </h2>
                <p className="text-[11px] text-foreground-subtle">
                  {tab === "wizard"
                    ? "Launch a ready-made bot crew, coordinator, and group chat in one tap"
                    : "Manage global memories & import from ChatGPT, Claude, or Grok"}
                </p>
              </div>
            </div>
          </div>

          {/* Switcher */}
          <div className="px-4 pt-3">
            <div className="grid grid-cols-2 gap-1 rounded-2xl border border-border/70 bg-card p-1">
              <button
                type="button"
                onClick={() => setTab("wizard")}
                data-testid="wizard-tab-packs"
                className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-xs font-semibold ${
                  tab === "wizard"
                    ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                    : "text-foreground-subtle"
                }`}
              >
                <BotCrewIcon className="size-3.5" /> Team Packs
              </button>
              <button
                type="button"
                onClick={() => setTab("shared_memory")}
                data-testid="wizard-tab-shared-memory"
                className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-xs font-semibold ${
                  tab === "shared_memory"
                    ? "border border-violet-500/35 bg-violet-600/14 text-violet-700 dark:border-violet-400/35 dark:bg-violet-500/20 dark:text-violet-200"
                    : "text-foreground-subtle"
                }`}
              >
                <Brain className="size-3.5" /> Shared Memory ({sharedMemories.length})
              </button>
            </div>
          </div>

          {toast ? (
            <div className="mx-4 mt-2.5 rounded-xl border border-emerald-500/35 bg-emerald-500/12 px-3 py-2 text-xs font-medium text-emerald-500">
              {toast}
            </div>
          ) : null}

          <div className="flex-1 overflow-y-auto px-4 py-4 pb-10 space-y-3">
            {tab === "wizard" ? (
              packs.map((pack) => (
                <div
                  key={pack.id}
                  className="rounded-2xl border border-border/80 bg-card p-4 space-y-2.5"
                  data-testid={`wizard-pack-${pack.id}`}
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex items-center gap-2.5">
                      <span
                        className="flex size-10 shrink-0 items-center justify-center rounded-2xl"
                        style={{ backgroundColor: `${pack.color}22`, color: pack.color }}
                      >
                        <BotCrewIcon className="size-5" />
                      </span>
                      <div>
                        <div className="text-sm font-bold text-foreground">{pack.title}</div>
                        <div className="text-xs text-foreground-subtle leading-snug">
                          {pack.subtitle}
                        </div>
                      </div>
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5 text-[10.5px] text-foreground-subtle">
                    <span className="rounded-full bg-surface px-2.5 py-0.5 font-medium text-foreground">
                      {pack.templateIds.length} specialist bots
                    </span>
                    <span className="rounded-full bg-surface px-2.5 py-0.5">
                      Group: {pack.groupChatTitle}
                    </span>
                    <span className="rounded-full bg-primary/12 px-2.5 py-0.5 text-primary">
                      Includes coordinator
                    </span>
                  </div>
                  <button
                    type="button"
                    disabled={busyId !== null}
                    onClick={() => void handleLaunchPack(pack.id)}
                    data-testid={`wizard-launch-${pack.id}`}
                    className="flex w-full items-center justify-center gap-1.5 rounded-full bg-violet-600 py-2.5 text-xs font-semibold text-white hover:bg-violet-700 disabled:opacity-50 dark:bg-violet-500"
                  >
                    <BotCrewIcon className="size-3.5" />
                    {busyId === pack.id ? "Launching team..." : "Launch Team"}
                  </button>
                </div>
              ))
            ) : (
              <>
                {/* Add Shared User Memory */}
                <div className="rounded-2xl border border-border/80 bg-card p-4 space-y-2.5">
                  <div className="text-xs font-bold text-foreground">
                    Add Shared Memory (readable by all bots unless disabled)
                  </div>
                  <div className="flex gap-2">
                    <input
                      type="text"
                      value={newCategory}
                      onChange={(e) => setNewCategory(e.target.value)}
                      placeholder="Category (Profile...)"
                      className="w-32 rounded-xl border border-border/80 bg-background px-2.5 py-2 text-xs text-foreground outline-none"
                    />
                    <input
                      type="text"
                      value={newContent}
                      onChange={(e) => setNewContent(e.target.value)}
                      placeholder="e.g., Timezone UTC-8, prefer concise replies..."
                      className="flex-1 rounded-xl border border-border/80 bg-background px-3 py-2 text-xs text-foreground outline-none"
                    />
                  </div>
                  <div className="flex items-center justify-between">
                    <button
                      type="button"
                      onClick={() => setNewLocked((v) => !v)}
                      className="inline-flex items-center gap-1.5 text-xs text-foreground-subtle"
                    >
                      {newLocked ? <Lock className="size-3.5 text-amber-500" /> : <Unlock className="size-3.5" />}
                      {newLocked ? "Locked (bots cannot edit)" : "Bots can update"}
                    </button>
                    <button
                      type="button"
                      disabled={!newContent.trim() || busyId !== null}
                      onClick={() => void handleAddShared()}
                      className="inline-flex items-center gap-1 rounded-full bg-violet-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 dark:bg-violet-500"
                    >
                      <Plus className="size-3.5" /> Save
                    </button>
                  </div>
                </div>

                {/* Import from ChatGPT / Claude / Grok / Markdown */}
                <div className="rounded-2xl border border-primary/30 bg-card p-4 space-y-2.5">
                  <div className="flex items-center justify-between">
                    <span className="flex items-center gap-1.5 text-xs font-bold text-foreground">
                      <Upload className="size-3.5 text-primary" />
                      Import from ChatGPT / Claude / Grok / Markdown
                    </span>
                    <BotCustomSelect
                      ariaLabel="Import source format"
                      title="Memory import source"
                      variant="compact"
                      value={importSource}
                      onChange={(v) =>
                        setImportSource(
                          v as "auto" | "chatgpt" | "claude" | "grok" | "markdown",
                        )
                      }
                      options={[
                        { value: "auto", label: "Auto-detect" },
                        { value: "chatgpt", label: "ChatGPT JSON" },
                        { value: "claude", label: "Claude Export" },
                        { value: "grok", label: "Grok Bot" },
                        { value: "markdown", label: "Markdown / Text" },
                      ]}
                    />
                  </div>
                  <textarea
                    rows={4}
                    value={importText}
                    onChange={(e) => setImportText(e.target.value)}
                    placeholder="Paste ChatGPT/Claude/Grok JSON export or bullet list of memories... (secrets & duplicates auto-filtered)"
                    className="w-full rounded-xl border border-border/80 bg-background p-2.5 font-mono text-xs text-foreground outline-none"
                  />
                  <button
                    type="button"
                    disabled={!importText.trim() || busyId !== null}
                    onClick={() => void handleImportExternal()}
                    data-testid="shared-memory-import-btn"
                    className="flex w-full items-center justify-center gap-1.5 rounded-full bg-primary py-2 text-xs font-semibold text-primary-foreground disabled:opacity-50"
                  >
                    <Check className="size-3.5" />
                    {busyId === "import" ? "Importing & filtering secrets..." : "Import Safely"}
                  </button>
                </div>

                {/* Shared Memory List */}
                <div className="space-y-2">
                  {sharedMemories.map((m) => (
                    <div
                      key={m.id}
                      className="flex items-start justify-between gap-2 rounded-2xl border border-border/70 bg-card p-3"
                    >
                      <div className="min-w-0 flex-1 space-y-1">
                        <div className="flex items-center gap-1.5 text-[10.5px] text-foreground-subtle">
                          <span className="rounded-full bg-surface px-2 py-0.5 font-semibold text-foreground">
                            {m.category}
                          </span>
                          {m.sourceImport ? (
                            <span className="rounded-full bg-primary/10 px-2 py-0.5 text-primary">
                              {m.sourceImport}
                            </span>
                          ) : null}
                          {m.locked ? <Lock className="size-3 text-amber-500" /> : null}
                        </div>
                        <p className="text-xs text-foreground leading-relaxed">{m.content}</p>
                      </div>
                      <button
                        type="button"
                        onClick={async () => {
                          const res = await botsApi.deleteSharedMemory(m.id);
                          setSharedMemories(res.memories ?? []);
                        }}
                        className="p-1 text-foreground-subtle hover:text-red-500"
                        aria-label="Forget memory"
                      >
                        <Trash2 className="size-3.5" />
                      </button>
                    </div>
                  ))}
                  {sharedMemories.length === 0 ? (
                    <p className="py-4 text-center text-xs text-foreground-subtle">
                      No shared memories yet. Add one above or import from ChatGPT, Claude, or Grok.
                    </p>
                  ) : null}
                </div>
              </>
            )}
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
