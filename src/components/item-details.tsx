import { FolderOpenIcon, InfoIcon, SparklesIcon } from "lucide-react";
import { useState } from "react";
import { commands, type Item, type ItemId } from "@/bindings";
import { RiskBadge } from "@/components/risk-badge";
import { SizeCell } from "@/components/size-cell";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { VerdictBadge, VerdictChecks } from "@/components/verdict";
import type { Measurement } from "@/hooks/use-scan";
import { formatAge, formatCount, formatDate, formatFact } from "@/lib/format";

function Row({
  label,
  children,
}: {
  label: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex items-baseline justify-between gap-4">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="text-right">{children}</dd>
    </div>
  );
}

export function ItemDetails({
  item,
  measurement,
  open,
  onClose,
  onClean,
}: {
  item: Item | undefined;
  measurement: Measurement | undefined;
  open: boolean;
  onClose: () => void;
  onClean: (item: Item) => void;
}) {
  // One sheet shows every item, so the error remembers which item it belongs to.
  const [revealError, setRevealError] = useState<{
    id: ItemId;
    message: string;
  } | null>(null);

  const unavailable = item?.actions.find(
    (action) => action.type === "unavailable",
  );

  async function reveal(target: Item) {
    setRevealError(null);
    try {
      await commands.revealItem(target.id);
    } catch (error) {
      setRevealError({ id: target.id, message: String(error) });
    }
  }

  return (
    <Sheet
      open={open && item !== undefined}
      onOpenChange={(next) => {
        if (next) return;
        setRevealError(null);
        onClose();
      }}
    >
      <SheetContent className="sm:max-w-md">
        {item && (
          <>
            <SheetHeader>
              <SheetTitle className="break-all">{item.name}</SheetTitle>
              <SheetDescription className="font-mono text-xs break-all">
                {item.path}
              </SheetDescription>
            </SheetHeader>
            <dl className="flex flex-col gap-3 px-4 text-sm">
              <Row label="Size">
                <SizeCell measurement={measurement} />
              </Row>
              {measurement && measurement.status !== "pending" && (
                <Row label="Files">{formatCount(measurement.files)}</Row>
              )}
              {measurement?.status === "done" && (
                <Row label="Unreadable">
                  {formatCount(measurement.unreadable)}
                </Row>
              )}
              <Row label="Risk">
                <RiskBadge risk={item.risk} />
              </Row>
              {item.verdict && (
                <div className="grid grid-cols-[1fr_auto] items-baseline gap-x-4 gap-y-2">
                  <dt className="text-muted-foreground">Verdict</dt>
                  <dd className="text-right">
                    <VerdictBadge verdict={item.verdict} />
                  </dd>
                  <dd className="col-span-2">
                    <VerdictChecks verdict={item.verdict} />
                  </dd>
                </div>
              )}
              <Row label="Kind">{item.kind}</Row>
              {item.lastChange != null && (
                <Row label="Last change">
                  {formatDate(item.lastChange)} ({formatAge(item.lastChange)})
                </Row>
              )}
              <Separator />
              {item.facts.map((fact) => (
                <Row key={fact.label} label={fact.label}>
                  {formatFact(fact)}
                </Row>
              ))}
            </dl>
            {measurement?.status === "done" && measurement.unreadable > 0 && (
              <p className="px-4 text-xs text-muted-foreground">
                Some entries could not be read, so the real size may be larger.
                Some folders need Full Disk Access in System Settings.
              </p>
            )}
            <p className="px-4 text-xs text-muted-foreground">
              Sizes add up file lengths. Cloned files share space on disk, so
              removing them may free less.
            </p>
            <SheetFooter>
              {item.actions.some(
                (action) =>
                  action.type === "delete" ||
                  action.type === "runTool" ||
                  action.type === "removeWorktree",
              ) && (
                <Button onClick={() => onClean(item)}>
                  <SparklesIcon />
                  Clean
                </Button>
              )}
              {unavailable && (
                <Alert>
                  <InfoIcon />
                  <AlertTitle>Reclaim cannot clean this</AlertTitle>
                  <AlertDescription>{unavailable.reason}</AlertDescription>
                </Alert>
              )}
              {item.actions.some((action) => action.type === "reveal") && (
                <Button variant="outline" onClick={() => reveal(item)}>
                  <FolderOpenIcon />
                  Show in Finder
                </Button>
              )}
              {revealError?.id === item.id && (
                <p className="text-xs text-destructive">
                  {revealError.message}
                </p>
              )}
            </SheetFooter>
          </>
        )}
      </SheetContent>
    </Sheet>
  );
}
