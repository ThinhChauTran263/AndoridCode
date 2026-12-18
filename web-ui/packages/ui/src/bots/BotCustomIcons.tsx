/**
 * Precision, optically balanced SVG icon suite for AndroidCode Bots.
 * Every icon shares a cohesive 24x24 grid, 1.85px round-cap stroke geometry,
 * and `shapeRendering="geometricPrecision"` — replacing generic AI sparkles
 * and inconsistent emojis with editorial, product-grade iconography.
 */
import { useId, type SVGProps } from "react";

type IconProps = SVGProps<SVGSVGElement>;

/**
 * Clean horizontal phone-down hangup handset (NO diagonal slash) — exact match
 * to Grok Bot mobile red hangup button in user reference screenshots.
 */
export function PhoneHangupIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2.05}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <path d="M22.2 13.8c-2.6-2.4-6.3-3.8-10.2-3.8s-7.6 1.4-10.2 3.8a1.4 1.4 0 0 0-.1 2l1.6 1.6a1.4 1.4 0 0 0 1.9.1l2.3-1.6a1.4 1.4 0 0 0 .6-1.1v-1.2c2.5-.7 5.3-.7 7.8 0v1.2a1.4 1.4 0 0 0 .6 1.1l2.3 1.6a1.4 1.4 0 0 0 1.9-.1l1.6-1.6a1.4 1.4 0 0 0-.1-2Z" />
    </svg>
  );
}

/**
 * Clean rounded square-bottom speech bubble with 3 centered dots — exact match
 * to Grok Bot voice pill transcript button.
 */
export function VoiceMessageBubbleIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <path d="M5.2 18.8H12a7.8 7.8 0 1 0-7.8-7.8v6.8a1 1 0 0 0 1 1Z" />
      <circle cx="8.8" cy="11.2" r="0.95" fill="currentColor" stroke="none" />
      <circle cx="12" cy="11.2" r="0.95" fill="currentColor" stroke="none" />
      <circle cx="15.2" cy="11.2" r="0.95" fill="currentColor" stroke="none" />
    </svg>
  );
}

/**
 * Crisp 5-bar symmetrical voice-mode waveform launcher icon inside the composer
 * Bot-accented circle button.
 */
export function VoiceWaveActionIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2.2}
      strokeLinecap="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <line x1="4.5" y1="10" x2="4.5" y2="14" />
      <line x1="8.25" y1="7" x2="8.25" y2="17" />
      <line x1="12" y1="4.5" x2="12" y2="19.5" />
      <line x1="15.75" y1="7.5" x2="15.75" y2="16.5" />
      <line x1="19.5" y1="10" x2="19.5" y2="14" />
    </svg>
  );
}

/**
 * Exact bottom-left Marketplace / Apps launcher icon:
 * 3 clean rounded squares + crisp `+` in bottom-right.
 */
export function BotAppsGridPlusIcon({ className = "size-5", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.95}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <rect x="4" y="4" width="6.2" height="6.2" rx="1.6" />
      <rect x="13.8" y="4" width="6.2" height="6.2" rx="1.6" />
      <rect x="4" y="13.8" width="6.2" height="6.2" rx="1.6" />
      <line x1="16.9" y1="14.1" x2="16.9" y2="19.7" />
      <line x1="14.1" y1="16.9" x2="19.7" y2="16.9" />
    </svg>
  );
}

/**
 * Precision Soul & Model emblem: concentric persona core + calibrated orbital axis
 * (clean Linear/Apple SF-inspired vector replacing generic AI sparkles).
 */
export function SoulPersonaIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <circle cx="12" cy="12" r="8.25" />
      <circle cx="12" cy="12" r="3" />
      <path d="M12 3.75v2.5" />
      <path d="M12 17.75v2.5" />
      <path d="M3.75 12h2.5" />
      <path d="M17.75 12h2.5" />
    </svg>
  );
}

/**
 * Precision Model & Compute chip emblem (for Model, Budget & Voice settings).
 */
export function BotModelChipIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <rect x="6" y="6" width="12" height="12" rx="2.5" />
      <rect x="9.5" y="9.5" width="5" height="5" rx="1" />
      <path d="M9.5 3v3M14.5 3v3M9.5 18v3M14.5 18v3M3 9.5h3M3 14.5h3M18 9.5h3M18 14.5h3" />
    </svg>
  );
}

/**
 * Precision Skills & Teach icon: clean stacked playbook layers (replaces crude wrench).
 */
export function BotSkillsIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <path d="m12 3.5 8.2 4.3-8.2 4.3-8.2-4.3L12 3.5Z" />
      <path d="m3.8 12.1 8.2 4.3 8.2-4.3" />
      <path d="m3.8 16.4 8.2 4.3 8.2-4.3" />
    </svg>
  );
}

/**
 * Precision Sessions & Limits icon: crisp stacked worker thread window
 * (replaces semantically incorrect ShieldAlert on the Sessions tab).
 */
export function BotSessionsIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <rect x="3.5" y="4.5" width="17" height="15" rx="3" />
      <path d="M3.5 9.5h17" />
      <path d="m8 13.5 2.2 1.8L8 17.1" />
      <path d="M12.8 17.1h3.4" />
    </svg>
  );
}

/**
 * Precision Bot Templates blueprint icon (replaces Sparkles on Bot Templates tab).
 */
export function BotTemplatesIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <rect x="4" y="4" width="7" height="7" rx="1.8" />
      <rect x="13" y="4" width="7" height="7" rx="1.8" />
      <rect x="4" y="13" width="7" height="7" rx="1.8" />
      <circle cx="16.5" cy="16.5" r="3.4" />
    </svg>
  );
}

/**
 * Precision Bot Crew / Team orchestration icon (replaces Wand2 on Team Packs).
 */
export function BotCrewIcon({ className = "size-4", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <circle cx="12" cy="7.5" r="3" />
      <circle cx="5.75" cy="16.25" r="2.4" />
      <circle cx="18.25" cy="16.25" r="2.4" />
      <path d="M10.1 10.1 7.2 14.2" />
      <path d="M13.9 10.1 16.8 14.2" />
      <path d="M8.4 16.25h7.2" />
    </svg>
  );
}

/**
 * Precision Hub Sliders / Workspace Command icon for Bots Hub button in bottom bar.
 */
export function BotHubSlidersIcon({ className = "size-5", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.9}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <line x1="4.5" y1="7" x2="19.5" y2="7" />
      <circle cx="9.5" cy="7" r="2.2" fill="var(--color-card, currentColor)" />
      <line x1="4.5" y1="12" x2="19.5" y2="12" />
      <circle cx="15" cy="12" r="2.2" fill="var(--color-card, currentColor)" />
      <line x1="4.5" y1="17" x2="19.5" y2="17" />
      <circle cx="9.5" cy="17" r="2.2" fill="var(--color-card, currentColor)" />
    </svg>
  );
}

/**
 * Product-grade Smart Auto Model Router emblem:
 * Optically matched squircle mark (same visual footprint & contrast weight as official
 * provider logos like Anthropic / OpenAI) with a precision knockout dual-path router glyph.
 */
export function AutoModelRouterIcon({ className = "size-4", ...rest }: IconProps) {
  const maskId = `auto-router-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <defs>
        <mask id={maskId} maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">
          <rect x="0" y="0" width="24" height="24" fill="white" />
          <circle cx="7.1" cy="12" r="1.75" fill="black" />
          <path
            d="M8.5 12C11.1 12 11.4 8.2 14.3 8.2H17.3M15.2 6.1L17.5 8.2L15.2 10.3M8.5 12C11.1 12 11.4 15.8 14.3 15.8H17.3M15.2 13.7L17.5 15.8L15.2 17.9"
            stroke="black"
            strokeWidth="2.05"
            strokeLinecap="round"
            strokeLinejoin="round"
            fill="none"
          />
        </mask>
      </defs>
      <rect
        x="1.5"
        y="1.5"
        width="21"
        height="21"
        rx="6"
        fill="currentColor"
        mask={`url(#${maskId})`}
      />
    </svg>
  );
}

/**
 * Bespoke Motion Studio / Effects Gallery emblem (replaces generic AI Sparkles star):
 * Stacked kinematic motion frames paired with a calibrated Bezier trajectory arc & keyframe node.
 */
export function BotMotionStudioIcon({ className = "size-4.5", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <rect x="9.5" y="4" width="10.5" height="10.5" rx="3" />
      <path d="M9.5 8.5H7a3 3 0 0 0-3 3v5.5a3 3 0 0 0 3 3h5.5a3 3 0 0 0 3-3v-2.5" />
      <path d="M12.5 11.2c.9-2.2 2.4-3.7 4.6-4.2" />
      <circle cx="16.8" cy="7.1" r="1.25" fill="currentColor" stroke="none" />
    </svg>
  );
}

/**
 * Precision Bots Settings architectural gear/dial emblem (matches BotHubSlidersIcon & Plug2 weight).
 */
export function BotSettingsCogIcon({ className = "size-[19px]", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <circle cx="12" cy="12" r="3.1" />
      <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a1.9 1.9 0 0 1-2.69 2.69l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a1.9 1.9 0 0 1-3.8 0v-.09a1.65 1.65 0 0 0-1.08-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a1.9 1.9 0 0 1-2.69-2.69l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a1.9 1.9 0 0 1 0-3.8h.09a1.65 1.65 0 0 0 1.51-1.08 1.65 1.65 0 0 0-.33-1.82l-.06-.06a1.9 1.9 0 0 1 2.69-2.69l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a1.9 1.9 0 0 1 3.8 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a1.9 1.9 0 0 1 2.69 2.69l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a1.9 1.9 0 0 1 0 3.8h-.09a1.65 1.65 0 0 0-1.51 1Z" />
    </svg>
  );
}

/**
 * Clean Acoustic Resonance icon for Sounds & Audio Cues inside Bots Settings.
 */
export function BotSoundWaveIcon({ className = "size-4.5", ...rest }: IconProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.85}
      strokeLinecap="round"
      strokeLinejoin="round"
      shapeRendering="geometricPrecision"
      aria-hidden="true"
      className={className}
      {...rest}
    >
      <path d="M11 5.5 6.8 9H4.5a1.5 1.5 0 0 0-1.5 1.5v3A1.5 1.5 0 0 0 4.5 15h2.3L11 18.5V5.5Z" />
      <path d="M15.2 9.1a4.5 4.5 0 0 1 0 5.8" />
      <path d="M18.1 6.4a8.4 8.4 0 0 1 0 11.2" />
    </svg>
  );
}
