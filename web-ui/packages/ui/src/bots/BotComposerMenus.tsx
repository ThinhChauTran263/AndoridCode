/**
 * Shared Bots & Group Room Composer Popovers + Synchronized Living Mention Chips:
 *
 * 1. `BotSlashCommandMenu` — Minimalist vertical `/` slash menu (NO header, NO footer —
 *    pure compact rows: `[15px crisp icon] [command name] [muted 1-line description]`).
 *    Shared identically across 1-on-1 Bots and Group Rooms with live prefix/fuzzy filtering!
 * 2. `BotPlusActionMenu` — Compact keyboard-safe `+` popover (5 core actions, synchronized
 *    between 1-on-1 Bots and Group Rooms so it never overflows the status bar when IME opens).
 * 3. `BotMentionChip` & `renderTextWithBotMentions` — Living synchronized `@mention` pills
 *    (`[BotMascotAvatar botId={member.id}] + Bot Name [+ x]`) sharing the exact `bot:${id}`
 *    engine with sidebar, header, and message avatars so every instance animates in lockstep!
 */
import { type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Brain,
  CalendarClock,
  ClipboardPaste,
  Download,
  FileSearch,
  Globe,
  HelpCircle,
  ImagePlus,
  KeyRound,
  ListChecks,
  Minimize2,
  Newspaper,
  Paperclip,
  Plug2,
  RotateCcw,
  ShieldCheck,
  SlidersHorizontal,
  Target,
  Users,
  Wand2,
  X,
  type LucideIcon,
} from "lucide-react";
import { BotSkillsIcon } from "./BotCustomIcons.js";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import type { BotSkillItem, MascotShape } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

export interface BotSlashCommandItem {
  name: string;
  description: string;
  icon: LucideIcon;
  /** If true, selecting inserts `/name ` into composer so user can type arguments. */
  takesArgs?: boolean;
  /** Default argument hint placeholder when inserting. */
  insertTemplate?: string;
}

export function buildBotSlashCommands(skills: BotSkillItem[] = []): BotSlashCommandItem[] {
  const base: BotSlashCommandItem[] = [
    {
      name: "goal",
      description: "Add or track an active goal until finished.",
      icon: Target,
      takesArgs: true,
      insertTemplate: "/goal ",
    },
    {
      name: "compact",
      description: "Summarize conversation history to free up context.",
      icon: Minimize2,
    },
    {
      name: "remember",
      description: "Pin a permanent fact to this Bot's memory.",
      icon: Brain,
      takesArgs: true,
      insertTemplate: "/remember ",
    },
    {
      name: "schedule",
      description: "Run an instruction on a recurring schedule or trigger.",
      icon: CalendarClock,
    },
    {
      name: "browser",
      description: "Open and automate a web page in AndroidCode Browser.",
      icon: Globe,
      takesArgs: true,
      insertTemplate: "/browser ",
    },
    {
      name: "plan",
      description: "Plan carefully step-by-step before executing a task.",
      icon: ListChecks,
      takesArgs: true,
      insertTemplate: "/plan ",
    },
    {
      name: "review",
      description: "Audit workspace changes or recent output for issues.",
      icon: FileSearch,
    },
    {
      name: "model",
      description: "Switch active model or reasoning effort level.",
      icon: SlidersHorizontal,
    },
    {
      name: "skills",
      description: "Browse installed skills (SKILL.md) or teach a task.",
      icon: Wand2,
    },
    {
      name: "connectors",
      description: "Manage App Connectors & Plugins for this Bot.",
      icon: Plug2,
    },
    {
      name: "vault",
      description: "Open encrypted Vault for logins, cards, contacts & env secrets.",
      icon: KeyRound,
    },
    {
      name: "safety",
      description: "Configure permissions, auto-review rules & secret vault.",
      icon: ShieldCheck,
    },
    {
      name: "whatsnew",
      description: "See latest AndroidCode Bot capabilities & updates.",
      icon: Newspaper,
    },
    {
      name: "export",
      description: "Export this conversation transcript as Markdown.",
      icon: Download,
    },
    {
      name: "clear",
      description: "Start a fresh thread while keeping memories & goals.",
      icon: RotateCcw,
    },
    {
      name: "help",
      description: "List all available slash commands and shortcuts.",
      icon: HelpCircle,
    },
  ];

  for (const sk of skills) {
    base.push({
      name: `skill:${sk.slug}`,
      description: sk.description || `Run skill: ${sk.name}`,
      icon: Wand2,
      takesArgs: true,
      insertTemplate: `/skill:${sk.slug} `,
    });
  }

  return base;
}

export function buildRoomSlashCommands(): BotSlashCommandItem[] {
  return [
    {
      name: "goal",
      description: "Assign a shared room goal to the Coordinator.",
      icon: Target,
      takesArgs: true,
      insertTemplate: "/goal ",
    },
    {
      name: "compact",
      description: "Summarize recent multi-bot discussion into a crisp brief.",
      icon: Minimize2,
    },
    {
      name: "remember",
      description: "Pin a shared fact to room Coordinator & shared memory.",
      icon: Brain,
      takesArgs: true,
      insertTemplate: "/remember ",
    },
    {
      name: "browser",
      description: "Ask the room to open or inspect a web page in Browser.",
      icon: Globe,
      takesArgs: true,
      insertTemplate: "/browser ",
    },
    {
      name: "plan",
      description: "Have the team collaborate on a step-by-step plan.",
      icon: ListChecks,
      takesArgs: true,
      insertTemplate: "/plan ",
    },
    {
      name: "members",
      description: "View room member Bots, Coordinator & handoff limits.",
      icon: Users,
    },
    {
      name: "skills",
      description: "Open Skills (SKILL.md) & Teach-a-Task for this team.",
      icon: Wand2,
    },
    {
      name: "connectors",
      description: "Manage App Connectors & Plugins for this team.",
      icon: Plug2,
    },
    {
      name: "vault",
      description: "Open encrypted Vault for logins, cards, contacts & env secrets.",
      icon: KeyRound,
    },
    {
      name: "whatsnew",
      description: "See latest AndroidCode Bot & Room capabilities.",
      icon: Newspaper,
    },
    {
      name: "export",
      description: "Export the full room transcript as Markdown.",
      icon: Download,
    },
    {
      name: "help",
      description: "Show available room commands and @mention tips.",
      icon: HelpCircle,
    },
  ];
}

export function filterSlashCommands(
  commands: BotSlashCommandItem[],
  query: string,
): BotSlashCommandItem[] {
  const q = query.trim().toLowerCase();
  if (!q) return commands;
  const starts = commands.filter((c) => c.name.toLowerCase().startsWith(q));
  const includes = commands.filter(
    (c) =>
      !c.name.toLowerCase().startsWith(q) &&
      (c.name.toLowerCase().includes(q) || c.description.toLowerCase().includes(q)),
  );
  return [...starts, ...includes];
}

export function BotSlashCommandMenu({
  open,
  commands,
  activeIndex = 0,
  onSelect,
  testId = "bots-slash-menu",
}: {
  open: boolean;
  commands: BotSlashCommandItem[];
  activeIndex?: number;
  onSelect: (cmd: BotSlashCommandItem) => void;
  testId?: string;
}) {
  return (
    <AnimatePresence>
      {open && commands.length > 0 ? (
        <motion.div
          key="bot-slash-command-menu"
          initial={{ opacity: 0, y: 8, scale: 0.985 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: 6, scale: 0.985 }}
          transition={botSprings.snappy}
          data-testid={testId}
          role="listbox"
          className="pointer-events-auto mb-1.5 max-h-[min(38vh,244px)] w-full overflow-y-auto rounded-[18px] border border-border/80 bg-card/98 p-1 shadow-[0_14px_34px_-8px_rgba(0,0,0,0.2)] backdrop-blur-xl"
        >
          <div className="space-y-0.5">
            {commands.map((cmd, idx) => {
              const Icon = cmd.icon;
              const isActive = idx === activeIndex;
              return (
                <button
                  key={cmd.name}
                  type="button"
                  role="option"
                  aria-selected={isActive}
                  data-testid={`${testId}-item-${cmd.name}`}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => onSelect(cmd)}
                  className={`flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-left transition-colors ${
                    isActive
                      ? "bg-surface text-foreground"
                      : "text-foreground/95 hover:bg-surface/75 active:bg-surface"
                  }`}
                >
                  <Icon
                    className="size-[15px] shrink-0 text-foreground-subtle"
                    strokeWidth={1.85}
                  />
                  <span className="shrink-0 text-[13.5px] font-semibold tracking-[-0.01em] text-foreground">
                    {cmd.name}
                  </span>
                  <span className="min-w-0 flex-1 truncate text-[12.5px] font-normal text-foreground-subtle">
                    {cmd.description}
                  </span>
                </button>
              );
            })}
          </div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}

/**
 * Synchronized, Compact, Keyboard-Safe `+` Action Popover shared by 1-on-1 Bots & Group Room.
 * Strictly keeps the 5 high-value everyday actions so it never overflows the status bar when
 * the Android soft keyboard opens. Slash-driven utilities live cleanly inside `/`.
 */
export function BotPlusActionMenu({
  open,
  onClose,
  onAttachFiles,
  onAttachImages,
  onPasteClipboard,
  onOpenSkills,
  onOpenConnectors,
  testId = "bots-quick-actions-popover",
  itemPrefix = "bots-quick",
}: {
  open: boolean;
  onClose: () => void;
  onAttachFiles: () => void;
  onAttachImages: () => void;
  onPasteClipboard: () => void;
  onOpenSkills?: () => void;
  onOpenConnectors?: () => void;
  testId?: string;
  itemPrefix?: string;
}) {
  return (
    <AnimatePresence>
      {open ? (
        <>
          <div className="fixed inset-0 z-20" onClick={onClose} />
          <motion.div
            key="bot-plus-action-menu"
            initial={{ opacity: 0, y: 10, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.96 }}
            transition={botSprings.snappy}
            data-testid={testId}
            className="pointer-events-auto absolute bottom-full left-0 z-30 mb-2 flex max-h-[min(42vh,264px)] w-[252px] flex-col gap-0.5 overflow-y-auto rounded-[20px] border border-border/80 bg-card/98 p-1.5 shadow-[0_14px_36px_-8px_rgba(0,0,0,0.2)] backdrop-blur-xl"
          >
            <button
              type="button"
              data-testid={`${itemPrefix}-attach-files`}
              onClick={() => {
                onClose();
                onAttachFiles();
              }}
              className="flex items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface active:bg-surface"
            >
              <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-surface text-foreground">
                <Paperclip className="size-4" />
              </span>
              <span className="truncate">Attach files</span>
            </button>

            <button
              type="button"
              data-testid={`${itemPrefix}-attach-images`}
              onClick={() => {
                onClose();
                onAttachImages();
              }}
              className="flex items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface active:bg-surface"
            >
              <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-surface text-foreground">
                <ImagePlus className="size-4" />
              </span>
              <span className="truncate">Photos &amp; Images</span>
            </button>

            <button
              type="button"
              data-testid={`${itemPrefix}-paste-clipboard`}
              onClick={() => {
                onClose();
                onPasteClipboard();
              }}
              className="flex items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface active:bg-surface"
            >
              <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-surface text-foreground">
                <ClipboardPaste className="size-4" />
              </span>
              <span className="truncate">Paste from clipboard</span>
            </button>

            {onOpenSkills || onOpenConnectors ? (
              <div className="my-0.5 border-t border-border/55" />
            ) : null}

            {onOpenSkills ? (
              <button
                type="button"
                data-testid={`${itemPrefix}-skills`}
                onClick={() => {
                  onClose();
                  onOpenSkills();
                }}
                className="flex items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface active:bg-surface"
              >
                <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-surface text-foreground">
                  <BotSkillsIcon className="size-4" />
                </span>
                <span className="truncate">Skills &amp; Teach-a-Task</span>
              </button>
            ) : null}

            {onOpenConnectors ? (
              <button
                type="button"
                data-testid={`${itemPrefix}-connectors`}
                onClick={() => {
                  onClose();
                  onOpenConnectors();
                }}
                className="flex items-center gap-2.5 rounded-xl px-2.5 py-2 text-left text-[13.5px] font-medium text-foreground transition-colors hover:bg-surface active:bg-surface"
              >
                <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-surface text-foreground">
                  <Plug2 className="size-4" />
                </span>
                <span className="truncate">App Connectors &amp; Plugins</span>
              </button>
            ) : null}
          </motion.div>
        </>
      ) : null}
    </AnimatePresence>
  );
}

export interface MentionableBotInfo {
  id: string;
  botKey: string;
  name: string;
  avatarShape: MascotShape;
  avatarColor: string;
  avatarImageUrl?: string | null;
}

/**
 * Living synchronized `@mention` chip for Composer (with optional `×`) and Chat Messages.
 * Always passes the canonical `botId={bot.id}` so its mascot moves & blinks in 100% frame-exact
 * lockstep with the Bot header, sidebar, and message avatars!
 */
export function BotMentionChip({
  bot,
  everyone = false,
  onRemove,
  inverted = false,
  compact = false,
  testId,
}: {
  bot?: MentionableBotInfo;
  everyone?: boolean;
  onRemove?: () => void;
  inverted?: boolean;
  compact?: boolean;
  testId?: string;
}) {
  if (everyone) {
    return (
      <span
        data-testid={testId}
        className={`inline-flex max-w-[200px] items-center gap-1 rounded-full align-middle font-semibold leading-none ${
          compact ? "px-1.5 py-0.5 text-[12.5px]" : "py-0.5 pr-1.5 pl-1.5 text-[13px]"
        } ${
          inverted
            ? "bg-white/20 text-white"
            : "border border-[#2563EB]/25 bg-[#2563EB]/10 text-[#2563EB] dark:border-[#60A5FA]/30 dark:bg-[#2563EB]/20 dark:text-[#93C5FD]"
        }`}
      >
        <Users className={compact ? "size-3 shrink-0" : "size-3.5 shrink-0"} />
        <span className="truncate">Everyone</span>
        {onRemove ? (
          <button
            type="button"
            onClick={onRemove}
            aria-label="Remove Everyone mention"
            className="ml-0.5 flex size-4 shrink-0 items-center justify-center rounded-full hover:bg-black/10 dark:hover:bg-white/15"
          >
            <X className="size-2.5" />
          </button>
        ) : null}
      </span>
    );
  }
  if (!bot) return null;

  return (
    <span
      data-testid={testId}
      className={`inline-flex max-w-[268px] items-center gap-1.5 rounded-full align-middle font-semibold leading-none ${
        compact ? "py-0.5 pr-2 pl-1 text-[12.5px]" : "py-0.5 pr-1.5 pl-1 text-[13px]"
      } ${
        inverted
          ? "bg-white/20 text-white"
          : "border border-border/75 bg-surface/95 text-foreground shadow-2xs"
      }`}
    >
      <span className="inline-flex shrink-0 items-center justify-center">
        <BotMascotAvatar
          botId={bot.id}
          shape={bot.avatarShape}
          color={bot.avatarColor}
          imageUrl={bot.avatarImageUrl ?? undefined}
          size={compact ? 16 : 18}
          mood="idle"
          seed={bot.botKey}
        />
      </span>
      <span className="truncate">{bot.name}</span>
      {onRemove ? (
        <button
          type="button"
          onClick={onRemove}
          aria-label={`Remove ${bot.name} mention`}
          className="ml-0.5 flex size-4 shrink-0 items-center justify-center rounded-full text-foreground-subtle hover:bg-black/10 hover:text-foreground dark:hover:bg-white/15"
        >
          <X className="size-2.5" />
        </button>
      ) : null}
    </span>
  );
}

/**
 * Replaces raw `@bot-key` or `@everyone` tokens inside user bubbles / plain text with
 * living synchronized `BotMentionChip` pills (`[BotMascotAvatar + Bot Name]`).
 */
export function renderTextWithBotMentions(
  text: string,
  members: MentionableBotInfo[],
  inverted = false,
): ReactNode {
  if (!text || (!text.includes("@") && members.length === 0)) return text;

  const byKey = new Map<string, MentionableBotInfo>();
  for (const m of members) {
    byKey.set(m.botKey.toLowerCase(), m);
    byKey.set(m.name.toLowerCase(), m);
  }

  const escapedKeys = Array.from(byKey.keys())
    .sort((a, b) => b.length - a.length)
    .map((k) => k.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  const patternParts = ["everyone", "all", ...escapedKeys];
  if (patternParts.length === 0) return text;

  const regex = new RegExp(`@(${patternParts.join("|")})(?![\\w-])`, "gi");
  const out: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let keyIdx = 0;

  while ((match = regex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      out.push(text.slice(lastIndex, match.index));
    }
    const token = (match[1] ?? "").toLowerCase();
    if (token === "everyone" || token === "all") {
      out.push(
        <BotMentionChip
          key={`mn-all-${keyIdx++}`}
          everyone
          compact
          inverted={inverted}
          testId="bots-inline-mention-everyone"
        />,
      );
    } else {
      const matchedBot = byKey.get(token);
      if (matchedBot) {
        out.push(
          <BotMentionChip
            key={`mn-${matchedBot.id}-${keyIdx++}`}
            bot={matchedBot}
            compact
            inverted={inverted}
            testId={`bots-inline-mention-${matchedBot.botKey}`}
          />,
        );
      } else {
        out.push(match[0]);
      }
    }
    lastIndex = match.index + match[0].length;
  }

  if (lastIndex === 0) return text;
  if (lastIndex < text.length) {
    out.push(text.slice(lastIndex));
  }
  return out;
}
