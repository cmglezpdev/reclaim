import { RotateCwIcon } from "lucide-react";
import { useState } from "react";
import { cn } from "cn";
import type { UpdateState } from "@/bindings";
import { Button } from "@/components/ui/button";
import {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
} from "@/components/ui/popover";
import { Progress } from "@/components/ui/progress";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { useUpdate } from "@/hooks/use-update";
import {
  downloadProgress,
  updateButtonView,
  updateTooltip,
} from "@/lib/update";

/**
 * The update icon in the top bar, next to Rescan. It checks on click and says when it
 * last checked. Once there is a release or an error, it opens a popover
 * instead.
 */
export function UpdateButton() {
  const { snapshot, confirmed, check, install } = useUpdate();
  const [now, setNow] = useState(Date.now);

  if (!snapshot) return null;
  const { state, version } = snapshot;
  const view = updateButtonView(state);
  if (view.hidden) return null;

  const icon = (
    <>
      <RotateCwIcon
        aria-hidden="true"
        className={cn(view.spinning && "motion-safe:animate-spin")}
      />
      {view.dot && (
        <span
          aria-hidden="true"
          className={cn(
            "absolute top-1 right-1 size-1.5 rounded-full ring-2 ring-background",
            view.dot === "error" ? "bg-destructive" : "bg-primary",
          )}
        />
      )}
    </>
  );

  if (!view.popover) {
    return (
      <Tooltip
        onOpenChange={(open) => {
          if (open) setNow(Date.now());
        }}
      >
        <TooltipTrigger
          render={
            <Button
              variant="ghost"
              size="icon-sm"
              className="relative"
              aria-label={
                view.spinning ? "Checking for updates" : "Check for updates"
              }
              aria-disabled={!view.canCheck}
              onClick={() => {
                if (view.canCheck) check();
              }}
            />
          }
        >
          {icon}
        </TooltipTrigger>
        <TooltipContent side="bottom">
          {updateTooltip(state, version, confirmed, now)}
        </TooltipContent>
      </Tooltip>
    );
  }

  return (
    <Popover>
      <PopoverTrigger
        render={
          <Button
            variant="ghost"
            size="icon-sm"
            className="relative"
            aria-label="Reclaim updates"
          />
        }
      >
        {icon}
      </PopoverTrigger>
      <PopoverContent side="bottom" align="end" sideOffset={8}>
        <UpdateDetails
          state={state}
          version={version}
          onCheck={check}
          onInstall={install}
        />
      </PopoverContent>
    </Popover>
  );
}

function UpdateDetails({
  state,
  version,
  onCheck,
  onInstall,
}: {
  state: UpdateState;
  version: string;
  onCheck: () => void;
  onInstall: () => void;
}) {
  if (state.kind === "error") {
    const retryDownload = state.retry.kind === "download";
    return (
      <>
        <PopoverHeader>
          <PopoverTitle>
            {retryDownload
              ? "Couldn’t download the update"
              : "Couldn’t check for updates"}
          </PopoverTitle>
          <PopoverDescription>{state.message}</PopoverDescription>
        </PopoverHeader>
        <Button variant="outline" onClick={retryDownload ? onInstall : onCheck}>
          Try again
        </Button>
      </>
    );
  }
  if (!("release" in state)) return null;

  const progress =
    state.kind === "downloading"
      ? downloadProgress(state.received, state.total)
      : null;

  return (
    <>
      <PopoverHeader>
        <PopoverTitle>
          Reclaim {state.release.version} is available
        </PopoverTitle>
        <PopoverDescription>You have {version}</PopoverDescription>
      </PopoverHeader>
      {state.kind === "available" && state.release.notes.length > 0 && (
        <div
          aria-label="Release notes"
          tabIndex={0}
          className="flex max-h-40 flex-col gap-2 overflow-y-auto text-sm"
        >
          {state.release.notes.map((section, index) => (
            <section key={index}>
              <h4 className="mb-0.5 text-xs font-medium text-muted-foreground">
                {section.title}
              </h4>
              <ul className="list-disc pl-4">
                {section.items.map((item, index) => (
                  <li key={index}>{item}</li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}
      {progress && (
        <>
          <Progress aria-label="Update download" value={progress.value} />
          <div className="flex justify-between text-sm text-muted-foreground tabular-nums">
            <span>Downloading</span>
            <span>{progress.text}</span>
            <span role="status" className="sr-only">
              {progress.announcement}
            </span>
          </div>
        </>
      )}
      {state.kind === "waiting" && (
        <p role="status" className="text-sm text-muted-foreground">
          Reclaim restarts when the cleanup finishes.
        </p>
      )}
      {state.kind === "installing" ? (
        <p role="status" className="text-sm text-muted-foreground">
          Restarting Reclaim…
        </p>
      ) : (
        <Button disabled={state.kind !== "available"} onClick={onInstall}>
          Update and restart
        </Button>
      )}
    </>
  );
}
