/**
 * Dedicated Bots Settings Sheet — Calm Apple / GrokBot Design Language
 *
 * Visually unified with clean grouped cards, crisp vivid blue (#2563EB) toggles,
 * and anchored inline dropdown menus (zero harsh black switches, zero third-party naming):
 *  - Appearance (Theme: Follow system / Light / Dark, Accent: Blue / Bot color, Spell check)
 *  - Notifications (In-app stacked alerts, Do Not Disturb, Preview stack, Per-Bot live toggles)
 *  - Sounds & Audio (Master toggle, Volume, Voice Chat open/close & Notification chimes)
 *  - Motion & Expressions (Effects Gallery studio launcher)
 */
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Bot, ChevronLeft, ChevronRight, KeyRound, Play, Settings, X } from "lucide-react";
import { useZCodeStore } from "@/store/StoreProvider.js";
import type { Theme } from "@/useTheme.js";
import { BotMotionStudioIcon } from "./BotCustomIcons.js";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { BotPersonalizationTab } from "./BotPersonalizationTab.js";
import {
  BotBlueSwitch,
  BotInlineDropdown,
  BotSettingsSection,
  saveBotAppearancePrefs,
  useBotAppearancePrefs,
  type BotAccentMode,
} from "./BotSettingsPrimitives.js";
import { BotVaultView } from "./BotVaultView.js";
import { GB } from "./botBieuCamCore.js";
import {
  NOTIFICATION_SOUND_OPTIONS,
  VOICE_END_SOUND_OPTIONS,
  VOICE_START_SOUND_OPTIONS,
  previewBotSoundCue,
  saveBotSoundPrefs,
  toggleBotNotificationsMuted,
  useBotSoundPrefs,
  type BotSoundChoice,
} from "./botSoundEffects.js";
import { triggerBotCompletionPopupPreview } from "./BotCompletionBannerHost.js";
import { EffectsGalleryModal } from "./BotSoundsAndEffectsSettings.js";
import { botsApi, MASCOT_SHAPES, type BotSummary } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

const TOTAL_BOT_STATES = Object.keys(GB.hB).length;
const TOTAL_MASCOT_SHAPES = MASCOT_SHAPES.length;

const THEME_OPTIONS = [
  { value: "system", label: "Follow system" },
  { value: "zai-light", label: "Light" },
  { value: "zai-dark", label: "Dark" },
];

const ACCENT_OPTIONS = [
  { value: "blue", label: "Blue" },
  { value: "bot_color", label: "Bot color" },
];

const VOICE_START_DROPDOWN_OPTIONS = VOICE_START_SOUND_OPTIONS.map((o) => ({
  value: o.id,
  label: o.label,
  description: o.description,
}));

const VOICE_END_DROPDOWN_OPTIONS = VOICE_END_SOUND_OPTIONS.map((o) => ({
  value: o.id,
  label: o.label,
  description: o.description,
}));

const NOTIF_DROPDOWN_OPTIONS = NOTIFICATION_SOUND_OPTIONS.map((o) => ({
  value: o.id,
  label: o.label,
  description: o.description,
}));

export interface BotSettingsSheetProps {
  open: boolean;
  initialSection?: "general" | "bot" | "vault";
  bots: BotSummary[];
  dndActive: boolean;
  onToggleDnd: (active: boolean) => void;
  onOpenConnectors?: () => void;
  onClose: () => void;
}

export const BotSettingsSheet = memo(function BotSettingsSheet({
  open,
  initialSection = "general",
  bots,
  dndActive,
  onToggleDnd,
  onOpenConnectors,
  onClose,
}: BotSettingsSheetProps) {
  const prefs = useBotSoundPrefs();
  const appearance = useBotAppearancePrefs();
  const theme = useZCodeStore((s) => s.theme);
  const setTheme = useZCodeStore((s) => s.setTheme);
  const [section, setSection] = useState<"general" | "bot" | "vault">(initialSection);
  const [mobileScreen, setMobileScreen] = useState<"menu" | "detail">(
    initialSection === "vault" ? "detail" : "menu",
  );
  const [isDesktop, setIsDesktop] = useState<boolean>(() =>
    typeof window !== "undefined" ? window.matchMedia("(min-width: 768px)").matches : false,
  );
  const [vaultCount, setVaultCount] = useState<number | null>(null);
  const [galleryOpen, setGalleryOpen] = useState(false);
  const wasOpenRef = useRef(false);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const mql = window.matchMedia("(min-width: 768px)");
    const onChange = (e: MediaQueryListEvent) => setIsDesktop(e.matches);
    setIsDesktop(mql.matches);
    mql.addEventListener("change", onChange);
    return () => mql.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    if (open && !wasOpenRef.current) {
      setSection(initialSection);
      setMobileScreen(initialSection === "vault" ? "detail" : "menu");
      void botsApi
        .listVaultItems()
        .then((res) => setVaultCount((res.items ?? []).length))
        .catch(() => {});
    }
    wasOpenRef.current = open;
  }, [open, initialSection]);

  const handleThemeChange = useCallback((v: string) => setTheme(v as Theme), [setTheme]);
  const handleAccentChange = useCallback(
    (v: string) => saveBotAppearancePrefs({ accentMode: v as BotAccentMode }),
    [],
  );
  const handleCloseGallery = useCallback(() => setGalleryOpen(false), []);

  const normalizedThemeValue =
    theme === "light" || theme === "zai-light"
      ? "zai-light"
      : theme === "dark" || theme === "zai-dark"
        ? "zai-dark"
        : "system";

  const mutedSet = useMemo(() => new Set(prefs.mutedBotIds), [prefs.mutedBotIds]);

  const sortedBots = useMemo(() => {
    const visible = bots.filter((b) => !b.hidden);
    return [...visible].sort((a, b) => {
      const am = mutedSet.has(a.id) ? 0 : 1;
      const bm = mutedSet.has(b.id) ? 0 : 1;
      if (am !== bm) return am - bm;
      if (a.isPrimary !== b.isPrimary) return a.isPrimary ? -1 : 1;
      return a.name.localeCompare(b.name);
    });
  }, [bots, mutedSet]);

  const mutedCount = useMemo(
    () => sortedBots.filter((b) => mutedSet.has(b.id)).length,
    [sortedBots, mutedSet],
  );

  const updateChoice = (
    key: "voiceStartCue" | "voiceEndCue" | "notificationCue",
    value: string,
  ) => {
    const choice = value as BotSoundChoice;
    saveBotSoundPrefs({ [key]: choice });
    if (choice !== "none") {
      previewBotSoundCue(choice);
    }
  };

  const handleUnmuteAll = () => {
    const previouslyMuted = [...prefs.mutedBotIds];
    saveBotSoundPrefs({ mutedBotIds: [] });
    for (const id of previouslyMuted) {
      void botsApi.setBotNotifications(id, true).catch(() => {});
    }
  };

  const navItems = [
    { id: "general", label: "General", Icon: Settings },
    { id: "bot", label: "Bot", Icon: Bot },
    { id: "vault", label: "Vault", Icon: KeyRound },
  ] as const;

  const sectionTitle = section === "vault" ? "Vault" : section === "bot" ? "Bot" : "General";

  return (
    <>
      <AnimatePresence>
        {open ? (
          <motion.div
            key="bots-settings-sheet"
            initial={{ opacity: 0, y: 22 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 18 }}
            transition={botSprings.sheet}
            data-testid="bots-settings-sheet"
            className="fixed inset-0 z-[138] flex flex-col bg-background text-foreground md:flex-row"
          >
            {isDesktop ? (
              <>
                {/* Desktop / Tablet Split-Pane Close `×` */}
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={onClose}
                  aria-label="Close Bots Settings"
                  data-testid="bots-settings-close"
                  className="absolute top-4 right-4 z-20 flex size-10 items-center justify-center rounded-lg text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground"
                >
                  <X className="size-4.5 stroke-[1.75]" />
                </motion.button>

                {/* Desktop Left Sidebar Nav */}
                <nav
                  aria-label="Bot settings sections"
                  className="flex w-[228px] shrink-0 flex-col gap-0.5 border-r border-black/[0.07] bg-surface/40 px-3 py-4 dark:border-white/[0.08] dark:bg-white/[0.02]"
                >
                  {navItems.map(({ id, label, Icon }) => {
                    const active = section === id;
                    return (
                      <button
                        key={id}
                        type="button"
                        data-testid={`bots-settings-nav-${id}`}
                        aria-current={active ? "page" : undefined}
                        onClick={() => setSection(id)}
                        className={`flex min-h-[38px] items-center gap-2.5 rounded-[10px] px-3 py-2 text-[14px] transition-[color,background-color] duration-150 ${
                          active
                            ? "bg-black/[0.06] font-medium text-foreground dark:bg-white/[0.09]"
                            : "font-normal text-foreground/80 hover:bg-black/[0.035] hover:text-foreground dark:hover:bg-white/[0.05]"
                        }`}
                      >
                        <Icon className="size-[16px] shrink-0 stroke-[1.75]" />
                        <span className="truncate">{label}</span>
                        {id === "vault" && vaultCount !== null ? (
                          <span
                            data-testid="bots-settings-vault-badge"
                            className="ml-auto text-[12px] font-normal tabular-nums text-foreground-subtle"
                          >
                            {vaultCount}
                          </span>
                        ) : null}
                      </button>
                    );
                  })}
                </nav>
              </>
            ) : mobileScreen === "menu" ? (
              /* Mobile Root Screen: clean circular `<` back + centered `Settings` + grouped 3-row drill-down list */
              <motion.div
                key="mobile-settings-menu"
                initial={{ opacity: 0, x: -16 }}
                animate={{ opacity: 1, x: 0 }}
                transition={botSprings.snappy}
                data-testid="bots-settings-mobile-menu"
                className="flex h-full w-full flex-col"
              >
                <div className="grid shrink-0 grid-cols-[44px_1fr_44px] items-center px-4 pt-3 pb-3">
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.92 }}
                    onClick={onClose}
                    aria-label="Back to Bots"
                    data-testid="bots-settings-back"
                    className="flex size-10 items-center justify-center rounded-full border border-black/[0.08] bg-card text-foreground shadow-[0_2px_8px_rgba(0,0,0,0.05)] transition-colors hover:bg-surface dark:border-white/[0.1]"
                  >
                    <ChevronLeft className="size-5" />
                  </motion.button>
                  <h2 className="text-center text-[17px] font-semibold tracking-[-0.015em] text-foreground">
                    Settings
                  </h2>
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.92 }}
                    onClick={onClose}
                    aria-label="Close Bots Settings"
                    data-testid="bots-settings-close"
                    className="flex size-10 items-center justify-center rounded-full text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground"
                  >
                    <X className="size-4.5 stroke-[1.75]" />
                  </motion.button>
                </div>

                <div className="flex-1 overflow-y-auto px-4 pt-2 pb-12">
                  <nav
                    aria-label="Bot settings sections"
                    className="mx-auto w-full max-w-xl overflow-hidden rounded-[16px] border border-black/[0.08] bg-card/75 divide-y divide-black/[0.06] dark:border-white/[0.1] dark:bg-white/[0.025] dark:divide-white/[0.07]"
                  >
                    {navItems.map(({ id, label, Icon }) => (
                      <button
                        key={id}
                        type="button"
                        data-testid={`bots-settings-nav-${id}`}
                        onClick={() => {
                          setSection(id);
                          setMobileScreen("detail");
                        }}
                        className="flex min-h-[56px] w-full items-center justify-between gap-3 px-4 py-3.5 text-left transition-colors hover:bg-surface/65 active:bg-surface"
                      >
                        <div className="flex min-w-0 items-center gap-3">
                          <Icon className="size-[19px] shrink-0 text-foreground/85 stroke-[1.75]" />
                          <span className="truncate text-[15px] font-normal text-foreground">
                            {label}
                          </span>
                        </div>
                        <div className="flex shrink-0 items-center gap-2 text-foreground-subtle">
                          {id === "vault" && vaultCount !== null ? (
                            <span
                              data-testid="bots-settings-vault-badge"
                              className="text-[13.5px] font-normal tabular-nums text-foreground-subtle"
                            >
                              {vaultCount}
                            </span>
                          ) : null}
                          <ChevronRight className="size-4 shrink-0 text-foreground-subtle/75" />
                        </div>
                      </button>
                    ))}
                  </nav>
                </div>
              </motion.div>
            ) : (
              /* Mobile Detail Header: circular `<` back to 3-item menu + centered section title */
              <div className="grid shrink-0 grid-cols-[44px_1fr_44px] items-center px-4 pt-3 pb-2.5">
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={() => setMobileScreen("menu")}
                  aria-label="Back to Settings menu"
                  data-testid="bots-settings-mobile-back"
                  className="flex size-10 items-center justify-center rounded-full border border-black/[0.08] bg-card text-foreground shadow-[0_2px_8px_rgba(0,0,0,0.05)] transition-colors hover:bg-surface dark:border-white/[0.1]"
                >
                  <ChevronLeft className="size-5" />
                </motion.button>
                <h2 className="text-center text-[17px] font-semibold tracking-[-0.015em] text-foreground">
                  {sectionTitle}
                </h2>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={onClose}
                  aria-label="Close Bots Settings"
                  data-testid="bots-settings-close"
                  className="flex size-10 items-center justify-center rounded-full text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground"
                >
                  <X className="size-4.5 stroke-[1.75]" />
                </motion.button>
              </div>
            )}

            {/* Scrollable Detail Pane (always visible on Desktop; visible on Mobile when drilled into a section) */}
            {isDesktop || mobileScreen === "detail" ? (
            <motion.div
              key={isDesktop ? `desktop-${section}` : `mobile-detail-${section}`}
              initial={isDesktop ? false : { opacity: 0, x: 18 }}
              animate={{ opacity: 1, x: 0 }}
              transition={botSprings.snappy}
              className="min-w-0 flex-1 overflow-y-auto px-4 pt-2 pb-14 md:px-10 md:py-8"
            >
              <div className="mx-auto w-full max-w-xl md:mx-0 md:max-w-[660px]">
                <h1 className="mb-6 hidden text-[24px] font-semibold tracking-[-0.025em] text-foreground md:block">
                  {sectionTitle}
                </h1>
              {section === "vault" ? (
                <BotVaultView
                  onOpenConnectors={onOpenConnectors}
                  onItemCountChange={setVaultCount}
                  onCloseParentSheet={onClose}
                />
              ) : section === "bot" ? (
                <BotPersonalizationTab />
              ) : (
              <div className="space-y-6">
                {/* 1. Appearance */}
                <BotSettingsSection title="Appearance" testId="bots-settings-appearance">
                  <div className="flex min-h-[54px] items-center justify-between gap-3 px-4 py-3 md:px-5">
                    <span className="text-[14.5px] font-normal text-foreground">Theme</span>
                    <BotInlineDropdown
                      ariaLabel="Theme"
                      testId="bots-settings-theme-select"
                      value={normalizedThemeValue}
                      onChange={handleThemeChange}
                      options={THEME_OPTIONS}
                    />
                  </div>

                  <div className="flex min-h-[54px] items-center justify-between gap-3 px-4 py-3 md:px-5">
                    <span className="text-[14.5px] font-normal text-foreground">Accent</span>
                    <BotInlineDropdown
                      ariaLabel="Accent color"
                      testId="bots-settings-accent-select"
                      value={appearance.accentMode}
                      onChange={handleAccentChange}
                      options={ACCENT_OPTIONS}
                    />
                  </div>
                </BotSettingsSection>

                {/* 2. Input */}
                <BotSettingsSection title="Input" testId="bots-settings-input">
                  <div className="flex min-h-[54px] items-center justify-between gap-3 px-4 py-3 md:px-5">
                    <span className="text-[14.5px] font-normal text-foreground">
                      Check spelling while typing
                    </span>
                    <BotBlueSwitch
                      ariaLabel="Check spelling while typing"
                      testId="bots-settings-spellcheck-switch"
                      checked={appearance.spellCheck}
                      onCheckedChange={(checked) =>
                        saveBotAppearancePrefs({ spellCheck: checked })
                      }
                    />
                  </div>
                </BotSettingsSection>

                {/* 3. Notifications */}
                <BotSettingsSection
                  title="Notifications"
                  testId="bots-settings-notifications"
                  action={
                    <button
                      type="button"
                      data-testid="bots-settings-preview-stack"
                      onClick={() => triggerBotCompletionPopupPreview(true)}
                      className="inline-flex h-7 items-center gap-1.5 rounded-[8px] border border-black/[0.1] bg-background px-2.5 text-[12px] font-normal text-foreground transition-colors hover:bg-surface active:scale-[0.98] dark:border-white/[0.12]"
                    >
                      <Play className="size-2.5 fill-current" />
                      Preview
                    </button>
                  }
                >
                  <div className="flex min-h-[54px] items-center justify-between gap-4 px-4 py-3.5 md:px-5">
                    <div className="min-w-0">
                      <div className="text-[14.5px] font-normal text-foreground">
                        In-app stacked alerts
                      </div>
                      <p className="mt-0.5 text-[12.5px] leading-snug text-foreground-subtle">
                        Show Bot replies &amp; permissions for 15s. Swipe right to dismiss, left
                        to mute.
                      </p>
                    </div>
                    <BotBlueSwitch
                      ariaLabel="In-app stacked alerts"
                      testId="bots-settings-popup-switch"
                      checked={prefs.backgroundPopupEnabled}
                      onCheckedChange={(checked) =>
                        saveBotSoundPrefs({ backgroundPopupEnabled: checked })
                      }
                    />
                  </div>

                  <div className="flex min-h-[54px] items-center justify-between gap-4 px-4 py-3.5 md:px-5">
                    <div className="min-w-0">
                      <div className="text-[14.5px] font-normal text-foreground">
                        Do Not Disturb
                      </div>
                      <p className="mt-0.5 text-[12.5px] leading-snug text-foreground-subtle">
                        Pause all Bot alerts and chimes while you focus
                      </p>
                    </div>
                    <BotBlueSwitch
                      ariaLabel="Do Not Disturb"
                      testId="bots-settings-dnd-switch"
                      checked={dndActive}
                      onCheckedChange={onToggleDnd}
                    />
                  </div>
                </BotSettingsSection>

                {/* 4. Per-Bot alerts (promoted out of nested card for clean flat hierarchy) */}
                <BotSettingsSection
                  title="Per-Bot alerts"
                  testId="bots-settings-per-bot-alerts"
                  action={
                    <div className="flex items-center gap-2.5">
                      <span
                        data-testid="bots-settings-muted-count"
                        className={`text-[12px] font-normal tabular-nums ${
                          mutedCount > 0
                            ? "text-rose-600 dark:text-rose-400"
                            : "text-foreground-subtle"
                        }`}
                      >
                        {mutedCount > 0 ? `${mutedCount} muted` : "All active"}
                      </span>
                      {mutedCount > 0 ? (
                        <button
                          type="button"
                          data-testid="bots-settings-unmute-all"
                          onClick={handleUnmuteAll}
                          className="text-[12px] font-medium text-[#2563EB] hover:underline dark:text-[#60A5FA]"
                        >
                          Unmute all
                        </button>
                      ) : null}
                    </div>
                  }
                >
                  {sortedBots.length === 0 ? (
                    <p className="px-4 py-3.5 text-[13px] text-foreground-subtle md:px-5">
                      No Bots available yet.
                    </p>
                  ) : (
                    sortedBots.map((bot) => {
                      const isMuted = mutedSet.has(bot.id);
                      return (
                        <div
                          key={bot.id}
                          data-testid={`bot-notif-row-${bot.id}`}
                          className="flex min-h-[54px] items-center justify-between gap-3 px-4 py-3 md:px-5"
                        >
                          <div className="flex min-w-0 items-center gap-3">
                            <BotMascotAvatar
                              botId={bot.id}
                              shape={bot.avatarShape}
                              color={bot.avatarColor}
                              imageUrl={bot.avatarImageUrl}
                              size={28}
                              mood={isMuted ? "sleeping" : "idle"}
                              seed={bot.botKey || bot.id}
                            />
                            <div className="min-w-0">
                              <div className="truncate text-[14.5px] font-normal text-foreground">
                                {bot.name}
                              </div>
                              <div className="text-[12px] text-foreground-subtle">
                                {isMuted ? "Muted" : "Alerts on"}
                              </div>
                            </div>
                          </div>

                          <BotBlueSwitch
                            ariaLabel={`Toggle notifications for ${bot.name}`}
                            testId={`bot-notif-mute-toggle-${bot.id}`}
                            checked={!isMuted}
                            onCheckedChange={() => {
                              const nowMuted = toggleBotNotificationsMuted(bot.id);
                              void botsApi
                                .setBotNotifications(bot.id, !nowMuted)
                                .catch(() => {});
                            }}
                          />
                        </div>
                      );
                    })
                  )}
                </BotSettingsSection>

                {/* 5. Sounds & Audio */}
                <BotSettingsSection title="Sounds & Audio" testId="bots-settings-sounds">
                  <div className="flex min-h-[54px] items-center justify-between gap-4 px-4 py-3.5 md:px-5">
                    <div className="min-w-0">
                      <div className="text-[14.5px] font-normal text-foreground">
                        Sound effects
                      </div>
                      <p className="mt-0.5 text-[12.5px] leading-snug text-foreground-subtle">
                        Voice Chat chimes &amp; Bot alerts (system mic beep muted)
                      </p>
                    </div>
                    <BotBlueSwitch
                      ariaLabel="Sound effects"
                      testId="bots-settings-sound-switch"
                      checked={prefs.enabled}
                      onCheckedChange={(checked) => saveBotSoundPrefs({ enabled: checked })}
                    />
                  </div>

                  <div className="space-y-2 px-4 py-3.5 md:px-5">
                    <div className="flex items-center justify-between text-[14.5px]">
                      <span className="font-normal text-foreground">Cue volume</span>
                      <span className="text-[12.5px] tabular-nums text-foreground-subtle">
                        {Math.round(prefs.volume * 100)}%
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      step={5}
                      value={Math.round(prefs.volume * 100)}
                      disabled={!prefs.enabled}
                      data-testid="bots-settings-sound-volume"
                      onChange={(e) =>
                        saveBotSoundPrefs({ volume: Number(e.target.value) / 100 })
                      }
                      className="w-full accent-[#2563EB] disabled:opacity-45"
                    />
                  </div>

                  <div className="flex min-h-[54px] items-center justify-between gap-3 px-4 py-3 md:px-5">
                    <span className="min-w-0 truncate text-[14.5px] font-normal text-foreground">
                      Voice open
                    </span>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <BotInlineDropdown
                        ariaLabel="Voice Chat open sound"
                        testId="bots-settings-voice-start-select"
                        value={prefs.voiceStartCue}
                        disabled={!prefs.enabled}
                        onChange={(v) => updateChoice("voiceStartCue", v)}
                        options={VOICE_START_DROPDOWN_OPTIONS}
                      />
                      <button
                        type="button"
                        disabled={!prefs.enabled || prefs.voiceStartCue === "none"}
                        aria-label="Preview Voice Chat open sound"
                        data-testid="bots-settings-test-voice-start"
                        onClick={() => previewBotSoundCue(prefs.voiceStartCue)}
                        className="flex size-9 shrink-0 items-center justify-center rounded-[10px] border border-black/[0.1] bg-background text-foreground transition-colors hover:bg-surface active:scale-[0.97] disabled:opacity-35 dark:border-white/[0.12]"
                      >
                        <Play className="size-3.5 fill-current" />
                      </button>
                    </div>
                  </div>

                  <div className="flex min-h-[54px] items-center justify-between gap-3 px-4 py-3 md:px-5">
                    <span className="min-w-0 truncate text-[14.5px] font-normal text-foreground">
                      Voice close
                    </span>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <BotInlineDropdown
                        ariaLabel="Voice Chat close sound"
                        testId="bots-settings-voice-end-select"
                        value={prefs.voiceEndCue}
                        disabled={!prefs.enabled}
                        onChange={(v) => updateChoice("voiceEndCue", v)}
                        options={VOICE_END_DROPDOWN_OPTIONS}
                      />
                      <button
                        type="button"
                        disabled={!prefs.enabled || prefs.voiceEndCue === "none"}
                        aria-label="Preview Voice Chat close sound"
                        data-testid="bots-settings-test-voice-end"
                        onClick={() => previewBotSoundCue(prefs.voiceEndCue)}
                        className="flex size-9 shrink-0 items-center justify-center rounded-[10px] border border-black/[0.1] bg-background text-foreground transition-colors hover:bg-surface active:scale-[0.97] disabled:opacity-35 dark:border-white/[0.12]"
                      >
                        <Play className="size-3.5 fill-current" />
                      </button>
                    </div>
                  </div>

                  <div className="flex min-h-[54px] items-center justify-between gap-3 px-4 py-3 md:px-5">
                    <span className="min-w-0 truncate text-[14.5px] font-normal text-foreground">
                      Alert chime
                    </span>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <BotInlineDropdown
                        ariaLabel="Notification sound"
                        testId="bots-settings-notif-sound-select"
                        value={prefs.notificationCue}
                        disabled={!prefs.enabled}
                        onChange={(v) => updateChoice("notificationCue", v)}
                        options={NOTIF_DROPDOWN_OPTIONS}
                      />
                      <button
                        type="button"
                        disabled={!prefs.enabled || prefs.notificationCue === "none"}
                        aria-label="Preview notification sound"
                        data-testid="bots-settings-test-notif-sound"
                        onClick={() => previewBotSoundCue(prefs.notificationCue)}
                        className="flex size-9 shrink-0 items-center justify-center rounded-[10px] border border-black/[0.1] bg-background text-foreground transition-colors hover:bg-surface active:scale-[0.97] disabled:opacity-35 dark:border-white/[0.12]"
                      >
                        <Play className="size-3.5 fill-current" />
                      </button>
                    </div>
                  </div>
                </BotSettingsSection>

                {/* 6. Motion & Expressions */}
                <BotSettingsSection title="Motion & Expressions" testId="bots-settings-effects">
                  <button
                    type="button"
                    data-testid="bots-settings-open-effects-gallery"
                    onClick={() => setGalleryOpen(true)}
                    className="flex min-h-[56px] w-full items-center justify-between gap-3 px-4 py-3.5 text-left transition-colors hover:bg-surface/60 active:bg-surface md:px-5"
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <span className="flex size-8 shrink-0 items-center justify-center rounded-[8px] bg-surface text-foreground-subtle">
                        <BotMotionStudioIcon className="size-[17px]" />
                      </span>
                      <div className="min-w-0">
                        <div className="text-[14.5px] font-normal text-foreground">
                          Effects Gallery
                        </div>
                        <div className="text-[12.5px] tabular-nums text-foreground-subtle">
                          19 Chat Effects · {TOTAL_BOT_STATES} Bot States · {TOTAL_MASCOT_SHAPES}{" "}
                          Shapes
                        </div>
                      </div>
                    </div>
                    <ChevronRight className="size-4 shrink-0 text-foreground-subtle" />
                  </button>
                </BotSettingsSection>
              </div>
              )}
              </div>
            </motion.div>
            ) : null}
          </motion.div>
        ) : null}
      </AnimatePresence>

      <EffectsGalleryModal open={galleryOpen} onClose={handleCloseGallery} />
    </>
  );
});
