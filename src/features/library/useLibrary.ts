import { useCallback, useEffect, useRef, useState } from "react";
import { bridge } from "@/lib/bridge";
import type { Recording } from "@/lib/contracts";

export function useLibrary() {
  const [recordings, setRecordings] = useState<Recording[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refreshSeq = useRef(0);

  const refresh = useCallback(async () => {
    const seq = ++refreshSeq.current;
    try {
      const list = await bridge.listRecordings();
      if (seq === refreshSeq.current) {
        setRecordings(list);
        setError(null);
      }
    } catch (reason) {
      if (seq === refreshSeq.current) {
        setError(reason instanceof Error ? reason.message : "Could not load the library.");
        setRecordings((current) => current ?? []);
      }
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void refresh();
    void bridge
      .onLibraryChanged(() => {
        if (!disposed) void refresh();
      })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      });
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => {
      disposed = true;
      window.removeEventListener("focus", onFocus);
      unlisten?.();
    };
  }, [refresh]);

  return { recordings, setRecordings, error, refresh, loading: recordings === null };
}
