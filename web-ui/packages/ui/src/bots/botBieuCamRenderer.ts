/**
 * Complete Native Canvas 2D + 3D Quaternion Vector Renderer
 * Faithfully ported from `AndroidCode-Bot-Bieu-cam.html`:
 * - All 53 states (`GB.hB`), 28 motion clips (`GB.fB`), 9 canonical faces (`GB.wR` + `GB.pR`),
 *   15 morph indicators (`GB.bQ`), and 27 body silhouettes (`sphere` + 26 `S3D` 3D projectors)
 * - Exact 12 Light/Dark dual-tone gradients (`BIEU_CAM_PAL` / `BIEU_CAM_SOLID`)
 * - 3D spherical eye-capsule SDF contour projection + Catmull-Rom Bezier smoothing (`smoothD`)
 * - Clipped offscreen `destination-out` knockout eyes (zero antialias seams, razor-sharp HiDPI)
 * - Single shared `requestAnimationFrame` scheduler + `IntersectionObserver` pausing +
 *   per-`botId` synchronized controller registry so Sidebar, Chat Header, Activity Line,
 *   Voice Pill, Full-Screen Voice, and Lightbox all move in 100% lockstep!
 */
import {
  GB,
  S3D,
  type BieuCamEye,
  type BieuCamFrame,
  type BieuCamMorphPart,
  type BieuCamMotionInstance,
  type BieuCamStateController,
} from "./botBieuCamCore.js";

const TAU = Math.PI * 2;

export type BieuCamColorKey =
  | "black"
  | "brown"
  | "red"
  | "orange"
  | "yellow"
  | "lemon"
  | "green"
  | "cyan"
  | "blue"
  | "violet"
  | "magenta"
  | "gray";

/** Exact 12 dual-tone gradients from AndroidCode-Bot-Bieu-cam.html (`PAL`: [light0, light1, dark0, dark1]). */
export const BIEU_CAM_PAL: Record<BieuCamColorKey, [string, string, string, string]> = {
  black: ["#585858", "#000000", "#FFFFFF", "#C2C2C2"],
  brown: ["#AE8968", "#855C36", "#A27952", "#604227"],
  red: ["#FF5667", "#E02135", "#FF3E51", "#A21826"],
  orange: ["#FF8838", "#E05B00", "#FF781C", "#C24E00"],
  yellow: ["#FFAF38", "#E08600", "#FFA31C", "#C27400"],
  lemon: ["#FFDD38", "#E0BB00", "#FFD91C", "#C2A100"],
  green: ["#1CCF82", "#009957", "#00C972", "#008048"],
  cyan: ["#58D3C5", "#00A592", "#1CC3B0", "#007769"],
  blue: ["#459FFE", "#0E74E0", "#2A92FE", "#0C64C1"],
  violet: ["#B792FE", "#804EE0", "#9159FE", "#5C39A1"],
  magenta: ["#FF77BE", "#E02A88", "#FF47A6", "#A21E62"],
  gray: ["#A6A6A6", "#696969", "#B7B7B7", "#777777"],
};

export const BIEU_CAM_SOLID: Record<BieuCamColorKey, [string, string]> = {
  black: ["#000000", "#FFFFFF"],
  brown: ["#A27952", "#855C36"],
  red: ["#FF3E51", "#E02135"],
  orange: ["#FF781C", "#FF6700"],
  yellow: ["#FFAF38", "#FF9800"],
  lemon: ["#FFD400", "#FFD400"],
  green: ["#00C972", "#009957"],
  cyan: ["#1CC3B0", "#00A592"],
  blue: ["#2A92FE", "#0E74E0"],
  violet: ["#A97EFE", "#804EE0"],
  magenta: ["#FF5EB1", "#E02A88"],
  gray: ["#959595", "#777777"],
};

const HEX_TO_PAL_KEY: Record<string, BieuCamColorKey> = {
  "#111114": "black",
  "#000000": "black",
  "#141413": "black",
  "#1c1c1c": "black",
  "#8b5a2b": "brown",
  "#a27952": "brown",
  "#f4214f": "red",
  "#ff3e51": "red",
  "#e02135": "red",
  "#ff5c00": "orange",
  "#ff781c": "orange",
  "#ff9500": "yellow",
  "#ffaf38": "yellow",
  "#ffd60a": "lemon",
  "#ffd400": "lemon",
  "#10c961": "green",
  "#00c972": "green",
  "#00bfa5": "cyan",
  "#1cc3b0": "cyan",
  "#1a73e8": "blue",
  "#2a92fe": "blue",
  "#1680f3": "blue",
  "#8b5cf6": "violet",
  "#a97efe": "violet",
  "#804ee0": "violet",
  "#ff2d87": "magenta",
  "#ff5eb1": "magenta",
  "#e02a88": "magenta",
  "#71717a": "gray",
  "#959595": "gray",
};

const S3D_VALID_SHAPES = new Set([
  "arch",
  "bean",
  "capsule",
  "cloud",
  "clover",
  "crystal",
  "cylinder",
  "dome",
  "egg",
  "gem",
  "heartChubby",
  "hex",
  "house",
  "leaf",
  "pebble",
  "pumpkin",
  "shield",
  "sparkle",
  "square",
  "squircle",
  "star6",
  "starFlower",
  "tablet",
  "teardrop",
  "turkey",
  "wedge",
]);

/** Maps AndroidCode's 13 shape keys (and all 27 Bot-Bieu-cam keys) to exact `GB`/`S3D` body keys. */
export function resolveBieuCamShape(shape?: string): string {
  const raw = (shape ?? "circle").trim();
  const low = raw.toLowerCase();
  switch (low) {
    case "circle":
    case "blob":
    case "sphere":
    case "":
      return "sphere";
    case "cloud":
      return "cloud";
    case "square":
      return "square";
    case "four_star":
    case "four-star":
    case "sparkle":
      return "sparkle";
    case "clover":
      return "clover";
    case "heart":
    case "heartchubby":
      return "heartChubby";
    case "flower":
    case "starflower":
      return "starFlower";
    case "droplet":
    case "teardrop":
      return "teardrop";
    case "pill":
    case "tablet":
      return "tablet";
    case "triangle":
    case "wedge":
      return "wedge";
    case "house":
      return "house";
    case "starburst":
    case "star":
    case "star6":
      return "star6";
    case "hexagon":
    case "hex":
      return "hex";
    case "horseshoe":
    case "arch":
      return "arch";
    default:
      if (S3D_VALID_SHAPES.has(raw)) return raw;
      for (const candidate of S3D_VALID_SHAPES) {
        if (candidate.toLowerCase() === low) return candidate;
      }
      return "sphere";
  }
}

/** Maps any state / legacy alias to one of the 53 canonical `GB.hB` state keys. */
export function resolveBieuCamState(state?: string): string {
  const raw = (state ?? "idle").trim();
  if (raw in GB.hB) return raw;
  switch (raw) {
    case "speaking":
      return "streaming";
    case "connecting":
      return "orbit";
    case "ending":
      return "listening";
    case "paused":
      return "sleeping";
    case "error":
      return "failed";
    case "calm":
      return "listening";
    case "squinted":
      return "suspicious";
    case "still":
      return "idle";
    default:
      return "idle";
  }
}

function clampByte(n: number): number {
  return Math.max(0, Math.min(255, Math.round(n)));
}

function rgbHex(r: number, g: number, b: number): string {
  return `#${clampByte(r).toString(16).padStart(2, "0")}${clampByte(g)
    .toString(16)
    .padStart(2, "0")}${clampByte(b).toString(16).padStart(2, "0")}`;
}

function mixHex(hex: string, target: [number, number, number], ratio: number): string {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return hex;
  const r = Number.parseInt(clean.slice(0, 2), 16);
  const g = Number.parseInt(clean.slice(2, 4), 16);
  const b = Number.parseInt(clean.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return hex;
  return rgbHex(
    r + (target[0] - r) * ratio,
    g + (target[1] - g) * ratio,
    b + (target[2] - b) * ratio,
  );
}

export function resolveBotColors(
  color: string | undefined,
  isDark: boolean,
  gray = false,
): { g0: string; g1: string; solid: string } {
  if (gray) {
    const p = BIEU_CAM_PAL.gray;
    return {
      g0: isDark ? p[2] : p[0],
      g1: isDark ? p[3] : p[1],
      solid: BIEU_CAM_SOLID.gray[isDark ? 1 : 0],
    };
  }
  const norm = (color ?? "#8B5CF6").trim().toLowerCase();
  const key =
    (norm in BIEU_CAM_PAL ? (norm as BieuCamColorKey) : undefined) ??
    HEX_TO_PAL_KEY[norm];
  if (key) {
    const p = BIEU_CAM_PAL[key];
    return {
      g0: isDark ? p[2] : p[0],
      g1: isDark ? p[3] : p[1],
      solid: BIEU_CAM_SOLID[key][isDark ? 1 : 0],
    };
  }
  const clean = norm.replace("#", "");
  const valid = /^[0-9a-f]{6}$/.test(clean) ? `#${clean}` : "#8B5CF6";
  return {
    g0: mixHex(valid, [255, 255, 255], isDark ? 0.14 : 0.24),
    g1: mixHex(valid, [0, 0, 0], isDark ? 0.28 : 0.18),
    solid: valid,
  };
}

// ── Exact SDF Contour + Catmull-Rom Path Pipeline from AndroidCode-Bot-Bieu-cam.html ──

function smooth01(x: number): number {
  const c = Math.min(1, Math.max(0, x));
  return c * c * (3 - 2 * c);
}

interface EyeSDF {
  seg: Float64Array;
  hw: number;
  rx: number;
  ry: number;
  m: number;
}

function mkSDF(e: BieuCamEye): EyeSDF {
  const [rx, ry] = e.oval;
  const m =
    rx > 1e-5 && ry > 1e-5
      ? e.ovalMix > 1e-4
        ? Math.min(1, e.ovalMix)
        : smooth01(Math.min(rx, ry) / 0.08)
      : 0;
  const n = Math.max(0, e.pts.length - 1);
  const seg = new Float64Array(n * 5);
  for (let i = 0; i < n; i += 1) {
    const p0 = e.pts[i]!;
    const p1 = e.pts[i + 1]!;
    const x = p0[0];
    const y = p0[1];
    const dx = p1[0] - x;
    const dy = p1[1] - y;
    const l = dx * dx + dy * dy;
    seg.set([x, y, dx, dy, l > 0 ? 1 / l : 0], i * 5);
  }
  return { seg, hw: e.wid > 0 ? e.wid : -1, rx, ry, m };
}

function evalSDF(S: EyeSDF, x: number, y: number): number {
  let r = 1e6;
  for (let i = 0; i < S.seg.length; i += 5) {
    const a = x - S.seg[i]!;
    const o = y - S.seg[i + 1]!;
    const s = S.seg[i + 2]!;
    const c = S.seg[i + 3]!;
    let l = (a * s + o * c) * S.seg[i + 4]!;
    l = l < 0 ? 0 : l > 1 ? 1 : l;
    const d = a - s * l;
    const f = o - c * l;
    const p = d * d + f * f;
    if (p < r) r = p;
  }
  r = Math.sqrt(r) - S.hw;
  if (S.m === 0) return r;
  const ix = x / S.rx;
  const iy = y / S.ry;
  const q = (Math.sqrt(ix * ix + iy * iy) - 1) * Math.min(S.rx, S.ry);
  return r * (1 - S.m) + q * S.m;
}

function bboxSDF(S: EyeSDF) {
  let x0 = 1e9;
  let y0 = 1e9;
  let x1 = -1e9;
  let y1 = -1e9;
  if (S.hw > 0 && S.m < 1 && S.seg.length) {
    for (let i = 0; i < S.seg.length; i += 5) {
      const px0 = S.seg[i]!;
      const py0 = S.seg[i + 1]!;
      const px1 = px0 + S.seg[i + 2]!;
      const py1 = py0 + S.seg[i + 3]!;
      x0 = Math.min(x0, px0 - S.hw, px1 - S.hw);
      y0 = Math.min(y0, py0 - S.hw, py1 - S.hw);
      x1 = Math.max(x1, px0 + S.hw, px1 + S.hw);
      y1 = Math.max(y1, py0 + S.hw, py1 + S.hw);
    }
  }
  if (S.m > 0) {
    x0 = Math.min(x0, -S.rx);
    y0 = Math.min(y0, -S.ry);
    x1 = Math.max(x1, S.rx);
    y1 = Math.max(y1, S.ry);
  }
  return x1 > x0 && y1 > y0 ? { x0, y0, x1, y1 } : null;
}

function marchingContours(
  f: (x: number, y: number) => number,
  b: { x0: number; y0: number; x1: number; y1: number },
  N: number,
): Array<Array<[number, number]>> {
  const st = Math.max(b.x1 - b.x0, b.y1 - b.y0) / N;
  if (!(st > 0)) return [];
  const pad = 2 * st;
  const x0 = b.x0 - pad;
  const y0 = b.y0 - pad;
  const nx = Math.ceil((b.x1 - b.x0 + 2 * pad) / st) + 1;
  const ny = Math.ceil((b.y1 - b.y0 + 2 * pad) / st) + 1;
  const v = new Float32Array(nx * ny);
  for (let j = 0; j < ny; j += 1) {
    for (let i = 0; i < nx; i += 1) {
      v[j * nx + i] = f(x0 + i * st, y0 + j * st);
    }
  }
  const pt = new Map<number, [number, number]>();
  const adj = new Map<number, number[]>();
  const ep = (i: number, j: number, k: number) => {
    const id = (j * nx + i) * 2 + k;
    if (pt.has(id)) return id;
    const a = v[j * nx + i]!;
    const bb = k === 0 ? v[j * nx + i + 1]! : v[(j + 1) * nx + i]!;
    const t = a / (a - bb);
    pt.set(
      id,
      k === 0 ? [x0 + (i + t) * st, y0 + j * st] : [x0 + i * st, y0 + (j + t) * st],
    );
    return id;
  };
  const link = (a: number, bId: number) => {
    let la = adj.get(a);
    if (!la) {
      la = [];
      adj.set(a, la);
    }
    la.push(bId);
    let lb = adj.get(bId);
    if (!lb) {
      lb = [];
      adj.set(bId, lb);
    }
    lb.push(a);
  };
  for (let j = 0; j < ny - 1; j += 1) {
    for (let i = 0; i < nx - 1; i += 1) {
      const a = v[j * nx + i]! < 0;
      const bb = v[j * nx + i + 1]! < 0;
      const c = v[(j + 1) * nx + i + 1]! < 0;
      const d = v[(j + 1) * nx + i]! < 0;
      const k = (a ? 1 : 0) | (bb ? 2 : 0) | (c ? 4 : 0) | (d ? 8 : 0);
      if (k === 0 || k === 15) continue;
      const T = () => ep(i, j, 0);
      const R = () => ep(i + 1, j, 1);
      const B = () => ep(i, j + 1, 0);
      const L = () => ep(i, j, 1);
      switch (k) {
        case 1:
        case 14:
          link(L(), T());
          break;
        case 2:
        case 13:
          link(T(), R());
          break;
        case 3:
        case 12:
          link(L(), R());
          break;
        case 4:
        case 11:
          link(R(), B());
          break;
        case 6:
        case 9:
          link(T(), B());
          break;
        case 7:
        case 8:
          link(L(), B());
          break;
        case 5:
          link(L(), T());
          link(R(), B());
          break;
        case 10:
          link(T(), R());
          link(L(), B());
          break;
      }
    }
  }
  const seen = new Set<number>();
  const loops: Array<Array<[number, number]>> = [];
  for (const s of adj.keys()) {
    if (seen.has(s)) continue;
    const loop: Array<[number, number]> = [];
    let cur: number | undefined = s;
    let prev = -1;
    while (cur !== undefined && !seen.has(cur)) {
      seen.add(cur);
      const coord = pt.get(cur);
      if (coord) loop.push(coord);
      const nextId: number | undefined = adj
        .get(cur)
        ?.find((x) => x !== prev && !seen.has(x));
      prev = cur;
      cur = nextId;
    }
    if (loop.length > 2) loops.push(loop);
  }
  return loops;
}

const EYE_LOOP_CACHE = new Map<string, Array<Array<[number, number]>>>();

function eyeLoopsCached(e: BieuCamEye, gridN: number): Array<Array<[number, number]>> {
  const n = e.pts.length;
  const p0 = e.pts[0] ?? [0, 0];
  const pm = e.pts[Math.floor(n / 2)] ?? [0, 0];
  const pe = e.pts[n - 1] ?? [0, 0];
  const key = `${gridN}|${e.wid.toFixed(4)}|${e.oval[0].toFixed(4)},${e.oval[1].toFixed(4)}|${e.ovalMix.toFixed(3)}|${p0[0].toFixed(4)},${p0[1].toFixed(4)}|${pm[0].toFixed(4)},${pm[1].toFixed(4)}|${pe[0].toFixed(4)},${pe[1].toFixed(4)}`;
  const cached = EYE_LOOP_CACHE.get(key);
  if (cached) return cached;
  const S = mkSDF(e);
  const b = bboxSDF(S);
  const loops = b ? marchingContours((x, y) => evalSDF(S, x, y), b, gridN) : [];
  if (EYE_LOOP_CACHE.size > 400) EYE_LOOP_CACHE.clear();
  EYE_LOOP_CACHE.set(key, loops);
  return loops;
}

function eyePolys(f: BieuCamFrame, cssSize: number): Array<Array<[number, number]>> {
  const out: Array<Array<[number, number]>> = [];
  if (!f.eyes) return out;
  const R = GB.YL(f.quat);
  const gridN = cssSize >= 84 ? 88 : 56;
  f.eyes.forEach((e, idx) => {
    const fr = GB.sR[idx];
    if (!fr) return;
    const M = GB.$L(R, fr.M);
    const C = GB.$L(R, fr.C);
    const T = GB.$L(R, fr.T);
    const cu = Math.cos(e.tilt);
    const sn = Math.sin(e.tilt);
    const fx = e.off[0];
    const fy = e.off[1];
    for (const lp of eyeLoopsCached(e, gridN)) {
      const poly: Array<[number, number]> = [];
      let ok = true;
      for (const [t, n] of lp) {
        const r2 = n * e.lidY;
        const i = fx + cu * t + sn * r2;
        const a = fy - sn * t + cu * r2;
        const l = Math.sqrt(i * i + a * a);
        const m = l > 1e-12 ? Math.sin(l) / l : 1;
        const h = Math.cos(l);
        const X = h * M[0] + m * (i * C[0] + a * T[0]);
        const Y = h * M[1] + m * (i * C[1] + a * T[1]);
        const Z = h * M[2] + m * (i * C[2] + a * T[2]);
        if (Z <= 0) {
          ok = false;
          break;
        }
        poly.push([X, Y]);
      }
      if (ok) out.push(poly);
    }
  });
  return out;
}

const SMOOTH_CACHE = new Map<string, string>();
const PATH_CACHE = new Map<string, Path2D>();

function smoothD(d: string): string {
  const cached = SMOOTH_CACHE.get(d);
  if (cached) return cached;
  const out: string[] = [];
  for (const sub of d.split("Z")) {
    const nums = sub
      .replace(/[ML]/g, " ")
      .trim()
      .split(/[\s,]+/)
      .filter((x) => x !== "")
      .map(Number);
    const P: Array<[number, number]> = [];
    for (let i = 0; i + 1 < nums.length; i += 2) {
      const p: [number, number] = [nums[i]!, nums[i + 1]!];
      const q = P[P.length - 1];
      if (!q || Math.hypot(p[0] - q[0], p[1] - q[1]) > 1e-6) P.push(p);
    }
    if (
      P.length > 2 &&
      Math.hypot(P[0]![0] - P[P.length - 1]![0], P[0]![1] - P[P.length - 1]![1]) < 1e-6
    ) {
      P.pop();
    }
    const n = P.length;
    if (n < 3) continue;
    const corner = new Array<boolean>(n).fill(false);
    const cosLimit = Math.cos((38 * Math.PI) / 180);
    for (let i = 0; i < n; i += 1) {
      const a = P[(i - 1 + n) % n]!;
      const b = P[i]!;
      const e = P[(i + 1) % n]!;
      const v1x = b[0] - a[0];
      const v1y = b[1] - a[1];
      const v2x = e[0] - b[0];
      const v2y = e[1] - b[1];
      const l1 = Math.hypot(v1x, v1y);
      const l2 = Math.hypot(v2x, v2y);
      if (l1 < 1e-9 || l2 < 1e-9) continue;
      const cs = (v1x * v2x + v1y * v2y) / (l1 * l2);
      if (cs < cosLimit) corner[i] = true;
    }
    const fmt = (v: number) => Math.round(v * 100) / 100;
    let s = `M${fmt(P[0]![0])} ${fmt(P[0]![1])}`;
    for (let i = 0; i < n; i += 1) {
      const p0 = P[(i - 1 + n) % n]!;
      const p1 = P[i]!;
      const p2 = P[(i + 1) % n]!;
      const p3 = P[(i + 2) % n]!;
      const c1: [number, number] = corner[i]
        ? p1
        : [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6];
      const c2: [number, number] = corner[(i + 1) % n]
        ? p2
        : [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6];
      s += `C${fmt(c1[0])} ${fmt(c1[1])} ${fmt(c2[0])} ${fmt(c2[1])} ${fmt(p2[0])} ${fmt(p2[1])}`;
    }
    out.push(`${s}Z`);
  }
  const res = out.join("");
  if (SMOOTH_CACHE.size > 2400) SMOOTH_CACHE.clear();
  SMOOTH_CACHE.set(d, res);
  return res;
}

function getPath2D(d: string): Path2D {
  let p = PATH_CACHE.get(d);
  if (!p) {
    p = new Path2D(d);
    if (PATH_CACHE.size > 2400) PATH_CACHE.clear();
    PATH_CACHE.set(d, p);
  }
  return p;
}

function smoothPolyPath(polys: Array<Array<[number, number]>>): Path2D {
  const path = new Path2D();
  for (const poly of polys) {
    if (poly.length < 3) continue;
    const d = `M${poly.map((q) => `${q[0].toFixed(2)} ${q[1].toFixed(2)}`).join(" ")}Z`;
    path.addPath(getPath2D(smoothD(d)));
  }
  return path;
}

function parseTf(ctx: CanvasRenderingContext2D, str: string) {
  const re = /(translate|rotate|scale)\(([^)]*)\)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(str))) {
    const rawArgs = m[2] ?? "";
    const a = rawArgs.trim().split(/[\s,]+/).map(Number);
    const a0 = a[0] ?? 0;
    const a1 = a[1] ?? 0;
    const a2 = a[2] ?? 0;
    if (m[1] === "translate") {
      ctx.translate(a0, a1);
    } else if (m[1] === "scale") {
      ctx.scale(a[0] ?? 1, a.length > 1 ? (a[1] ?? 1) : (a[0] ?? 1));
    } else {
      const r = (a0 * Math.PI) / 180;
      if (a.length >= 3) {
        ctx.translate(a1, a2);
        ctx.rotate(r);
        ctx.translate(-a1, -a2);
      } else {
        ctx.rotate(r);
      }
    }
  }
}

function drawMorphPart(ctx: CanvasRenderingContext2D, p: BieuCamMorphPart, col: string) {
  ctx.save();
  ctx.globalAlpha = Math.max(0, Math.min(1, p.opacity));
  if (p.type === "disc") {
    ctx.fillStyle = col;
    ctx.beginPath();
    ctx.arc(p.cx ?? 0, p.cy ?? 0, Math.max(0, p.r ?? 0), 0, TAU);
    ctx.fill();
  } else if (p.type === "ring") {
    ctx.strokeStyle = col;
    ctx.lineWidth = p.width ?? 2;
    ctx.beginPath();
    if (p.arc) {
      const s = (p.arc.startDeg * Math.PI) / 180;
      ctx.lineCap = "butt";
      ctx.arc(p.cx ?? 0, p.cy ?? 0, Math.max(0, p.r ?? 0), s, s + TAU * p.arc.fraction);
    } else {
      ctx.arc(p.cx ?? 0, p.cy ?? 0, Math.max(0, p.r ?? 0), 0, TAU);
    }
    ctx.stroke();
  } else if (p.type === "shape" && p.d) {
    if (p.transform) parseTf(ctx, p.transform);
    ctx.fillStyle = col;
    ctx.fill(getPath2D(p.d));
  } else if (p.type === "stroke" && p.d) {
    ctx.strokeStyle = col;
    ctx.lineWidth = p.width ?? 2;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.stroke(getPath2D(p.d));
  }
  ctx.restore();
}

let offscreenLayer: HTMLCanvasElement | null = null;

function getOffscreenLayer(px: number): HTMLCanvasElement {
  if (!offscreenLayer) {
    offscreenLayer = document.createElement("canvas");
  }
  if (offscreenLayer.width !== px || offscreenLayer.height !== px) {
    offscreenLayer.width = px;
    offscreenLayer.height = px;
  }
  return offscreenLayer;
}

function paintBody(
  ctx: CanvasRenderingContext2D,
  px: number,
  bodyPath: Path2D,
  grad: CanvasGradient,
  eyesPath: Path2D | null,
  after: ((lc: CanvasRenderingContext2D) => void) | null,
) {
  const alpha = ctx.globalAlpha;
  const layer = getOffscreenLayer(px);
  const lc = layer.getContext("2d");
  if (!lc) return;
  lc.setTransform(1, 0, 0, 1, 0, 0);
  lc.clearRect(0, 0, px, px);
  lc.setTransform(ctx.getTransform());
  lc.fillStyle = grad;
  lc.fill(bodyPath);
  if (eyesPath) {
    lc.save();
    lc.clip(bodyPath);
    lc.globalCompositeOperation = "destination-out";
    lc.fillStyle = "#000";
    lc.fill(eyesPath);
    lc.restore();
  }
  if (after) after(lc);
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha = alpha;
  ctx.drawImage(layer, 0, 0);
  ctx.restore();
}

function getRenderScale(): number {
  if (typeof window === "undefined") return 2;
  return Math.min(3.5, Math.max(2.25, window.devicePixelRatio || 2));
}

function detectDarkMode(): boolean {
  if (typeof document === "undefined") return false;
  const root = document.documentElement;
  return root.classList.contains("dark") || root.dataset.theme === "dark";
}

export function drawBieuCamFrame(
  cv: HTMLCanvasElement,
  frame: BieuCamFrame,
  opts: {
    cssSize: number;
    shapeKey: string;
    color?: string;
    isDark: boolean;
    gray?: boolean;
  },
) {
  const rs = getRenderScale();
  const S = Math.max(16, opts.cssSize);
  const px = Math.max(1, Math.round(S * rs));
  if (cv.width !== px || cv.height !== px) {
    cv.width = px;
    cv.height = px;
  }
  const ctx = cv.getContext("2d");
  if (!ctx) return;

  const k = px / S;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, px, px);
  ctx.setTransform(k, 0, 0, k, 0, 0);

  const n = frame.zoom * S * 0.5;
  const [sx, sy] = frame.squash;
  const cx = S / 2 + n * frame.offset[0];
  const cy = S / 2 - n * (frame.squashAnchor * (1 - sy) + frame.offset[1]);
  const b = frame.morph ? GB.bQ(frame.morph, S) : null;
  const { g0, g1, solid: col } = resolveBotColors(opts.color, opts.isDark, Boolean(opts.gray));

  ctx.save();
  if (b && b.zoom !== 1) {
    ctx.translate(S / 2, S / 2);
    ctx.scale(b.zoom, b.zoom);
    ctx.translate(-S / 2, -S / 2);
  }

  ctx.save();
  if (b) {
    const t = frame.morph!.amount;
    const fz = frame.zoom;
    const sh = 1 - t + (GB.Fz / fz) * (b.core.scale - (1 - t));
    const mkS = (GB.Fz * S) / 2 / GB.W;
    ctx.translate(cx + b.core.dx * mkS, cy + b.core.dy * mkS);
    ctx.rotate((b.core.rotation * Math.PI) / 180);
    ctx.scale(sh, sh);
    ctx.globalAlpha = Math.max(0, Math.min(1, b.core.opacity));
  } else {
    ctx.translate(cx, cy);
  }

  const bodyKey = opts.shapeKey;
  if (bodyKey !== "sphere" && S3D_VALID_SHAPES.has(bodyKey) && !(b && b.core.round > 0)) {
    const ii = Math.max(8, Math.round((S * frame.zoom) / (184 / 256)));
    const spr = Math.max(ii, S >= 72 ? 512 : 360);
    let projected = null;
    try {
      projected = S3D(
        { body: bodyKey, quat: frame.quat, zoom: frame.zoom },
        spr,
        frame.eyes && (!b || b.isFaceVisible) ? frame.eyes : null,
      );
    } catch {
      projected = null;
    }
    if (projected && projected.body.length > 0) {
      const m = ctx.getTransform();
      ctx.save();
      const half = S / 2;
      const ax = half + frame.offset[0] * frame.zoom * half;
      const oy = half - frame.offset[1] * frame.zoom * half;
      const sa = oy - frame.squashAnchor * frame.zoom * half;
      const u = ii / spr;
      ctx.setTransform(
        m.a,
        m.b,
        m.c,
        m.d,
        m.e - cx * m.a - cy * m.c,
        m.f - cx * m.b - cy * m.d,
      );
      ctx.translate(ax - (sx * ii) / 2, sa + sy * (oy - ii / 2 - sa));
      ctx.scale(sx * u, sy * u);

      const bp = new Path2D();
      for (const d of projected.body) bp.addPath(getPath2D(smoothD(d)));
      let ep: Path2D | null = null;
      if (projected.eyes.length > 0 && (!b || b.isFaceVisible)) {
        ep = new Path2D();
        for (const d of projected.eyes) ep.addPath(getPath2D(smoothD(d)));
      }
      const gr2 = ctx.createLinearGradient(
        spr / 2 - (spr * 184) / 512,
        spr / 2 - (spr * 184) / 512,
        spr / 2 + (spr * 184) / 512,
        spr / 2 + (spr * 184) / 512,
      );
      gr2.addColorStop(0, g0);
      gr2.addColorStop(1, g1);

      const stems = projected.stem;
      paintBody(
        ctx,
        px,
        bp,
        gr2,
        ep,
        stems && stems.length > 0
          ? (lc) => {
              for (const st of stems) {
                lc.fillStyle = st.fill;
                lc.fill(getPath2D(smoothD(st.d)));
              }
            }
          : null,
      );
      ctx.restore();
      ctx.restore();

      if (b && b.parts.length > 0) {
        ctx.save();
        const kk = (GB.Fz * S * 0.5) / GB.W;
        ctx.translate(S / 2 - GB.W * kk, S / 2 - GB.W * kk);
        ctx.scale(kk, kk);
        for (const p of b.parts) drawMorphPart(ctx, p, col);
        ctx.restore();
      }
      ctx.restore();
      return;
    }
  }

  // Sphere / Morph core rendering
  const gr = ctx.createLinearGradient(-n, -n, n, n);
  gr.addColorStop(0, g0);
  gr.addColorStop(1, g1);
  ctx.scale(sx, sy);

  const bp = new Path2D();
  if (b && b.core.round > 0) {
    const kk = n / GB.W;
    const rd = b.core.round;
    const pts: Array<[number, number]> = [];
    const NR = b.core.ring.length;
    const N = NR || 256;
    for (let i = 0; i < NR; i += 1) {
      const a = (i / N) * TAU;
      const ex = Math.cos(a) * n;
      const ey = Math.sin(a) * n;
      const rg = b.core.ring[i]!;
      const rx = (rg[0] - GB.W) * kk;
      const ry = (rg[1] - GB.W) * kk;
      pts.push([ex + (rx - ex) * rd, ey + (ry - ey) * rd]);
    }
    bp.addPath(smoothPolyPath([pts]));
  } else {
    bp.ellipse(0, 0, Math.abs(n), Math.abs(n), 0, 0, TAU);
  }

  let ep: Path2D | null = null;
  if (frame.eyes && (!b || b.isFaceVisible)) {
    const polys = eyePolys(frame, S).map((poly) =>
      poly.map(([x, y]): [number, number] => [(x * n) / sx, (-y * n) / sy]),
    );
    if (polys.length > 0) ep = smoothPolyPath(polys);
  }
  paintBody(ctx, px, bp, gr, ep, null);
  ctx.restore();

  if (b && b.parts.length > 0) {
    ctx.save();
    const kk = (GB.Fz * S * 0.5) / GB.W;
    ctx.translate(S / 2 - GB.W * kk, S / 2 - GB.W * kk);
    ctx.scale(kk, kk);
    for (const p of b.parts) drawMorphPart(ctx, p, col);
    ctx.restore();
  }
  ctx.restore();
}

// ── Shared Synchronized Bot Engine Registry + Global Single-rAF Scheduler ──

interface CanvasBinding {
  canvas: HTMLCanvasElement;
  cssSize: number;
  shapeKey: string;
  color: string;
  visible: boolean;
  occluded: boolean;
  still: boolean;
  faceOverride: string | null;
  forceGray: boolean;
}

interface SharedBotEntry {
  key: string;
  motion: BieuCamMotionInstance;
  controller: BieuCamStateController;
  state: string;
  seed: number;
  bindings: Set<CanvasBinding>;
  lastFrame: BieuCamFrame | null;
  acc: number;
}

let seedCounter = 11;
function hashSeedNum(str: string): number {
  let h = 2166136261;
  for (let i = 0; i < str.length; i += 1) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return Math.abs(h) % 997 + 1;
}

const entries = new Map<string, SharedBotEntry>();
const canvasToBinding = new WeakMap<HTMLCanvasElement, CanvasBinding>();
let globalDark = detectDarkMode();
let rafId = 0;
let lastNow = 0;
let ewmaFrameMs = 16.67;
let lastVisibleLiveCount = 0;
let observer: IntersectionObserver | null = null;
let themeObserverStarted = false;

function checkCanvasOccluded(canvas: HTMLCanvasElement): boolean {
  if (typeof canvas.closest !== "function") return false;
  return Boolean(canvas.closest('[data-bot-canvas-paused="true"]'));
}

/**
 * Re-checks whether any mounted Bot canvases live under a covered overlay (`data-bot-canvas-paused="true"`).
 * Called only on overlay transitions — zero DOM queries inside the rAF tick loop!
 */
export function refreshOccludedBotCanvases(): void {
  let hasActive = false;
  for (const entry of entries.values()) {
    for (const b of entry.bindings) {
      if (b.still) continue;
      b.occluded = checkCanvasOccluded(b.canvas);
      if (!b.occluded && b.visible) hasActive = true;
    }
  }
  if (hasActive) ensureSchedulerRunning();
}

export function getBotRendererMetrics() {
  const detectedHz = ewmaFrameMs > 0.5 ? Math.round(1000 / ewmaFrameMs) : 60;
  return {
    adaptiveHighRefreshRate: true,
    detectedHz,
    avgFrameMs: Math.round(ewmaFrameMs * 100) / 100,
    visibleLiveCount: lastVisibleLiveCount,
    totalEntries: entries.size,
    frameCapHz: lastVisibleLiveCount > 8 ? 60 : null,
  };
}

if (typeof window !== "undefined") {
  (
    window as unknown as {
      __androidCodeBotRendererMetrics?: typeof getBotRendererMetrics;
    }
  ).__androidCodeBotRendererMetrics = getBotRendererMetrics;
}

function ensureThemeObserver() {
  if (themeObserverStarted || typeof document === "undefined") return;
  themeObserverStarted = true;
  globalDark = detectDarkMode();
  const mo = new MutationObserver(() => {
    const next = detectDarkMode();
    if (next !== globalDark) {
      globalDark = next;
      redrawAllBindingsNow();
    }
  });
  mo.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["class", "data-theme"],
  });
}

function ensureIntersectionObserver(): IntersectionObserver | null {
  if (typeof IntersectionObserver === "undefined") return null;
  if (!observer) {
    observer = new IntersectionObserver(
      (list) => {
        for (const item of list) {
          const binding = canvasToBinding.get(item.target as HTMLCanvasElement);
          if (binding) {
            binding.visible = item.isIntersecting;
          }
        }
      },
      { rootMargin: "90px" },
    );
  }
  return observer;
}

function getOrCreateEntry(key: string, initialState: string): SharedBotEntry {
  let entry = entries.get(key);
  if (entry) return entry;
  const seed = hashSeedNum(key) + (seedCounter += 7);
  const motion = GB.lB({ isGazeAlways: false });
  const safeState = resolveBieuCamState(initialState);
  const controller = GB.xB(motion, safeState, {
    seed,
    firstPhase: safeState === "idle" ? (seed % 100) / 100 : 0,
  });
  motion.advance(0.02);
  controller.advance(0.02);
  entry = {
    key,
    motion,
    controller,
    state: safeState,
    seed,
    bindings: new Set(),
    lastFrame: motion.frame(),
    acc: 0,
  };
  entries.set(key, entry);
  return entry;
}

function redrawAllBindingsNow() {
  for (const entry of entries.values()) {
    const f = entry.motion.frame();
    entry.lastFrame = f;
    const isGray = entry.state === "sleeping";
    for (const b of entry.bindings) {
      if (!b.visible && !b.still) continue;
      drawBieuCamFrame(b.canvas, f, {
        cssSize: b.cssSize,
        shapeKey: b.shapeKey,
        color: b.color,
        isDark: globalDark,
        gray: b.forceGray || isGray,
      });
    }
  }
}

function tickScheduler(now: number) {
  rafId = 0;
  if (entries.size === 0) return;

  const dtMsRaw = lastNow > 0 ? now - lastNow : 16.67;
  lastNow = now;
  if (dtMsRaw >= 3 && dtMsRaw <= 100) {
    ewmaFrameMs = ewmaFrameMs * 0.88 + dtMsRaw * 0.12;
  }
  const dtRaw = dtMsRaw / 1000;
  const dt = Math.min(0.05, Math.max(0.001, dtRaw));
  const hidden = typeof document !== "undefined" && document.hidden;

  let hasAnyLive = false;
  if (!hidden) {
    // Count unoccluded live visible entries:
    // - <= 8 visible bots: 0ms artificial cap -> runs natively at 60Hz / 90Hz / 120Hz / 144Hz+!
    // - > 8 visible bots simultaneously: smooth 60fps floor (never choppy 30fps) to protect thermals.
    let visibleCount = 0;
    for (const entry of entries.values()) {
      for (const b of entry.bindings) {
        if (!b.still && b.visible && !b.occluded) {
          visibleCount += 1;
          break;
        }
      }
    }
    lastVisibleLiveCount = visibleCount;
    const minStep = visibleCount > 8 ? 1 / 60 : 0;

    for (const entry of entries.values()) {
      let anyVisibleLive = false;
      for (const b of entry.bindings) {
        if (!b.still && b.visible && !b.occluded) {
          anyVisibleLive = true;
          break;
        }
      }
      if (!anyVisibleLive) continue;
      hasAnyLive = true;
      entry.acc += dt;
      if (minStep > 0 && entry.acc < minStep) continue;
      const stepDt = Math.min(0.05, entry.acc);
      entry.acc = 0;

      entry.motion.advance(stepDt);
      entry.controller.advance(stepDt);
      const frame = entry.motion.frame();
      entry.lastFrame = frame;
      const isGray = entry.state === "sleeping";

      for (const b of entry.bindings) {
        if (b.still || !b.visible || b.occluded) continue;
        drawBieuCamFrame(b.canvas, frame, {
          cssSize: b.cssSize,
          shapeKey: b.shapeKey,
          color: b.color,
          isDark: globalDark,
          gray: b.forceGray || isGray,
        });
      }
    }
  } else {
    lastVisibleLiveCount = 0;
    hasAnyLive = true;
  }

  // Keep running whenever any non-still, non-occluded binding exists
  if (!hasAnyLive) {
    for (const entry of entries.values()) {
      for (const b of entry.bindings) {
        if (!b.still && !b.occluded) {
          hasAnyLive = true;
          break;
        }
      }
      if (hasAnyLive) break;
    }
  }
  if (hasAnyLive) {
    rafId = requestAnimationFrame(tickScheduler);
  } else {
    lastNow = 0;
  }
}

function ensureSchedulerRunning() {
  if (rafId === 0 && typeof requestAnimationFrame !== "undefined") {
    lastNow = performance.now();
    rafId = requestAnimationFrame(tickScheduler);
  }
}

export function registerBotCanvas(params: {
  syncKey: string;
  canvas: HTMLCanvasElement;
  cssSize: number;
  shapeKey: string;
  color: string;
  state: string;
  faceOverride?: string | null;
  still?: boolean;
}): () => void {
  ensureThemeObserver();
  const safeState = resolveBieuCamState(params.state);
  const still = Boolean(params.still);

  if (still) {
    // Paint a single crisp static frame with zero continuous rAF overhead
    const m = GB.lB({ isGazeAlways: false });
    const c = GB.xB(m, safeState, { seed: hashSeedNum(params.syncKey), firstPhase: 0 });
    if (params.faceOverride) m.holdFace(params.faceOverride);
    m.advance(0.02);
    c.advance(0.02);
    const f = m.frame();
    drawBieuCamFrame(params.canvas, f, {
      cssSize: params.cssSize,
      shapeKey: params.shapeKey,
      color: params.color,
      isDark: globalDark,
      gray: safeState === "sleeping",
    });

    // Listen to dark-mode changes for static swatches too
    const binding: CanvasBinding = {
      canvas: params.canvas,
      cssSize: params.cssSize,
      shapeKey: params.shapeKey,
      color: params.color,
      visible: true,
      occluded: false,
      still: true,
      faceOverride: params.faceOverride ?? null,
      forceGray: safeState === "sleeping",
    };
    const staticKey = `still:${params.syncKey}:${Math.random().toString(36).slice(2, 7)}`;
    const staticEntry: SharedBotEntry = {
      key: staticKey,
      motion: m,
      controller: c,
      state: safeState,
      seed: 1,
      bindings: new Set([binding]),
      lastFrame: f,
      acc: 0,
    };
    entries.set(staticKey, staticEntry);
    canvasToBinding.set(params.canvas, binding);
    return () => {
      entries.delete(staticKey);
    };
  }

  const entry = getOrCreateEntry(params.syncKey, safeState);
  if (entry.state !== safeState) {
    entry.state = safeState;
    entry.controller = GB.xB(entry.motion, safeState, {
      seed: entry.seed,
      firstPhase: 0,
    });
  }
  entry.motion.holdFace(params.faceOverride ?? null);

  const binding: CanvasBinding = {
    canvas: params.canvas,
    cssSize: params.cssSize,
    shapeKey: params.shapeKey,
    color: params.color,
    visible: true,
    occluded: checkCanvasOccluded(params.canvas),
    still: false,
    faceOverride: params.faceOverride ?? null,
    forceGray: safeState === "sleeping",
  };
  entry.bindings.add(binding);
  canvasToBinding.set(params.canvas, binding);

  const io = ensureIntersectionObserver();
  io?.observe(params.canvas);

  // Paint immediately on mount so there is never an empty flash frame
  const f = entry.motion.frame();
  entry.lastFrame = f;
  drawBieuCamFrame(params.canvas, f, {
    cssSize: params.cssSize,
    shapeKey: params.shapeKey,
    color: params.color,
    isDark: globalDark,
    gray: safeState === "sleeping",
  });

  ensureSchedulerRunning();

  return () => {
    io?.unobserve(params.canvas);
    entry.bindings.delete(binding);
    if (entry.bindings.size === 0) {
      entries.delete(params.syncKey);
    }
  };
}

/** Update shape, color, or size on an already-registered canvas without resetting 3D physics! */
export function updateBotCanvasStyle(
  canvas: HTMLCanvasElement,
  next: { cssSize: number; shapeKey: string; color: string },
): void {
  const binding = canvasToBinding.get(canvas);
  if (!binding) return;
  const changed =
    binding.cssSize !== next.cssSize ||
    binding.shapeKey !== next.shapeKey ||
    binding.color !== next.color;
  if (!changed) return;
  binding.cssSize = next.cssSize;
  binding.shapeKey = next.shapeKey;
  binding.color = next.color;
  for (const entry of entries.values()) {
    if (!entry.bindings.has(binding)) continue;
    const f = entry.lastFrame ?? entry.motion.frame();
    drawBieuCamFrame(binding.canvas, f, {
      cssSize: binding.cssSize,
      shapeKey: binding.shapeKey,
      color: binding.color,
      isDark: globalDark,
      gray: binding.forceGray || entry.state === "sleeping",
    });
    break;
  }
}

/** Sync live emotion state onto an existing controller seamlessly without recreating physics! */
export function setBotEngineState(syncKeyOrBotId: string, state: string): void {
  const entry =
    entries.get(syncKeyOrBotId) ?? entries.get(`bot:${syncKeyOrBotId}`);
  if (!entry) return;
  const safeState = resolveBieuCamState(state);
  if (entry.state === safeState) return;
  entry.state = safeState;
  entry.controller = GB.xB(entry.motion, safeState, {
    seed: entry.seed,
    firstPhase: 0,
  });
  for (const b of entry.bindings) {
    b.forceGray = safeState === "sleeping";
  }
  ensureSchedulerRunning();
}

/** Update optional face hold without recreating physics. */
export function setBotFaceOverride(
  syncKeyOrBotId: string,
  face: string | null,
): void {
  const entry =
    entries.get(syncKeyOrBotId) ?? entries.get(`bot:${syncKeyOrBotId}`);
  if (!entry) return;
  entry.motion.holdFace(face);
}

/** Trigger an authentic `GB` physics poke (`spin` | `bounce` | `nod`) on all avatars of a Bot! */
export function pokeBotEngine(
  syncKeyOrBotId: string,
  kind: "spin" | "bounce" | "nod" = "bounce",
  turns = 1,
): void {
  const entry =
    entries.get(syncKeyOrBotId) ?? entries.get(`bot:${syncKeyOrBotId}`);
  if (!entry) return;
  entry.motion.poke(kind, { turns });
  ensureSchedulerRunning();
}

/** Trigger a crisp natural blink on all avatars of a Bot! */
export function blinkBotEngine(syncKeyOrBotId: string): void {
  const entry =
    entries.get(syncKeyOrBotId) ?? entries.get(`bot:${syncKeyOrBotId}`);
  if (!entry) return;
  entry.motion.blink();
}

/** Point a Bot's live 3D gaze (`[x, y]` in `-1..1`, or `null` to relax) toward touch/pointer! */
export function setBotGaze(
  syncKeyOrBotId: string,
  gaze: [number, number] | null,
): void {
  const entry =
    entries.get(syncKeyOrBotId) ?? entries.get(`bot:${syncKeyOrBotId}`);
  if (!entry) return;
  entry.motion.setGaze(gaze);
}

/** Exposes all 53 state names from `GB.hB` for diagnostics & testing. */
export const ALL_BIEU_CAM_STATES = Object.keys(GB.hB);
