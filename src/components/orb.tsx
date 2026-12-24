import { RefreshCwIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { formatBytes } from "@/lib/format";

export type OrbPhase =
  | { type: "listing" }
  | { type: "measuring"; measured: number; count: number }
  | { type: "stopped" }
  | { type: "ready" }
  | { type: "clean" };

const radius = 172;
const around = 2 * Math.PI * radius;
const gap = 16;

type Segment = { size: number; stroke: string };

function Arc({
  length,
  start = 0,
  stroke,
}: {
  length: number;
  start?: number;
  stroke: string;
}) {
  return (
    <circle
      cx="180"
      cy="180"
      r={radius}
      fill="none"
      strokeWidth="7"
      strokeLinecap="round"
      className={stroke}
      strokeDasharray={`${length} ${around}`}
      strokeDashoffset={-start}
    />
  );
}

function Ring({ phase, segments }: { phase: OrbPhase; segments: Segment[] }) {
  const parts = segments.filter((segment) => segment.size > 0);
  const total = parts.reduce((sum, part) => sum + part.size, 0);
  const share = (size: number) =>
    (size / total) * (around - parts.length * gap);
  const scanning = phase.type === "listing" || phase.type === "measuring";
  return (
    <svg
      viewBox="0 0 360 360"
      aria-hidden="true"
      className="absolute inset-0 size-full -rotate-90"
    >
      {scanning || total === 0 ? (
        <>
          <Arc length={around} stroke="stroke-muted-foreground/20" />
          {phase.type === "measuring" && phase.measured > 0 && (
            <Arc
              length={(phase.measured / phase.count) * around}
              stroke="stroke-safe"
            />
          )}
        </>
      ) : (
        parts.map((part, index) => (
          <Arc
            key={part.stroke}
            length={share(part.size)}
            start={parts
              .slice(0, index)
              .reduce((sum, each) => sum + share(each.size) + gap, gap / 2)}
            stroke={part.stroke}
          />
        ))
      )}
    </svg>
  );
}

function BigNumber({ value, unit }: { value: string; unit: string }) {
  return (
    <>
      <span className="text-5xl leading-none font-semibold tracking-tighter tabular-nums xl:text-6xl">
        {value}
      </span>
      <span>{unit}</span>
    </>
  );
}

function Face({
  phase,
  total,
  readySize,
}: {
  phase: OrbPhase;
  total: number;
  readySize: number;
}) {
  switch (phase.type) {
    case "listing":
      return <span className="text-xl">Searching…</span>;
    case "measuring":
      return (
        <>
          <span>Measuring</span>
          <BigNumber
            value={`${Math.floor((phase.measured / Math.max(1, phase.count)) * 100)}%`}
            unit={`${formatBytes(total)} so far`}
          />
        </>
      );
    case "ready": {
      const [value, unit] = formatBytes(readySize).split(" ");
      return (
        <>
          <span>Can go without a check</span>
          <BigNumber value={value} unit={unit} />
        </>
      );
    }
    case "clean":
      return <span className="text-xl">Nothing to clean</span>;
    case "stopped":
      return <span className="text-xl">The scan stopped</span>;
  }
}

export function Orb({
  phase,
  segments,
  total,
  readySize,
  onRescan,
}: {
  phase: OrbPhase;
  segments: Segment[];
  total: number;
  readySize: number;
  onRescan: () => void;
}) {
  const scanning = phase.type === "listing" || phase.type === "measuring";
  return (
    <div className="relative grid size-68 place-items-center xl:size-80">
      <Ring phase={phase} segments={segments} />
      <Button
        disabled={scanning}
        data-scanning={scanning || undefined}
        className="orb size-[79%] flex-col gap-1 rounded-full text-sm hover:brightness-105 disabled:opacity-100 xl:text-base"
        onClick={onRescan}
      >
        <Face phase={phase} total={total} readySize={readySize} />
        {scanning ? (
          <span className="sr-only">Rescan</span>
        ) : (
          <span className="mt-2 flex items-center gap-1.5 rounded-full bg-orb-label/90 px-4 py-1.5 text-sm text-orb-label-foreground">
            <RefreshCwIcon />
            Rescan
          </span>
        )}
      </Button>
    </div>
  );
}
