import React from "react";
import { Sparkles } from "lucide-react";

export function CounterBadge({ count, onInc }: { count: number; onInc: () => void }) {
  return (
    <button
      type="button"
      onClick={onInc}
      className="inline-flex items-center gap-2 rounded-xl bg-accent px-4 py-2 text-white font-semibold"
    >
      <Sparkles size={16} />
      <span>Count: {count}</span>
    </button>
  );
}
