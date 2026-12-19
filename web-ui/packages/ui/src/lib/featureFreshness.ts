/**
 * Time-bounded "New" badge freshness utility.
 *
 * Instead of hardcoding static `"New"` pills forever, every newly launched feature
 * records its release timestamp here and automatically displays `"New"` only during
 * its first 7 days (`FEATURE_NEW_WINDOW_DAYS = 7`). After 7 days pass, the badge
 * disappears cleanly on its own.
 */

export const FEATURE_NEW_WINDOW_DAYS = 7;
const MS_PER_DAY = 24 * 60 * 60 * 1000;

export type FreshFeatureId =
  | "bots"
  | "appConnectors"
  | "botSuperAutomation"
  | "modelOAuth"
  | "quotaTracker";

/**
 * ISO-8601 release timestamps for recently shipped features.
 * Update or add an entry when shipping a brand-new capability; it will
 * automatically display the `"New"` pill for 7 days from its release date.
 */
export const FEATURE_RELEASE_DATES: Record<FreshFeatureId, string> = {
  bots: "2026-12-15T00:00:00+07:00",
  appConnectors: "2026-12-15T00:00:00+07:00",
  botSuperAutomation: "2026-12-15T00:00:00+07:00",
  modelOAuth: "2026-12-19T00:00:00+07:00",
  quotaTracker: "2026-12-19T00:00:00+07:00",
};

/**
 * Returns true strictly when `nowMs` is within `[releasedAt, releasedAt + windowDays]`
 * (and handles device clocks set behind the release timestamp gracefully using a
 * persisted first-seen timestamp per feature so the badge still expires in 7 days).
 */
export function isFeatureNew(
  featureId: FreshFeatureId,
  options?: { nowMs?: number; windowDays?: number },
): boolean {
  const windowDays = options?.windowDays ?? FEATURE_NEW_WINDOW_DAYS;
  const windowMs = Math.max(0, windowDays) * MS_PER_DAY;
  if (windowMs === 0) return false;

  const nowMs = options?.nowMs ?? Date.now();
  const iso = FEATURE_RELEASE_DATES[featureId];
  const releaseMs = Date.parse(iso);
  if (!Number.isFinite(releaseMs)) return false;

  // Normal path: device clock is at or after the release date.
  if (nowMs >= releaseMs) {
    return nowMs - releaseMs < windowMs;
  }

  // Fallback for devices whose system clock is behind the release date:
  // anchor expiry to first-seen timestamp in localStorage so it STILL disappears
  // automatically after 7 days instead of sticking forever.
  if (typeof window === "undefined" || !window.localStorage) {
    return false;
  }
  const key = `androidcode:feature-first-seen:${featureId}:${iso}`;
  try {
    const raw = window.localStorage.getItem(key);
    if (raw) {
      const firstSeenMs = Number.parseInt(raw, 10);
      if (Number.isFinite(firstSeenMs)) {
        return nowMs >= firstSeenMs && nowMs - firstSeenMs < windowMs;
      }
    }
    window.localStorage.setItem(key, String(nowMs));
    return true;
  } catch {
    return false;
  }
}
