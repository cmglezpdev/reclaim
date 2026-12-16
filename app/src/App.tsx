import { useEffect, useState } from "react";
import { type ActionKind, commands, type Item, type Risk } from "@/bindings";
import { Badge } from "@/components/ui/badge";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";

const riskBadge: Record<
  Risk,
  { label: string; variant: "secondary" | "outline" | "destructive" }
> = {
  low: { label: "Low risk", variant: "secondary" },
  medium: { label: "Medium risk", variant: "outline" },
  high: { label: "High risk", variant: "destructive" },
};

const actionLabel: Record<ActionKind, string> = {
  reveal: "Show in Finder",
  delete: "Delete",
};

function formatSize(size: Item["size"]) {
  return size == null ? "Not measured" : `${size} bytes`;
}

export default function App() {
  const [items, setItems] = useState<Item[] | null>(null);

  useEffect(() => {
    commands.listItems().then(setItems);
  }, []);

  return (
    <main className="h-screen overflow-y-auto bg-background p-8 text-foreground">
      <h1 className="font-heading text-3xl font-semibold tracking-tight">
        Reclaim
      </h1>
      {items === null ? (
        <p className="mt-4 text-sm text-muted-foreground">
          Connecting to the engine…
        </p>
      ) : (
        <ul className="mt-6 flex flex-col gap-3">
          {items.map((item) => (
            <li key={item.id}>
              <Card>
                <CardHeader>
                  <CardTitle>{item.name}</CardTitle>
                  <CardDescription className="font-mono text-xs">
                    {item.path}
                  </CardDescription>
                </CardHeader>
                <CardContent className="flex flex-wrap items-center gap-2">
                  <Badge variant={riskBadge[item.risk].variant}>
                    {riskBadge[item.risk].label}
                  </Badge>
                  <Badge variant="outline">{formatSize(item.size)}</Badge>
                  {item.actions.map((action) => (
                    <Badge key={action} variant="ghost">
                      {actionLabel[action]}
                    </Badge>
                  ))}
                </CardContent>
              </Card>
            </li>
          ))}
        </ul>
      )}
    </main>
  );
}
