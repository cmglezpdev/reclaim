import { useCallback, useEffect, useRef, useState } from "react";
import {
  commands,
  events,
  type UpdateSnapshot,
  type UpdateState,
} from "@/bindings";

const CONFIRMATION_MS = 5000;

export function useUpdate() {
  const [snapshot, setSnapshot] = useState<UpdateSnapshot | null>(null);
  const [confirmed, setConfirmed] = useState(false);
  const manual = useRef(false);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    let timer: number | undefined;
    // An event can arrive before `getUpdate` answers, and is newer.
    let latest: UpdateState | null = null;

    async function follow() {
      const off = await events.updateChanged.listen(({ payload }) => {
        latest = payload;
        setSnapshot((current) => current && { ...current, state: payload });
        if (payload.kind === "checking") return;

        window.clearTimeout(timer);
        const upToDate = manual.current && payload.kind === "idle";
        manual.current = false;
        setConfirmed(upToDate);
        if (upToDate) {
          timer = window.setTimeout(() => setConfirmed(false), CONFIRMATION_MS);
        }
      });
      if (!active) return off();
      unlisten = off;

      const reply = await commands.getUpdate();
      if (active) {
        setSnapshot(
          (current) => current ?? { ...reply, state: latest ?? reply.state },
        );
      }
    }

    void follow();
    return () => {
      active = false;
      window.clearTimeout(timer);
      unlisten?.();
    };
  }, []);

  const check = useCallback(() => {
    manual.current = true;
    setConfirmed(false);
    void commands.checkForUpdate();
  }, []);

  const install = useCallback(() => {
    void commands.installUpdate();
  }, []);

  return { snapshot, confirmed, check, install };
}
