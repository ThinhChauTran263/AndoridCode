import React, { useState } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { CounterBadge } from "./components/CounterBadge";

declare global {
  interface Window {
    __AC_REACT_INSTANCES__?: Set<unknown>;
    __AC_REACT_COUNT?: number;
  }
}

const seen = (window.__AC_REACT_INSTANCES__ ??= new Set<unknown>());
seen.add(React);
window.__AC_REACT_COUNT = seen.size;

function App() {
  const [count, setCount] = useState(42);
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-4 p-6">
      <h1 className="text-2xl font-bold">ReactTailwindLucideOK</h1>
      <CounterBadge count={count} onInc={() => setCount((c) => c + 1)} />
    </main>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
