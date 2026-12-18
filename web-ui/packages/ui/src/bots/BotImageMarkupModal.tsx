/**
 * Grok-grade Image Markup & Numbered Pin Annotator:
 * - Tap anywhere on an attached image to place numbered pins (#1, #2, #3...)
 * - Or draw freehand red highlights directly on the image canvas
 * - Flattens annotations into a crisp PNG Data URL + structured pin notes for the Bot
 */
import { useEffect, useRef, useState, type PointerEvent } from "react";
import { Check, Eraser, MapPin, PenTool, X } from "lucide-react";

interface MarkupPin {
  id: number;
  xRatio: number;
  yRatio: number;
  note: string;
}

export function BotImageMarkupModal({
  open,
  imageDataUrl,
  fileName,
  onCancel,
  onDone,
}: {
  open: boolean;
  imageDataUrl: string;
  fileName: string;
  onCancel: () => void;
  onDone: (annotatedDataUrl: string, pinNotes: string[]) => void;
}) {
  const [mode, setMode] = useState<"pin" | "draw">("pin");
  const [pins, setPins] = useState<MarkupPin[]>([]);
  const [strokes, setStrokes] = useState<Array<Array<{ x: number; y: number }>>>([]);
  const [drawing, setDrawing] = useState(false);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);

  useEffect(() => {
    if (!open || !imageDataUrl) return;
    setPins([]);
    setStrokes([]);
    const img = new Image();
    img.onload = () => {
      imgRef.current = img;
      redraw(img, [], []);
    };
    img.src = imageDataUrl;
  }, [open, imageDataUrl]);

  const redraw = (
    img: HTMLImageElement,
    curPins: MarkupPin[],
    curStrokes: Array<Array<{ x: number; y: number }>>,
  ) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const maxW = 720;
    const scale = Math.min(1, maxW / Math.max(1, img.naturalWidth));
    canvas.width = Math.round(img.naturalWidth * scale);
    canvas.height = Math.round(img.naturalHeight * scale);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);

    // Draw freehand highlights
    ctx.strokeStyle = "#F4214F";
    ctx.lineWidth = Math.max(3, Math.round(canvas.width / 160));
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    for (const stroke of curStrokes) {
      const first = stroke[0];
      if (!first) continue;
      ctx.beginPath();
      ctx.moveTo(first.x * canvas.width, first.y * canvas.height);
      for (let i = 1; i < stroke.length; i += 1) {
        const pt = stroke[i];
        if (pt) ctx.lineTo(pt.x * canvas.width, pt.y * canvas.height);
      }
      ctx.stroke();
    }

    // Draw numbered pins
    const r = Math.max(13, Math.round(canvas.width / 36));
    for (const pin of curPins) {
      const cx = pin.xRatio * canvas.width;
      const cy = pin.yRatio * canvas.height;
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, Math.PI * 2);
      ctx.fillStyle = "#FF5C00";
      ctx.fill();
      ctx.lineWidth = 2.5;
      ctx.strokeStyle = "#FFFFFF";
      ctx.stroke();

      ctx.fillStyle = "#FFFFFF";
      ctx.font = `bold ${Math.round(r * 1.1)}px sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(String(pin.id), cx, cy + 1);
    }
  };

  useEffect(() => {
    if (imgRef.current) {
      redraw(imgRef.current, pins, strokes);
    }
  }, [pins, strokes]);

  if (!open) return null;

  const getRatios = (e: PointerEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const xRatio = Math.max(0, Math.min(1, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const yRatio = Math.max(0, Math.min(1, (e.clientY - rect.top) / Math.max(1, rect.height)));
    return { xRatio, yRatio };
  };

  const handlePointerDown = (e: PointerEvent<HTMLCanvasElement>) => {
    const { xRatio, yRatio } = getRatios(e);
    if (mode === "pin") {
      setPins((prev) => [
        ...prev,
        { id: prev.length + 1, xRatio, yRatio, note: "" },
      ]);
    } else {
      setDrawing(true);
      setStrokes((prev) => [...prev, [{ x: xRatio, y: yRatio }]]);
    }
  };

  const handlePointerMove = (e: PointerEvent<HTMLCanvasElement>) => {
    if (!drawing || mode !== "draw") return;
    const { xRatio, yRatio } = getRatios(e);
    setStrokes((prev) => {
      if (prev.length === 0) return prev;
      const copy = [...prev];
      const last = copy[copy.length - 1];
      if (last) {
        copy[copy.length - 1] = [...last, { x: xRatio, y: yRatio }];
      }
      return copy;
    });
  };

  const handlePointerUp = () => {
    setDrawing(false);
  };

  const handleCommit = () => {
    const canvas = canvasRef.current;
    const outUrl = canvas ? canvas.toDataURL("image/png") : imageDataUrl;
    const notes = pins.map(
      (p) => `#${p.id}: ${p.note.trim() || "Inspect or edit this pinned area"}`,
    );
    onDone(outUrl, notes);
  };

  return (
    <div
      className="fixed inset-0 z-[150] flex flex-col bg-black/90 p-4 text-white"
      data-testid="bots-image-markup-modal"
    >
      <div className="mb-3 flex items-center justify-between">
        <button
          type="button"
          onClick={onCancel}
          className="flex size-9 items-center justify-center rounded-full bg-white/15"
        >
          <X className="size-4" />
        </button>
        <div className="text-sm font-semibold truncate max-w-[55%]">
          Annotate ({fileName})
        </div>
        <button
          type="button"
          onClick={handleCommit}
          className="inline-flex items-center gap-1 rounded-full bg-emerald-500 px-3.5 py-1.5 text-xs font-semibold text-white"
        >
          <Check className="size-3.5" /> Done
        </button>
      </div>

      {/* Mode Bar */}
      <div className="mb-3 flex items-center justify-center gap-2">
        <button
          type="button"
          onClick={() => setMode("pin")}
          className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold ${
            mode === "pin" ? "bg-orange-500 text-white" : "bg-white/15 text-white/80"
          }`}
        >
          <MapPin className="size-3.5" /> Pin (#)
        </button>
        <button
          type="button"
          onClick={() => setMode("draw")}
          className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-xs font-semibold ${
            mode === "draw" ? "bg-rose-500 text-white" : "bg-white/15 text-white/80"
          }`}
        >
          <PenTool className="size-3.5" /> Draw
        </button>
        <button
          type="button"
          onClick={() => {
            setPins([]);
            setStrokes([]);
          }}
          className="inline-flex items-center gap-1 rounded-full bg-white/15 px-3 py-1.5 text-xs text-white/85"
        >
          <Eraser className="size-3.5" /> Clear
        </button>
      </div>

      <div className="flex flex-1 items-center justify-center overflow-hidden">
        <canvas
          ref={canvasRef}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          className="max-h-full max-w-full touch-none rounded-2xl border border-white/20"
        />
      </div>

      {/* Pin Note Inputs */}
      {pins.length > 0 ? (
        <div className="mt-3 max-h-36 overflow-y-auto space-y-1.5 rounded-2xl bg-white/10 p-2.5">
          {pins.map((p) => (
            <div key={p.id} className="flex items-center gap-2">
              <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-orange-500 text-[11px] font-bold">
                {p.id}
              </span>
              <input
                type="text"
                value={p.note}
                onChange={(e) =>
                  setPins((prev) =>
                    prev.map((x) => (x.id === p.id ? { ...x, note: e.target.value } : x)),
                  )
                }
                placeholder={`Note for pin #${p.id} (e.g., change button color)...`}
                className="flex-1 rounded-lg bg-black/40 px-2.5 py-1.5 text-xs text-white outline-none"
              />
            </div>
          ))}
        </div>
      ) : (
        <p className="mt-2 text-center text-[11px] text-white/70">
          Tap the image to drop numbered pins or switch to Draw to highlight areas for the bot.
        </p>
      )}
    </div>
  );
}
