/**
 * Extended Grok-Bot-Parity Rich In-Chat Cards (100% Real, Interactive & Offline-Ready):
 * 1. `XPostDisplayCard` (`card:x_post`) — author, verified badge, post text, media, engagement metrics, Open on X
 * 2. `CarRentalCard` (`card:car_rental`) — vehicle class, company, seats/transmission, pickup/dropoff, Reserve CTA
 * 3. `RestaurantReservationCard` (`card:restaurant`) — cuisine, rating, party size, tappable time slots, Reserve & Call
 * 4. `CartAndOrderCard` (`card:cart` & upgraded `card:order`) — itemized list, subtotal/total, real Checkout & Cancel
 * 5. `InlineChartCard` (`card:chart`) — native offline SVG Bar / Line / Donut charts
 * 6. `InlineDiagramCard` (`card:diagram`) — native offline SVG Flowchart / Mermaid `A --> B` graph renderer
 * 7. `InlineVideoCard` (`card:video`) — playable HTML5 `<video>` or video thumbnail launcher
 * 8. `InlineFileAttachmentCard` (`card:file`) — extension badge, expandable text preview & real Blob download
 */
import { useMemo, useState } from "react";
import {
  BadgeCheck,
  BarChart3,
  Calendar,
  Car,
  Check,
  ChevronDown,
  Download,
  ExternalLink,
  FileText,
  Film,
  GitBranch,
  Heart,
  MapPin,
  MessageCircle,
  Package,
  Phone,
  Play,
  Repeat2,
  ShoppingCart,
  Star,
  Users,
  Utensils,
  X,
} from "lucide-react";

function openSafeLink(url: string) {
  const win = window as unknown as { AndroidCodeBridge?: { openExternal?: (u: string) => void } };
  if (
    win.AndroidCodeBridge?.openExternal &&
    (url.startsWith("http://") || url.startsWith("https://") || url.startsWith("tel:") || url.startsWith("mailto:"))
  ) {
    win.AndroidCodeBridge.openExternal(url);
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

// ── 1. X Post Display Card (`card:x_post`) ───────────────────────────────────

export function XPostDisplayCard({ data }: { data: Record<string, unknown> }) {
  const author = String(data.author ?? data.name ?? "X User");
  const handleRaw = String(data.handle ?? data.username ?? "user").replace(/^@/, "");
  const verified = Boolean(data.verified);
  const text = String(data.text ?? data.body ?? "");
  const timestamp = data.timestamp ? String(data.timestamp) : data.date ? String(data.date) : "";
  const mediaUrl = typeof data.mediaUrl === "string" ? data.mediaUrl : typeof data.imageUrl === "string" ? data.imageUrl : "";
  const likes = data.likes !== undefined ? String(data.likes) : "";
  const reposts = data.reposts !== undefined ? String(data.reposts) : "";
  const replies = data.replies !== undefined ? String(data.replies) : "";
  const url = typeof data.url === "string" ? data.url : "";
  const initials = author
    .split(/\s+/)
    .slice(0, 2)
    .map((w) => w[0]?.toUpperCase() ?? "")
    .join("");

  return (
    <div
      data-testid="bot-rich-x-post-card"
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)] space-y-2.5"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="flex size-9 shrink-0 items-center justify-center rounded-full bg-violet-600/12 text-xs font-bold text-violet-700 dark:bg-violet-500/20 dark:text-violet-200">
            {initials || "X"}
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-1">
              <span className="truncate text-[14px] font-semibold text-foreground">{author}</span>
              {verified ? <BadgeCheck className="size-3.5 shrink-0 text-sky-500" /> : null}
            </div>
            <div className="truncate text-[12px] text-foreground-subtle">
              @{handleRaw}
              {timestamp ? ` · ${timestamp}` : ""}
            </div>
          </div>
        </div>
        <span className="flex size-6 shrink-0 items-center justify-center rounded-full bg-surface text-[12px] font-bold text-foreground">
          𝕏
        </span>
      </div>

      {text ? (
        <p className="whitespace-pre-wrap text-[14px] leading-relaxed text-foreground">{text}</p>
      ) : null}

      {mediaUrl ? (
        <div className="overflow-hidden rounded-2xl border border-border/60 bg-surface">
          <img src={mediaUrl} alt="Post attachment" className="max-h-56 w-full object-cover" />
        </div>
      ) : null}

      <div className="flex items-center justify-between border-t border-border/50 pt-2 text-[12px] text-foreground-subtle">
        <div className="flex items-center gap-3.5 tabular-nums">
          {replies ? (
            <span className="inline-flex items-center gap-1">
              <MessageCircle className="size-3.5" /> {replies}
            </span>
          ) : null}
          {reposts ? (
            <span className="inline-flex items-center gap-1">
              <Repeat2 className="size-3.5" /> {reposts}
            </span>
          ) : null}
          {likes ? (
            <span className="inline-flex items-center gap-1">
              <Heart className="size-3.5" /> {likes}
            </span>
          ) : null}
        </div>
        {url ? (
          <button
            type="button"
            onClick={() => openSafeLink(url)}
            className="inline-flex items-center gap-1 font-medium text-foreground hover:underline"
          >
            Open on X <ExternalLink className="size-3" />
          </button>
        ) : null}
      </div>
    </div>
  );
}

// ── 2. Car Rental Card (`card:car_rental`) ───────────────────────────────────

export function CarRentalCard({
  data,
  onNotifyBot,
}: {
  data: Record<string, unknown>;
  onNotifyBot?: (msg: string) => void;
}) {
  const [reserved, setReserved] = useState(false);
  const vehicle = String(data.vehicle ?? data.name ?? "Rental Car");
  const company = String(data.company ?? data.provider ?? "Car Rental");
  const vehicleClass = data.class ? String(data.class) : "";
  const seats = data.seats ? String(data.seats) : "";
  const transmission = data.transmission ? String(data.transmission) : "";
  const pickup = String(data.pickup ?? data.location ?? "");
  const dates = String(data.dates ?? "");
  const price = String(data.price ?? data.pricePerDay ?? "");
  const url = typeof data.url === "string" ? data.url : "";

  return (
    <div
      data-testid="bot-rich-car-rental-card"
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)] space-y-2.5"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2.5 min-w-0">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-sky-500/12 text-sky-600 dark:text-sky-400">
            <Car className="size-4.5" />
          </span>
          <div className="min-w-0">
            <div className="truncate text-[14.5px] font-semibold text-foreground">{vehicle}</div>
            <div className="text-[12px] text-foreground-subtle">
              {company}
              {vehicleClass ? ` · ${vehicleClass}` : ""}
            </div>
          </div>
        </div>
        {price ? (
          <span className="shrink-0 text-[14px] font-semibold text-foreground tabular-nums">
            {price}
          </span>
        ) : null}
      </div>

      <div className="flex flex-wrap gap-1.5 text-[11.5px] text-foreground-subtle">
        {seats ? (
          <span className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-0.5">
            <Users className="size-3" /> {seats} seats
          </span>
        ) : null}
        {transmission ? (
          <span className="rounded-full bg-surface px-2.5 py-0.5">{transmission}</span>
        ) : null}
        {dates ? (
          <span className="inline-flex items-center gap-1 rounded-full bg-surface px-2.5 py-0.5">
            <Calendar className="size-3" /> {dates}
          </span>
        ) : null}
      </div>

      {pickup ? (
        <div className="flex items-center gap-1.5 text-[12px] text-foreground-subtle">
          <MapPin className="size-3.5 shrink-0" />
          <span className="truncate">{pickup}</span>
        </div>
      ) : null}

      <div className="flex items-center justify-end gap-2 pt-0.5">
        {reserved ? (
          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/14 px-3 py-1 text-xs font-semibold text-emerald-600 dark:text-emerald-400">
            <Check className="size-3" /> Reservation requested
          </span>
        ) : (
          <button
            type="button"
            onClick={() => {
              if (url) openSafeLink(url);
              setReserved(true);
              onNotifyBot?.(`Please reserve ${vehicle} from ${company}${dates ? ` (${dates})` : ""}.`);
            }}
            className="rounded-full bg-violet-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 active:scale-95 dark:bg-violet-500"
          >
            Reserve car
          </button>
        )}
      </div>
    </div>
  );
}

// ── 3. Restaurant Reservation Card (`card:restaurant`) ───────────────────────

export function RestaurantReservationCard({
  data,
  onNotifyBot,
}: {
  data: Record<string, unknown>;
  onNotifyBot?: (msg: string) => void;
}) {
  const slots = Array.isArray(data.timeSlots)
    ? data.timeSlots.map(String)
    : Array.isArray(data.slots)
      ? data.slots.map(String)
      : ["6:30 PM", "7:00 PM", "7:30 PM", "8:00 PM"];
  const [selectedSlot, setSelectedSlot] = useState<string>(slots[0] ?? "7:00 PM");
  const [bookedSlot, setBookedSlot] = useState<string | null>(null);

  const name = String(data.name ?? "Restaurant");
  const cuisine = String(data.cuisine ?? "");
  const rating = data.rating ? String(data.rating) : "";
  const partySize = data.partySize ? String(data.partySize) : data.guests ? String(data.guests) : "2 guests";
  const date = data.date ? String(data.date) : "Tonight";
  const address = data.address ? String(data.address) : "";
  const phone = data.phone ? String(data.phone) : "";
  const url = typeof data.url === "string" ? data.url : "";

  return (
    <div
      data-testid="bot-rich-restaurant-card"
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)] space-y-2.5"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2.5 min-w-0">
          <span className="flex size-9 shrink-0 items-center justify-center rounded-xl bg-amber-500/12 text-amber-600 dark:text-amber-400">
            <Utensils className="size-4.5" />
          </span>
          <div className="min-w-0">
            <div className="truncate text-[14.5px] font-semibold text-foreground">{name}</div>
            <div className="flex items-center gap-1.5 text-[12px] text-foreground-subtle">
              {rating ? (
                <span className="inline-flex items-center gap-0.5 font-semibold text-foreground">
                  <Star className="size-3 fill-amber-400 text-amber-400" /> {rating}
                </span>
              ) : null}
              {cuisine ? <span>· {cuisine}</span> : null}
              <span>
                · {date} · {partySize}
              </span>
            </div>
          </div>
        </div>
      </div>

      {address ? (
        <div className="flex items-center gap-1.5 text-[12px] text-foreground-subtle">
          <MapPin className="size-3.5 shrink-0" />
          <span className="truncate">{address}</span>
        </div>
      ) : null}

      {/* Interactive Tappable Time Slots */}
      {!bookedSlot ? (
        <div className="flex flex-wrap gap-1.5 pt-0.5">
          {slots.slice(0, 6).map((slot) => (
            <button
              key={slot}
              type="button"
              onClick={() => setSelectedSlot(slot)}
              className={`rounded-full px-3 py-1 text-[12px] font-semibold transition-colors ${
                selectedSlot === slot
                  ? "bg-violet-600/12 text-violet-700 ring-1 ring-violet-500/35 dark:bg-violet-500/20 dark:text-violet-200"
                  : "border border-border/75 bg-surface/70 text-foreground hover:bg-surface"
              }`}
            >
              {slot}
            </button>
          ))}
        </div>
      ) : null}

      <div className="flex items-center justify-between gap-2 pt-1">
        {phone ? (
          <button
            type="button"
            onClick={() => openSafeLink(`tel:${phone}`)}
            className="inline-flex items-center gap-1 rounded-full bg-surface px-3 py-1.5 text-xs font-medium text-foreground"
          >
            <Phone className="size-3" /> Call
          </button>
        ) : (
          <span />
        )}
        {bookedSlot ? (
          <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/14 px-3 py-1 text-xs font-semibold text-emerald-600 dark:text-emerald-400">
            <Check className="size-3" /> Reserved · {bookedSlot}
          </span>
        ) : (
          <button
            type="button"
            onClick={() => {
              if (url) openSafeLink(url);
              setBookedSlot(selectedSlot);
              onNotifyBot?.(`Book table at ${name} for ${partySize} on ${date} at ${selectedSlot}.`);
            }}
            className="rounded-full bg-violet-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 active:scale-95 dark:bg-violet-500"
          >
            Reserve {selectedSlot}
          </button>
        )}
      </div>
    </div>
  );
}

// ── 4. Shopping Cart & Interactive Order Card (`card:cart` / `card:order`) ───

export function CartAndOrderCard({
  kind,
  data,
  onNotifyBot,
}: {
  kind: "cart" | "order";
  data: Record<string, unknown>;
  onNotifyBot?: (msg: string) => void;
}) {
  const [actionState, setActionState] = useState<"active" | "checked_out" | "cancelled">("active");
  const title = String(data.title ?? (kind === "cart" ? "Shopping Cart" : "Order"));
  const store = String(data.store ?? data.merchant ?? "");
  const confirmation = data.confirmation ? String(data.confirmation) : "";
  const total = String(data.total ?? "");
  const shipping = data.shipping ? String(data.shipping) : "";
  const checkoutUrl = typeof data.checkoutUrl === "string" ? data.checkoutUrl : typeof data.url === "string" ? data.url : "";
  const items = Array.isArray(data.items)
    ? (data.items as Array<Record<string, unknown>>)
    : [];

  return (
    <div
      data-testid={kind === "cart" ? "bot-rich-cart-card" : "bot-rich-order-card"}
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)] space-y-2.5"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span className="flex size-8 shrink-0 items-center justify-center rounded-xl bg-amber-500/12 text-amber-600 dark:text-amber-400">
            {kind === "cart" ? <ShoppingCart className="size-4" /> : <Package className="size-4" />}
          </span>
          <div className="min-w-0">
            <div className="truncate text-[14.5px] font-semibold text-foreground">{title}</div>
            <div className="text-[12px] text-foreground-subtle">
              {store}
              {confirmation ? ` · #${confirmation}` : ""}
            </div>
          </div>
        </div>
        {total ? (
          <span className="shrink-0 text-[14px] font-semibold text-foreground tabular-nums">
            {total}
          </span>
        ) : null}
      </div>

      {items.length > 0 ? (
        <div className="divide-y divide-border/45 rounded-2xl border border-border/60 bg-background/60 px-3">
          {items.slice(0, 8).map((it, idx) => (
            <div key={idx} className="flex items-center justify-between gap-2 py-2 text-[12.5px]">
              <div className="min-w-0 flex-1">
                <span className="font-medium text-foreground">
                  {it.qty ? `${String(it.qty)}× ` : ""}
                  {String(it.name ?? it.title ?? "Item")}
                </span>
                {it.variant ? (
                  <span className="ml-1.5 text-[11px] text-foreground-subtle">
                    ({String(it.variant)})
                  </span>
                ) : null}
              </div>
              <span className="shrink-0 font-medium text-foreground tabular-nums">
                {String(it.price ?? "")}
              </span>
            </div>
          ))}
        </div>
      ) : null}

      {shipping ? (
        <div className="flex items-center justify-between px-1 text-[11.5px] text-foreground-subtle">
          <span>Shipping</span>
          <span>{shipping}</span>
        </div>
      ) : null}

      {actionState === "active" ? (
        <div className="flex items-center justify-end gap-2 pt-0.5">
          <button
            type="button"
            onClick={() => {
              setActionState("cancelled");
              onNotifyBot?.(`Cancel ${kind === "cart" ? "cart" : "order"}: ${title}${confirmation ? ` (#${confirmation})` : ""}.`);
            }}
            className="rounded-full bg-surface px-3.5 py-1.5 text-xs font-medium text-foreground-subtle hover:text-foreground"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={() => {
              if (checkoutUrl) openSafeLink(checkoutUrl);
              setActionState("checked_out");
              onNotifyBot?.(`Proceed to checkout for ${title} (${total || "total confirmed"}).`);
            }}
            className="rounded-full bg-violet-600 px-4 py-1.5 text-xs font-semibold text-white hover:bg-violet-700 active:scale-95 dark:bg-violet-500"
          >
            {kind === "cart" ? "Checkout" : "Pay / Track"}
          </button>
        </div>
      ) : (
        <div className="flex justify-end">
          <span
            className={`inline-flex items-center gap-1 rounded-full px-3 py-1 text-xs font-semibold ${
              actionState === "checked_out"
                ? "bg-emerald-500/14 text-emerald-600 dark:text-emerald-400"
                : "bg-surface text-foreground-subtle"
            }`}
          >
            {actionState === "checked_out" ? (
              <>
                <Check className="size-3" /> Checkout initiated
              </>
            ) : (
              <>
                <X className="size-3" /> Cancelled
              </>
            )}
          </span>
        </div>
      )}
    </div>
  );
}

// ── 5. Inline Offline SVG Chart Card (`card:chart`) ──────────────────────────

const CHART_PALETTE = ["#7C4DFF", "#1A73E8", "#10C961", "#FF9500", "#FF2D87", "#00BFA5"];

export function InlineChartCard({ data }: { data: Record<string, unknown> }) {
  const title = String(data.title ?? "Chart");
  const subtitle = data.subtitle ? String(data.subtitle) : "";
  const unit = data.unit ? String(data.unit) : "";
  const chartType = String(data.type ?? "bar").toLowerCase();
  const points = (Array.isArray(data.data) ? data.data : Array.isArray(data.points) ? data.points : [])
    .map((p, i) => {
      const rec = (p && typeof p === "object" ? p : {}) as Record<string, unknown>;
      return {
        label: String(rec.label ?? rec.name ?? `#${i + 1}`),
        value: Number(rec.value ?? 0) || 0,
        color: typeof rec.color === "string" ? rec.color : CHART_PALETTE[i % CHART_PALETTE.length]!,
      };
    })
    .slice(0, 12);

  if (points.length === 0) return null;
  const maxVal = Math.max(1, ...points.map((p) => p.value));
  const totalVal = Math.max(
    1,
    points.reduce((acc, p) => acc + Math.max(0, p.value), 0),
  );

  return (
    <div
      data-testid="bot-rich-chart-card"
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)] space-y-3"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <BarChart3 className="size-4 shrink-0 text-violet-500" />
          <div className="min-w-0">
            <div className="truncate text-[14.5px] font-semibold text-foreground">{title}</div>
            {subtitle ? <div className="text-[11.5px] text-foreground-subtle">{subtitle}</div> : null}
          </div>
        </div>
      </div>

      {chartType === "donut" || chartType === "pie" ? (
        <div className="flex items-center gap-4">
          <svg viewBox="0 0 120 120" className="size-28 shrink-0 -rotate-90" shapeRendering="geometricPrecision">
            {(() => {
              const r = 42;
              const circ = 2 * Math.PI * r;
              let acc = 0;
              return points.map((p, i) => {
                const frac = Math.max(0, p.value) / totalVal;
                const dash = frac * circ;
                const offset = -acc * circ;
                acc += frac;
                return (
                  <circle
                    key={i}
                    cx="60"
                    cy="60"
                    r={r}
                    fill="none"
                    stroke={p.color}
                    strokeWidth="16"
                    strokeDasharray={`${dash} ${circ - dash}`}
                    strokeDashoffset={offset}
                  />
                );
              });
            })()}
          </svg>
          <div className="min-w-0 flex-1 space-y-1.5">
            {points.map((p, i) => (
              <div key={i} className="flex items-center justify-between gap-2 text-[12px]">
                <span className="flex min-w-0 items-center gap-1.5">
                  <span className="size-2.5 shrink-0 rounded-full" style={{ backgroundColor: p.color }} />
                  <span className="truncate text-foreground">{p.label}</span>
                </span>
                <span className="shrink-0 font-semibold text-foreground tabular-nums">
                  {p.value}
                  {unit}
                </span>
              </div>
            ))}
          </div>
        </div>
      ) : chartType === "line" ? (
        <div className="space-y-1.5">
          <svg viewBox="0 0 320 128" className="w-full h-32" shapeRendering="geometricPrecision">
            {[24, 62, 100].map((y) => (
              <line key={y} x1="12" y1={y} x2="308" y2={y} stroke="currentColor" strokeOpacity="0.09" strokeWidth="1" />
            ))}
            {(() => {
              const coords = points.map((p, i) => {
                const x = points.length === 1 ? 160 : 18 + (i / (points.length - 1)) * 284;
                const y = 104 - (p.value / maxVal) * 82;
                return { x, y, ...p };
              });
              const linePath = coords.map((c, i) => `${i === 0 ? "M" : "L"}${c.x.toFixed(1)} ${c.y.toFixed(1)}`).join(" ");
              const areaPath = `${linePath} L${coords[coords.length - 1]!.x.toFixed(1)} 106 L${coords[0]!.x.toFixed(1)} 106 Z`;
              return (
                <>
                  <path d={areaPath} fill={CHART_PALETTE[0]} fillOpacity="0.12" />
                  <path d={linePath} fill="none" stroke={CHART_PALETTE[0]} strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
                  {coords.map((c, i) => (
                    <g key={i}>
                      <circle cx={c.x} cy={c.y} r="4" fill={CHART_PALETTE[0]} stroke="#FFFFFF" strokeWidth="1.5" />
                      <text x={c.x} y="122" textAnchor="middle" fontSize="9.5" fill="currentColor" fillOpacity="0.62">
                        {c.label.slice(0, 7)}
                      </text>
                    </g>
                  ))}
                </>
              );
            })()}
          </svg>
        </div>
      ) : (
        <div className="space-y-2">
          {points.map((p, i) => (
            <div key={i} className="space-y-1">
              <div className="flex items-center justify-between text-[12px]">
                <span className="truncate font-medium text-foreground">{p.label}</span>
                <span className="shrink-0 font-semibold text-foreground tabular-nums">
                  {p.value}
                  {unit}
                </span>
              </div>
              <div className="h-2.5 w-full overflow-hidden rounded-full bg-surface">
                <div
                  className="h-full rounded-full transition-all duration-500"
                  style={{
                    width: `${Math.max(6, Math.round((p.value / maxVal) * 100))}%`,
                    backgroundColor: p.color,
                  }}
                />
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

// ── 6. Inline Offline SVG Flowchart / Diagram Card (`card:diagram`) ──────────

interface DiagramNode {
  id: string;
  label: string;
  sub?: string;
  accent?: string;
}

interface DiagramEdge {
  from: string;
  to: string;
  label?: string;
}

function parseDiagramSpec(data: Record<string, unknown>): {
  nodes: DiagramNode[];
  edges: DiagramEdge[];
} {
  if (Array.isArray(data.nodes) && data.nodes.length > 0) {
    const nodes: DiagramNode[] = (data.nodes as Array<Record<string, unknown>>).map((n, i) => ({
      id: String(n.id ?? `n${i}`),
      label: String(n.label ?? n.title ?? `Step ${i + 1}`),
      sub: n.sub ? String(n.sub) : undefined,
      accent: typeof n.accent === "string" ? n.accent : undefined,
    }));
    const edges: DiagramEdge[] = Array.isArray(data.edges)
      ? (data.edges as Array<Record<string, unknown>>).map((e) => ({
          from: String(e.from ?? ""),
          to: String(e.to ?? ""),
          label: e.label ? String(e.label) : undefined,
        }))
      : [];
    return { nodes, edges };
  }

  // Lightweight offline Mermaid flowchart parser (`A[User] -->|prompt| B[Bot]`)
  const mermaid = String(data.mermaid ?? data.code ?? "");
  const nodeMap = new Map<string, DiagramNode>();
  const edges: DiagramEdge[] = [];
  const ensureNode = (rawToken: string) => {
    const trimmed = rawToken.trim();
    const m = /^([A-Za-z0-9_-]+)\s*(?:\[([^\]]+)\]|\(([^)]+)\)|\{([^}]+)\})?/.exec(trimmed);
    const id = m?.[1] ?? trimmed;
    const label = (m?.[2] ?? m?.[3] ?? m?.[4] ?? id).trim();
    if (!nodeMap.has(id)) nodeMap.set(id, { id, label });
    return id;
  };
  for (const line of mermaid.split("\n")) {
    const clean = line.trim();
    if (!clean || /^(graph|flowchart)\s/i.test(clean)) continue;
    const edgeMatch =
      /(.+?)\s*-->\s*\|([^|]+)\|\s*(.+)/.exec(clean) ??
      /(.+?)\s*--\s+([^->]+?)\s*-->\s*(.+)/.exec(clean) ??
      /(.+?)\s*-->\s*(.+)/.exec(clean);
    if (edgeMatch) {
      const hasLabel = edgeMatch.length === 4;
      const from = ensureNode(edgeMatch[1] ?? "");
      const label = hasLabel ? edgeMatch[2]?.trim() : undefined;
      const to = ensureNode((hasLabel ? edgeMatch[3] : edgeMatch[2]) ?? "");
      edges.push({ from, to, label });
    }
  }
  return { nodes: Array.from(nodeMap.values()), edges };
}

export function InlineDiagramCard({ data }: { data: Record<string, unknown> }) {
  const title = String(data.title ?? "Diagram");
  const { nodes, edges } = useMemo(() => parseDiagramSpec(data), [data]);
  if (nodes.length === 0) return null;

  const nodeW = 220;
  const nodeH = 44;
  const gapY = 26;
  const padY = 14;
  const svgW = 280;
  const svgH = padY * 2 + nodes.length * nodeH + Math.max(0, nodes.length - 1) * gapY;
  const posById = new Map<string, { cx: number; top: number; bottom: number }>();
  nodes.forEach((n, i) => {
    const top = padY + i * (nodeH + gapY);
    posById.set(n.id, { cx: svgW / 2, top, bottom: top + nodeH });
  });

  return (
    <div
      data-testid="bot-rich-diagram-card"
      className="bot-card-in rounded-[22px] border border-border/80 bg-card p-3.5 shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)] space-y-2"
    >
      <div className="flex items-center gap-2 text-[14px] font-semibold text-foreground">
        <GitBranch className="size-4 text-violet-500" />
        <span>{title}</span>
      </div>
      <div className="overflow-x-auto rounded-2xl border border-border/60 bg-background/70 p-2">
        <svg viewBox={`0 0 ${svgW} ${svgH}`} className="mx-auto w-full max-w-[290px]" shapeRendering="geometricPrecision">
          <defs>
            <marker id="bot-diag-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
              <path d="M 0 1 L 10 5 L 0 9 z" fill="currentColor" fillOpacity="0.45" />
            </marker>
          </defs>
          {edges.map((e, i) => {
            const a = posById.get(e.from);
            const b = posById.get(e.to);
            if (!a || !b) return null;
            const y1 = a.bottom + 2;
            const y2 = b.top - 4;
            const midY = (y1 + y2) / 2;
            return (
              <g key={i}>
                <line
                  x1={a.cx}
                  y1={y1}
                  x2={b.cx}
                  y2={y2}
                  stroke="currentColor"
                  strokeOpacity="0.38"
                  strokeWidth="1.6"
                  markerEnd="url(#bot-diag-arrow)"
                />
                {e.label ? (
                  <text x={a.cx + 8} y={midY + 3} fontSize="10" fill="currentColor" fillOpacity="0.62">
                    {e.label}
                  </text>
                ) : null}
              </g>
            );
          })}
          {nodes.map((n, i) => {
            const p = posById.get(n.id)!;
            const x = p.cx - nodeW / 2;
            const stroke = n.accent ?? CHART_PALETTE[i % CHART_PALETTE.length]!;
            return (
              <g key={n.id}>
                <rect
                  x={x}
                  y={p.top}
                  width={nodeW}
                  height={nodeH}
                  rx="13"
                  fill="var(--color-card, #ffffff)"
                  stroke={stroke}
                  strokeWidth="1.6"
                />
                <text
                  x={p.cx}
                  y={n.sub ? p.top + 19 : p.top + 26}
                  textAnchor="middle"
                  fontSize="12.5"
                  fontWeight="600"
                  fill="currentColor"
                >
                  {n.label.slice(0, 28)}
                </text>
                {n.sub ? (
                  <text x={p.cx} y={p.top + 34} textAnchor="middle" fontSize="10" fill="currentColor" fillOpacity="0.6">
                    {n.sub.slice(0, 32)}
                  </text>
                ) : null}
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
}

// ── 7. Inline Video Card (`card:video`) ──────────────────────────────────────

export function InlineVideoCard({ data }: { data: Record<string, unknown> }) {
  const title = String(data.title ?? "Video");
  const duration = data.duration ? String(data.duration) : "";
  const poster = typeof data.poster === "string" ? data.poster : typeof data.thumbnailUrl === "string" ? data.thumbnailUrl : "";
  const videoUrl = typeof data.videoUrl === "string" ? data.videoUrl : "";
  const pageUrl = typeof data.url === "string" ? data.url : videoUrl;
  const isDirectVideo = /\.(mp4|webm|mov)(\?|$)/i.test(videoUrl) || videoUrl.startsWith("data:video/");

  return (
    <div
      data-testid="bot-rich-video-card"
      className="bot-card-in overflow-hidden rounded-[22px] border border-border/80 bg-card shadow-[0_3px_14px_-4px_rgba(0,0,0,0.06)]"
    >
      {isDirectVideo ? (
        <video
          src={videoUrl}
          poster={poster || undefined}
          controls
          playsInline
          className="max-h-60 w-full bg-black object-contain"
        />
      ) : (
        <button
          type="button"
          onClick={() => {
            if (pageUrl) openSafeLink(pageUrl);
          }}
          className="relative flex h-44 w-full items-center justify-center bg-surface text-foreground"
        >
          {poster ? (
            <img src={poster} alt={title} className="size-full object-cover" />
          ) : (
            <Film className="size-10 text-foreground-subtle/60" />
          )}
          <span className="absolute flex size-12 items-center justify-center rounded-full bg-black/72 text-white shadow-lg backdrop-blur-xs">
            <Play className="size-5 ml-0.5 fill-current" />
          </span>
          {duration ? (
            <span className="absolute right-2.5 bottom-2.5 rounded-full bg-black/72 px-2 py-0.5 text-[11px] font-semibold text-white tabular-nums">
              {duration}
            </span>
          ) : null}
        </button>
      )}
      <div className="flex items-center justify-between gap-2 px-3.5 py-2.5">
        <span className="truncate text-[13.5px] font-semibold text-foreground">{title}</span>
        {pageUrl ? (
          <button
            type="button"
            onClick={() => openSafeLink(pageUrl)}
            className="inline-flex shrink-0 items-center gap-1 rounded-full bg-surface px-2.5 py-1 text-[11.5px] font-medium text-foreground"
          >
            Open <ExternalLink className="size-3" />
          </button>
        ) : null}
      </div>
    </div>
  );
}

// ── 8. Downloadable File Attachment Card (`card:file`) ───────────────────────

export function InlineFileAttachmentCard({ data }: { data: Record<string, unknown> }) {
  const [expanded, setExpanded] = useState(false);
  const name = String(data.name ?? data.filename ?? "attachment.txt");
  const sizeLabel = data.size ? String(data.size) : "";
  const mime = String(data.mimeType ?? "text/plain");
  const content = typeof data.content === "string" ? data.content : "";
  const url = typeof data.url === "string" ? data.url : "";
  const ext = (name.split(".").pop() ?? "FILE").toUpperCase().slice(0, 5);

  const handleDownload = () => {
    if (content) {
      const blob = new Blob([content], { type: mime });
      const blobUrl = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = blobUrl;
      a.download = name;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      window.setTimeout(() => URL.revokeObjectURL(blobUrl), 1000);
    } else if (url) {
      openSafeLink(url);
    }
  };

  return (
    <div
      data-testid="bot-rich-file-card"
      className="bot-card-in rounded-[20px] border border-border/80 bg-card p-3 shadow-[0_2px_10px_-3px_rgba(0,0,0,0.05)] space-y-2"
    >
      <div className="flex items-center justify-between gap-2.5">
        <div className="flex items-center gap-2.5 min-w-0">
          <span className="flex h-10 min-w-10 shrink-0 items-center justify-center rounded-xl bg-violet-500/12 px-1.5 font-mono text-[10.5px] font-bold text-violet-600 dark:text-violet-400">
            {ext}
          </span>
          <div className="min-w-0">
            <div className="truncate text-[13.5px] font-semibold text-foreground">{name}</div>
            <div className="flex items-center gap-1.5 text-[11.5px] text-foreground-subtle">
              <FileText className="size-3" />
              <span>{sizeLabel || mime}</span>
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {content ? (
            <button
              type="button"
              onClick={() => setExpanded((v) => !v)}
              aria-label="Toggle file preview"
              className="flex size-8 items-center justify-center rounded-full bg-surface text-foreground-subtle hover:text-foreground"
            >
              <ChevronDown className={`size-4 transition-transform ${expanded ? "rotate-180" : ""}`} />
            </button>
          ) : null}
          {content || url ? (
            <button
              type="button"
              onClick={handleDownload}
              aria-label={`Download ${name}`}
              className="inline-flex items-center gap-1 rounded-full bg-violet-600 px-3 py-1.5 text-[11.5px] font-semibold text-white hover:bg-violet-700 active:scale-95 dark:bg-violet-500"
            >
              <Download className="size-3" /> Save
            </button>
          ) : null}
        </div>
      </div>

      {expanded && content ? (
        <pre className="max-h-48 overflow-auto rounded-xl border border-border/60 bg-background/80 p-2.5 font-mono text-[11px] leading-relaxed text-foreground-subtle">
          {content.slice(0, 4000)}
        </pre>
      ) : null}
    </div>
  );
}
