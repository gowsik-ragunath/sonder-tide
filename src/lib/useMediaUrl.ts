import { useEffect, useState } from "react";
import { bridge } from "@/lib/bridge";
import type { MediaAsset } from "@/lib/contracts";

/**
 * Resolve a token-protected local media URL. Returns null while loading or
 * when the asset does not exist.
 */
export function useMediaUrl(
  recordingId: string | null | undefined,
  asset: MediaAsset,
  enabled = true,
): string | null {
  const [url, setUrl] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    if (!recordingId || !enabled) {
      setUrl(null);
      return;
    }
    setUrl(null);
    bridge
      .getMediaUrl(recordingId, asset)
      .then((value) => {
        if (!cancelled) setUrl(value);
      })
      .catch(() => {
        if (!cancelled) setUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [recordingId, asset, enabled]);

  return url;
}
