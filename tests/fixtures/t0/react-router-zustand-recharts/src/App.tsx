import React from "react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { Line, LineChart, XAxis, YAxis } from "recharts";
import { useDashboardStore } from "./store";

function DashboardPage() {
  const points = useDashboardStore((s) => s.points);
  return (
    <main>
      <h1>ReactRouterZustandRechartsOK</h1>
      <LineChart width={320} height={180} data={[...points]}>
        <XAxis dataKey="label" />
        <YAxis />
        <Line type="monotone" dataKey="value" stroke="#2563eb" />
      </LineChart>
    </main>
  );
}

export function App() {
  return (
    <MemoryRouter>
      <Routes>
        <Route path="/" element={<DashboardPage />} />
      </Routes>
    </MemoryRouter>
  );
}
