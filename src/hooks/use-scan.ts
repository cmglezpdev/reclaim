import { Channel } from "@tauri-apps/api/core";
import { useCallback, useEffect, useReducer, useRef } from "react";
import { commands, type Item, type ItemId, type ScanEvent } from "@/bindings";

export type Measurement =
  | { status: "pending" }
  | { status: "measuring"; size: number; files: number }
  | { status: "done"; size: number; files: number; unreadable: number };

export type Measurements = Record<ItemId, Measurement>;

type ScanState = {
  items: Item[];
  measurements: Measurements;
  scanning: boolean;
  /** Why the last scan stopped early, or null. */
  error: string | null;
};

type ScanAction =
  | { type: "requested" }
  | { type: "listed"; items: Item[] }
  | { type: "failed"; error: string }
  | ScanEvent;

function reduce(state: ScanState, action: ScanAction): ScanState {
  switch (action.type) {
    case "requested":
      return { ...state, scanning: true, error: null };
    case "listed":
      return {
        items: action.items,
        measurements: Object.fromEntries(
          action.items.map((item) => [item.id, { status: "pending" }]),
        ),
        scanning: true,
        error: null,
      };
    case "failed":
      return { ...state, scanning: false, error: action.error };
    case "progress":
      return withMeasurement(state, action.id, {
        status: "measuring",
        size: action.size,
        files: action.files,
      });
    case "measured":
      return withMeasurement(state, action.id, {
        status: "done",
        size: action.size,
        files: action.files,
        unreadable: action.unreadable,
      });
    case "finished":
      return { ...state, scanning: false };
  }
}

function withMeasurement(
  state: ScanState,
  id: ItemId,
  measurement: Measurement,
): ScanState {
  return {
    ...state,
    measurements: { ...state.measurements, [id]: measurement },
  };
}

/** Lists every item and measures it, live. Starts on mount; `rescan` runs it again. */
export function useScan() {
  const [state, dispatch] = useReducer(reduce, {
    items: [],
    measurements: {},
    scanning: true,
    error: null,
  });

  // Never rejects: a failure ends the scan and lands in `error`, so Rescan works again.
  const rescan = useCallback(async () => {
    dispatch({ type: "requested" });
    try {
      dispatch({ type: "listed", items: await commands.listItems() });
      const channel = new Channel<ScanEvent>();
      channel.onmessage = dispatch;
      await commands.measureItems(channel);
    } catch (error) {
      dispatch({ type: "failed", error: String(error) });
    }
  }, []);

  // Refs survive React's development double mount, so the launch scan runs once.
  const launched = useRef(false);
  useEffect(() => {
    if (launched.current) return;
    launched.current = true;
    void rescan();
  }, [rescan]);

  return { ...state, rescan };
}

/** The size known so far, while measuring or once done. */
export function knownSize(measurement: Measurement | undefined) {
  return measurement && measurement.status !== "pending" ? measurement.size : 0;
}
