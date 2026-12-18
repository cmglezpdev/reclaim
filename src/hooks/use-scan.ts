import { Channel } from "@tauri-apps/api/core";
import {
  type Dispatch,
  useCallback,
  useEffect,
  useReducer,
  useRef,
} from "react";
import {
  commands,
  type IconSource,
  type Item,
  type ItemId,
  type ScanEvent,
  type Snapshot,
  type Timestamp,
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
  scannedAt: Timestamp | null;
};

type ScanAction =
  | { type: "requested" }
  | { type: "restored"; snapshot: Snapshot }
  | { type: "listed"; items: Item[] }
  | { type: "failed"; error: string }
  | { type: "inspected"; items: Item[] }
  | { type: "iconChanged"; id: ItemId; icon: IconSource | null }
  | ScanEvent;

function reduce(state: ScanState, action: ScanAction): ScanState {
  switch (action.type) {
    case "requested":
      return { ...state, scanning: true, listing: true, error: null };
    case "restored":
      return {
        items: action.snapshot.items,
        measurements: Object.fromEntries(
          action.snapshot.sizes.map(({ id, size, files, unreadable }) => [
            id,
            { status: "done", size, files, unreadable },
          ]),
        ),
        scanning: false,
        listing: false,
        error: null,
        scannedAt: action.snapshot.takenAt,
      };
    case "listed":
      return {
        ...state,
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
      return {
        ...state,
        scanning: false,
        scannedAt: Math.floor(Date.now() / 1000),
      };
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

function nextScan(latest: { current: number }) {
  const thisScan = ++latest.current;
  return () => latest.current === thisScan;
}

function inspect(dispatch: Dispatch<ScanAction>, isLatest: () => boolean) {
  // A failed check leaves the items without verdicts.
  commands
    .inspectItems()
    .then((inspected) => {
      if (isLatest()) dispatch({ type: "inspected", items: inspected });
    })
    .catch(() => {});
}

/**
 * Lists every item, then measures it live and checks what the engine
 * checks in the background. On mount it shows the last scan the engine
 * kept, and scans again only without one or when it is from an earlier
 * day, also when the window comes back into focus on a new day; `rescan`
 * scans again, and a newer scan replaces one still running.
 */
export function useScan() {
  const [state, dispatch] = useReducer(reduce, {
    items: [],
    measurements: {},
    scanning: true,
    listing: true,
    error: null,
    scannedAt: null,
  });

  // Numbers each rescan. A scan that a newer one replaced may still send
  // events for a moment; they are dropped so they cannot mix with the new ones.
  const latestScan = useRef(0);

  // Never rejects: a failure ends the scan and lands in `error`, so Rescan works again.
  const rescan = useCallback(async () => {
    const isLatest = nextScan(latestScan);
    dispatch({ type: "requested" });
    try {
      const items = await commands.listItems();
      if (!isLatest()) return;
      dispatch({ type: "listed", items });
      inspect(dispatch, isLatest);
      const channel = new Channel<ScanEvent>();
      channel.onmessage = (event) => {
        if (isLatest()) dispatch(event);
      };
      await commands.measureItems(channel);
    } catch (error) {
      if (isLatest()) dispatch({ type: "failed", error: String(error) });
    }
  }, []);

  // Refs survive React's development double mount, so the launch runs once.
  const launched = useRef(false);
  useEffect(() => {
    if (launched.current) return;
    launched.current = true;
    void (async () => {
      const last = await commands.lastScan().catch(() => null);
      if (last?.snapshot)
        dispatch({ type: "restored", snapshot: last.snapshot });
      if (!last?.snapshot || last.stale) return rescan();
      inspect(dispatch, nextScan(latestScan));
    })();
  }, [rescan]);

  // Reclaim left open overnight scans again when the user comes back to it
  // on a new day, as a launch would. A check still waiting when a scan
  // starts is dropped, so it never replaces that scan.
  useEffect(() => {
    if (state.scanning) return;
    let waiting = true;
    let asking = false;
    const check = () => {
      if (asking || document.visibilityState !== "visible") return;
      asking = true;
      commands
        .lastScan()
        .then((last) => {
          if (waiting && last.stale) void rescan();
        })
        .catch(() => {})
        .finally(() => {
          asking = false;
        });
    };
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", check);
    return () => {
      waiting = false;
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", check);
    };
  }, [state.scanning, rescan]);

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
