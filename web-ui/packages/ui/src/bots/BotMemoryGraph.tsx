/**
 * Interactive SVG Memory Graph (KiroCrew 0.16.0 clustered topic visualization)
 * with Pointer Box-Select & multi-node batch actions (Pin / Send to Bot / Delete).
 */
import { memo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { motion, AnimatePresence } from "motion/react";
import { BoxSelect, Brain, Pin, Send, Trash2, X } from "lucide-react";
import type { MemoryGraphLayout, MemoryGraphNode } from "./botsRpc.js";
import { botSprings } from "./motionTokens.js";

export const BotMemoryGraph = memo(function BotMemoryGraph({
  graph,
  onSelectNode,
  onBatchAction,
}: {
  graph: MemoryGraphLayout;
  onSelectNode?: (nodeId: string) => void;
  onBatchAction?: (action: "pin" | "unpin" | "delete" | "send", ids: string[]) => void;
}) {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [selected, setSelected] = useState<MemoryGraphNode | null>(null);
  const [boxMode, setBoxMode] = useState(false);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [dragBox, setDragBox] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(
    null,
  );

  if (!graph.nodes.length) {
    return (
      <div className="rounded-2xl border border-border/70 bg-card/60 px-4 py-7 text-center">
        <Brain className="mx-auto mb-2 size-5 text-foreground-subtle" />
        <p className="text-xs text-foreground-subtle">
          No memories to plot yet. Type{" "}
          <code className="rounded bg-surface px-1 py-0.5 text-[11px]">/remember</code> in chat
          or add a memory below.
        </p>
      </div>
    );
  }

  const nodeMap = new Map(graph.nodes.map((n) => [n.id, n]));

  const clientToSvg = (e: ReactPointerEvent<SVGSVGElement>) => {
    const svg = svgRef.current;
    if (!svg) return { x: 0, y: 0 };
    const rect = svg.getBoundingClientRect();
    const x = ((e.clientX - rect.left) / Math.max(1, rect.width)) * 100;
    const y = ((e.clientY - rect.top) / Math.max(1, rect.height)) * 100;
    return { x: Math.max(0, Math.min(100, x)), y: Math.max(0, Math.min(100, y)) };
  };

  const handlePointerDown = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (!boxMode) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const p = clientToSvg(e);
    setDragBox({ x0: p.x, y0: p.y, x1: p.x, y1: p.y });
  };

  const handlePointerMove = (e: ReactPointerEvent<SVGSVGElement>) => {
    if (!dragBox) return;
    const p = clientToSvg(e);
    setDragBox((prev) => (prev ? { ...prev, x1: p.x, y1: p.y } : null));
  };

  const handlePointerUp = () => {
    if (!dragBox) return;
    const minX = Math.min(dragBox.x0, dragBox.x1);
    const maxX = Math.max(dragBox.x0, dragBox.x1);
    const minY = Math.min(dragBox.y0, dragBox.y1);
    const maxY = Math.max(dragBox.y0, dragBox.y1);
    const hits = graph.nodes
      .filter((n) => n.x >= minX && n.x <= maxX && n.y >= minY && n.y <= maxY)
      .map((n) => n.id);
    if (hits.length > 0) {
      setSelectedIds(hits);
      setSelected(null);
    }
    setDragBox(null);
  };

  const toggleNodeSelection = (n: MemoryGraphNode) => {
    if (boxMode) {
      setSelectedIds((prev) =>
        prev.includes(n.id) ? prev.filter((id) => id !== n.id) : [...prev, n.id],
      );
    } else {
      setSelected(n);
      onSelectNode?.(n.id);
    }
  };

  return (
    <div className="rounded-2xl border border-border/80 bg-card/80 p-3">
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <span className="text-xs font-semibold text-foreground">
          Memory Graph · {graph.clusters.length}{" "}
          {graph.clusters.length === 1 ? "topic" : "topics"} · {graph.nodes.length}{" "}
          {graph.nodes.length === 1 ? "memory" : "memories"}
        </span>
        <div className="flex items-center gap-1.5">
          {onBatchAction ? (
            <button
              type="button"
              onClick={() => {
                setBoxMode((v) => !v);
                setSelectedIds([]);
                setDragBox(null);
              }}
              data-testid="memory-graph-box-select-toggle"
              className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[10.5px] font-medium transition-colors ${
                boxMode
                  ? "bg-primary text-primary-foreground"
                  : "bg-surface text-foreground-subtle hover:text-foreground"
              }`}
            >
              <BoxSelect className="size-3" />
              {boxMode ? "Selecting" : "Box Select"}
            </button>
          ) : null}
          {graph.clusters.slice(0, 3).map((c) => (
            <span
              key={c.topic}
              className="inline-flex items-center gap-1 rounded-full bg-surface px-2 py-0.5 text-[10px] font-medium text-foreground-subtle"
            >
              <span className="size-1.5 rounded-full" style={{ backgroundColor: c.color }} />
              {c.topic} ({c.count})
            </span>
          ))}
        </div>
      </div>

      <div className="relative overflow-hidden rounded-xl border border-border/50 bg-background/70">
        <svg
          ref={svgRef}
          viewBox="0 0 100 100"
          className={`h-48 w-full select-none ${boxMode ? "touch-none cursor-crosshair" : ""}`}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
        >
          {graph.clusters.map((c) => (
            <g key={`cluster-${c.topic}`}>
              <circle cx={c.cx} cy={c.cy} r={15} fill={c.color} fillOpacity={0.09} />
              <text
                x={c.cx}
                y={Math.max(8, c.cy - 15)}
                textAnchor="middle"
                fill="currentColor"
                className="fill-foreground-subtle"
                fontSize="3.3"
                fontWeight="600"
              >
                {c.topic}
              </text>
            </g>
          ))}

          {graph.edges.map((e, i) => {
            const a = nodeMap.get(e.from);
            const b = nodeMap.get(e.to);
            if (!a || !b) return null;
            return (
              <line
                key={`edge-${i}`}
                x1={a.x}
                y1={a.y}
                x2={b.x}
                y2={b.y}
                stroke={a.color}
                strokeOpacity={0.35}
                strokeWidth="0.6"
              />
            );
          })}

          {graph.nodes.map((n) => {
            const isSel = selected?.id === n.id || selectedIds.includes(n.id);
            return (
              <g key={n.id} className="cursor-pointer" onClick={() => toggleNodeSelection(n)}>
                {n.pinned || isSel ? (
                  <circle
                    cx={n.x}
                    cy={n.y}
                    r={n.radius + 2.2}
                    fill="none"
                    stroke={isSel ? "#38BDF8" : n.color}
                    strokeOpacity={isSel ? 1 : 0.45}
                    strokeWidth={isSel ? "1.3" : "0.7"}
                  />
                ) : null}
                <circle
                  cx={n.x}
                  cy={n.y}
                  r={n.radius}
                  fill={n.color}
                  fillOpacity={isSel ? 1 : 0.85}
                />
              </g>
            );
          })}

          {dragBox ? (
            <rect
              x={Math.min(dragBox.x0, dragBox.x1)}
              y={Math.min(dragBox.y0, dragBox.y1)}
              width={Math.abs(dragBox.x1 - dragBox.x0)}
              height={Math.abs(dragBox.y1 - dragBox.y0)}
              fill="#38BDF8"
              fillOpacity={0.18}
              stroke="#38BDF8"
              strokeWidth="0.8"
              strokeDasharray="2 1.5"
            />
          ) : null}
        </svg>
      </div>

      {/* Multi-select batch action bar (#10 Box-Select) */}
      <AnimatePresence>
        {selectedIds.length > 0 && onBatchAction ? (
          <motion.div
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={botSprings.snappy}
            className="mt-2.5 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-primary/30 bg-primary/10 px-3 py-2 text-xs"
          >
            <span className="font-semibold text-foreground">
              {selectedIds.length} {selectedIds.length === 1 ? "memory" : "memories"} selected
            </span>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => {
                  onBatchAction("pin", selectedIds);
                  setSelectedIds([]);
                }}
                className="inline-flex items-center gap-1 rounded-full bg-amber-500/20 px-2.5 py-1 text-[11px] font-medium text-amber-500"
              >
                <Pin className="size-3" /> Pin
              </button>
              <button
                type="button"
                onClick={() => {
                  onBatchAction("send", selectedIds);
                  setSelectedIds([]);
                }}
                className="inline-flex items-center gap-1 rounded-full bg-primary/20 px-2.5 py-1 text-[11px] font-medium text-primary"
              >
                <Send className="size-3" /> Send to Bot
              </button>
              <button
                type="button"
                onClick={() => {
                  onBatchAction("delete", selectedIds);
                  setSelectedIds([]);
                }}
                className="inline-flex items-center gap-1 rounded-full bg-red-500/20 px-2.5 py-1 text-[11px] font-medium text-red-500"
              >
                <Trash2 className="size-3" /> Delete
              </button>
              <button
                type="button"
                onClick={() => setSelectedIds([])}
                className="rounded-full p-1 text-foreground-subtle hover:text-foreground"
                aria-label="Clear selection"
              >
                <X className="size-3.5" />
              </button>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>

      <AnimatePresence mode="wait">
        {selected && selectedIds.length === 0 ? (
          <motion.div
            key={selected.id}
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={botSprings.snappy}
            className="mt-2.5 flex items-start gap-2 rounded-xl bg-surface/90 px-3 py-2 text-xs"
          >
            <span
              className="mt-1 size-2 shrink-0 rounded-full"
              style={{ backgroundColor: selected.color }}
            />
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-1.5 font-semibold text-foreground">
                <span>{selected.topic}</span>
                {selected.pinned ? (
                  <span className="inline-flex items-center gap-0.5 rounded-full bg-amber-500/15 px-1.5 py-0.2 text-[10px] text-amber-500">
                    <Pin className="size-2.5" /> Pinned
                  </span>
                ) : null}
              </div>
              <p className="mt-0.5 leading-relaxed text-foreground-subtle">{selected.label}</p>
            </div>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
});
