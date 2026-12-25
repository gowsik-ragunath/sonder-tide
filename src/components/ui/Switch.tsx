import { cn } from "@/lib/format";

interface SwitchProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  label: string;
}

export function Switch({ checked, onChange, disabled, label }: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cn(
        "focus-ring relative h-6 w-10 shrink-0 rounded-full border transition-colors duration-200 disabled:opacity-45",
        checked
          ? "border-transparent bg-cream-50"
          : "border-white/10 bg-white/10 hover:bg-white/15",
      )}
    >
      <span
        className={cn(
          "absolute top-1/2 h-4 w-4 -translate-y-1/2 rounded-full shadow-[0_2px_6px_rgba(0,0,0,0.35)] transition-all duration-200",
          checked ? "left-[22px] bg-ink-900" : "left-[3px] bg-cream-200",
        )}
      />
    </button>
  );
}
