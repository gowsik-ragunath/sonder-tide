import { useCallback, useEffect, useRef, useState } from "react";
import { bridge } from "@/lib/bridge";
import type { RecordingDetail } from "@/lib/contracts";

export function useRecording(id: string | undefined) {
  const [detail, setDetail] = useState<RecordingDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const seqRef = useRef(0);

  const refresh = useCallback(async () => {
    if (!id) return;
    const seq = ++seqRef.current;
    try {
      const next = await bridge.getRecording(id);
      if (seq === seqRef.current) {
        setDetail(next);
        setError(null);
      }
    } catch (reason) {
      if (seq === seqRef.current) {
        setError(reason instanceof Error ? reason.message : "Could not load this recording.");
      }
    } finally {
      if (seq === seqRef.current) setLoading(false);
    }
  }, [id]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    setLoading(true);
    setDetail(null);
    setError(null);
    void refresh();
    void bridge
      .onLibraryChanged((event) => {
        if (disposed) return;
        if (!event.id || event.id === id) void refresh();
      })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [id, refresh]);

  // Events are the primary update path. While a transcript is pending or
  // running, a slow poll also covers a missed event without hammering the IPC.
  const transcriptStatus = detail?.recording.transcriptStatus;
  useEffect(() => {
    if (transcriptStatus !== "pending" && transcriptStatus !== "running") return;
    const timer = window.setInterval(() => void refresh(), 2500);
    return () => window.clearInterval(timer);
  }, [transcriptStatus, refresh]);

  return { detail, setDetail, error, loading, refresh };
}
