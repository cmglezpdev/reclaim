import { CircleAlertIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { commands, type HistoryEntry, type StepResult } from "@/bindings";
import { ActionCell } from "@/components/action-cell";
import { GlyphIcon } from "@/components/item-icon";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty";
import { Spinner } from "@/components/ui/spinner";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { formatBytes, formatDate } from "@/lib/format";
import { kindIcon } from "@/lib/icons";

type Loaded =
  | { status: "loading" }
  | { status: "loaded"; days: Day[] }
  | { status: "failed"; message: string };

type Day = { key: string; title: string; entries: HistoryEntry[] };

const time = new Intl.DateTimeFormat("en-US", { timeStyle: "short" });

function dayKey(date: Date) {
  return `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`;
}

function dayTitle(at: number, now: Date) {
  const key = dayKey(new Date(at * 1000));
  if (key === dayKey(now)) return "Today";
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (key === dayKey(yesterday)) return "Yesterday";
  return formatDate(at);
}

function byDay(entries: HistoryEntry[], now: Date) {
  const days: Day[] = [];
  for (const entry of entries) {
    const key = dayKey(new Date(entry.at * 1000));
    const last = days[days.length - 1];
    if (last?.key === key) {
      last.entries.push(entry);
    } else {
      days.push({ key, title: dayTitle(entry.at, now), entries: [entry] });
    }
  }
  return days;
}

function freed(result: StepResult) {
  return result.type === "skipped" ? 0 : result.freed;
}

export function HistoryView() {
  const [loaded, setLoaded] = useState<Loaded>({ status: "loading" });

  useEffect(() => {
    let current = true;
    commands.history().then(
      (entries) =>
        current &&
        setLoaded({ status: "loaded", days: byDay(entries, new Date()) }),
      (error: unknown) =>
        current && setLoaded({ status: "failed", message: String(error) }),
    );
    return () => {
      current = false;
    };
  }, []);

  if (loaded.status === "loading") {
    return (
      <p className="flex items-center gap-2 text-sm text-muted-foreground">
        <Spinner />
        Reading the history…
      </p>
    );
  }
  if (loaded.status === "failed") {
    return (
      <Alert variant="destructive">
        <CircleAlertIcon />
        <AlertTitle>Reclaim could not show its history</AlertTitle>
        <AlertDescription>{loaded.message}</AlertDescription>
      </Alert>
    );
  }
  if (loaded.days.length === 0) {
    return (
      <Empty>
        <EmptyHeader>
          <EmptyTitle>Nothing removed yet</EmptyTitle>
          <EmptyDescription>
            Everything Reclaim cleans shows up here, with when and how it went.
          </EmptyDescription>
        </EmptyHeader>
      </Empty>
    );
  }
  return (
    <div className="flex flex-col gap-6">
      {loaded.days.map((day) => (
        <section key={day.key} className="flex flex-col gap-2">
          <h2 className="flex items-center gap-2 text-sm">
            <span className="font-medium">{day.title}</span>
            <span className="text-muted-foreground tabular-nums">
              {formatBytes(
                day.entries.reduce(
                  (sum, entry) => sum + freed(entry.result),
                  0,
                ),
              )}{" "}
              freed
            </span>
          </h2>
          <Card className="gap-0 px-2 py-1 ring-0">
            <Table className="table-fixed">
              <TableHeader>
                <TableRow>
                  <TableHead className="w-24">Time</TableHead>
                  <TableHead>Item</TableHead>
                  <TableHead className="w-44 lg:w-64">Action</TableHead>
                  <TableHead className="w-52 lg:w-72">Result</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {day.entries.map((entry, index) => (
                  <EntryRows
                    key={`${entry.at}-${entry.id}-${index}`}
                    entry={entry}
                  />
                ))}
              </TableBody>
            </Table>
          </Card>
        </section>
      ))}
    </div>
  );
}

function EntryRows({ entry }: { entry: HistoryEntry }) {
  const { backup } = entry;
  return (
    <>
      <TableRow className={backup ? "border-b-0" : undefined}>
        <TableCell className="text-muted-foreground tabular-nums">
          {time.format(entry.at * 1000)}
        </TableCell>
        <TableCell className="whitespace-normal">
          <span className="flex min-w-0 items-center gap-2">
            <GlyphIcon icon={kindIcon(entry.kind)} />
            <span className="truncate">{entry.name}</span>
          </span>
          <span className="mt-0.5 block font-mono text-xs break-all text-muted-foreground select-text">
            {entry.path}
          </span>
        </TableCell>
        <ActionCell action={entry.action} wrap />
        <TableCell className="whitespace-normal">
          <ResultCell result={entry.result} />
        </TableCell>
      </TableRow>
      {backup && (
        <TableRow className="hover:bg-transparent">
          <TableCell />
          <TableCell colSpan={3} className="pt-0 text-xs whitespace-normal">
            Backed up first under {backup.reference} in {backup.repo}. To
            restore it, run:
            <code className="mt-1 block rounded bg-muted p-2 font-mono break-all select-all">
              {backup.restore}
            </code>
          </TableCell>
        </TableRow>
      )}
    </>
  );
}

function ResultCell({ result }: { result: StepResult }) {
  if (result.type === "done") {
    return <>Freed {formatBytes(result.freed)}</>;
  }
  const skipped = result.type === "skipped";
  return (
    <span className="flex flex-col items-start gap-1">
      <Badge variant={skipped ? "outline" : "destructive"}>
        {skipped ? "Skipped" : "Failed"}
      </Badge>
      {!skipped && result.freed > 0 && (
        <span>Freed {formatBytes(result.freed)}</span>
      )}
      <span className="text-xs text-muted-foreground">
        {skipped ? result.reason : result.error}
      </span>
    </span>
  );
}
