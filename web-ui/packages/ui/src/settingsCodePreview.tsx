import type { Theme } from "@/useTheme.js";
import { useState } from "react";
import { Check, Monitor, Moon, Sun } from "lucide-react";
import { resolveTheme } from "@/useTheme.js";
import { Card, CardContent } from "@/components/ui/card.js";
import { Input } from "@/components/ui/input.js";
import { Switch } from "@/components/ui/switch.js";
import {
  getThemeOptionLabel,
  SettingsRow,
  ThemePreviewCard,
  ThemeSelect,
} from "@/settings/SettingsPageParts.js";
import { getCodePreviewTheme } from "@/lib/codePreviewPreferences.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import type { CodePreviewSettings } from "@/store/index.js";
import { MAX_UI_FONT_SIZE_PX, MIN_UI_FONT_SIZE_PX } from "@/lib/uiFontSize.js";

function FontSizeInput({
  value,
  min,
  max,
  ariaLabel,
  onChange,
}: {
  value: number;
  min: number;
  max: number;
  ariaLabel: string;
  onChange: (value: number) => void;
}) {
  const [draft, setDraft] = useState(String(value));

  const commit = () => {
    const parsed = draft.trim() === "" ? Number.NaN : Number(draft);
    const nextValue = Number.isFinite(parsed)
      ? Math.min(max, Math.max(min, Math.round(parsed)))
      : value;
    setDraft(String(nextValue));
    if (nextValue !== value) {
      onChange(nextValue);
    }
  };

  return (
    <div className="relative w-28">
      <Input
        type="number"
        inputMode="numeric"
        min={min}
        max={max}
        step={1}
        value={draft}
        aria-label={ariaLabel}
        onChange={(event) => setDraft(event.currentTarget.value)}
        onBlur={commit}
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.currentTarget.blur();
          } else if (event.key === "Escape") {
            event.preventDefault();
            setDraft(String(value));
          }
        }}
        className="rounded-xl pr-8 text-right tabular-nums [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
      />
      <span className="pointer-events-none absolute inset-y-0 right-2 flex items-center text-ui-lg text-foreground-subtle">
        px
      </span>
    </div>
  );
}

export function AppearanceSectionContent({
  codePreviewSettings,
  setCodePreviewSettings,
  theme,
  setTheme,
  uiFontSizePx,
  setUiFontSizePx,
  isMacDesktop,
  fontSmoothingEnabled,
  setFontSmoothingEnabled,
}: {
  codePreviewSettings: CodePreviewSettings;
  setCodePreviewSettings: (settings: Partial<CodePreviewSettings>) => void;
  theme: Theme;
  setTheme: (theme: Theme) => void;
  isMacDesktop: boolean;
  fontSmoothingEnabled: boolean;
  setFontSmoothingEnabled: (enabled: boolean) => void;
  uiFontSizePx: number;
  setUiFontSizePx: (fontSizePx: number) => void;
}) {
  const { intl } = useZCodeIntl();
  const activePreviewMode = resolveTheme(theme);

  return (
    <>
      <div className="min-w-0 space-y-3">
        <div>
          <h3 className="text-balance text-ui-lg font-semibold text-foreground">
            {intl.formatMessage({ id: "settings.appearance.interfaceTitle" })}
          </h3>
          <p className="mt-1 text-pretty text-ui-base leading-6 text-foreground-subtle">
            {intl.formatMessage({
              id: "settings.appearance.interfaceDescription",
            })}
          </p>
        </div>
        <Card className="overflow-hidden rounded-2xl border border-border/80 bg-card py-0 shadow-none">
          <CardContent className="space-y-0 px-0">
            <div
              data-settings-search-id="settings.themeMode"
              className="border-b border-border/70 px-4 py-4 space-y-3"
            >
              <div>
                <div className="text-ui-base font-medium text-foreground">
                  {intl.formatMessage({ id: "settings.themeMode" })}
                </div>
                <p className="mt-0.5 text-pretty text-ui-sm leading-5 text-foreground-subtle">
                  {intl.formatMessage({
                    id: "settings.themeModeDescription",
                  })}
                </p>
              </div>
              <div
                className="grid grid-cols-3 gap-2.5"
                role="radiogroup"
                aria-label={intl.formatMessage({ id: "settings.themeMode" })}
              >
                {(
                  [
                    {
                      mode: "zai-light" as Theme,
                      key: "light",
                      label: "Light",
                      Icon: Sun,
                      preview: (
                        <div className="relative h-14 w-full overflow-hidden rounded-lg border border-black/10 bg-[#F8F8F8] p-2">
                          <div className="flex items-center gap-1.5">
                            <span className="size-2.5 rounded-full bg-[#8B5CF6]" />
                            <span className="h-1.5 w-10 rounded-full bg-black/75" />
                          </div>
                          <div className="mt-2 space-y-1.5 rounded-md bg-white p-1.5 shadow-2xs ring-1 ring-black/6">
                            <div className="h-1.5 w-12 rounded-full bg-black/20" />
                            <div className="h-1.5 w-8 rounded-full bg-black/10" />
                          </div>
                        </div>
                      ),
                    },
                    {
                      mode: "zai-dark" as Theme,
                      key: "dark",
                      label: "Dark",
                      Icon: Moon,
                      preview: (
                        <div className="relative h-14 w-full overflow-hidden rounded-lg border border-white/12 bg-[#141416] p-2">
                          <div className="flex items-center gap-1.5">
                            <span className="size-2.5 rounded-full bg-[#8B5CF6]" />
                            <span className="h-1.5 w-10 rounded-full bg-white/80" />
                          </div>
                          <div className="mt-2 space-y-1.5 rounded-md bg-[#1F1F23] p-1.5 ring-1 ring-white/8">
                            <div className="h-1.5 w-12 rounded-full bg-white/25" />
                            <div className="h-1.5 w-8 rounded-full bg-white/12" />
                          </div>
                        </div>
                      ),
                    },
                    {
                      mode: "system" as Theme,
                      key: "system",
                      label: "System",
                      Icon: Monitor,
                      preview: (
                        <div className="relative grid h-14 w-full grid-cols-2 overflow-hidden rounded-lg border border-border">
                          <div className="bg-[#F8F8F8] p-1.5">
                            <div className="size-2 rounded-full bg-[#8B5CF6]" />
                            <div className="mt-2 h-1.5 w-6 rounded-full bg-black/25" />
                            <div className="mt-1 h-1.5 w-4 rounded-full bg-black/12" />
                          </div>
                          <div className="bg-[#141416] p-1.5">
                            <div className="size-2 rounded-full bg-[#8B5CF6]" />
                            <div className="mt-2 h-1.5 w-6 rounded-full bg-white/30" />
                            <div className="mt-1 h-1.5 w-4 rounded-full bg-white/15" />
                          </div>
                        </div>
                      ),
                    },
                  ] as const
                ).map(({ mode, key, label, Icon, preview }) => {
                  const selected =
                    theme === mode ||
                    (mode === "zai-light" && theme === "light") ||
                    (mode === "zai-dark" && theme === "dark");
                  return (
                    <button
                      key={mode}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      data-testid={`settings-theme-card-${key}`}
                      onClick={() => setTheme(mode)}
                      className={`group flex flex-col items-start rounded-xl border p-2 text-left transition-all ${
                        selected
                          ? "border-foreground bg-surface ring-1 ring-foreground/20"
                          : "border-border/80 bg-background/60 hover:border-border-hover"
                      }`}
                    >
                      {preview}
                      <div className="mt-2 flex w-full items-center justify-between gap-1 px-0.5">
                        <span className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
                          <Icon className="size-3.5 text-foreground-subtle" />
                          {label}
                        </span>
                        {selected ? (
                          <span className="flex size-4 items-center justify-center rounded-full bg-foreground text-background">
                            <Check className="size-2.5" strokeWidth={3} />
                          </span>
                        ) : null}
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
            <SettingsRow
              searchId="settings.uiFontSize"
              label={intl.formatMessage({ id: "settings.uiFontSize" })}
              description={intl.formatMessage({
                id: "settings.uiFontSizeDescription",
              })}
              control={
                <FontSizeInput
                  key={uiFontSizePx}
                  min={MIN_UI_FONT_SIZE_PX}
                  max={MAX_UI_FONT_SIZE_PX}
                  value={uiFontSizePx}
                  onChange={setUiFontSizePx}
                  ariaLabel={intl.formatMessage({ id: "settings.uiFontSize" })}
                />
              }
            />
            {isMacDesktop ? (
              <SettingsRow
                searchId="settings.fontSmoothing"
                label={intl.formatMessage({ id: "settings.fontSmoothing" })}
                description={intl.formatMessage({ id: "settings.fontSmoothingDescription" })}
                control={
                  <Switch
                    data-testid="font-smoothing-switch"
                    aria-label={intl.formatMessage({ id: "settings.fontSmoothing" })}
                    checked={fontSmoothingEnabled}
                    onCheckedChange={setFontSmoothingEnabled}
                  />
                }
              />
            ) : null}
          </CardContent>
        </Card>
      </div>

      <div className="space-y-6">
        <div className="min-w-0 space-y-3">
          <div>
            <h3 className="text-balance text-ui-lg font-semibold text-foreground">
              {intl.formatMessage({ id: "settings.appearance.codeTitle" })}
            </h3>
            <p className="mt-1 text-pretty text-ui-base leading-6 text-foreground-subtle">
              {intl.formatMessage({
                id: "settings.appearance.codeDescription",
              })}
            </p>
          </div>
          <Card className="overflow-hidden rounded-2xl border border-border/80 bg-card py-0 shadow-none [&_[data-slot=select-trigger]]:w-full">
            <CardContent className="space-y-0 px-0">
              <SettingsRow
                searchId="settings.lightTheme"
                controlLayout="wide"
                label={intl.formatMessage({ id: "settings.lightTheme" })}
                description={intl.formatMessage({
                  id: "settings.lightThemeDescription",
                })}
                control={
                  <ThemeSelect
                    value={codePreviewSettings.lightTheme}
                    onValueChange={(value) => setCodePreviewSettings({ lightTheme: value })}
                  />
                }
              />
              <SettingsRow
                searchId="settings.darkTheme"
                controlLayout="wide"
                label={intl.formatMessage({ id: "settings.darkTheme" })}
                description={intl.formatMessage({
                  id: "settings.darkThemeDescription",
                })}
                control={
                  <ThemeSelect
                    value={codePreviewSettings.darkTheme}
                    onValueChange={(value) => setCodePreviewSettings({ darkTheme: value })}
                  />
                }
              />
              <SettingsRow
                searchId="settings.showLineNumbers"
                label={intl.formatMessage({ id: "settings.showLineNumbers" })}
                description={intl.formatMessage({
                  id: "settings.showLineNumbersDescription",
                })}
                control={
                  <Switch
                    checked={codePreviewSettings.showLineNumbers}
                    onCheckedChange={(checked) =>
                      setCodePreviewSettings({ showLineNumbers: checked })
                    }
                  />
                }
              />
              <SettingsRow
                searchId="settings.wrapLongLines"
                label={intl.formatMessage({ id: "settings.wrapLongLines" })}
                description={intl.formatMessage({
                  id: "settings.wrapLongLinesDescription",
                })}
                control={
                  <Switch
                    checked={codePreviewSettings.wrapLongLines}
                    onCheckedChange={(checked) =>
                      setCodePreviewSettings({ wrapLongLines: checked })
                    }
                  />
                }
              />
              <SettingsRow
                searchId="settings.fontSize"
                label={intl.formatMessage({ id: "settings.fontSize" })}
                description={intl.formatMessage({
                  id: "settings.fontSizeDescription",
                })}
                control={
                  <FontSizeInput
                    key={codePreviewSettings.fontSizePx}
                    min={12}
                    max={20}
                    value={codePreviewSettings.fontSizePx}
                    onChange={(fontSizePx) => setCodePreviewSettings({ fontSizePx })}
                    ariaLabel={intl.formatMessage({ id: "settings.fontSize" })}
                  />
                }
              />
            </CardContent>
          </Card>
        </div>

        <div className="min-w-0 space-y-4">
          <div>
            <h3 className="text-balance text-ui-base font-semibold text-foreground">
              {intl.formatMessage({ id: "settings.previewSectionTitle" })}
            </h3>
            <p className="mt-1 text-pretty text-ui-base leading-6 text-foreground-subtle">
              {intl.formatMessage({ id: "settings.previewDescription" })}
            </p>
          </div>
          <div className="grid gap-4 sm:grid-cols-2">
            <ThemePreviewCard
              mode="light"
              title={intl.formatMessage({ id: "settings.previewLight" })}
              themeName={getThemeOptionLabel(codePreviewSettings.lightTheme)}
              theme={getCodePreviewTheme("light", codePreviewSettings)}
              isActive={activePreviewMode === "light"}
              showLineNumbers={codePreviewSettings.showLineNumbers}
              wrapLongLines={codePreviewSettings.wrapLongLines}
              fontSizePx={codePreviewSettings.fontSizePx}
            />
            <ThemePreviewCard
              mode="dark"
              title={intl.formatMessage({ id: "settings.previewDark" })}
              themeName={getThemeOptionLabel(codePreviewSettings.darkTheme)}
              theme={getCodePreviewTheme("dark", codePreviewSettings)}
              isActive={activePreviewMode === "dark"}
              showLineNumbers={codePreviewSettings.showLineNumbers}
              wrapLongLines={codePreviewSettings.wrapLongLines}
              fontSizePx={codePreviewSettings.fontSizePx}
            />
          </div>
        </div>
      </div>
    </>
  );
}
