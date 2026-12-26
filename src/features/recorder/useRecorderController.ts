import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { bridge } from "@/lib/bridge";
import type {
  DeviceLists,
  EngineStatus,
  RecordingConfig,
} from "@/lib/contracts";
import { sleep } from "@/lib/format";
import { loadTranscriptionLanguage, saveTranscriptionLanguage } from "@/lib/preferences";

export type RecorderPhase =
  | "idle"
  | "preparing"
  | "preview"
  | "arming"
  | "recording"
  | "stopping"
  | "error";

const EMPTY_CONFIG: RecordingConfig = {
  useDemo: false,
  screenSource: null,
  cameraSource: null,
  microphoneSource: null,
  resolution: "1080p",
  quality: "balanced",
  pipCorner: "bottomRight",
  detection: false,
  transcriptionLanguage: "auto",
  screenCaptureMode: "display",
};

function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Something went wrong. Please try again.";
}

function defaultsFor(devices: DeviceLists): RecordingConfig {
  const screen = devices.screens[0]?.id ?? null;
  const camera = screen ? null : (devices.cameras[0]?.id ?? null);
  const microphone = devices.microphones[0]?.id ?? null;
  return {
    ...EMPTY_CONFIG,
    screenSource: screen,
    cameraSource: camera,
    microphoneSource: microphone,
    transcriptionLanguage: loadTranscriptionLanguage(),
  };
}

export function useRecorderController() {
  const navigate = useNavigate();

  const [devices, setDevices] = useState<DeviceLists | null>(null);
  const [devicesError, setDevicesError] = useState<string | null>(null);
  const [config, setConfigState] = useState<RecordingConfig>(() => ({
    ...EMPTY_CONFIG,
    transcriptionLanguage: loadTranscriptionLanguage(),
  }));
  const [phase, setPhaseState] = useState<RecorderPhase>("idle");
  const [sessionId, setSessionIdState] = useState<string | null>(null);
  const [previewUrl, setPreviewUrlState] = useState<string | null>(null);
  const [status, setStatusState] = useState<EngineStatus | null>(null);
  const [error, setErrorState] = useState<string | null>(null);
  const [hasPreviewFrame, setHasPreviewFrame] = useState(false);
  const [recordingId, setRecordingId] = useState<string | null>(null);

  const configRef = useRef(config);
  const phaseRef = useRef(phase);
  const sessionIdRef = useRef<string | null>(null);
  const statusRef = useRef<EngineStatus | null>(null);

  const setPhase = (next: RecorderPhase) => {
    phaseRef.current = next;
    setPhaseState(next);
  };
  const setError = (next: string | null) => {
    setErrorState(next);
  };
  const applyConfig = (next: RecordingConfig) => {
    configRef.current = next;
    setConfigState(next);
  };
  const setSession = (nextSessionId: string | null, nextPreviewUrl: string | null) => {
    sessionIdRef.current = nextSessionId;
    setSessionIdState(nextSessionId);
    setPreviewUrlState(nextPreviewUrl);
    if (!nextSessionId) {
      setHasPreviewFrame(false);
      setRecordingId(null);
    }
  };
  const clearSession = () => {
    setSession(null, null);
    statusRef.current = null;
    setStatusState(null);
  };

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    bridge
      .getDevices()
      .then((list) => {
        if (disposed) return;
        setDevices(list);
        applyConfig(defaultsFor(list));
      })
      .catch((reason: unknown) => {
        if (!disposed) setDevicesError(errorMessage(reason));
      });

    void bridge
      .onEngineStatus((incoming) => {
        if (disposed) return;
        statusRef.current = incoming;
        setStatusState(incoming);
        if (incoming.sessionId !== sessionIdRef.current) return;

        if (incoming.phase === "recording") {
          const current = phaseRef.current;
          if (current === "arming" || current === "preview" || current === "recording") {
            setPhase("recording");
            if (incoming.recordingId) setRecordingId(incoming.recordingId);
          }
        }
        if (incoming.phase === "error") {
          const current = phaseRef.current;
          if (current === "arming" || current === "preview" || current === "recording") {
            setError(incoming.message ?? "The capture pipeline stopped unexpectedly.");
            if (current === "recording") setPhase("error");
          }
        }
      })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      });

    return () => {
      disposed = true;
      unlisten?.();
      // Leaving the page must never leave a capture session orphaned. If a
      // recording is live, save it in the background instead of cancelling.
      const sid = sessionIdRef.current;
      const currentPhase = phaseRef.current;
      if (sid) {
        if (currentPhase === "recording") {
          void bridge
            .stopRecording(sid, configRef.current.transcriptionLanguage)
            .catch(() => undefined);
        } else if (currentPhase !== "stopping") {
          void bridge.cancelPreview(sid).catch(() => undefined);
        }
      }
    };
  }, []);

  const refreshDevices = async (): Promise<DeviceLists | null> => {
    try {
      const list = await bridge.getDevices();
      setDevices(list);
      setDevicesError(null);
      return list;
    } catch (reason) {
      setDevicesError(errorMessage(reason));
      return null;
    }
  };

  const updateConfig = (patch: Partial<RecordingConfig>) => {
    const current = phaseRef.current;
    if (current === "preparing" || current === "arming" || current === "recording" || current === "stopping") {
      return;
    }
    const next = { ...configRef.current, ...patch };
    applyConfig(next);
    if (patch.transcriptionLanguage) saveTranscriptionLanguage(patch.transcriptionLanguage);
    // Language only affects the final transcription pass, not capture setup.
    if (Object.keys(patch).length === 1 && patch.transcriptionLanguage !== undefined) return;
    setError(null);
    if (phaseRef.current !== "idle") setPhase("idle");

    const sid = sessionIdRef.current;
    if (sid) {
      clearSession();
      void bridge.cancelPreview(sid).catch(() => undefined);
    }
  };

  const stopPreview = async () => {
    const current = phaseRef.current;
    if (current !== "preview" && current !== "error") return;
    const sid = sessionIdRef.current;
    clearSession();
    setError(null);
    setPhase("idle");
    if (sid) {
      try {
        await bridge.cancelPreview(sid);
      } catch {
        /* Ending a preview is best-effort. */
      }
    }
  };

  const startPreview = async () => {
    const current = phaseRef.current;
    if (current === "preparing" || current === "arming" || current === "recording" || current === "stopping") {
      return;
    }
    const active = configRef.current;
    if (!active.screenSource && !active.cameraSource) {
      setError("Choose a screen or a camera before previewing.");
      setPhase("error");
      return;
    }

    const previous = sessionIdRef.current;
    if (previous) {
      clearSession();
      void bridge.cancelPreview(previous).catch(() => undefined);
    }
    setError(null);
    setPhase("preparing");
    try {
      const info = await bridge.preparePreview(configRef.current);
      if (phaseRef.current !== "preparing") {
        void bridge.cancelPreview(info.sessionId).catch(() => undefined);
        return;
      }
      setSession(info.sessionId, info.previewUrl);
      setPhase("preview");
    } catch (reason) {
      setError(errorMessage(reason));
      setPhase("error");
    }
  };

  const waitForReady = async (
    sid: string,
    snapshot: RecordingConfig,
    timeoutMs = 90_000,
  ) => {
    const started = Date.now();
    while (Date.now() - started < timeoutMs) {
      if (sessionIdRef.current !== sid || phaseRef.current === "idle") {
        throw new Error("Preview was cancelled.");
      }
      const current = statusRef.current;
      if (current && current.sessionId === sid) {
        if (current.phase === "error") {
          throw new Error(current.message ?? "The capture engine stopped.");
        }
        const needsScreen = Boolean(snapshot.screenSource);
        const needsCamera = Boolean(snapshot.cameraSource);
        const ready =
          (!needsScreen || current.screenReady) && (!needsCamera || current.cameraReady);
        if (ready) return;
        if (current.message) throw new Error(current.message);
      }
      await sleep(60);
    }
    throw new Error(
      "Timed out waiting for the selected sources. Check system permissions and try again.",
    );
  };

  const beginFromSession = async (sid: string) => {
    try {
      await waitForReady(sid, configRef.current);
      if (sessionIdRef.current !== sid) return;
      const recording = await bridge.beginRecording(sid);
      if (sessionIdRef.current !== sid) return;
      setRecordingId(recording.id);
      setPhase("recording");
    } catch (reason) {
      if (sessionIdRef.current === sid) {
        setError(errorMessage(reason));
        if (phaseRef.current !== "recording") setPhase("preview");
      }
    }
  };

  const stopRecording = async () => {
    const sid = sessionIdRef.current;
    if (!sid || phaseRef.current !== "recording") return;
    setError(null);
    setPhase("stopping");
    try {
      const recording = await bridge.stopRecording(sid, configRef.current.transcriptionLanguage);
      clearSession();
      setPhase("idle");
      navigate(`/recordings/${recording.id}`);
    } catch (reason) {
      setError(errorMessage(reason));
      setPhase(sessionIdRef.current ? "preview" : "error");
    }
  };

  const record = async () => {
    const current = phaseRef.current;
    if (current === "recording") {
      await stopRecording();
      return;
    }
    if (current === "preparing" || current === "arming" || current === "stopping") {
      return;
    }

    if (current === "preview" && sessionIdRef.current) {
      setError(null);
      setPhase("arming");
      await beginFromSession(sessionIdRef.current);
      return;
    }

    const active = configRef.current;
    if (!active.screenSource && !active.cameraSource) {
      setError("Choose a screen or a camera before recording.");
      setPhase("error");
      return;
    }

    const previous = sessionIdRef.current;
    if (previous) {
      clearSession();
      void bridge.cancelPreview(previous).catch(() => undefined);
    }
    setError(null);
    setPhase("preparing");

    try {
      const info = await bridge.preparePreview(configRef.current);
      if (phaseRef.current !== "preparing") {
        void bridge.cancelPreview(info.sessionId).catch(() => undefined);
        return;
      }
      setSession(info.sessionId, info.previewUrl);
      setPhase("arming");
      await beginFromSession(info.sessionId);
    } catch (reason) {
      const sid = sessionIdRef.current;
      clearSession();
      if (sid) void bridge.cancelPreview(sid).catch(() => undefined);
      setError(errorMessage(reason));
      setPhase("error");
    }
  };

  const onPreviewFrame = useCallback(() => {
    setHasPreviewFrame(true);
  }, []);

  const previewActive = phase === "preview" || phase === "arming" || phase === "recording" || phase === "stopping";
  const busy = phase === "preparing" || phase === "arming" || phase === "stopping";
  const configuringAllowed =
    phase === "idle" || phase === "preview" || phase === "error";
  const hasVideo = Boolean(config.screenSource || config.cameraSource);

  return {
    devices,
    devicesError,
    config,
    phase,
    sessionId,
    previewUrl,
    status,
    error,
    hasPreviewFrame,
    recordingId,
    previewActive,
    busy,
    configuringAllowed,
    hasVideo,
    refreshDevices,
    updateConfig,
    startPreview,
    stopPreview,
    record,
    onPreviewFrame,
  };
}

export type RecorderController = ReturnType<typeof useRecorderController>;
