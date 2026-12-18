/*
 * Derived from vercel/ai-elements (packages/elements/src/shimmer.tsx).
 * Copyright 2023 Vercel, Inc. Licensed under Apache-2.0.
 * Modified by ZCode: local integration, formatting and adaptations.
 * See THIRD-PARTY-NOTICES.md in the repository root for license and provenance.
 */
"use client";

import { cn } from "../lib/utils.js";
import type { ElementType } from "react";
import { memo } from "react";

export interface TextShimmerProps {
  children: string;
  as?: ElementType;
  className?: string;
  duration?: number;
  spread?: number;
}

/**
 * Unified AndroidCode Silk Shimmer (replaces legacy ZCode Framer-Motion Shimmer
 * with the exact `.bot-shimmer-subtle` 2.2s steps(60) luminance sweep used in Bots).
 */
const ShimmerComponent = ({
  children,
  as: Component = "p",
  className,
}: TextShimmerProps) => {
  return (
    <Component
      data-androidcode-shimmer="unified"
      className={cn("bot-shimmer-subtle inline-block", className)}
    >
      {children}
    </Component>
  );
};

export const Shimmer = memo(ShimmerComponent);
