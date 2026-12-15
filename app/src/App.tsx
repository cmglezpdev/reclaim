import { useEffect, useState } from "react";
import { type ActionKind, commands, type Item, type Risk } from "./bindings";

const riskLabel: Record<Risk, string> = {
  low: "Riesgo bajo",
  medium: "Riesgo medio",
  high: "Riesgo alto",
};

const actionLabel: Record<ActionKind, string> = {
  reveal: "Mostrar en Finder",
  delete: "Borrar",
};

function formatSize(size: Item["size"]) {
  return size == null ? "sin medir" : `${size} bytes`;
}

export default function App() {
  const [items, setItems] = useState<Item[] | null>(null);

  useEffect(() => {
    commands.listItems().then(setItems);
  }, []);

  return (
    <main className="h-screen overflow-y-auto bg-neutral-950 p-8 text-neutral-100">
      <h1 className="text-3xl font-semibold tracking-tight">Reclaim</h1>
      {items === null ? (
        <p className="mt-4 text-sm text-neutral-400">Conectando con el motor…</p>
      ) : (
        <ul className="mt-6 flex flex-col gap-3">
          {items.map((item) => (
            <li key={item.id} className="rounded-lg border border-neutral-800 p-4">
              <div className="flex items-baseline justify-between gap-4">
                <span className="font-medium">{item.name}</span>
                <span className="text-sm text-neutral-400">{formatSize(item.size)}</span>
              </div>
              <p className="mt-1 font-mono text-xs text-neutral-500">{item.path}</p>
              <p className="mt-2 text-xs text-neutral-400">
                {item.kind} · {riskLabel[item.risk]} ·{" "}
                {item.actions.map((action) => actionLabel[action]).join(", ")}
              </p>
            </li>
          ))}
        </ul>
      )}
    </main>
  );
}
