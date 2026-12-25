import { cn } from "@/lib/format";

export function Logo({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 40 40"
      fill="none"
      aria-hidden="true"
      className={cn("shrink-0", className)}
    >
      <defs>
        <linearGradient id="sonder-logo-bg" x1="4" y1="2" x2="36" y2="38" gradientUnits="userSpaceOnUse">
          <stop stopColor="#03110C" />
          <stop offset="1" stopColor="#0F3A2B" />
        </linearGradient>
      </defs>
      <rect x="1" y="1" width="38" height="38" rx="13" fill="url(#sonder-logo-bg)" />
      <rect x="1.5" y="1.5" width="37" height="37" rx="12.5" stroke="rgba(248,234,220,0.22)" />
      <circle cx="25.5" cy="13.5" r="5" fill="#F3D2AF" />
      <path
        d="M7 25.2c3.1-2.9 6.2-2.9 9.3 0s6.2 2.9 9.3 0 5.3-2.7 7.4-1.1"
        stroke="#F8EADC"
        strokeWidth="2.6"
        strokeLinecap="round"
      />
      <path
        d="M8.5 30.7c2.5-2.1 5-2.1 7.5 0s5 2.1 7.5 0 4.7-2.2 6.8-1"
        stroke="#A55704"
        strokeOpacity="0.85"
        strokeWidth="2"
        strokeLinecap="round"
      />
    </svg>
  );
}
