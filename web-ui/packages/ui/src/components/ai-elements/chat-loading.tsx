"use client";

import { useEffect, useRef, useState, type ComponentPropsWithoutRef } from "react";
import { AnimatePresence, motion } from "motion/react";
import { cn } from "@/components/lib/utils.js";
import { formatRunningWorkDuration } from "@/lib/workDuration.js";
import { useZCodeIntl } from "@/i18n/IntlProvider.js";
import { BotMascotAvatar, type MascotMood } from "@/bots/BotMascotAvatar.js";
import {
  CODE_AGENT_BOT_ID,
  openCodeAgentMascotCustomizer,
  useCodeAgentMascot,
} from "@/v4/codeAgentMascotStore.js";

export interface ChatLoadingProps extends ComponentPropsWithoutRef<"div"> {
  loading: boolean;
  initialElapsedMs?: number;
  size?: "default" | "sm";
  /** Authentic AndroidCode-Bot-Bieu-cam.html expressive character mood (working, coding, reading, running, streaming, blocked, curious, excited...) */
  characterMood?: MascotMood;
  /** Authentic AndroidCode-Bot-Bieu-cam.html live morph indicator (thinking, radar, writing, progress, spawning, orbit, receiving, alerting...) */
  morphMood?: MascotMood;
  /** Live real-time phase verb from active Code Mode rows */
  statusLabel?: string;
}

/**
 * Unified AndroidCode Living Agent Indicator (replaces legacy ZCode dot-matrix "Z" orb).
 * Always reflects the user's customized Code Mode Bot mascot (27 shapes · 12 colors · 53 states).
 */
export function ChatLoadingOrbs() {
  const mascot = useCodeAgentMascot();
  return (
    <span
      data-androidcode-chat-mascot="true"
      className="inline-flex size-6 shrink-0 items-center justify-center"
    >
      <BotMascotAvatar
        botId={CODE_AGENT_BOT_ID}
        shape={mascot.shape}
        color={mascot.color}
        imageUrl={mascot.imageUrl}
        size={22}
        mood="working"
        seed={CODE_AGENT_BOT_ID}
      />
    </span>
  );
}

/**
 * Unified AndroidCode Code-Mode Activity Status Line:
 * 1. User's full customized living Bot character (`AndroidCode-Bot-Bieu-cam.html` 27 shapes + 53 states,
 *    always showing eyes, body silhouette, squash/stretch, head tilts — tap to customize!).
 * 2. Frosted status pill pairing the authentic 15-morph indicator (pulsing dots / radar / pencil / orbit /
 *    spawning / progress) with the rolling silk-shimmer status verb & live elapsed timer.
 */
export function ChatLoading({
  loading,
  initialElapsedMs = 0,
  className,
  size = "default",
  characterMood = "working",
  morphMood = "thinking",
  statusLabel,
  ...props
}: ChatLoadingProps) {
  const { intl, locale } = useZCodeIntl();
  const mascot = useCodeAgentMascot();
  const [elapsedMs, setElapsedMs] = useState(initialElapsedMs);
  const baselineRef = useRef<{ elapsedMs: number; startedAt: number } | null>(null);

  useEffect(() => {
    if (!loading) {
      baselineRef.current = null;
      return;
    }
    const now = performance.now();
    const previous = baselineRef.current;
    baselineRef.current = {
      elapsedMs: Math.max(
        initialElapsedMs,
        previous ? previous.elapsedMs + now - previous.startedAt : 0,
      ),
      startedAt: now,
    };
  }, [loading, initialElapsedMs]);

  useEffect(() => {
    if (!loading) return;
    const tick = () => {
      const baseline = baselineRef.current;
      if (baseline) setElapsedMs(baseline.elapsedMs + performance.now() - baseline.startedAt);
    };
    tick();
    const timer = window.setInterval(tick, 1000);
    return () => window.clearInterval(timer);
  }, [loading]);

  if (!loading) return null;

  const isCompact = size === "sm";
  const resolvedLabel = statusLabel?.trim() || intl.formatMessage({ id: "chat.loading.working" });

  return (
    <div
      role="status"
      aria-label={intl.formatMessage({ id: "common.loading" })}
      data-androidcode-chat-loading="true"
      data-code-mascot-mood={characterMood}
      data-code-morph-mood={morphMood}
      {...props}
      className={cn(
        "bot-activity-row inline-flex w-fit items-center gap-2.5",
        isCompact ? "py-0.5" : "py-1",
        className,
      )}
    >
      {/* Living Customized Bot Character Icon (tap to customize 27 shapes · 12 colors · 53 states) */}
      <button
        type="button"
        onClick={openCodeAgentMascotCustomizer}
        aria-label="Customize Code Agent Mascot"
        title="Tap to customize Code Agent Mascot"
        data-chat-loading-icon
        data-testid="code-chat-loading-mascot"
        className="bot-activity-mark flex shrink-0 items-center justify-center rounded-full transition-transform active:scale-90"
        style={{ width: isCompact ? 22 : 28, height: isCompact ? 22 : 28 }}
      >
        <BotMascotAvatar
          botId={CODE_AGENT_BOT_ID}
          shape={mascot.shape}
          color={mascot.color}
          imageUrl={mascot.imageUrl}
          size={isCompact ? 22 : 28}
          mood={characterMood}
          seed={CODE_AGENT_BOT_ID}
        />
      </button>

      {/* Frosted Pill: Authentic Bieu-cam Morph Indicator + Rolling Silk Shimmer Verb + Timer */}
      <span className="bot-activity-bub inline-flex items-center gap-2">
        {mascot.showMorphIndicator ? (
          <span
            aria-hidden="true"
            data-androidcode-chat-morph="true"
            className="inline-flex size-4 shrink-0 items-center justify-center"
          >
            <BotMascotAvatar
              shape="circle"
              color={mascot.color}
              size={16}
              mood={morphMood}
              seed={`code-live-morph-${morphMood}`}
            />
          </span>
        ) : null}
        <span className="relative inline-flex overflow-hidden">
          <AnimatePresence mode="wait" initial={false}>
            <motion.span
              key={resolvedLabel}
              initial={{ opacity: 0, y: 10 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -10 }}
              transition={{ duration: 0.24, ease: [0.165, 0.84, 0.44, 1] }}
              className="bot-shimmer-subtle text-[13.5px] font-medium"
            >
              {resolvedLabel}
            </motion.span>
          </AnimatePresence>
        </span>
        <span
          aria-hidden="true"
          className="font-mono text-[11.5px] tabular-nums text-foreground-subtle/75"
        >
          {formatRunningWorkDuration(
            elapsedMs,
            (descriptor) => intl.formatMessage(descriptor),
            locale,
          )}
        </span>
      </span>
    </div>
  );
}
