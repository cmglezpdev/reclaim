import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export default function App() {
  const [coreVersion, setCoreVersion] = useState<string | null>(null);

  useEffect(() => {
    invoke<string>("core_version").then(setCoreVersion);
  }, []);

  return (
    <main className="flex h-screen flex-col items-center justify-center gap-2 bg-neutral-950 text-neutral-100">
      <h1 className="text-3xl font-semibold tracking-tight">Reclaim</h1>
      <p className="text-sm text-neutral-400">
        {coreVersion ? `reclaim-core ${coreVersion}` : "Connecting to the core…"}
      </p>
    </main>
  );
}
