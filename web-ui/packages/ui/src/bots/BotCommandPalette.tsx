/**
 * Global Offline FTS5 Search & Command Palette (`Cmd/Ctrl+K`) across all Bots,
 * Messages, Routines/Schedules, Shared User Memories, and Quick Actions.
 */
import { useEffect, useState } from "react";
import { motion, AnimatePresence } from "motion/react";
import {
  Brain,
  CalendarClock,
  MessageSquare,
  Plus,
  Search,
  Users,
  X,
} from "lucide-react";
import { BotCrewIcon } from "./BotCustomIcons.js";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { botsApi, formatRelativeTimeVi, type MascotShape } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

export function BotCommandPalette({
  open,
  onClose,
  onSelectBot,
  onOpenCreate,
  onOpenWizard,
  onOpenGroupDialog,
}: {
  open: boolean;
  onClose: () => void;
  onSelectBot: (botId: string) => void;
  onOpenCreate: () => void;
  onOpenWizard: () => void;
  onOpenGroupDialog: () => void;
}) {
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [results, setResults] = useState<{
    bots: Array<{
      id: string;
      name: string;
      description: string;
      avatarShape: MascotShape;
      avatarColor: string;
      paused: boolean;
    }>;
    messages: Array<{
      msgId: string;
      botId: string;
      botName: string;
      role: string;
      snippet: string;
      createdAtMs: number;
    }>;
    schedules: Array<{
      id: string;
      botId: string;
      botName: string;
      title: string;
      cronExpr: string;
    }>;
    sharedMemories: Array<{ id: string; category: string; content: string }>;
  }>({ bots: [], messages: [], schedules: [], sharedMemories: [] });

  useEffect(() => {
    if (!open) return;
    const timer = setTimeout(() => {
      setLoading(true);
      botsApi
        .globalSearch(query)
        .then((res) => setResults(res))
        .catch(() => {})
        .finally(() => setLoading(false));
    }, 120);
    return () => clearTimeout(timer);
  }, [open, query]);

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          key="bot-cmd-palette"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[145] flex items-start justify-center bg-black/55 p-3 pt-12 backdrop-blur-xs"
          onClick={onClose}
          data-testid="bots-command-palette"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: -12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: -10 }}
            transition={botSprings.snappy}
            onClick={(e) => e.stopPropagation()}
            className="flex max-h-[80vh] w-full max-w-lg flex-col overflow-hidden rounded-3xl border border-border/80 bg-card shadow-2xl"
          >
            {/* Search Input */}
            <div className="flex items-center gap-2.5 border-b border-border/60 px-4 py-3">
              <Search className="size-4.5 text-foreground-subtle" />
              <input
                type="text"
                autoFocus
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search bots, messages, routines, memories..."
                className="flex-1 bg-transparent text-sm text-foreground outline-none placeholder:text-foreground-subtle/75"
              />
              {loading ? (
                <span className="text-[10px] text-foreground-subtle">Searching...</span>
              ) : null}
              <button type="button" onClick={onClose} className="text-foreground-subtle">
                <X className="size-4" />
              </button>
            </div>

            <div className="flex-1 overflow-y-auto p-3 space-y-4">
              {/* Quick Commands */}
              <div>
                <div className="mb-1.5 px-2 text-[10.5px] font-semibold uppercase tracking-wide text-foreground-subtle">
                  Quick Actions
                </div>
                <div className="grid grid-cols-3 gap-1.5">
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenCreate();
                    }}
                    className="flex items-center gap-1.5 rounded-xl border border-border/70 bg-background px-2.5 py-2 text-xs font-medium text-foreground hover:border-primary/40"
                  >
                    <Plus className="size-3.5 text-primary" /> New Bot
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenWizard();
                    }}
                    className="flex items-center gap-1.5 rounded-xl border border-border/70 bg-background px-2.5 py-2 text-xs font-medium text-foreground hover:border-primary/40"
                  >
                    <BotCrewIcon className="size-3.5 text-violet-500" /> Build Team
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenGroupDialog();
                    }}
                    className="flex items-center gap-1.5 rounded-xl border border-border/70 bg-background px-2.5 py-2 text-xs font-medium text-foreground hover:border-primary/40"
                  >
                    <Users className="size-3.5 text-emerald-500" /> Group Chat
                  </button>
                </div>
              </div>

              {/* Bots */}
              {results.bots.length > 0 ? (
                <div>
                  <div className="mb-1.5 px-2 text-[10.5px] font-semibold uppercase tracking-wide text-foreground-subtle">
                    Bots ({results.bots.length})
                  </div>
                  <div className="space-y-1">
                    {results.bots.map((b) => (
                      <button
                        key={b.id}
                        type="button"
                        onClick={() => {
                          onClose();
                          onSelectBot(b.id);
                        }}
                        className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left hover:bg-surface"
                      >
                        <BotMascotAvatar
                          shape={b.avatarShape}
                          color={b.avatarColor}
                          size={28}
                          mood="still"
                          seed={b.id}
                        />
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-xs font-semibold text-foreground">
                            {b.name}
                          </div>
                          <div className="truncate text-[11px] text-foreground-subtle">
                            {b.description}
                          </div>
                        </div>
                      </button>
                    ))}
                  </div>
                </div>
              ) : null}

              {/* FTS5 Chat Messages */}
              {results.messages.length > 0 ? (
                <div>
                  <div className="mb-1.5 flex items-center gap-1 px-2 text-[10.5px] font-semibold uppercase tracking-wide text-foreground-subtle">
                    <MessageSquare className="size-3" /> Messages ({results.messages.length})
                  </div>
                  <div className="space-y-1">
                    {results.messages.map((m) => (
                      <button
                        key={m.msgId}
                        type="button"
                        onClick={() => {
                          onClose();
                          onSelectBot(m.botId);
                        }}
                        className="w-full rounded-xl border border-border/50 bg-background/60 px-3 py-2 text-left hover:border-primary/40"
                      >
                        <div className="flex items-center justify-between text-[10.5px] text-foreground-subtle">
                          <span className="font-semibold text-foreground">{m.botName}</span>
                          <span>{formatRelativeTimeVi(m.createdAtMs)}</span>
                        </div>
                        <div className="mt-0.5 line-clamp-2 text-xs text-foreground-subtle">
                          {m.snippet}
                        </div>
                      </button>
                    ))}
                  </div>
                </div>
              ) : null}

              {/* Schedules */}
              {results.schedules.length > 0 ? (
                <div>
                  <div className="mb-1.5 flex items-center gap-1 px-2 text-[10.5px] font-semibold uppercase tracking-wide text-foreground-subtle">
                    <CalendarClock className="size-3" /> Routines ({results.schedules.length})
                  </div>
                  <div className="space-y-1">
                    {results.schedules.map((s) => (
                      <button
                        key={s.id}
                        type="button"
                        onClick={() => {
                          onClose();
                          onSelectBot(s.botId);
                        }}
                        className="flex w-full items-center justify-between rounded-xl px-2.5 py-2 text-left text-xs hover:bg-surface"
                      >
                        <span className="font-medium text-foreground">
                          {s.botName} · {s.title}
                        </span>
                        <span className="font-mono text-[10.5px] text-foreground-subtle">
                          {s.cronExpr}
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
              ) : null}

              {/* Shared Memories */}
              {results.sharedMemories.length > 0 ? (
                <div>
                  <div className="mb-1.5 flex items-center gap-1 px-2 text-[10.5px] font-semibold uppercase tracking-wide text-foreground-subtle">
                    <Brain className="size-3" /> Shared Memory ({results.sharedMemories.length})
                  </div>
                  <div className="space-y-1">
                    {results.sharedMemories.map((m) => (
                      <div
                        key={m.id}
                        className="rounded-xl border border-border/50 bg-background/60 px-3 py-2 text-xs text-foreground"
                      >
                        <span className="mr-1.5 rounded bg-surface px-1.5 py-0.5 text-[10px] font-semibold">
                          {m.category}
                        </span>
                        {m.content}
                      </div>
                    ))}
                  </div>
                </div>
              ) : null}
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
