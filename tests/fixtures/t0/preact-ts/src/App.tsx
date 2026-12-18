import { useState } from "preact/hooks";

export function App() {
  const [clicks, setClicks] = useState<number>(1);
  return (
    <main>
      <h1>PreactTsOK</h1>
      <button type="button" onClick={() => setClicks((n) => n + 1)}>
        Clicks: {clicks}
      </button>
    </main>
  );
}
