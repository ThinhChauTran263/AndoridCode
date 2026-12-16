import accessibilityIcon from "../assets/brand-icons/accessibility.svg";
import airtableIcon from "../assets/brand-icons/airtable.svg";
import alarmIcon from "../assets/brand-icons/alarm.svg";
import amplitudeIcon from "../assets/brand-icons/amplitude.svg";
import apifyIcon from "../assets/brand-icons/apify.svg";
import asanaIcon from "../assets/brand-icons/asana.svg";
import atlassianIcon from "../assets/brand-icons/atlassian.svg";
import boxIcon from "../assets/brand-icons/box.svg";
import calendarIcon from "../assets/brand-icons/calendar.svg";
import canvaIcon from "../assets/brand-icons/canva.svg";
import clickupIcon from "../assets/brand-icons/clickup.svg";
import clipboardIcon from "../assets/brand-icons/clipboard.svg";
import cloudflareIcon from "../assets/brand-icons/cloudflare.svg";
import contactsIcon from "../assets/brand-icons/contacts.svg";
import context7Icon from "../assets/brand-icons/context7.svg";
import datadogIcon from "../assets/brand-icons/datadog.svg";
import deepwikiIcon from "../assets/brand-icons/deepwiki.svg";
import deviceIcon from "../assets/brand-icons/device.svg";
import discordIcon from "../assets/brand-icons/discord.svg";
import docusignIcon from "../assets/brand-icons/docusign.svg";
import dropboxIcon from "../assets/brand-icons/dropbox.svg";
import exaIcon from "../assets/plugin-icons/exa.png";
import facebookIcon from "../assets/brand-icons/facebook.svg";
import figmaIcon from "../assets/brand-icons/figma.svg";
import firecrawlIcon from "../assets/plugin-icons/firecrawl.png";
import ganalyticsIcon from "../assets/brand-icons/ganalytics.svg";
import gcalendarIcon from "../assets/brand-icons/gcalendar.svg";
import gdocsIcon from "../assets/brand-icons/gdocs.svg";
import gdriveIcon from "../assets/brand-icons/gdrive.svg";
import githubIcon from "../assets/brand-icons/github.svg";
import gmailIcon from "../assets/brand-icons/gmail.svg";
import gmapsIcon from "../assets/brand-icons/gmaps.svg";
import googleIcon from "../assets/brand-icons/google.svg";
import gsearchconsoleIcon from "../assets/brand-icons/gsearchconsole.svg";
import gsheetsIcon from "../assets/brand-icons/gsheets.svg";
import gslidesIcon from "../assets/brand-icons/gslides.svg";
import gtasksIcon from "../assets/brand-icons/gtasks.svg";
import hubspotIcon from "../assets/brand-icons/hubspot.svg";
import huggingfaceIcon from "../assets/brand-icons/huggingface.svg";
import instagramIcon from "../assets/brand-icons/instagram.svg";
import intercomIcon from "../assets/brand-icons/intercom.svg";
import linearIcon from "../assets/brand-icons/linear.svg";
import linkedinIcon from "../assets/brand-icons/linkedin.svg";
import locationIcon from "../assets/brand-icons/location.svg";
import mcpIcon from "../assets/brand-icons/mcp.svg";
import mediaIcon from "../assets/brand-icons/media.svg";
import messengerIcon from "../assets/brand-icons/messenger.svg";
import microsoftIcon from "../assets/brand-icons/microsoft.svg";
import miroIcon from "../assets/brand-icons/miro.svg";
import mondayIcon from "../assets/brand-icons/monday.svg";
import mstodoIcon from "../assets/brand-icons/mstodo.svg";
import neonIcon from "../assets/brand-icons/neon.svg";
import netlifyIcon from "../assets/brand-icons/netlify.svg";
import notificationsIcon from "../assets/brand-icons/notifications.svg";
import notionIcon from "../assets/brand-icons/notion.svg";
import onedriveIcon from "../assets/brand-icons/onedrive.svg";
import onenoteIcon from "../assets/brand-icons/onenote.svg";
import outlookIcon from "../assets/brand-icons/outlook.svg";
import paypalIcon from "../assets/brand-icons/paypal.svg";
import phoneIcon from "../assets/brand-icons/phone.svg";
import posthogIcon from "../assets/brand-icons/posthog.svg";
import redditIcon from "../assets/brand-icons/reddit.svg";
import sentryIcon from "../assets/brand-icons/sentry.svg";
import shareIcon from "../assets/brand-icons/share.svg";
import slackIcon from "../assets/brand-icons/slack.svg";
import spotifyIcon from "../assets/brand-icons/spotify.svg";
import stripeIcon from "../assets/brand-icons/stripe.svg";
import supabaseIcon from "../assets/brand-icons/supabase.svg";
import tavilyIcon from "../assets/plugin-icons/tavily.png";
import teamsIcon from "../assets/brand-icons/teams.svg";
import telegramIcon from "../assets/brand-icons/telegram.svg";
import todoistIcon from "../assets/brand-icons/todoist.svg";
import vercelIcon from "../assets/brand-icons/vercel.svg";
import webflowIcon from "../assets/brand-icons/webflow.svg";
import whatsappIcon from "../assets/brand-icons/whatsapp.svg";
import youtubeIcon from "../assets/brand-icons/youtube.svg";
import zaloIcon from "../assets/brand-icons/zalo.svg";
import zapierIcon from "../assets/brand-icons/zapier.svg";

export type BrandIconSize = "xs" | "sm" | "md" | "lg";

const SIZE_SPEC: Record<
  BrandIconSize,
  { tile: string; radius: string; glyph: string; wideGlyph: string }
> = {
  xs: { tile: "size-7", radius: "rounded-[8px]", glyph: "size-[18px]", wideGlyph: "size-[20px]" },
  sm: { tile: "size-9", radius: "rounded-[10px]", glyph: "size-[22px]", wideGlyph: "size-[25px]" },
  md: { tile: "size-11", radius: "rounded-[12px]", glyph: "size-[26px]", wideGlyph: "size-[30px]" },
  lg: { tile: "size-16", radius: "rounded-[18px]", glyph: "size-[38px]", wideGlyph: "size-[44px]" },
};

const ICON_URLS: Record<string, string> = {
  // Google Suite
  google: googleIcon,
  gmail: gmailIcon,
  gdrive: gdriveIcon,
  gcalendar: gcalendarIcon,
  gdocs: gdocsIcon,
  gsheets: gsheetsIcon,
  gslides: gslidesIcon,
  gtasks: gtasksIcon,
  gmaps: gmapsIcon,
  youtube: youtubeIcon,
  ganalytics: ganalyticsIcon,
  gsearchconsole: gsearchconsoleIcon,
  // Microsoft 365
  microsoft: microsoftIcon,
  outlook: outlookIcon,
  onedrive: onedriveIcon,
  mstodo: mstodoIcon,
  onenote: onenoteIcon,
  teams: teamsIcon,
  // Social & Messaging
  telegram: telegramIcon,
  whatsapp: whatsappIcon,
  messenger: messengerIcon,
  zalo: zaloIcon,
  facebook: facebookIcon,
  instagram: instagramIcon,
  discord: discordIcon,
  slack: slackIcon,
  reddit: redditIcon,
  linkedin: linkedinIcon,
  intercom: intercomIcon,
  // Productivity & Docs
  notion: notionIcon,
  atlassian: atlassianIcon,
  linear: linearIcon,
  asana: asanaIcon,
  monday: mondayIcon,
  clickup: clickupIcon,
  todoist: todoistIcon,
  airtable: airtableIcon,
  miro: miroIcon,
  dropbox: dropboxIcon,
  box: boxIcon,
  docusign: docusignIcon,
  zapier: zapierIcon,
  // Design & Media
  figma: figmaIcon,
  canva: canvaIcon,
  webflow: webflowIcon,
  spotify: spotifyIcon,
  // Developer & AI
  github: githubIcon,
  vercel: vercelIcon,
  cloudflare: cloudflareIcon,
  supabase: supabaseIcon,
  neon: neonIcon,
  netlify: netlifyIcon,
  sentry: sentryIcon,
  datadog: datadogIcon,
  context7: context7Icon,
  deepwiki: deepwikiIcon,
  huggingface: huggingfaceIcon,
  // Research, Analytics & Finance
  firecrawl: firecrawlIcon,
  exa: exaIcon,
  tavily: tavilyIcon,
  apify: apifyIcon,
  posthog: posthogIcon,
  amplitude: amplitudeIcon,
  hubspot: hubspotIcon,
  stripe: stripeIcon,
  paypal: paypalIcon,
  // On-Device Android
  calendar: calendarIcon,
  contacts: contactsIcon,
  alarm: alarmIcon,
  location: locationIcon,
  phone: phoneIcon,
  clipboard: clipboardIcon,
  device: deviceIcon,
  share: shareIcon,
  notifications: notificationsIcon,
  media: mediaIcon,
  accessibility: accessibilityIcon,
  mcp: mcpIcon,
};

interface TileStyle {
  /** CSS background (solid or gradient) matching the real-world official Android/iOS/Grok app tile */
  bg: string;
  /** Border ring for crisp optical silhouette on both dark and light surfaces */
  ring: string;
  /** Full-bleed SVGs (Instagram, Miro, Todoist, Neon, Intercom, Canva) fill edge-to-edge with zero inner box */
  fullBleed?: boolean;
  /** Slightly wider glyph sizing for wide wordmarks like Zalo, Box, Wix */
  wide?: boolean;
}

const WHITE_TILE: TileStyle = {
  bg: "#FFFFFF",
  ring: "ring-1 ring-inset ring-black/8 shadow-[0_1px_2px_rgba(0,0,0,0.22)]",
};

const BLACK_TILE: TileStyle = {
  bg: "#0B0B0D",
  ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.35)]",
};

const FULL_BLEED_TILE: TileStyle = {
  bg: "transparent",
  ring: "ring-1 ring-inset ring-white/12 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  fullBleed: true,
};

const TILE_STYLES: Record<string, TileStyle> = {
  // ── Full-bleed native official rounded-square SVGs (zero double border) ────────
  instagram: FULL_BLEED_TILE,
  miro: FULL_BLEED_TILE,
  todoist: FULL_BLEED_TILE,
  neon: FULL_BLEED_TILE,
  intercom: {
    bg: "#FFFFFF",
    ring: "ring-1 ring-inset ring-white/12 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
    fullBleed: true,
  },
  canva: {
    bg: "transparent",
    ring: "",
    fullBleed: true,
  },

  // ── Official solid-color brand app squircles with pure white glyphs ────────────
  telegram: {
    bg: "linear-gradient(180deg, #37AEE2 0%, #1E96C8 100%)",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  whatsapp: {
    bg: "linear-gradient(180deg, #3AE676 0%, #20B858 100%)",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  zalo: {
    bg: "linear-gradient(180deg, #0A7CFF 0%, #0062EB 100%)",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
    wide: true,
  },
  facebook: {
    bg: "#1877F2",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  discord: {
    bg: "#5865F2",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  reddit: {
    bg: "#FF4500",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  linkedin: {
    bg: "#0A66C2",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  dropbox: {
    bg: "#0061FF",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  box: {
    bg: "#0061D5",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
    wide: true,
  },
  docusign: {
    bg: "#4C00FF",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  webflow: {
    bg: "#146EF5",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  datadog: {
    bg: "#632CA6",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },
  stripe: {
    bg: "#635BFF",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.25)]",
  },

  // ── Official dark/black brand squircles (matches Grok & real iOS/Android icons) ─
  x: BLACK_TILE,
  threads: BLACK_TILE,
  tiktok: BLACK_TILE,
  wix: { ...BLACK_TILE, wide: true },
  render: BLACK_TILE,
  square: BLACK_TILE,
  vercel: BLACK_TILE,
  github: {
    bg: "#161B22",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.3)]",
  },
  prisma: {
    bg: "#0C344B",
    ring: "ring-1 ring-inset ring-white/15 shadow-[0_1px_2px_rgba(0,0,0,0.3)]",
  },
  spotify: {
    bg: "#121212",
    ring: "ring-1 ring-inset ring-white/14 shadow-[0_1px_2px_rgba(0,0,0,0.3)]",
  },
  supabase: {
    bg: "#18181B",
    ring: "ring-1 ring-inset ring-white/14 shadow-[0_1px_2px_rgba(0,0,0,0.3)]",
  },
  sentry: {
    bg: "#2B1E4A",
    ring: "ring-1 ring-inset ring-white/14 shadow-[0_1px_2px_rgba(0,0,0,0.3)]",
  },
  linear: {
    bg: "#161826",
    ring: "ring-1 ring-inset ring-white/14 shadow-[0_1px_2px_rgba(0,0,0,0.3)]",
  },

  // ── Soft tinted squircle for Amplitude (matches Grok mobile Amplitude tile) ────
  amplitude: {
    bg: "#EBF2FF",
    ring: "ring-1 ring-inset ring-blue-500/15 shadow-[0_1px_2px_rgba(0,0,0,0.2)]",
  },

  // ── Official crisp white squircles (Google, Microsoft, Notion, Slack, Figma...) ─
  google: WHITE_TILE,
  gmail: WHITE_TILE,
  gdrive: WHITE_TILE,
  gcalendar: WHITE_TILE,
  gdocs: WHITE_TILE,
  gsheets: WHITE_TILE,
  gslides: WHITE_TILE,
  gtasks: WHITE_TILE,
  gmaps: WHITE_TILE,
  youtube: WHITE_TILE,
  ganalytics: WHITE_TILE,
  gsearchconsole: WHITE_TILE,
  microsoft: WHITE_TILE,
  outlook: WHITE_TILE,
  onedrive: WHITE_TILE,
  mstodo: WHITE_TILE,
  onenote: WHITE_TILE,
  teams: WHITE_TILE,
  messenger: WHITE_TILE,
  slack: WHITE_TILE,
  notion: WHITE_TILE,
  atlassian: WHITE_TILE,
  asana: WHITE_TILE,
  monday: WHITE_TILE,
  clickup: WHITE_TILE,
  airtable: WHITE_TILE,
  zapier: WHITE_TILE,
  figma: WHITE_TILE,
  cloudflare: WHITE_TILE,
  netlify: WHITE_TILE,
  huggingface: WHITE_TILE,
  firecrawl: FULL_BLEED_TILE,
  posthog: WHITE_TILE,
  hubspot: WHITE_TILE,
  paypal: WHITE_TILE,
  apify: WHITE_TILE,

  // ── Native Android device & Zero-Auth AI tinted glass squircles ────────────────
  calendar: {
    bg: "rgba(59, 130, 246, 0.16)",
    ring: "ring-1 ring-inset ring-blue-400/25",
  },
  contacts: {
    bg: "rgba(16, 185, 129, 0.16)",
    ring: "ring-1 ring-inset ring-emerald-400/25",
  },
  alarm: {
    bg: "rgba(245, 158, 11, 0.16)",
    ring: "ring-1 ring-inset ring-amber-400/25",
  },
  location: {
    bg: "rgba(239, 68, 68, 0.16)",
    ring: "ring-1 ring-inset ring-rose-400/25",
  },
  phone: {
    bg: "rgba(34, 197, 94, 0.16)",
    ring: "ring-1 ring-inset ring-emerald-400/25",
  },
  clipboard: {
    bg: "rgba(6, 182, 212, 0.16)",
    ring: "ring-1 ring-inset ring-cyan-400/25",
  },
  device: {
    bg: "rgba(20, 184, 166, 0.16)",
    ring: "ring-1 ring-inset ring-teal-400/25",
  },
  share: {
    bg: "rgba(6, 182, 212, 0.16)",
    ring: "ring-1 ring-inset ring-cyan-400/25",
  },
  notifications: {
    bg: "rgba(139, 92, 246, 0.18)",
    ring: "ring-1 ring-inset ring-violet-400/25",
  },
  media: {
    bg: "rgba(34, 197, 94, 0.16)",
    ring: "ring-1 ring-inset ring-green-400/25",
  },
  accessibility: {
    bg: "rgba(249, 115, 22, 0.16)",
    ring: "ring-1 ring-inset ring-orange-400/25",
  },
  context7: {
    bg: "rgba(16, 185, 129, 0.16)",
    ring: "ring-1 ring-inset ring-emerald-400/25",
  },
  deepwiki: {
    bg: "rgba(56, 189, 248, 0.16)",
    ring: "ring-1 ring-inset ring-sky-400/25",
  },
  exa: FULL_BLEED_TILE,
  tavily: FULL_BLEED_TILE,
  mcp: {
    bg: "rgba(148, 163, 184, 0.14)",
    ring: "ring-1 ring-inset ring-white/12",
  },
};

type DarkTileGlyphKey =
  | "github"
  | "vercel"
  | "x"
  | "threads"
  | "tiktok"
  | "wix"
  | "prisma"
  | "render"
  | "square";

const DARK_TILE_GLYPHS = new Set<string>([
  "github",
  "vercel",
  "x",
  "threads",
  "tiktok",
  "wix",
  "prisma",
  "render",
  "square",
]);

function DarkTileBrandGlyph({
  iconKey,
  className,
}: {
  iconKey: DarkTileGlyphKey;
  className: string;
}) {
  switch (iconKey) {
    case "vercel":
      return (
        <svg viewBox="0 0 256 222" className={className} aria-hidden="true">
          <path fill="#FFFFFF" d="m128 0l128 221.705H0z" />
        </svg>
      );
    case "x":
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            fill="#FFFFFF"
            d="M14.234 10.162L22.977 0h-2.072l-7.591 8.824L7.251 0H.258l9.168 13.343L.258 24H2.33l8.016-9.318L16.749 24h6.993zm-2.837 3.299l-.929-1.329L3.076 1.56h3.182l5.965 8.532l.929 1.329l7.754 11.09h-3.182z"
          />
        </svg>
      );
    case "threads":
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            fill="#FFFFFF"
            d="M18.263 11.097c-.03-3.486-1.92-5.586-5.111-5.586c-2.13 0-3.922.963-4.863 2.499l2.062 1.438c.535-.843 1.272-1.543 2.628-1.543c1.528 0 2.318.85 2.544 2.431a15 15 0 0 0-2.236-.173c-4.125 0-6.068 1.867-6.068 4.336s1.943 3.99 4.804 3.99c3.139 0 5.013-2.115 5.781-4.735c.798.361 1.348 1.204 1.348 2.47c0 3.387-3.907 5.232-7.22 5.232c-4.885 0-8.077-3.207-8.077-8.424c0-6.392 4.223-10.487 9.9-10.487c3.808 0 5.69 1.671 6.97 3.914l2.108-1.475C21.44 2.078 18.331 0 13.663 0C6.227 0 1.168 5.277 1.168 12.934c0 7 4.953 11.066 10.856 11.066c4.878 0 9.809-2.846 9.809-7.716c0-2.545-1.46-4.231-3.569-5.187m-6.33 4.855c-1.077 0-2.026-.512-2.026-1.453c0-1.483 1.822-1.934 3.606-1.934c.678 0 1.34.045 1.927.173c-.422 1.927-1.671 3.215-3.508 3.214Z"
          />
        </svg>
      );
    case "tiktok":
      return (
        <svg viewBox="0 0 256 290" className={className} aria-hidden="true">
          <path
            fill="#ff004f"
            d="M189.72 104.421c18.678 13.345 41.56 21.197 66.273 21.197v-47.53a67 67 0 0 1-13.918-1.456v37.413c-24.711 0-47.59-7.851-66.272-21.195v96.996c0 48.523-39.356 87.855-87.9 87.855c-18.113 0-34.949-5.473-48.934-14.86c15.962 16.313 38.222 26.432 62.848 26.432c48.548 0 87.905-39.332 87.905-87.857v-96.995zm17.17-47.952c-9.546-10.423-15.814-23.893-17.17-38.785v-6.113h-13.189c3.32 18.927 14.644 35.097 30.358 44.898M69.673 225.607a40 40 0 0 1-8.203-24.33c0-22.192 18.001-40.186 40.21-40.186a40.3 40.3 0 0 1 12.197 1.883v-48.593c-4.61-.631-9.262-.9-13.912-.801v37.822a40.3 40.3 0 0 0-12.203-1.882c-22.208 0-40.208 17.992-40.208 40.187c0 15.694 8.997 29.281 22.119 35.9"
          />
          <path
            fill="#00f2ea"
            d="M242.075 76.63V66.516a66.3 66.3 0 0 1-35.186-10.047a66.47 66.47 0 0 0 35.186 20.163M176.53 11.57a68 68 0 0 1-.728-5.457V0h-47.834v189.845c-.076 22.13-18.046 40.05-40.208 40.05a40.06 40.06 0 0 1-18.09-4.287c7.347 9.637 18.949 15.857 32.007 15.857c22.16 0 40.132-17.918 40.21-40.05V11.571zM99.966 113.58v-10.769a89 89 0 0 0-12.061-.818C39.355 101.993 0 141.327 0 189.845c0 30.419 15.467 57.227 38.971 72.996c-15.502-15.838-25.053-37.516-25.053-61.427c0-47.9 38.354-86.848 86.048-87.833"
          />
          <path
            fill="#FFFFFF"
            d="M175.803 92.849c18.683 13.344 41.56 21.195 66.272 21.195V76.631c-13.794-2.937-26.005-10.141-35.186-20.162c-15.715-9.802-27.038-25.972-30.358-44.898h-34.643v189.843c-.079 22.132-18.049 40.052-40.21 40.052c-13.058 0-24.66-6.221-32.007-15.86c-13.12-6.618-22.118-20.206-22.118-35.898c0-22.193 18-40.187 40.208-40.187c4.255 0 8.356.662 12.203 1.882v-37.822c-47.692.985-86.047 39.933-86.047 87.834c0 23.912 9.551 45.589 25.053 61.428c13.985 9.385 30.82 14.86 48.934 14.86c48.545 0 87.9-39.335 87.9-87.857z"
          />
        </svg>
      );
    case "wix":
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            fill="#FFFFFF"
            d="m0 7.354l2.113 9.292h.801a1.54 1.54 0 0 0 1.506-1.218l1.351-6.34a.17.17 0 0 1 .167-.137c.08 0 .15.058.167.137l1.352 6.34a1.54 1.54 0 0 0 1.506 1.218h.805l2.113-9.292h-.565c-.62 0-1.159.43-1.296 1.035l-1.26 5.545l-1.106-5.176a1.76 1.76 0 0 0-2.19-1.324c-.639.176-1.113.716-1.251 1.365l-1.094 5.127l-1.26-5.537A1.33 1.33 0 0 0 .563 7.354zm13.992 0a.95.95 0 0 0-.951.95v8.342h.635a.95.95 0 0 0 .951-.95V7.353h-.635zm1.778 0l3.158 4.66l-3.14 4.632h1.325c.368 0 .712-.181.918-.486l1.756-2.59a.12.12 0 0 1 .197 0l1.754 2.59c.206.305.55.486.918.486h1.326l-3.14-4.632L24 7.354h-1.326c-.368 0-.712.181-.918.486l-1.772 2.617a.12.12 0 0 1-.197 0L18.014 7.84a1.11 1.11 0 0 0-.918-.486z"
          />
        </svg>
      );
    case "prisma":
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            fill="#FFFFFF"
            d="M21.807 18.285L13.553.757a1.32 1.32 0 0 0-1.129-.755a1.31 1.31 0 0 0-1.206.626l-8.952 14.5a1.36 1.36 0 0 0 .016 1.455l4.376 6.778a1.41 1.41 0 0 0 1.58.581l12.703-3.757c.389-.115.707-.39.873-.755s.164-.783-.007-1.145m-1.848.752L9.18 22.224a.452.452 0 0 1-.575-.52l3.85-18.438c.072-.345.549-.4.699-.08l7.129 15.138a.515.515 0 0 1-.325.713"
          />
        </svg>
      );
    case "render":
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            fill="#FFFFFF"
            d="M18.263.007c-3.121-.147-5.744 2.109-6.192 5.082c-.018.138-.045.272-.067.405c-.696 3.703-3.936 6.507-7.827 6.507a7.9 7.9 0 0 1-3.825-.979a.202.202 0 0 0-.302.178V24H12v-8.999c0-1.656 1.338-3 2.987-3h2.988c3.382 0 6.103-2.817 5.97-6.244c-.12-3.084-2.61-5.603-5.682-5.75"
          />
        </svg>
      );
    case "square":
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            fill="#FFFFFF"
            d="M4.01 0A4.01 4.01 0 0 0 0 4.01v15.98c0 2.21 1.8 4 4.01 4.01h15.98C22.2 24 24 22.2 24 19.99V4a4.01 4.01 0 0 0-4.01-4H4zm1.62 4.36h12.74c.7 0 1.26.57 1.26 1.27v12.74c0 .7-.56 1.27-1.26 1.27H5.63c-.7 0-1.26-.57-1.26-1.27V5.63a1.27 1.27 0 0 1 1.26-1.27m3.83 4.35a.73.73 0 0 0-.73.73v5.09c0 .4.32.72.72.72h5.1a.73.73 0 0 0 .73-.72V9.44a.73.73 0 0 0-.73-.73h-5.1Z"
          />
        </svg>
      );
    case "github":
    default:
      return (
        <svg viewBox="0 0 24 24" className={className} aria-hidden="true">
          <path
            fill="#FFFFFF"
            d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"
          />
        </svg>
      );
  }
}

export function hasConnectorBrandIcon(iconKey: string): boolean {
  return (
    DARK_TILE_GLYPHS.has(iconKey) ||
    Object.prototype.hasOwnProperty.call(ICON_URLS, iconKey)
  );
}

const BRAND_HINT_ALIASES: Array<[RegExp, string]> = [
  [/gdrive|google[._ -]?drive|\bdrive\b/, "gdrive"],
  [/gmail|google[._ -]?mail|email_send|send_mail/, "gmail"],
  [/gcalendar|google[._ -]?calendar|\bcalendar\b/, "gcalendar"],
  [/gdocs|google[._ -]?docs/, "gdocs"],
  [/gsheets|google[._ -]?sheets|spreadsheet/, "gsheets"],
  [/gslides|google[._ -]?slides/, "gslides"],
  [/gmaps|google[._ -]?maps/, "gmaps"],
  [/notion/, "notion"],
  [/slack/, "slack"],
  [/linear/, "linear"],
  [/github/, "github"],
  [/figma/, "figma"],
  [/discord/, "discord"],
  [/telegram/, "telegram"],
  [/whatsapp/, "whatsapp"],
  [/outlook/, "outlook"],
  [/onedrive/, "onedrive"],
  [/teams/, "teams"],
  [/asana/, "asana"],
  [/atlassian|jira|confluence/, "atlassian"],
  [/airtable/, "airtable"],
  [/hubspot/, "hubspot"],
  [/stripe/, "stripe"],
  [/vercel/, "vercel"],
  [/supabase/, "supabase"],
  [/youtube/, "youtube"],
  [/\bx\b|twitter|tweet/, "x"],
  [/spotify/, "spotify"],
  [/zapier/, "zapier"],
  [/cloudflare/, "cloudflare"],
  [/sentry/, "sentry"],
];

/**
 * Resolves any connectorId, toolName, or app keyword (e.g. "google.drive", "slack.post_message",
 * "notion", "gmail") into an official bundled ConnectorBrandIcons key when available.
 */
export function resolveConnectorBrandKey(hint?: string | null): string | null {
  if (!hint) return null;
  const raw = hint.trim().toLowerCase();
  if (!raw) return null;
  if (hasConnectorBrandIcon(raw)) return raw;
  const leaf = raw.split(/[.:/]/).pop() ?? raw;
  if (hasConnectorBrandIcon(leaf)) return leaf;
  for (const [pattern, key] of BRAND_HINT_ALIASES) {
    if (pattern.test(raw) && hasConnectorBrandIcon(key)) {
      return key;
    }
  }
  return null;
}

/**
 * Bare 14–18px official app brand glyph (NO bulky square tile frame) for inline chat tool-step
 * traces, inline app reference pills (`[Drive Travel policy]`), and output destination pills
 * (`[Notion Filed in Fuel costs]`, `[Slack Posted to #ops-daily]`).
 */
export function ConnectorBrandGlyph({
  iconKey,
  size = 16,
  className = "",
}: {
  iconKey: string;
  size?: number;
  className?: string;
}) {
  const key = resolveConnectorBrandKey(iconKey) ?? iconKey;
  if (DARK_TILE_GLYPHS.has(key)) {
    return (
      <span
        className={`inline-flex shrink-0 items-center justify-center rounded-[4px] bg-[#161822] text-white ${className}`}
        style={{ width: size, height: size, padding: Math.max(2, Math.round(size * 0.14)) }}
      >
        <DarkTileBrandGlyph
          iconKey={key as DarkTileGlyphKey}
          className="size-full"
        />
      </span>
    );
  }
  const src = ICON_URLS[key];
  if (!src) return null;
  return (
    <img
      src={src}
      alt=""
      aria-hidden="true"
      draggable={false}
      width={size}
      height={size}
      style={{ width: size, height: size }}
      className={`inline-block shrink-0 object-contain select-none ${className}`}
    />
  );
}

export function ConnectorBrandIcon({
  iconKey,
  size = "md",
  className = "",
}: {
  iconKey: string;
  accentColor?: string;
  size?: BrandIconSize;
  className?: string;
}) {
  const dims = SIZE_SPEC[size];
  const style = TILE_STYLES[iconKey] ?? TILE_STYLES.mcp;
  const glyphClass = style.fullBleed
    ? "size-full object-cover"
    : `object-contain select-none ${style.wide ? dims.wideGlyph : dims.glyph}`;

  if (DARK_TILE_GLYPHS.has(iconKey)) {
    return (
      <div
        className={`relative flex shrink-0 items-center justify-center overflow-hidden ${dims.tile} ${dims.radius} ${style.ring} ${className}`}
        style={{ background: style.bg }}
      >
        <DarkTileBrandGlyph
          iconKey={iconKey as DarkTileGlyphKey}
          className={style.wide ? dims.wideGlyph : dims.glyph}
        />
      </div>
    );
  }

  const src = ICON_URLS[iconKey] ?? ICON_URLS.mcp;

  return (
    <div
      className={`relative flex shrink-0 items-center justify-center overflow-hidden ${dims.tile} ${dims.radius} ${style.ring} ${className}`}
      style={{ background: style.bg }}
    >
      <img
        src={src}
        alt=""
        aria-hidden="true"
        draggable={false}
        className={glyphClass}
      />
    </div>
  );
}
