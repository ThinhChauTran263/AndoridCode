import type { ZCodeAppLogoProps } from "@/components/mobile-ui/contract.js";
import { cn } from "@/components/lib/utils.js";

/**
 * AndroidCode application monogram icon (rounded tile with clean code brackets).
 */
export function ZCodeAppLogo({ className }: ZCodeAppLogoProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 64 64"
      fill="none"
      aria-hidden="true"
      focusable="false"
      data-app-logo="androidcode"
      className={cn("shrink-0 select-none text-current", className)}
    >
      <rect x="4" y="4" width="56" height="56" rx="14" fill="#111827" />
      <path
        d="M25 22L15 32L25 42"
        stroke="#F9FAFB"
        strokeWidth="4.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M39 22L49 32L39 42"
        stroke="#F9FAFB"
        strokeWidth="4.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M35 19L29 45"
        stroke="#60A5FA"
        strokeWidth="4"
        strokeLinecap="round"
      />
    </svg>
  );
}
