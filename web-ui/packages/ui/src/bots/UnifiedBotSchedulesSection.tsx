/**
 * Unified Bot Schedules overview section mounted inside main ZCode AutomationsSection (#9).
 * Mirrors KiroCrew 0.16.0's `ScheduleBotSections.tsx` so users inspect & toggle all Bot schedules
 * alongside workspace automations in one place.
 */
import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, CalendarClock, Play, RefreshCw } from "lucide-react";
import { BotMascotAvatar } from "./BotMascotAvatar.js";
import { botsApi, type UnifiedBotScheduleItem } from "./botsRpc.js";

export function UnifiedBotSchedulesSection() {
  const [schedules, setSchedules] = useState<UnifiedBotScheduleItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await botsApi.listAllSchedules();
      setSchedules(res.schedules ?? []);
    } catch {
      // bridge might not be ready yet
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  if (!loading && schedules.length === 0) {
    return null;
  }

  const handleToggle = async (item: UnifiedBotScheduleItem) => {
    setBusyId(item.id);
    try {
      await botsApi.toggleSchedule(item.botId, item.id, !item.enabled);
      await load();
    } finally {
      setBusyId(null);
    }
  };

  const handleRunNow = async (item: UnifiedBotScheduleItem) => {
    setBusyId(item.id);
    try {
      await botsApi.runScheduleNow(item.botId, item.id);
      await load();
    } finally {
      setBusyId(null);
    }
  };

  return (
    <section
      className="flex w-full flex-col gap-3 rounded-2xl border border-border/75 bg-card/70 p-4"
      data-testid="unified-bot-schedules-section"
    >
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <CalendarClock className="size-4 text-primary" />
          <h2 className="text-sm font-semibold text-foreground">
            Bot Schedules ({schedules.length})
          </h2>
        </div>
        <button
          type="button"
          onClick={() => void load()}
          disabled={loading}
          className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-1 text-[11px] font-medium text-foreground-subtle hover:text-foreground"
        >
          <RefreshCw className={`size-3 ${loading ? "animate-spin" : ""}`} />
          Refresh
        </button>
      </div>

      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
        {schedules.map((s) => (
          <div
            key={s.id}
            className="flex flex-col gap-2 rounded-xl border border-border/60 bg-background/80 p-3"
          >
            <div className="flex items-center gap-2.5">
              <BotMascotAvatar
                shape={s.botAvatarShape}
                color={s.botAvatarColor}
                size={28}
                mood="still"
                seed={s.botId}
              />
              <div className="min-w-0 flex-1">
                <div className="truncate text-xs font-semibold text-foreground">{s.title}</div>
                <div className="flex items-center gap-1.5 text-[11px] text-foreground-subtle">
                  <span>{s.botName}</span>
                  <span>·</span>
                  <code className="rounded bg-surface px-1 py-0.2 font-mono text-[10px]">
                    {s.cronExpr}
                  </code>
                </div>
              </div>
              <button
                type="button"
                disabled={busyId === s.id}
                onClick={() => void handleToggle(s)}
                className={`rounded-full px-2.5 py-0.5 text-[10.5px] font-semibold ${
                  s.enabled
                    ? "bg-emerald-500/15 text-emerald-500"
                    : "bg-surface text-foreground-subtle"
                }`}
              >
                {s.enabled ? "On" : "Off"}
              </button>
            </div>

            <p className="line-clamp-2 text-[11.5px] text-foreground-subtle">{s.prompt}</p>

            <div className="flex items-center justify-between pt-0.5 text-[10.5px] text-foreground-subtle">
              <div className="flex items-center gap-1.5">
                <span>
                  Runs: {s.runCount} · {s.lastStatus}
                </span>
                {s.consecutiveFailures > 0 ? (
                  <span className="inline-flex items-center gap-0.5 rounded-full bg-amber-500/15 px-1.5 py-0.2 text-amber-500">
                    <AlertTriangle className="size-2.5" />
                    Errors {s.consecutiveFailures}/{s.autoPauseAfterFailures}
                  </span>
                ) : null}
              </div>
              <button
                type="button"
                disabled={busyId === s.id || s.botPaused}
                onClick={() => void handleRunNow(s)}
                className="inline-flex items-center gap-1 rounded-full bg-primary/15 px-2.5 py-0.5 text-[10.5px] font-medium text-primary disabled:opacity-40"
              >
                <Play className="size-2.5" /> Run now
              </button>
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
