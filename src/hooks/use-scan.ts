import { Channel } from "@tauri-apps/api/core";
import { useCallback, useEffect, useReducer, useRef } from "react";
import {
  commands,
  type IconSource,
  type Item,
  type ItemId,
  type ScanEvent,
} from "@/bindings";

export type Measurement =
  | { status: "pending" }
  | { status: "measuring"; size: number; files: number }
  | { status: "done"; size: number; files: number; unreadable: number };

export type Measurements = Record<ItemId, Measurement>;

type ScanState = {
  items: Item[];
  measurements: Measurements;
  scanning: boolean;
  /** True until the engine has listed the items, which includes the search for projects. */
  listing: boolean;
  /** Why the last scan stopped early, or null. */
  error: string | null;
};

type ScanAction =
  | { type: "requested" }
  | { type: "listed"; items: Item[] }
  | { type: "failed"; error: string }
  | { type: "inspected"; items: Item[] }
  | { type: "iconChanged"; id: ItemId; icon: IconSource | null }
  | ScanEvent;

function reduce(state: ScanState, action: ScanAction): ScanState {
  switch (action.type) {
    case "requested":
      return { ...state, scanning: true, listing: true, error: null };
    case "listed":
      return {
        items: action.items,
        measurements: Object.fromEntries(
          action.items.map((item) => [item.id, { status: "pending" }]),
        ),
        scanning: true,
        listing: false,
        error: null,
      };
    case "failed":
      return {
        ...state,
        scanning: false,
        listing: false,
        error: action.error,
      };
    case "inspected": {
      const inspected = new Map(action.items.map((item) => [item.id, item]));
      return {
        ...state,
        items: state.items.map((item) => inspected.get(item.id) ?? item),
      };
    }
    case "iconChanged":
      return {
        ...state,
        items: state.items.map((item) =>
          item.id === action.id ? { ...item, icon: action.icon } : item,
        ),
      };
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

/**
 * Lists every item, then measures it live and checks what the engine
 * checks in the background, such as whether a worktree is safe to delete.
 * Starts on mount; `rescan` runs it again, and a newer scan replaces one
 * still running.
 */
export function useScan() {
  const [state, dispatch] = useReducer(reduce, {
    items: [],
    measurements: {},
    scanning: true,
    listing: true,
    error: null,
  });

  // Numbers each rescan. A scan that a newer one replaced may still send
  // events for a moment; they are dropped so they cannot mix with the new ones.
  const latestScan = useRef(0);

  // Never rejects: a failure ends the scan and lands in `error`, so Rescan works again.
  const rescan = useCallback(async () => {
    const thisScan = ++latestScan.current;
    const isLatest = () => latestScan.current === thisScan;
    dispatch({ type: "requested" });
    try {
      const items = await commands.listItems();
      if (!isLatest()) return;
      dispatch({ type: "listed", items });
      // A failed check leaves the items without verdicts.
      commands
        .inspectItems()
        .then((inspected) => {
          if (isLatest()) dispatch({ type: "inspected", items: inspected });
        })
        .catch(() => {});
      const channel = new Channel<ScanEvent>();
      channel.onmessage = (event) => {
        if (isLatest()) dispatch(event);
      };
      await commands.measureItems(channel);
    } catch (error) {
      if (isLatest()) dispatch({ type: "failed", error: String(error) });
    }
  }, []);

  // Refs survive React's development double mount, so the launch scan runs once.
  const launched = useRef(false);
  useEffect(() => {
    if (launched.current) return;
    launched.current = true;
    void rescan();
  }, [rescan]);

  /** Shows the icon the user picked for an item, as `commands.setIcon` returned it. */
  const changeIcon = useCallback((id: ItemId, icon: IconSource | null) => {
    dispatch({ type: "iconChanged", id, icon });
  }, []);

  return { ...state, rescan, changeIcon };
}

/** The size known so far, while measuring or once done. */
export function knownSize(measurement: Measurement | undefined) {
  return measurement && measurement.status !== "pending" ? measurement.size : 0;
}
