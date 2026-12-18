import { create } from "zustand";

export interface MetricPoint {
  readonly label: string;
  readonly value: number;
}

interface DashboardState {
  readonly points: readonly MetricPoint[];
  addPoint: (label: string, value: number) => void;
}

export const useDashboardStore = create<DashboardState>((set) => ({
  points: [
    { label: "T0", value: 180 },
    { label: "T1", value: 95 },
    { label: "T2", value: 340 },
  ],
  addPoint: (label, value) =>
    set((state) => ({ points: [...state.points, { label, value }] })),
}));
