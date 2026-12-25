import { useEffect, useRef } from "react";
import type { RecordingConfig } from "@/lib/contracts";
import { isMockUrl } from "@/lib/bridge";
import { startMockPreview } from "./mockPreview";

interface PreviewCanvasProps {
  previewUrl: string | null;
  mockConfig: RecordingConfig;
  onFrame: () => void;
}

/**
 * Draws either the native preview stream (binary JPEG frames over a local
 * WebSocket) or the browser-only mock scene. The canvas is always 16:9 and
 * exactly fills the stage card.
 */
export function PreviewCanvas({ previewUrl, mockConfig, onFrame }: PreviewCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const frameCallback = useRef(onFrame);
  frameCallback.current = onFrame;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !previewUrl) return;

    const ctx = canvas.getContext("2d");
    if (ctx) {
      ctx.fillStyle = "#03100b";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
    }

    if (isMockUrl(previewUrl)) {
      // The mock painter owns canvas sizing while previewing.
      return startMockPreview(canvas, mockConfig, () => frameCallback.current());
    }

    let disposed = false;
    let firstFrame = true;
    const socket = new WebSocket(previewUrl);
    socket.binaryType = "blob";

    socket.onmessage = (event) => {
      if (disposed) return;
      const draw = async () => {
        try {
          const bitmap = await createImageBitmap(event.data as Blob);
          if (disposed) {
            bitmap.close();
            return;
          }
          const target = canvasRef.current;
          if (!target) {
            bitmap.close();
            return;
          }
          if (target.width !== bitmap.width || target.height !== bitmap.height) {
            target.width = bitmap.width;
            target.height = bitmap.height;
          }
          const targetCtx = target.getContext("2d");
          targetCtx?.drawImage(bitmap, 0, 0);
          bitmap.close();
          if (firstFrame) {
            firstFrame = false;
            frameCallback.current();
          }
        } catch {
          // A dropped or malformed preview frame is harmless; the next one
          // replaces it. Recording never depends on the preview socket.
        }
      };
      void draw();
    };

    return () => {
      disposed = true;
      socket.onmessage = null;
      socket.onclose = null;
      socket.onerror = null;
      socket.close();
    };
  }, [previewUrl, mockConfig]);

  return (
    <canvas
      ref={canvasRef}
      width={1280}
      height={720}
      aria-label="Live recording preview"
      className="absolute inset-0 h-full w-full"
    />
  );
}
