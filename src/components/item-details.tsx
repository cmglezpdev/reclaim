import {
  FolderOpenIcon,
  ImageIcon,
  InfoIcon,
  PlayIcon,
  SparklesIcon,
  Trash2Icon,
} from "lucide-react";
import { useState } from "react";
import { commands, type IconSource, type Item, type ItemId } from "@/bindings";
import { FactLabel, FactValue } from "@/components/fact";
import { IconPicker } from "@/components/icon-picker";
import { GlyphIcon, ItemIcon } from "@/components/item-icon";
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
import { Spinner } from "@/components/ui/spinner";
import { VerdictBadge, VerdictChecks } from "@/components/verdict";
import type { Measurement } from "@/hooks/use-scan";
import { formatAge, formatCount, formatDate } from "@/lib/format";
import { kindIcon, projectKinds } from "@/lib/icons";

function Row({
  label,
  children,
}: {
  label: React.ReactNode;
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
  onStarted,
  onIconChanged,
}: {
  item: Item | undefined;
  measurement: Measurement | undefined;
  open: boolean;
  onClose: () => void;
  onClean: (item: Item) => void;
  onStarted: (id: ItemId) => void;
  onIconChanged: (id: ItemId, icon: IconSource | null) => void;
}) {
  // One sheet shows every item, so the error remembers which item it belongs to.
  const [error, setError] = useState<{
    id: ItemId;
    message: string;
  } | null>(null);
  const [starting, setStarting] = useState<ItemId | null>(null);
  const [picking, setPicking] = useState(false);

  const unavailable = item?.actions.find(
    (action) => action.type === "unavailable",
  );
  const start = item?.actions.find((action) => action.type === "start");

  async function reveal(target: Item) {
    setError(null);
    try {
      await commands.revealItem(target.id);
    } catch (caught) {
      setError({ id: target.id, message: String(caught) });
    }
  }

  async function startEngine(target: Item) {
    setError(null);
    setStarting(target.id);
    try {
      await commands.startEngine(target.id);
      onStarted(target.id);
    } catch (caught) {
      setError({ id: target.id, message: String(caught) });
    } finally {
      setStarting(null);
    }
  }

  return (
    <Sheet
      open={open && item !== undefined}
      onOpenChange={(next) => {
        if (next) return;
        setError(null);
        setPicking(false);
        onClose();
      }}
    >
      <SheetContent className="sm:max-w-md">
        {item && (
          <>
            <SheetHeader>
              <SheetTitle className="flex items-center gap-3 break-all">
                <ItemIcon item={item} size="lg" />
                {item.name}
              </SheetTitle>
              <SheetDescription className="font-mono text-xs break-all">
                {item.path}
              </SheetDescription>
            </SheetHeader>
            <dl className="flex flex-col gap-3 px-4 text-sm">
              <Row label="Size">
                <SizeCell measurement={measurement} />
              </Row>
              {item.size == null &&
                measurement &&
                measurement.status !== "pending" && (
                  <Row label="Files">{formatCount(measurement.files)}</Row>
                )}
              {item.size == null && measurement?.status === "done" && (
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
              <Row label="Kind">
                <KindLabel kind={item.kind} />
              </Row>
              {item.lastChange != null && (
                <Row label="Last change">
                  {formatDate(item.lastChange)} ({formatAge(item.lastChange)})
                </Row>
              )}
              <Separator />
              {item.facts.map((fact) => (
                <Row key={fact.label} label={<FactLabel fact={fact} />}>
                  <FactValue fact={fact} />
                </Row>
              ))}
            </dl>
            {measurement?.status === "done" && measurement.unreadable > 0 && (
              <p className="px-4 text-xs text-muted-foreground">
                Some entries could not be read, so the real size may be larger.
                Some folders need Full Disk Access in System Settings.
              </p>
            )}
            {item.size == null && (
              <p className="px-4 text-xs text-muted-foreground">
                Sizes add up file lengths. Cloned files share space on disk, so
                removing them may free less.
              </p>
            )}
            {start && (
              <p className="px-4 text-xs text-muted-foreground">
                Reclaim never starts it on its own. Start runs{" "}
                <code className="font-mono">{start.command.join(" ")}</code> and
                waits until Docker answers, which can take a minute.
              </p>
            )}
            <SheetFooter>
              {start && (
                <Button
                  disabled={starting !== null}
                  onClick={() => startEngine(item)}
                >
                  {starting === item.id ? <Spinner /> : <PlayIcon />}
                  {starting === item.id ? "Starting…" : "Start"}
                </Button>
              )}
              {item.actions.some(
                (action) =>
                  action.type === "delete" ||
                  action.type === "runTool" ||
                  action.type === "removeWorktree" ||
                  action.type === "docker",
              ) && (
                <Button onClick={() => onClean(item)}>
                  <SparklesIcon />
                  Clean
                </Button>
              )}
              {item.actions.some(
                (action) => action.type === "deleteProject",
              ) && (
                <Button variant="destructive" onClick={() => onClean(item)}>
                  <Trash2Icon />
                  Delete project
                </Button>
              )}
              {unavailable && (
                <Alert>
                  <InfoIcon />
                  <AlertTitle>Reclaim cannot clean this</AlertTitle>
                  <AlertDescription>{unavailable.reason}</AlertDescription>
                </Alert>
              )}
              {projectKinds.has(item.kind) && (
                <Button variant="outline" onClick={() => setPicking(true)}>
                  <ImageIcon />
                  Change icon
                </Button>
              )}
              {item.actions.some((action) => action.type === "reveal") && (
                <Button variant="outline" onClick={() => reveal(item)}>
                  <FolderOpenIcon />
                  Show in Finder
                </Button>
              )}
              {error?.id === item.id && (
                <p className="text-xs text-destructive">{error.message}</p>
              )}
            </SheetFooter>
            {projectKinds.has(item.kind) && (
              <IconPicker
                item={item}
                open={picking}
                onOpenChange={setPicking}
                onChanged={(icon) => onIconChanged(item.id, icon)}
              />
            )}
          </>
        )}
      </SheetContent>
    </Sheet>
  );
}

function KindLabel({ kind }: { kind: string }) {
  return (
    <span className="inline-flex items-center gap-1.5">
      <GlyphIcon icon={kindIcon(kind)} />
      {kind}
    </span>
  );
}
