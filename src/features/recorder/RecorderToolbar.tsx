import { useEffect, useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Camera,
  Check,
  ChevronDown,
  FlaskConical,
  Frame,
  Languages,
  Mic,
  Monitor,
  RefreshCw,
  SlidersHorizontal,
} from "lucide-react";
import type {
  DeviceLists,
  PipCorner,
  Quality,
  RecordingConfig,
  Resolution,
  ScreenCaptureMode,
  TranscriptionLanguage,
} from "@/lib/contracts";
import { cn } from "@/lib/format";
import { TRANSCRIPTION_LANGUAGES } from "@/lib/preferences";
import { Switch } from "@/components/ui/Switch";
import type { RecorderController } from "./useRecorderController";

type PopoverKey = "screen" | "camera" | "mic" | "layout" | "quality" | "language" | null;

interface ToolbarProps {
  controller: RecorderController;
  devices: DeviceLists | null;
}

const popoverMotion = {
  initial: { opacity: 0, y: 10, scale: 0.97 },
  animate: { opacity: 1, y: 0, scale: 1 },
  exit: { opacity: 0, y: 6, scale: 0.98 },
  transition: { type: "spring" as const, stiffness: 420, damping: 32 },
};

export function RecorderToolbar({ controller, devices }: ToolbarProps) {
  const { config, phase, configuringAllowed, status } = controller;
  const [open, setOpen] = useState<PopoverKey>(null);
  const locked =
    !configuringAllowed || phase === "preparing" || phase === "arming" || phase === "recording" || phase === "stopping";

  useEffect(() => {
    if (locked) setOpen(null);
  }, [locked]);

  const toggle = (key: Exclude<PopoverKey, null>) => {
    if (locked) return;
    setOpen((current) => (current === key ? null : key));
  };
  const close = () => setOpen(null);
  const update = (patch: Partial<RecordingConfig>) => controller.updateConfig(patch);

  const demoActive = config.useDemo;
  const both = Boolean(config.screenSource && config.cameraSource);
  const message = controller.error ?? status?.message ?? null;
  const cameras = devices?.cameras ?? [];
  const noCameras = !demoActive && devices !== null && cameras.length === 0;

  // If a camera disappears (or was never usable), never leave a stale camera
  // id selected: that would make the next preview fail again.
  useEffect(() => {
    if (devices && cameras.length === 0 && config.cameraSource) {
      update({ cameraSource: null });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [devices, config.cameraSource]);

  return (
    <div className="relative z-40 flex flex-col items-center">
      <AnimatePresence>
        {message && (
          <motion.div
            key={message}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 4 }}
            className="pointer-events-none absolute -top-11 left-1/2 z-50 w-max max-w-[min(620px,80vw)] -translate-x-1/2"
          >
            <div className="flex items-center gap-2 rounded-full border border-coral-400/25 bg-ink-950/85 px-3.5 py-1.5 text-[12px] leading-snug text-cream-100 shadow-pill backdrop-blur-md">
              <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-coral-400" />
              <span className="line-clamp-1">{message}</span>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      <div
        role="toolbar"
        aria-label="Recording setup"
        className={cn(
          "glass-pill relative flex items-center gap-0.5 rounded-[22px] px-1.5 py-1.5 transition-opacity duration-200",
          locked && "opacity-[0.55]",
        )}
      >
        <ToolbarButton
          icon={<Monitor size={17} strokeWidth={1.9} />}
          label="Screen"
          active={Boolean(config.screenSource)}
          expanded={open === "screen"}
          disabled={locked}
          onClick={() => toggle("screen")}
        />
        <ToolbarButton
          icon={<Camera size={17} strokeWidth={1.9} />}
          label="Camera"
          active={Boolean(config.cameraSource)}
          expanded={open === "camera"}
          disabled={locked}
          onClick={() => {
            if (open !== "camera") void controller.refreshDevices();
            toggle("camera");
          }}
        />
        <ToolbarButton
          icon={<Mic size={17} strokeWidth={1.9} />}
          label="Mic"
          active={Boolean(config.microphoneSource)}
          expanded={open === "mic"}
          disabled={locked}
          onClick={() => toggle("mic")}
        />
        <Divider />
        <ToolbarButton
          icon={<Frame size={17} strokeWidth={1.9} />}
          label="Layout"
          active={both}
          expanded={open === "layout"}
          disabled={locked}
          onClick={() => toggle("layout")}
        />
        <ToolbarButton
          icon={<SlidersHorizontal size={17} strokeWidth={1.9} />}
          label="Quality"
          expanded={open === "quality"}
          disabled={locked}
          onClick={() => toggle("quality")}
        />
        <ToolbarButton
          icon={<Languages size={17} strokeWidth={1.9} />}
          label="Language"
          active={config.transcriptionLanguage !== "auto"}
          expanded={open === "language"}
          disabled={locked}
          onClick={() => toggle("language")}
        />
        <Divider />
        <ToolbarButton
          icon={<FlaskConical size={17} strokeWidth={1.9} />}
          label="Test"
          active={demoActive}
          title="Use generated test sources instead of hardware"
          disabled={locked}
          onClick={() => update({ useDemo: !demoActive })}
        />

        <AnimatePresence>
          {open === "screen" && (
            <Popover onClose={close} title="Screen">
              <SourcePopoverRow
                title="Capture display"
                description="Record what is on screen in the selected layout."
                checked={Boolean(config.screenSource)}
                onChange={(checked) => {
                  const id =
                    devices?.screens.find((screen) => screen.id === config.screenSource)?.id ??
                    devices?.screens[0]?.id ??
                    "display";
                  update({ screenSource: checked ? id : null });
                }}
              />
              <div className="mt-4">
                <FieldLabel>Capture area</FieldLabel>
                <Segmented
                  value={config.screenCaptureMode}
                  options={[
                    { value: "display", label: "Whole screen" },
                    { value: "window", label: "Single window" },
                  ]}
                  onChange={(value) =>
                    update({ screenCaptureMode: value as ScreenCaptureMode })
                  }
                />
              </div>
              {config.screenCaptureMode === "display" ? (
                <DeviceSelect
                  label="Display"
                  value={config.screenSource}
                  placeholder="Choose a display"
                  options={devices?.screens ?? []}
                  disabled={!config.screenSource || demoActive}
                  onChange={(value) => update({ screenSource: value })}
                />
              ) : (
                <Hint>
                  On Wayland, the system screen-sharing picker opens when preview starts so you
                  can choose one window. Other platforms capture the selected display for now.
                </Hint>
              )}
              {devices?.screenHint && <Hint>{devices.screenHint}</Hint>}
              {demoActive && <DemoNote />}
            </Popover>
          )}

          {open === "camera" && (
            <Popover onClose={close} title="Camera" className="w-[292px]">
              <SourcePopoverRow
                title="Camera overlay"
                description={
                  noCameras
                    ? "No usable camera is detected."
                    : "Add a camera bubble, or make the camera the whole frame."
                }
                checked={Boolean(config.cameraSource)}
                disabled={noCameras}
                onChange={(checked) => {
                  const id = config.cameraSource ?? cameras[0]?.id;
                  if (!id) return;
                  update({ cameraSource: checked ? id : null });
                }}
              />
              <DeviceSelect
                label="Camera"
                value={config.cameraSource}
                placeholder="Choose a camera"
                options={cameras}
                emptyLabel="No usable cameras found."
                disabled={!config.cameraSource || demoActive}
                onChange={(value) => update({ cameraSource: value })}
              />
              {noCameras && (
                <div className="mt-3.5 rounded-2xl border border-amber-300/15 bg-amber-300/[0.06] px-3 py-2.5 text-[11.5px] leading-relaxed text-cream-100/65">
                  Connect a webcam, close any app using it, or start a virtual camera source,
                  then rescan. On Linux, output-only loopback nodes are ignored.
                  <button
                    type="button"
                    onClick={() => void controller.refreshDevices()}
                    className="focus-ring mt-2.5 flex h-8 w-full items-center justify-center gap-1.5 rounded-full border border-white/10 bg-white/[0.04] text-[11.5px] font-medium text-cream-50 transition-colors hover:bg-white/[0.08]"
                  >
                    <RefreshCw size={12} />
                    Rescan cameras
                  </button>
                </div>
              )}
              {!config.screenSource && config.cameraSource && (
                <Hint>With no screen selected, the camera fills the whole stage.</Hint>
              )}
              {demoActive && <DemoNote />}
            </Popover>
          )}

          {open === "mic" && (
            <Popover onClose={close} title="Microphone" className="w-[292px]">
              <SourcePopoverRow
                title="Record voice"
                description="Captured as one mono track for transcription."
                checked={Boolean(config.microphoneSource)}
                onChange={(checked) => {
                  const id = config.microphoneSource ?? devices?.microphones[0]?.id ?? "0";
                  update({ microphoneSource: checked ? id : null });
                }}
              />
              <DeviceSelect
                label="Input"
                value={config.microphoneSource}
                placeholder="Choose a microphone"
                options={devices?.microphones ?? []}
                emptyLabel="No microphones were found."
                disabled={!config.microphoneSource || demoActive}
                onChange={(value) => update({ microphoneSource: value })}
              />
              <Hint>
                Microphone only. System and desktop audio are not captured. Without a mic, video is
                saved without transcription.
              </Hint>
              {demoActive && <DemoNote />}
            </Popover>
          )}

          {open === "layout" && (
            <Popover onClose={close} title="Layout" className="w-[300px]">
              <p className="text-[13px] leading-relaxed text-cream-200/65">
                With screen and camera both on, the camera sits in a rounded picture-in-picture
                bubble. Choose its corner.
              </p>
              <div className="mt-4 grid grid-cols-2 gap-2" role="group" aria-label="Camera bubble corner">
                {(
                  [
                    ["topLeft", "Top left"],
                    ["topRight", "Top right"],
                    ["bottomLeft", "Bottom left"],
                    ["bottomRight", "Bottom right"],
                  ] as Array<[PipCorner, string]>
                ).map(([value, label]) => (
                  <CornerOption
                    key={value}
                    corner={value}
                    label={label}
                    selected={config.pipCorner === value}
                    onSelect={() => update({ pipCorner: value })}
                  />
                ))}
              </div>
              {!both && (
                <Hint>
                  Turn on both Screen and Camera to see the picture-in-picture bubble in action.
                </Hint>
              )}
            </Popover>
          )}

          {open === "quality" && (
            <Popover onClose={close} title="Quality" className="w-[316px]">
              <FieldLabel>Capture size</FieldLabel>
              <Segmented
                value={config.resolution}
                options={[
                  { value: "720p", label: "720p", note: "Lighter" },
                  { value: "1080p", label: "1080p", note: "Sharper" },
                ]}
                onChange={(value) => update({ resolution: value as Resolution })}
              />
              <div className="mt-4">
                <FieldLabel>Encode quality</FieldLabel>
                <Segmented
                  value={config.quality}
                  options={[
                    { value: "compact", label: "Compact" },
                    { value: "balanced", label: "Balanced" },
                    { value: "high", label: "High" },
                  ]}
                  onChange={(value) => update({ quality: value as Quality })}
                />
              </div>
              <div className="mt-4 rounded-2xl border border-white/[0.07] bg-black/15 px-3.5 py-3 text-[12px] leading-relaxed text-cream-200/60">
                MP4 with H.264 video and AAC audio, encoded while you record. Output is 24 fps;
                choose the spoken language in the Language menu for faster captions.
              </div>
            </Popover>
          )}

          {open === "language" && (
            <Popover onClose={close} title="Transcription" className="w-[292px]">
              <DeviceSelect
                label="Spoken language"
                value={config.transcriptionLanguage}
                options={TRANSCRIPTION_LANGUAGES}
                placeholder="Auto detect"
                onChange={(value) =>
                  update({ transcriptionLanguage: value as TranscriptionLanguage })
                }
              />
              <Hint>
                Auto detect works for any language but runs an extra detection pass. Pick the
                language you speak to skip it and finish captions faster.
              </Hint>
            </Popover>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
}

function ToolbarButton({
  icon,
  label,
  active,
  expanded,
  disabled,
  onClick,
  title,
}: {
  icon: ReactNode;
  label: string;
  active?: boolean;
  expanded?: boolean;
  disabled?: boolean;
  onClick: () => void;
  title?: string;
}) {
  return (
    <button
      type="button"
      title={title}
      aria-pressed={expanded === undefined ? active : undefined}
      aria-expanded={expanded}
      aria-haspopup={expanded === undefined ? undefined : "dialog"}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        "focus-ring group relative flex h-[50px] min-w-[58px] flex-col items-center justify-center gap-1 rounded-[16px] px-2.5 transition-colors duration-150 disabled:cursor-default",
        expanded
          ? "bg-cream-50/[0.11] text-cream-50"
          : "text-cream-100/58 hover:bg-white/[0.06] hover:text-cream-50",
        active && "text-cream-50",
      )}
    >
      <span className="relative flex h-[18px] items-center justify-center">
        {icon}
        {active && (
          <span className="absolute -right-2 -top-1 h-1.5 w-1.5 rounded-full bg-cream-100 shadow-[0_0_0_2px_rgba(4,18,13,0.92)]" />
        )}
      </span>
      <span className="text-[9px] font-semibold uppercase leading-none tracking-[0.13em] opacity-80">
        {label}
      </span>
    </button>
  );
}

function Divider() {
  return <span className="mx-0.5 h-6 w-px shrink-0 bg-white/[0.08]" aria-hidden="true" />;
}

function Popover({
  title,
  children,
  onClose,
  className,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  className?: string;
}) {
  return (
    <>
      <button
        type="button"
        tabIndex={-1}
        aria-label="Close options"
        className="fixed inset-0 z-30 cursor-default bg-transparent"
        onClick={onClose}
      />
      <motion.div
        role="dialog"
        aria-label={`${title} options`}
        {...popoverMotion}
        className={cn(
          "popover-panel absolute bottom-[calc(100%+14px)] left-1/2 z-40 w-[310px] origin-bottom -translate-x-1/2 rounded-[24px] p-4",
          className,
        )}
      >
        <div className="mb-3 flex items-center justify-between">
          <span className="micro-label text-[10px] text-cream-100/50">{title}</span>
          <span className="h-1 w-1 rounded-full bg-cream-100/25" />
        </div>
        {children}
      </motion.div>
    </>
  );
}

function SourcePopoverRow({
  title,
  description,
  checked,
  onChange,
  disabled,
}: {
  title: string;
  description: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <div className={cn("flex items-start justify-between gap-4", disabled && "opacity-70")}>
      <div>
        <div className="text-[14px] font-medium tracking-[-0.01em] text-cream-50">{title}</div>
        <p className="mt-1 text-[12px] leading-relaxed text-cream-200/55">{description}</p>
      </div>
      <Switch checked={checked} disabled={disabled} onChange={onChange} label={title} />
    </div>
  );
}

function DeviceSelect({
  label,
  value,
  options,
  onChange,
  disabled,
  placeholder,
  emptyLabel = "Nothing available",
}: {
  label: string;
  value: string | null;
  options: Array<{ id: string; label: string }>;
  onChange: (value: string) => void;
  disabled?: boolean;
  placeholder: string;
  emptyLabel?: string;
}) {
  const empty = options.length === 0;
  return (
    <div className="mt-3.5">
      <FieldLabel>{label}</FieldLabel>
      <div className="relative">
        <select
          aria-label={label}
          value={value ?? ""}
          disabled={disabled || empty}
          onChange={(event) => onChange(event.target.value)}
          className={cn(
            "focus-ring h-11 w-full appearance-none rounded-2xl border border-white/[0.08] bg-black/20 px-3.5 pr-9 text-[13px] font-medium text-cream-50 outline-none transition-colors",
            "hover:border-white/[0.16] focus:border-cream-100/35 disabled:cursor-not-allowed disabled:text-cream-200/40",
          )}
        >
          {empty ? (
            <option value="">{emptyLabel}</option>
          ) : (
            <>
              {!value && (
                <option value="" disabled>
                  {placeholder}
                </option>
              )}
              {options.map((option) => (
                <option key={option.id} value={option.id} className="bg-ink-900 text-cream-50">
                  {option.label}
                </option>
              ))}
            </>
          )}
        </select>
        <ChevronDown
          size={15}
          className="pointer-events-none absolute right-3.5 top-1/2 -translate-y-1/2 text-cream-200/45"
        />
      </div>
    </div>
  );
}

function FieldLabel({ children }: { children: ReactNode }) {
  return (
    <div className="mb-1.5 text-[10px] font-semibold uppercase tracking-[0.13em] text-cream-200/45">
      {children}
    </div>
  );
}

function Hint({ children }: { children: ReactNode }) {
  return (
    <p className="mt-3.5 border-t border-white/[0.06] pt-3 text-[11.5px] leading-relaxed text-cream-200/45">
      {children}
    </p>
  );
}

function DemoNote() {
  return (
    <div className="mt-3.5 flex items-start gap-2 rounded-2xl border border-clay-300/20 bg-clay-300/[0.08] px-3 py-2.5 text-[11.5px] leading-relaxed text-cream-50/75">
      <FlaskConical size={13} className="mt-0.5 shrink-0 text-clay-300" />
      Test pattern is on, so this source uses the generated scene for now.
    </div>
  );
}

function CornerOption({
  corner,
  label,
  selected,
  onSelect,
}: {
  corner: PipCorner;
  label: string;
  selected: boolean;
  onSelect: () => void;
}) {
  const dotPosition: Record<PipCorner, string> = {
    topLeft: "left-1.5 top-1.5",
    topRight: "right-1.5 top-1.5",
    bottomLeft: "left-1.5 bottom-1.5",
    bottomRight: "right-1.5 bottom-1.5",
  };
  return (
    <button
      type="button"
      aria-pressed={selected}
      onClick={onSelect}
      className={cn(
        "focus-ring group flex items-center gap-2.5 rounded-2xl border px-2.5 py-2.5 text-left transition-colors",
        selected
          ? "border-cream-100/25 bg-cream-50/[0.09] text-cream-50"
          : "border-white/[0.07] bg-black/10 text-cream-100/60 hover:border-white/[0.14] hover:bg-white/[0.04]",
      )}
    >
      <span className="relative block h-8 w-11 shrink-0 overflow-hidden rounded-[7px] border border-white/15 bg-white/[0.05]">
        <span className="absolute inset-x-0 bottom-0 h-2 bg-white/[0.08]" />
        <span
          className={cn(
            "absolute h-2.5 w-3.5 rounded-[3px] border border-cream-50/90 bg-clay-500",
            dotPosition[corner],
          )}
        />
      </span>
      <span className="text-[12px] font-medium leading-tight tracking-[-0.01em]">{label}</span>
      {selected && <Check size={13} className="ml-auto shrink-0 text-cream-50" />}
    </button>
  );
}

function Segmented({
  value,
  options,
  onChange,
}: {
  value: string;
  options: Array<{ value: string; label: string; note?: string }>;
  onChange: (value: string) => void;
}) {
  return (
    <div className="flex gap-1 rounded-2xl border border-white/[0.07] bg-black/20 p-1">
      {options.map((option) => {
        const selected = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            aria-pressed={selected}
            onClick={() => onChange(option.value)}
            className={cn(
              "focus-ring flex h-10 flex-1 flex-col items-center justify-center rounded-[12px] px-2 text-[12.5px] font-medium transition-colors",
              selected
                ? "bg-cream-50 text-ink-900 shadow-[0_4px_12px_rgba(0,0,0,0.25)]"
                : "text-cream-100/60 hover:bg-white/[0.05] hover:text-cream-50",
            )}
          >
            <span className="leading-tight">{option.label}</span>
            {option.note && (
              <span
                className={cn(
                  "mt-0.5 text-[9.5px] font-medium leading-none",
                  selected ? "text-ink-900/55" : "text-cream-200/35",
                )}
              >
                {option.note}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
