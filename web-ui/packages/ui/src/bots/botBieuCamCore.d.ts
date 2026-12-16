export interface BieuCamEye {
  off: [number, number];
  tilt: number;
  wid: number;
  lidY: number;
  oval: [number, number];
  ovalMix: number;
  pts: Array<[number, number]>;
  path: number[] | null;
  fillRing: Array<[number, number]> | null;
}

export interface BieuCamMorphState {
  amount: number;
  spin: number;
  kind: string;
  outgoing: string | null;
  swap: number;
  clock: { stateTime: number; shotTime: number };
}

export interface BieuCamFrame {
  body: string;
  quat: [number, number, number, number];
  zoom: number;
  offset: [number, number];
  squash: [number, number];
  squashAnchor: number;
  eyes: BieuCamEye[] | null;
  morph: BieuCamMorphState | null;
  glow: { midT: number; [key: string]: unknown } | null;
}

export interface BieuCamMorphPart {
  type: "disc" | "ring" | "shape" | "stroke";
  opacity: number;
  cx?: number;
  cy?: number;
  r?: number;
  width?: number;
  arc?: { startDeg: number; fraction: number };
  transform?: string;
  d?: string;
}

export interface BieuCamMorphRender {
  core: {
    scale: number;
    dx: number;
    dy: number;
    rotation: number;
    opacity: number;
    round: number;
    ring: Array<[number, number]>;
  };
  isFaceVisible: boolean;
  zoom: number;
  parts: BieuCamMorphPart[];
}

export interface BieuCamMotionInstance {
  advance(dt: number): void;
  frame(): BieuCamFrame;
  poke(kind: "spin" | "bounce" | "nod", opts?: { turns?: number }): void;
  blink(): void;
  setGaze(gaze: [number, number] | null): void;
  holdFace(face: string | null): void;
}

export interface BieuCamStateController {
  advance(dt: number): void;
}

export interface BieuCamStateDef {
  clips: string[];
  compactClips?: string[];
  face?: string;
  morph?: string;
  next?: string;
  holdSeconds?: number;
}

export interface BieuCamEngine {
  lB(opts?: { isGazeAlways?: boolean }): BieuCamMotionInstance;
  xB(
    motion: BieuCamMotionInstance,
    state: string,
    opts?: { seed?: number; firstPhase?: number },
  ): BieuCamStateController;
  hB: Record<string, BieuCamStateDef>;
  fB: Array<{ name: string; duration: number; body: string; tracks: Record<string, unknown> }>;
  wR: Record<string, BieuCamEye[]>;
  uR: unknown;
  pR: Map<string, string>;
  bQ(morph: BieuCamMorphState, cssSize: number): BieuCamMorphRender;
  H(v: number, lo: number, hi: number): number;
  W: number;
  Fz: number;
  YL(quat: [number, number, number, number]): number[];
  $L(mat: number[], vec: number[]): [number, number, number];
  sR: Array<{ M: number[]; C: number[]; T: number[] }>;
}

export interface S3DResult {
  o: unknown;
  body: string[];
  eyes: string[];
  stem: Array<{ d: string; fill: string }>;
}

export declare const GB: BieuCamEngine;
export declare function S3D(
  frame: { body: string; quat: [number, number, number, number]; zoom: number },
  size: number,
  eyes: BieuCamEye[] | null,
): S3DResult;
