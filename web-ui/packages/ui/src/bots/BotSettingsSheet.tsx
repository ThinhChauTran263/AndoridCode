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
import { Bot, ChevronLeft, ChevronRight, KeyRound, Play, Settings2, X } from "lucide-react";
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
  const [vaultCount, setVaultCount] = useState<number | null>(null);
  const [galleryOpen, setGalleryOpen] = useState(false);
  const wasOpenRef = useRef(false);

  useEffect(() => {
    if (open && !wasOpenRef.current) {
      setSection(initialSection);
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
            className="fixed inset-0 z-[138] flex flex-col bg-background text-foreground"
          >
            {/* Clean Minimal Header + Calm General / Vault Segmented Switcher */}
            <div className="shrink-0 border-b border-border/55 bg-background/95 px-4 pt-3 pb-2.5 backdrop-blur-md">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-3">
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.92 }}
                    onClick={onClose}
                    aria-label="Back to Bots"
                    data-testid="bots-settings-back"
                    className="flex size-9 items-center justify-center rounded-full border border-border/75 bg-card text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.04)]"
                  >
                    <ChevronLeft className="size-5" />
                  </motion.button>
                  <h2 className="text-[18px] font-semibold tracking-tight text-foreground">
                    {section === "vault" ? "Vault" : section === "bot" ? "Bot" : "Settings"}
                  </h2>
                </div>

                <motion.button
                  type="button"
                  whileTap={{ scale: 0.92 }}
                  onClick={onClose}
                  aria-label="Close Bots Settings"
                  data-testid="bots-settings-close"
                  className="flex size-9 items-center justify-center rounded-full text-foreground-subtle transition-colors hover:bg-surface hover:text-foreground"
                >
                  <X className="size-4.5" />
                </motion.button>
              </div>

              {/* Clean Segmented Navigation: General | Bot | Vault */}
              <div className="mx-auto mt-3 grid max-w-xl grid-cols-3 gap-1 rounded-2xl border border-border/70 bg-surface/65 p-1">
                <button
                  type="button"
                  data-testid="bots-settings-nav-general"
                  onClick={() => setSection("general")}
                  className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-[13px] font-semibold transition-all ${
                    section === "general"
                      ? "bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,0.08)]"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  <Settings2 className="size-3.5" />
                  <span>General</span>
                </button>
                <button
                  type="button"
                  data-testid="bots-settings-nav-bot"
                  onClick={() => setSection("bot")}
                  className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-[13px] font-semibold transition-all ${
                    section === "bot"
                      ? "bg-card text-foreground shadow-[0_1px_3px_rgba(0,0,0,0.08)]"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  <Bot className="size-3.5" />
                  <span>Bot</span>
                </button>
                <button
                  type="button"
                  data-testid="bots-settings-nav-vault"
                  onClick={() => setSection("vault")}
                  className={`flex items-center justify-center gap-1.5 rounded-xl py-2 text-[13px] font-semibold transition-all ${
                    section === "vault"
                      ? "bg-card text-[#2563EB] shadow-[0_1px_3px_rgba(0,0,0,0.08)] dark:text-[#60A5FA]"
                      : "text-foreground-subtle hover:text-foreground"
                  }`}
                >
                  <KeyRound className="size-3.5" />
                  <span>Vault</span>
                  {vaultCount !== null ? (
                    <span
                      data-testid="bots-settings-vault-badge"
                      className={`rounded-full px-1.5 py-0.5 text-[11px] font-semibold tabular-nums ${
                        section === "vault"
                          ? "bg-[#2563EB]/12 text-[#2563EB] dark:bg-[#2563EB]/24 dark:text-[#93C5FD]"
                          : "bg-card/80 text-foreground-subtle"
                      }`}
                    >
                      {vaultCount}
                    </span>
                  ) : null}
                </button>
              </div>
            </div>

            {/* Scrollable Body: General | Bot | Vault */}
            <div className="flex-1 overflow-y-auto px-4 py-4 pb-12">
              {section === "vault" ? (
                <BotVaultView
                  onOpenConnectors={onOpenConnectors}
                  onItemCountChange={setVaultCount}
                  onCloseParentSheet={onClose}
                />
              ) : section === "bot" ? (
                <BotPersonalizationTab />
              ) : (
              <div className="mx-auto max-w-xl space-y-6">
                {/* 1. Appearance (Theme + Accent dropdowns matching Images 3 & 5) */}
                <BotSettingsSection title="Appearance" testId="bots-settings-appearance">
                  <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                    <span className="text-[14.5px] font-medium text-foreground">Theme</span>
                    <BotInlineDropdown
                      ariaLabel="Theme"
                      testId="bots-settings-theme-select"
                      value={normalizedThemeValue}
                      onChange={handleThemeChange}
                      options={THEME_OPTIONS}
                    />
                  </div>

                  <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                    <span className="text-[14.5px] font-medium text-foreground">Accent</span>
                    <BotInlineDropdown
                      ariaLabel="Accent color"
                      testId="bots-settings-accent-select"
                      value={appearance.accentMode}
                      onChange={handleAccentChange}
                      options={ACCENT_OPTIONS}
                    />
                  </div>

                  <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                    <span className="text-[14.5px] font-medium text-foreground">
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

                {/* 2. Notifications */}
                <BotSettingsSection
                  title="Notifications"
                  testId="bots-settings-notifications"
                  action={
                    <button
                      type="button"
                      data-testid="bots-settings-preview-stack"
                      onClick={() => triggerBotCompletionPopupPreview(true)}
                      className="inline-flex items-center gap-1 rounded-full border border-border/75 bg-card px-2.5 py-1 text-[11.5px] font-medium text-foreground transition-colors hover:bg-surface active:scale-95"
                    >
                      <Play className="size-2.5 fill-current" />
                      Preview
                    </button>
                  }
                >
                  <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                    <div className="min-w-0">
                      <div className="text-[14.5px] font-medium text-foreground">
                        In-app stacked alerts
                      </div>
                      <p className="mt-0.5 text-[12px] leading-snug text-foreground-subtle">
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

                  <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                    <div className="min-w-0">
                      <div className="text-[14.5px] font-medium text-foreground">
                        Do Not Disturb
                      </div>
                      <p className="mt-0.5 text-[12px] text-foreground-subtle">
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

                  {/* Per-Bot Alerts with synchronized botId={bot.id} mascots & crisp blue switches */}
                  <div className="px-4 py-3.5 space-y-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <span className="text-[13.5px] font-medium text-foreground">
                          Per-Bot alerts
                        </span>
                        <span
                          data-testid="bots-settings-muted-count"
                          className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                            mutedCount > 0
                              ? "bg-rose-500/12 text-rose-600 dark:text-rose-400"
                              : "bg-[#2563EB]/10 text-[#2563EB] dark:bg-[#2563EB]/20 dark:text-[#60A5FA]"
                          }`}
                        >
                          {mutedCount > 0 ? `${mutedCount} muted` : "All active"}
                        </span>
                      </div>
                      {mutedCount > 0 ? (
                        <button
                          type="button"
                          data-testid="bots-settings-unmute-all"
                          onClick={handleUnmuteAll}
                          className="text-[12.5px] font-medium text-[#2563EB] hover:underline dark:text-[#60A5FA]"
                        >
                          Unmute all
                        </button>
                      ) : null}
                    </div>

                    {sortedBots.length === 0 ? (
                      <p className="text-[12.5px] text-foreground-subtle">
                        No Bots available yet.
                      </p>
                    ) : (
                      <div className="divide-y divide-border/50 rounded-2xl border border-border/60 bg-background/55">
                        {sortedBots.map((bot) => {
                          const isMuted = mutedSet.has(bot.id);
                          return (
                            <div
                              key={bot.id}
                              data-testid={`bot-notif-row-${bot.id}`}
                              className="flex items-center justify-between gap-3 px-3 py-2.5"
                            >
                              <div className="flex min-w-0 items-center gap-2.5">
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
                                  <div className="truncate text-[13.5px] font-medium text-foreground">
                                    {bot.name}
                                  </div>
                                  <div className="text-[11.5px] text-foreground-subtle">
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
                        })}
                      </div>
                    )}
                  </div>
                </BotSettingsSection>

                {/* 3. Sounds & Audio */}
                <BotSettingsSection title="Sounds & Audio" testId="bots-settings-sounds">
                  <div className="flex items-center justify-between gap-3 px-4 py-3.5">
                    <div className="min-w-0">
                      <div className="text-[14.5px] font-medium text-foreground">
                        Sound effects
                      </div>
                      <p className="mt-0.5 text-[12px] text-foreground-subtle">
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

                  <div className="px-4 py-3.5 space-y-2">
                    <div className="flex items-center justify-between text-[14px]">
                      <span className="font-medium text-foreground">Cue volume</span>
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

                  <div className="flex items-center justify-between gap-3 px-4 py-3">
                    <span className="min-w-0 truncate text-[14px] font-medium text-foreground">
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
                        className="flex size-8.5 shrink-0 items-center justify-center rounded-xl border border-border/75 bg-card text-foreground hover:bg-surface active:scale-95 disabled:opacity-35"
                      >
                        <Play className="size-3.5 fill-current" />
                      </button>
                    </div>
                  </div>

                  <div className="flex items-center justify-between gap-3 px-4 py-3">
                    <span className="min-w-0 truncate text-[14px] font-medium text-foreground">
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
                        className="flex size-8.5 shrink-0 items-center justify-center rounded-xl border border-border/75 bg-card text-foreground hover:bg-surface active:scale-95 disabled:opacity-35"
                      >
                        <Play className="size-3.5 fill-current" />
                      </button>
                    </div>
                  </div>

                  <div className="flex items-center justify-between gap-3 px-4 py-3">
                    <span className="min-w-0 truncate text-[14px] font-medium text-foreground">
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
                        className="flex size-8.5 shrink-0 items-center justify-center rounded-xl border border-border/75 bg-card text-foreground hover:bg-surface active:scale-95 disabled:opacity-35"
                      >
                        <Play className="size-3.5 fill-current" />
                      </button>
                    </div>
                  </div>
                </BotSettingsSection>

                {/* 4. Motion & Expressions */}
                <BotSettingsSection title="Motion & Expressions" testId="bots-settings-effects">
                  <button
                    type="button"
                    data-testid="bots-settings-open-effects-gallery"
                    onClick={() => setGalleryOpen(true)}
                    className="flex w-full items-center justify-between gap-3 px-4 py-3.5 text-left transition-colors hover:bg-surface/60 active:bg-surface"
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-[#2563EB]/10 text-[#2563EB] dark:bg-[#2563EB]/20 dark:text-[#60A5FA]">
                        <BotMotionStudioIcon className="size-[19px]" />
                      </span>
                      <div className="min-w-0">
                        <div className="text-[14.5px] font-medium text-foreground">
                          Effects Gallery
                        </div>
                        <div className="text-[12px] text-foreground-subtle">
                          19 Chat Effects · {TOTAL_BOT_STATES} Bot States · {TOTAL_MASCOT_SHAPES}{" "}
                          Shapes
                        </div>
                      </div>
                    </div>
                    <ChevronRight className="size-4.5 shrink-0 text-foreground-subtle" />
                  </button>
                </BotSettingsSection>
              </div>
              )}
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      <EffectsGalleryModal open={galleryOpen} onClose={handleCloseGallery} />
    </>
  );
});
